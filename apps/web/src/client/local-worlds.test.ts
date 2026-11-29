import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import { deleteLocalWorld, listLocalWorlds } from "./local-worlds.ts";

function directory(meta?: string) {
	return {
		kind: "directory",
		async getFileHandle(name: string) {
			assert.equal(name, "meta.json");
			if (meta === undefined) throw new DOMException("missing", "NotFoundError");
			return { getFile: async () => new Blob([meta]) };
		},
	};
}

function mockNavigator(t: TestContext, storage?: object, locks: object | null = {}) {
	for (const [key, value] of Object.entries({ storage, locks })) {
		const original = Object.getOwnPropertyDescriptor(navigator, key);
		Object.defineProperty(navigator, key, { configurable: true, value });
		t.after(() => {
			if (original) Object.defineProperty(navigator, key, original);
			else Reflect.deleteProperty(navigator, key);
		});
	}
}

test("lists valid OPFS world directories in name order, including unreadable metadata", async t => {
	mockNavigator(t, { getDirectory: async () => ({
		async *entries() {
			yield ["world-z", directory('{"gameMode":"survival"}')];
			yield ["world-missing", directory()];
			yield ["world-broken", directory("{")];
			yield ["world-invalid-mode", directory('{"gameMode":"hard"}')];
			yield ["world-a_0-1", directory('{"seed":"42"}')];
			yield ["world-UPPER", directory()];
			yield ["world--leading", directory()];
			yield ["world-", directory()];
			yield [`world-${"a".repeat(33)}`, directory()];
			yield ["other", directory()];
			yield ["world-file", { kind: "file" }];
		},
	}) });
	assert.deepEqual(await listLocalWorlds(), [
		{ name: "a_0-1", gameMode: "creative" },
		{ name: "broken", gameMode: undefined },
		{ name: "invalid-mode", gameMode: undefined },
		{ name: "missing", gameMode: undefined },
		{ name: "z", gameMode: "survival" },
	]);
});

test("returns null when OPFS is unavailable", async t => {
	mockNavigator(t, { getDirectory: async () => { throw new DOMException("unavailable", "SecurityError"); } });
	assert.equal(await listLocalWorlds(), null);
});

test("returns null without accessing OPFS when Web Locks are unavailable", async t => {
	const getDirectory = t.mock.fn();
	mockNavigator(t, { getDirectory }, null);
	assert.equal(await listLocalWorlds(), null);
	assert.equal(getDirectory.mock.callCount(), 0);
});

function mockDeletion(t: TestContext, { busy = false, error }: { busy?: boolean; error?: DOMException } = {}) {
	const held: string[] = [];
	const removeEntry = t.mock.fn(async (name: string, options: FileSystemRemoveOptions) => {
		assert.equal(name, "world-main");
		assert.deepEqual(options, { recursive: true });
		assert.deepEqual(held, ["mcworld-session-main", "mcworld-import-main"]);
		if (error) throw error;
	});
	const request = t.mock.fn(async (name: string, options: LockOptions | LockGrantedCallback, callback?: LockGrantedCallback) => {
		if (typeof options !== "function") {
			assert.equal(name, "mcworld-session-main");
			assert.deepEqual(options, { mode: "exclusive", ifAvailable: true });
			if (busy) return callback!(null);
		}
		const run = typeof options === "function" ? options : callback!;
		held.push(name);
		try {
			return await run({ name, mode: "exclusive" });
		} finally {
			held.pop();
		}
	});
	mockNavigator(t, { getDirectory: async () => ({ removeEntry }) }, { request });
	return { removeEntry, request };
}

test("removes a local world under the session and import locks", async t => {
	const { removeEntry } = mockDeletion(t);
	await deleteLocalWorld("main");
	assert.equal(removeEntry.mock.callCount(), 1);
});

test("treats an already missing world as successfully removed", async t => {
	const { removeEntry } = mockDeletion(t, { error: new DOMException("missing", "NotFoundError") });
	await deleteLocalWorld("main");
	assert.equal(removeEntry.mock.callCount(), 1);
});

test("refuses to remove a world when another tab holds its session lock", async t => {
	const { removeEntry, request } = mockDeletion(t, { busy: true });
	await assert.rejects(deleteLocalWorld("main"), {
		message: "ほかのタブでこのワールドを遊んでいるため削除できません。そのタブを閉じてからお試しください",
	});
	assert.equal(request.mock.callCount(), 1);
	assert.equal(removeEntry.mock.callCount(), 0);
});

test("reports an OPFS deletion error with its cause", async t => {
	const error = new DOMException("in use", "NoModificationAllowedError");
	mockDeletion(t, { error });
	await assert.rejects(deleteLocalWorld("main"), {
		message: "ワールドを削除できませんでした。開いているタブを閉じてからお試しください",
		cause: error,
	});
});

test("rejects invalid names before requesting locks", async t => {
	const { request } = mockDeletion(t);
	await assert.rejects(deleteLocalWorld("../main"), /ワールド名の形式が正しくありません/);
	assert.equal(request.mock.callCount(), 0);
});
