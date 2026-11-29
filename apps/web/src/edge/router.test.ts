import assert from "node:assert/strict";
import { test } from "node:test";
import { handle } from "./router.ts";
import { sha256Hex, skinObjectKey } from "./skin.ts";
import type { RouterDeps, User } from "./router.ts";
import { createDB } from "./db.ts";
import type { GameMode } from "./db.ts";
import { testDB } from "./d1-shim.test.ts";
import { archiveKey, backupId, backupPrefix, type BackupOutcome } from "./backup.ts";

const owner: User = { id: "owner", name: "Owner", email: "Owner@example.com", emailVerified: true };
const player: User = {
	id: "player",
	name: "Player",
	email: "PLAYER@example.com",
	emailVerified: true,
};
const other: User = { id: "other", name: "Other", email: "other@example.com", emailVerified: true };

async function setup(t) {
	const f = testDB();
	t.after(f.close);
	for (const u of [owner, player, other]) {
		f.user(u.id, u.email);
	}
	const db = createDB(f.db);
	await db.createWorld("lobby", owner.id, owner.email.toLowerCase());
	await db.putMember("lobby", player.email.toLowerCase(), "player");
	const lobby = await db.world("lobby");
	assert.ok(lobby);
	let user: User | null = null;
	const calls: string[] = [];
	const forwarded: Request[] = [];
	const revocations: [string, string][] = [];
	const roleChanges: [string, string, "operator" | "player"][] = [];
	const disconnections: [string, number, string][] = [];
	const evictions: string[] = [];
	const creations: [string, string, string, GameMode][] = [];
	const deletions: [string, string, number][] = [];
	const modeChanges: [name: string, mode: GameMode, revision?: number, createdAt?: number][] = [];
	const modes = new Map<string, { mode: GameMode; revision: number }>();
	let modeUpdateFails = false;
	let revokeFailures = 0;
	let createFailure: "reset failed" | Error | undefined;
	let deleteFailure: "not found" | "forbidden" | "data deletion failed" | Error | undefined;
	let roleUpdateFails = 0;
	const limits: [string, string][] = [];
	let blocked = "";
	let captcha = true;
	let authCalls = 0;
	const deps: RouterDeps = {
		env: {
			DEBUG: "0",
			ACCESS_TOKEN: "operator-secret",
			WORLD_CREATORS: "  OWNER@EXAMPLE.COM ,",
			BETTER_AUTH_SECRET: "test-only-secret",
			GOOGLE_CLIENT_ID: "test-id",
			GOOGLE_CLIENT_SECRET: "test-secret",
			TURNSTILE_SECRET_KEY: "1x0000000000000000000000000000000AA",
			TURNSTILE_SITE_KEY: "1x00000000000000000000AA",
		},
		worlds: {
			getByName(name) {
				calls.push(name);
				return {
					async fetch(request) {
						forwarded.push(request);
						return new Response("forwarded");
					},
					async revoke(userId) {
						revocations.push([name, userId]);
						if (revokeFailures > 0) {
							revokeFailures--;
							throw new Error("revoke failed");
						}
						return 0;
					},
					async refreshRole(...args: [userId: string, world: string]) {
						assert.equal(args.length, 2);
						const [userId, world] = args;
						assert.equal(world, name);
						const { email } = f.sqlite.prepare('SELECT lower(email) AS email FROM "user" WHERE id = ?').get(userId);
						const member = await db.member(world, email);
						assert.ok(member);
						const { role } = member;
						roleChanges.push([world, userId, role]);
						if (roleUpdateFails > 0) {
							roleUpdateFails--;
							throw new Error("role update failed");
						}
						return 1;
					},
					async disconnectAll(code, reason) {
						disconnections.push([name, code, reason]);
						return 2;
					},
					async getGameMode() {
						return modes.get(name)?.mode ?? "creative";
					},
					async getGameModeRevision() {
						return modes.get(name)?.revision ?? 0;
					},
					async setGameMode(...args: [mode: GameMode, revision?: number, createdAt?: number]) {
						modeChanges.push([name, ...args]);
						const [mode, revision] = args;
						if (modeUpdateFails) throw new Error("game mode update failed");
						const current = modes.get(name)?.revision ?? 0;
						const next = revision ?? current + 1;
						if (!Number.isSafeInteger(next) || next <= current) return;
						modes.set(name, { mode, revision: next });
					},
					async evict() {
						evictions.push(name);
					},
					async createWorld(world, userId, email, gameMode) {
						assert.equal(world, name);
						creations.push([world, userId, email, gameMode]);
						if (createFailure instanceof Error) throw createFailure;
						if (createFailure) return createFailure;
						return db.createWorld(world, userId, email, gameMode);
					},
					async deleteWorld(world, ownerId, createdAt) {
						assert.equal(world, name);
						deletions.push([world, ownerId, createdAt]);
						if (deleteFailure instanceof Error) throw deleteFailure;
						if (deleteFailure) return deleteFailure;
						await db.deleteWorld(world);
						return "deleted";
					},
					async metrics() {
						return { players: 1 };
					},
					async backup(world) {
						assert.equal(world, name);
						return { ok: false, reason: "unavailable" };
					},
					async backupPrefix(world) {
						assert.equal(world, name);
						return null;
					},
					async scenario(seed, ticks) {
						return { seed, ticks };
					},
				};
			},
		},
		auth: {
			async getSession() {
				return user ? { user, session: { id: `session-${user.id}` } } : null;
			},
			async handler() {
				authCalls++;
				return Response.json({ auth: true });
			},
		},
		db,
		async limiter(name, key) {
			limits.push([name, key]);
			return name !== blocked;
		},
		async turnstile() {
			return captcha;
		},
	};
	const request = (path: string, method = "GET", input?: unknown, headers = {}) =>
		handle(
			new Request(`https://game.example${path}`, {
				method,
				headers: { ...(method === "GET" ? {} : { Origin: "https://game.example" }), ...headers },
				body: input === undefined ? undefined : JSON.stringify(input),
			}),
			deps,
		);
	return {
		...f,
		deps,
		db,
		lobby,
		calls,
		forwarded,
		revocations,
		roleChanges,
		disconnections,
		evictions,
		creations,
		deletions,
		modeChanges,
		failModeUpdate() {
			modeUpdateFails = true;
		},
		failRevocation(count = Infinity) {
			revokeFailures = count;
		},
		failCreation(failure: typeof createFailure) {
			createFailure = failure;
		},
		failDeletion(failure: typeof deleteFailure) {
			deleteFailure = failure;
		},
		failRoleUpdate(count = Infinity) {
			roleUpdateFails = count;
		},
		limits,
		request,
		login(u: User | null) {
			user = u;
		},
		block(name: string) {
			blocked = name;
		},
		captcha(ok: boolean) {
			captcha = ok;
		},
		authCalls: () => authCalls,
	};
}

test("unauthenticated, unknown and non-member worlds never reach DO", async t => {
	const f = await setup(t);
	for (const path of ["/ws/lobby", "/api/worlds/lobby/metrics"]) {
		assert.equal((await f.request(path)).status, 401);
	}
	f.login(other);
	for (const path of ["/ws/lobby", "/api/worlds/lobby/metrics"]) {
		assert.equal((await f.request(path)).status, 403);
	}
	for (const path of ["/ws/missing", "/api/worlds/missing/metrics"]) {
		assert.equal((await f.request(path)).status, 404);
	}
	assert.deepEqual(f.calls, []);
});

test("membership uses verified lowercase email; forwarded identity overwrites client header", async t => {
	const f = await setup(t);
	f.login(player);
	assert.equal(
		(await f.request("/ws/lobby", "GET", undefined, { "X-MC-User": "spoofed" })).status,
		200,
	);
	assert.equal(f.forwarded[0].headers.get("X-MC-User"), player.id);
	assert.equal((await f.request("/api/worlds/lobby/metrics")).status, 403);
	f.login({ ...player, emailVerified: false });
	assert.equal((await f.request("/ws/lobby")).status, 403);
	f.login(owner);
	assert.equal((await f.request("/api/worlds/lobby/metrics")).status, 200);
	assert.deepEqual(f.calls, ["lobby", "lobby"]);
});

test("world creation validates gameMode and exposes it in lists and details", async t => {
	const f = await setup(t);
	f.login(owner);
	const create = (name: string, input = {}) =>
		f.request("/api/worlds", "POST", { name, turnstileToken: "token", ...input });
	assert.equal((await create("default")).status, 201);
	assert.equal((await create("survival", { gameMode: "survival" })).status, 201);
	for (const gameMode of ["hardcore", null, 1, {}]) {
		assert.equal((await create("invalid", { gameMode })).status, 400);
	}
	assert.equal(await f.db.world("invalid"), null);
	assert.deepEqual(f.creations, [
		["default", owner.id, "owner@example.com", "creative"],
		["survival", owner.id, "owner@example.com", "survival"],
	]);
	assert.deepEqual(await (await f.request("/api/worlds")).json(), { worlds: [
		{ name: "default", role: "operator", owner: true, gameMode: "creative" },
		{ name: "lobby", role: "operator", owner: true, gameMode: "creative" },
		{ name: "survival", role: "operator", owner: true, gameMode: "survival" },
	] });
	assert.deepEqual(await (await f.request("/api/worlds/survival")).json(), {
		name: "survival", role: "operator", owner: true, gameMode: "survival",
	});
});

for (const failure of ["reset failed", new Error("RPC failed")] as const) {
	test(`world creation returns 502 when the DO ${failure instanceof Error ? "throws" : "reports a reset failure"}`, async t => {
		const f = await setup(t);
		f.login(owner);
		f.failCreation(failure);
		const errors = t.mock.method(console, "error", () => {});
		const createWorld = t.mock.method(f.db, "createWorld");

		const response = await f.request("/api/worlds", "POST", { name: "new", turnstileToken: "token" });
		assert.equal(response.status, 502);
		assert.deepEqual(await response.json(), { error: "world reset failed" });
		assert.deepEqual(f.creations, [["new", owner.id, "owner@example.com", "creative"]]);
		assert.equal(createWorld.mock.callCount(), 0);
		assert.equal(await f.db.world("new"), null);
		if (failure instanceof Error) assert.deepEqual(errors.mock.calls[0].arguments, ["world reset failed", "new", failure]);
	});
}

test("DELETE delegates to the named DO and returns success", async t => {
	const f = await setup(t);
	f.login(owner);
	const response = await f.request("/api/worlds/lobby", "DELETE");
	assert.equal(response.status, 200);
	assert.deepEqual(await response.json(), {});
	assert.deepEqual(f.deletions, [["lobby", owner.id, f.lobby.createdAt]]);
	assert.equal(await f.db.world("lobby"), null);
	assert.deepEqual(await f.db.members("lobby"), []);
	assert.equal((await f.request("/ws/lobby")).status, 404);
});

test("DELETE requires world ownership, membership, same origin, and user rate limit", async t => {
	const f = await setup(t);
	const remove = (name = "lobby", headers = {}) =>
		f.request(`/api/worlds/${name}`, "DELETE", undefined, headers);
	assert.equal((await remove()).status, 401);
	await f.db.putMember("lobby", player.email.toLowerCase(), "operator");
	f.login(player);
	assert.equal((await remove()).status, 403);
	f.login(other);
	assert.equal((await remove()).status, 403);
	f.login(owner);
	assert.equal((await remove("missing")).status, 404);
	await f.db.deleteMember("lobby", "owner@example.com");
	assert.equal((await remove()).status, 403);
	await f.db.putMember("lobby", "owner@example.com", "operator");
	assert.equal((await remove("lobby", { Origin: "https://other.example" })).status, 403);
	for (const method of ["POST", "PUT", "OPTIONS"]) {
		assert.equal((await f.request("/api/worlds/lobby", method)).status, 405);
	}
	f.block("USER_LIMIT");
	assert.equal((await remove()).status, 429);
	assert.ok(await f.db.world("lobby"));
	assert.deepEqual(f.calls, []);
});

for (const [failure, status, error] of [
	["not found", 404, "not found"],
	["forbidden", 403, "forbidden"],
	["data deletion failed", 502, "world data deletion failed"],
	[new Error("RPC failed"), 502, "world data deletion failed"],
] as const) {
	test(`DELETE maps DO ${failure instanceof Error ? "exception" : failure} to ${status}`, async t => {
		const f = await setup(t);
		f.login(owner);
		f.failDeletion(failure);
		const errors = t.mock.method(console, "error", () => {});
		const deleteWorld = t.mock.method(f.db, "deleteWorld");

		const response = await f.request("/api/worlds/lobby", "DELETE");
		assert.deepEqual(f.deletions, [["lobby", owner.id, f.lobby.createdAt]]);
		assert.equal(deleteWorld.mock.callCount(), 0);
		assert.equal(response.status, status);
		assert.deepEqual(await response.json(), { error });
		if (failure instanceof Error) assert.deepEqual(errors.mock.calls[0].arguments, [error, "lobby", failure]);
	});
}

test("DELETE returns 502 if its D1 precheck fails", async t => {
	const f = await setup(t);
	f.login(owner);
	const failure = new Error("D1 unavailable");
	t.mock.method(f.db, "world", async () => { throw failure; });
	const errors = t.mock.method(console, "error", () => {});
	const response = await f.request("/api/worlds/lobby", "DELETE");
	assert.equal(response.status, 502);
	assert.deepEqual(await response.json(), { error: "world data deletion failed" });
	assert.deepEqual(errors.mock.calls[0].arguments, ["world data deletion failed", "lobby", failure]);
	assert.deepEqual(f.deletions, []);
});

test("PATCH requires a world operator, valid mode, same origin, and user rate limit", async t => {
	const f = await setup(t);
	const patch = (input = { gameMode: "survival" }, name = "lobby", headers = {}) =>
		f.request(`/api/worlds/${name}`, "PATCH", input, headers);
	assert.equal((await patch()).status, 401);
	for (const user of [player, other]) {
		f.login(user);
		assert.equal((await patch()).status, 403);
	}
	f.login(owner);
	assert.equal((await patch(undefined, "missing")).status, 404);
	for (const input of [{}, { gameMode: null }, { gameMode: "invalid" }]) {
		assert.equal((await patch(input)).status, 400);
	}
	assert.equal((await patch(undefined, "lobby", { Origin: "https://other.example" })).status, 403);
	f.block("USER_LIMIT");
	assert.equal((await patch()).status, 429);
	assert.deepEqual(f.limits.at(-1), ["USER_LIMIT", owner.id]);
	assert.deepEqual(f.modeChanges, []);
	assert.equal((await f.db.world("lobby"))?.gameMode, "creative");
	assert.equal((await f.db.world("lobby"))?.gameModeRevision, 1);

	f.block("");
	await f.db.putMember("lobby", player.email.toLowerCase(), "operator");
	f.login(player);
	const response = await patch();
	assert.equal(response.status, 200);
	assert.deepEqual(await response.json(), { gameMode: "survival" });
	assert.equal((await f.db.world("lobby"))?.gameMode, "survival");
	assert.equal((await f.db.world("lobby"))?.gameModeRevision, 2);
	assert.deepEqual(f.modeChanges, [["lobby", "survival", 2, f.lobby.createdAt]]);
	assert.equal((await f.request("/ws/lobby", "GET", undefined, {
		"X-MC-Game-Mode": "creative",
		"X-MC-Game-Mode-Revision": "9",
	})).status, 200);
	assert.equal(f.forwarded[0].headers.get("X-MC-Game-Mode"), "survival");
	assert.equal(f.forwarded[0].headers.get("X-MC-Game-Mode-Revision"), "2");
});

test("failed game mode RPC leaves the new D1 value for the next WebSocket", async t => {
	const f = await setup(t);
	f.login(owner);
	f.failModeUpdate();
	const log = t.mock.method(console, "error", () => {});
	const response = await f.request("/api/worlds/lobby", "PATCH", { gameMode: "survival" });
	assert.equal(response.status, 502);
	assert.deepEqual(f.modeChanges, [["lobby", "survival", 2, f.lobby.createdAt]]);
	assert.equal(log.mock.callCount(), 1);
	assert.equal((await f.db.world("lobby"))?.gameMode, "survival");
	assert.equal((await f.db.world("lobby"))?.gameModeRevision, 2);
	assert.equal((await f.request("/ws/lobby", "GET", undefined, {
		"X-MC-Game-Mode": "creative",
		"X-MC-Game-Mode-Revision": "0",
	})).status, 200);
	assert.equal(f.forwarded[0].headers.get("X-MC-Game-Mode"), "survival");
	assert.equal(f.forwarded[0].headers.get("X-MC-Game-Mode-Revision"), "2");
});

for (const method of ["DELETE", "PATCH"] as const) {
	for (const [state, status, message] of [
		["recreated", 404, "not found"],
		["deleted", 404, "not found"],
		["demoted", 403, "forbidden"],
		["removed", 403, "forbidden"],
	] as const) {
		test(`${method} returns ${status} if the world or actor is ${state} after authorization`, async t => {
			let now = 1_000;
			t.mock.method(Date, "now", () => now);
			const f = await setup(t);
			const actorEmail = owner.email.toLowerCase();
			const targetEmail = player.email.toLowerCase();
			f.login(owner);
			const member = f.db.member;
			t.mock.method(f.db, "member").mock.mockImplementationOnce(async (name, email) => {
				const authorized = await member(name, email);
				assert.deepEqual(authorized, { role: "operator" });
				if (state === "demoted") await f.db.putMember(name, actorEmail, "player");
				if (state === "removed") await f.db.deleteMember(name, actorEmail);
				if (state === "recreated" || state === "deleted") await f.db.deleteWorld(name);
				if (state === "recreated") {
					now++;
					assert.equal(await f.db.createWorld(name, other.id, other.email), "created");
					await f.db.putMember(name, actorEmail, "operator");
					await f.db.putMember(name, targetEmail, "player");
				}
				return authorized;
			});

			const response = method === "PATCH"
				? await f.request("/api/worlds/lobby", "PATCH", { gameMode: "survival" })
				: await f.request("/api/worlds/lobby/members/player%40example.com", "DELETE");
			assert.equal(response.status, status);
			assert.deepEqual(await response.json(), { error: message });
			assert.deepEqual(f.calls, []);
			if (state !== "deleted") {
				assert.deepEqual(await member("lobby", targetEmail), { role: "player" });
				const world = await f.db.world("lobby");
				assert.equal(world?.gameMode, "creative");
				assert.equal(world?.gameModeRevision, 1);
			}
		});
	}
}

test("open and ops WebSockets strip the untrusted game mode header", async t => {
	const f = await setup(t);
	const headers = { "X-MC-Game-Mode": "survival", "X-MC-Game-Mode-Revision": "9" };
	assert.equal((await f.request("/ws/lobby", "GET", undefined, { ...headers, Authorization: "Bearer operator-secret" })).status, 200);
	f.deps.env.DEBUG = "1";
	assert.equal((await f.request("/ws/lobby", "GET", undefined, headers)).status, 200);
	assert.deepEqual(f.forwarded.map(request => request.headers.get("X-MC-Game-Mode")), [null, null]);
	assert.deepEqual(f.forwarded.map(request => request.headers.get("X-MC-Game-Mode-Revision")), [null, null]);
});

test("debug gamemode uses the open debug route guards and updates D1 and the DO", async t => {
	const f = await setup(t);
	const path = "/api/debug/gamemode?world=lobby&mode=survival";
	assert.equal((await f.request(path, "POST", undefined, { Authorization: "Bearer operator-secret" })).status, 404);
	f.deps.env.DEBUG = "1";
	f.block("IP_LIMIT");
	assert.equal((await f.request(path)).status, 405);
	assert.equal((await f.request(path, "POST", undefined, { Origin: "https://other.example" })).status, 403);
	for (const params of ["world=lobby", "world=lobby&mode=bad", "world=BAD&mode=survival"]) {
		assert.equal((await f.request(`/api/debug/gamemode?${params}`, "POST")).status, 400);
	}
	assert.deepEqual(f.modeChanges, []);
	const response = await handle(new Request(`https://game.example${path}`, { method: "POST" }), f.deps);
	assert.equal(response.status, 200);
	assert.deepEqual(await response.json(), { gameMode: "survival" });
	assert.deepEqual(f.modeChanges, [["lobby", "survival", 2]]);
	assert.equal((await (await f.request("/api/worlds/lobby")).json()).gameMode, "survival");
	assert.equal((await f.db.world("lobby"))?.gameMode, "survival");
	assert.equal((await f.db.world("lobby"))?.gameModeRevision, 2);
	assert.deepEqual(f.limits, []);

	f.login(owner);
	assert.equal((await f.request("/api/worlds/lobby", "PATCH", { gameMode: "creative" })).status, 200);
	assert.deepEqual(f.modeChanges, [["lobby", "survival", 2], ["lobby", "creative", 3, f.lobby.createdAt]]);
	assert.equal((await f.db.world("lobby"))?.gameMode, "creative");
	assert.equal((await f.db.world("lobby"))?.gameModeRevision, 3);
	assert.equal((await (await f.request("/api/worlds/lobby")).json()).gameMode, "creative");
});

test("debug gamemode applies when the DO revision is ahead of D1", async t => {
	const f = await setup(t);
	f.deps.env.DEBUG = "1";
	const world = f.deps.worlds.getByName("lobby");
	await world.setGameMode("creative", 7);
	await world.setGameMode("survival", 7);
	assert.equal(await world.getGameMode(), "creative");
	assert.equal((await f.db.world("lobby"))?.gameModeRevision, 1);

	const response = await f.request("/api/debug/gamemode?world=lobby&mode=survival", "POST");
	assert.equal(response.status, 200);
	assert.equal(await world.getGameMode(), "survival");
	assert.equal(await world.getGameModeRevision(), 8);
	assert.equal((await f.db.world("lobby"))?.gameMode, "survival");
	assert.equal((await f.db.world("lobby"))?.gameModeRevision, 8);
	assert.deepEqual(f.modeChanges.at(-1), ["lobby", "survival", 8]);
});

test("debug gamemode updates disposable worlds without creating a D1 row", async t => {
	const f = await setup(t);
	f.deps.env.DEBUG = "1";
	const response = await f.request("/api/debug/gamemode?world=disposable&mode=survival", "POST");
	assert.equal(response.status, 200);
	assert.deepEqual(await response.json(), { gameMode: "survival" });
	assert.deepEqual(f.modeChanges, [["disposable", "survival", undefined]]);
	assert.equal(await f.db.world("disposable"), null);
});

test("debug gamemode updates only the DO when the D1 lookup fails", async t => {
	const f = await setup(t);
	f.deps.env.DEBUG = "1";
	const lookup = t.mock.method(f.db, "world", async () => {
		throw new Error("D1_ERROR: no such table: world: SQLITE_ERROR");
	});
	const update = t.mock.method(f.db, "setWorldGameMode");

	const response = await f.request("/api/debug/gamemode?world=disposable&mode=survival", "POST");
	assert.equal(response.status, 200);
	assert.deepEqual(await response.json(), { gameMode: "survival" });
	assert.equal(lookup.mock.callCount(), 1);
	assert.equal(update.mock.callCount(), 0);
	assert.deepEqual(f.modeChanges, [["disposable", "survival", undefined]]);
});

test("debug gamemode updates D1 and the DO after a failed lookup on the same world", async t => {
	const f = await setup(t);
	f.deps.env.DEBUG = "1";
	const world = f.deps.worlds.getByName("lobby");
	const initial = await f.db.world("lobby");
	assert.ok(initial);
	await world.setGameMode(initial.gameMode, initial.gameModeRevision);
	const lookup = t.mock.method(f.db, "world", async () => {
		throw new Error("D1_ERROR: no such table: world: SQLITE_ERROR");
	}, { times: 1 });

	const path = "/api/debug/gamemode?world=lobby";
	const first = await f.request(`${path}&mode=survival`, "POST");
	assert.equal(first.status, 200);
	assert.equal(await world.getGameMode(), "survival");
	const firstRevision = await world.getGameModeRevision();
	assert.ok(firstRevision > initial.gameModeRevision);
	assert.equal(lookup.mock.callCount(), 1);
	assert.deepEqual(await f.db.world("lobby"), initial);

	const second = await f.request(`${path}&mode=creative`, "POST");
	assert.equal(second.status, 200);
	const row = await f.db.world("lobby");
	assert.ok(row);
	assert.equal(row.gameMode, "creative");
	assert.equal(await world.getGameMode(), "creative");
	assert.ok(row.gameModeRevision > firstRevision);
	assert.equal(await world.getGameModeRevision(), row.gameModeRevision);
});

test("debug gamemode returns an error when the D1 update fails for an existing world", async t => {
	const f = await setup(t);
	f.deps.env.DEBUG = "1";
	const update = t.mock.method(f.db, "setWorldGameMode", async () => {
		throw new Error("D1 update failed");
	});
	t.mock.method(console, "error", () => {});

	const response = await f.request("/api/debug/gamemode?world=lobby&mode=survival", "POST");
	assert.equal(response.status, 500);
	assert.equal(update.mock.callCount(), 1);
	assert.deepEqual(f.modeChanges, []);
	assert.equal((await f.db.world("lobby"))?.gameModeRevision, 1);
});

test("Worker replaces spoofed chat names with the verified session, operator or dev display name", async t => {
	const f = await setup(t);
	const name = "空 🙂 %";
	const headers = { "x-mc-name": "spoofed" };
	f.login({ ...player, name });
	assert.equal((await f.request("/ws/lobby", "GET", undefined, headers)).status, 200);
	assert.equal(f.forwarded[0].headers.get("X-MC-Name"), encodeURIComponent(name));

	assert.equal((await f.request("/ws/lobby", "GET", undefined, { ...headers, Authorization: "Bearer operator-secret" })).status, 200);
	assert.equal(f.forwarded[1].headers.get("X-MC-Name"), "operator");

	f.login(null);
	f.deps.env.DEBUG = "1";
	assert.equal((await f.request("/ws/lobby", "GET", undefined, headers)).status, 200);
	const identity = f.forwarded[2].headers.get("X-MC-User");
	assert.match(identity, /^dev:[0-9a-f]{8}-/);
	assert.equal(f.forwarded[2].headers.get("X-MC-Name"), `dev-${identity.slice(4, 8)}`);
});

test("Worker strips a spoofed role and assigns operator or player", async t => {
	const f = await setup(t);
	f.login(player);
	assert.equal((await f.request("/ws/lobby", "GET", undefined, { "x-mc-role": "operator" })).status, 200);
	assert.equal(f.forwarded[0].headers.get("X-MC-Role"), "player");

	f.login(owner);
	assert.equal((await f.request("/ws/lobby", "GET", undefined, { "X-MC-Role": "player" })).status, 200);
	assert.equal(f.forwarded[1].headers.get("X-MC-Role"), "operator");

	assert.equal((await f.request("/ws/lobby", "GET", undefined, {
		"X-MC-Role": "player",
		Authorization: "Bearer operator-secret",
	})).status, 200);
	assert.equal(f.forwarded[2].headers.get("X-MC-Role"), "operator");

	f.login(null);
	f.deps.env.DEBUG = "1";
	assert.equal((await f.request("/ws/lobby", "GET", undefined, { "X-MC-Role": "player" })).status, 200);
	assert.equal(f.forwarded[3].headers.get("X-MC-Role"), "operator");
});

test("member role changes pass the requested world to refreshRole for every matching user after writing to D1", async t => {
	const f = await setup(t);
	f.user("player-alias", "player@example.com");
	f.login(owner);
	assert.equal(await f.db.createWorld("role-world", owner.id, owner.email.toLowerCase()), "created");
	const promoted = await f.request("/api/worlds/role-world/members", "POST", {
		email: "PLAYER@example.com",
		role: "operator",
	});
	assert.equal(promoted.status, 200);
	assert.deepEqual(await promoted.json(), { email: "player@example.com", role: "operator" });
	assert.deepEqual([...f.roleChanges].sort(), [
		["role-world", "player", "operator"],
		["role-world", "player-alias", "operator"],
	]);
});

test("member addition returns 404 if the world is recreated while reading the body", async t => {
	let now = 1_000;
	t.mock.method(Date, "now", () => now);
	const f = await setup(t);
	f.login(owner);
	const reading = Promise.withResolvers<ReadableStreamDefaultController<Uint8Array>>();
	const body = new ReadableStream<Uint8Array>({
		pull(controller) { reading.resolve(controller); },
	}, { highWaterMark: 0 });
	const response = handle(new Request("https://game.example/api/worlds/lobby/members", {
		method: "POST",
		headers: { Origin: "https://game.example" },
		body,
		duplex: "half",
	} as RequestInit), f.deps);
	const controller = await Promise.race([
		reading.promise,
		response.then(result => assert.fail(`expected to read the body before responding with ${result.status}`)),
	]);
	await f.db.deleteWorld("lobby");
	now++;
	assert.equal(await f.db.createWorld("lobby", other.id, other.email), "created");
	controller.enqueue(new TextEncoder().encode(JSON.stringify({ email: owner.email, role: "operator" })));
	controller.close();

	const result = await response;
	assert.equal(result.status, 404);
	assert.deepEqual(await result.json(), { error: "not found" });
	assert.equal(await f.db.member("lobby", owner.email.toLowerCase()), null);
	assert.deepEqual(f.calls, []);
});

test("member role update retries refreshRole once and returns 502 when both attempts fail", async t => {
	const f = await setup(t);
	f.login(owner);
	f.failRoleUpdate(1);
	const retried = await f.request("/api/worlds/lobby/members", "POST", {
		email: "player@example.com",
		role: "operator",
	});
	assert.equal(retried.status, 200);
	assert.deepEqual(await retried.json(), { email: "player@example.com", role: "operator" });
	assert.deepEqual(f.roleChanges, [
		["lobby", "player", "operator"],
		["lobby", "player", "operator"],
	]);

	const missing = await f.request("/api/worlds/lobby/members", "POST", {
		email: "ghost@example.com",
		role: "player",
	});
	assert.equal(missing.status, 200);
	assert.deepEqual(await missing.json(), { email: "ghost@example.com", role: "player" });
	assert.deepEqual(f.roleChanges, [
		["lobby", "player", "operator"],
		["lobby", "player", "operator"],
	]);

	f.roleChanges.length = 0;
	f.failRoleUpdate(2);
	const denied = await f.request("/api/worlds/lobby/members", "POST", {
		email: "player@example.com",
		role: "player",
	});
	assert.equal(denied.status, 502);
	assert.deepEqual(await denied.json(), { error: "role update failed" });
	assert.deepEqual(await f.db.member("lobby", "player@example.com"), { role: "player" });
	assert.deepEqual(f.roleChanges, [
		["lobby", "player", "player"],
		["lobby", "player", "player"],
	]);
});

test("operator Bearer bypasses registration; cookie does not; failures consume AUTH_LIMIT", async t => {
	const f = await setup(t);
	for (const path of ["/ws/missing", "/api/worlds/missing/metrics"]) {
		assert.equal(
			(await f.request(path, "GET", undefined, { Cookie: "mc_session=operator-secret" })).status,
			401,
		);
		assert.equal(
			(await f.request(path, "GET", undefined, { Authorization: "Bearer operator-secret" })).status,
			200,
		);
	}
	assert.match(f.forwarded[0].headers.get("X-MC-User"), /^ops:/);
	assert.equal(
		(
			await f.request("/ws/lobby", "GET", undefined, {
				Authorization: "Bearer wrong",
				"CF-Connecting-IP": "192.0.2.1",
			})
		).status,
		401,
	);
	assert.ok(f.limits.some(([name, key]) => name === "AUTH_LIMIT" && key === "192.0.2.1"));
});

test("world creation permission, captcha, duplicate, quota, and creator membership", async t => {
	const f = await setup(t);
	const create = (name = "new") =>
		f.request("/api/worlds", "POST", { name, turnstileToken: "token" });
	assert.equal((await create()).status, 401);
	f.login(other);
	assert.equal((await create()).status, 403);
	f.login(owner);
	f.captcha(false);
	assert.equal((await create()).status, 403);
	f.captcha(true);
	assert.equal((await create("BAD NAME")).status, 400);
	const created = await create();
	assert.equal(created.status, 201);
	assert.deepEqual(await created.json(), { name: "new" });
	assert.deepEqual(await f.db.member("new", "owner@example.com"), { role: "operator" });
	const duplicate = await create();
	assert.equal(duplicate.status, 409);
	assert.deepEqual(await duplicate.json(), { error: "already exists" });
	assert.deepEqual(f.creations.slice(0, 2), [
		["new", owner.id, "owner@example.com", "creative"],
		["new", owner.id, "owner@example.com", "creative"],
	]);
	for (const name of ["two", "three", "four"]) {
		assert.equal((await create(name)).status, 201);
	}
	const limited = await create("six");
	assert.equal(limited.status, 429);
	assert.deepEqual(await limited.json(), { error: "rate limited" });
});

test("member API restricts operators and protects owner; lists and normalizes invites", async t => {
	const f = await setup(t);
	f.login(player);
	assert.equal((await f.request("/api/worlds/lobby/members")).status, 403);
	f.login(owner);
	assert.equal(
		(await f.request("/api/worlds/lobby/members/OWNER%40example.com", "DELETE")).status,
		400,
	);
	assert.equal(
		(
			await f.request("/api/worlds/lobby/members", "POST", {
				email: "OWNER@example.com",
				role: "player",
			})
		).status,
		400,
	);
	assert.equal(
		(
			await f.request("/api/worlds/lobby/members", "POST", {
				email: "Invited@example.com",
				role: "player",
			})
		).status,
		200,
	);
	assert.deepEqual(await f.db.member("lobby", "invited@example.com"), { role: "player" });
	const list = await (await f.request("/api/worlds/lobby/members")).json();
	assert.equal(list.members.length, 3);
	assert.equal(
		(await f.request("/api/worlds/lobby/members/invited%40example.com", "DELETE")).status,
		200,
	);
	assert.equal(await f.db.member("lobby", "invited@example.com"), null);
});

test("mutations require exact same Origin; websocket rejects foreign origins first", async t => {
	const f = await setup(t);
	f.login(owner);
	assert.equal(
		(
			await f.request(
				"/api/worlds",
				"POST",
				{ name: "new", turnstileToken: "token" },
				{ Origin: "https://evil.example" },
			)
		).status,
		403,
	);
	assert.equal(
		(
			await f.request("/api/worlds/lobby/members/player%40example.com", "DELETE", undefined, {
				Origin: "null",
			})
		).status,
		403,
	);
	const request = new Request("https://game.example/api/worlds", { method: "POST", body: "{}" });
	assert.equal((await handle(request, f.deps)).status, 403);
	f.block("IP_LIMIT");
	assert.equal(
		(await f.request("/ws/lobby", "GET", undefined, { Origin: "https://evil.example" })).status,
		403,
	);
	assert.deepEqual(f.calls, []);
});

test("all three rate limiters reject with 429; get-session skips AUTH_LIMIT", async t => {
	const f = await setup(t);
	f.login(owner);
	f.block("IP_LIMIT");
	assert.equal((await f.request("/ws/lobby")).status, 429);
	assert.equal((await f.request("/api/me")).status, 429);
	f.block("AUTH_LIMIT");
	assert.equal((await f.request("/api/auth/sign-in/social", "POST", {})).status, 429);
	assert.equal((await f.request("/api/auth/get-session")).status, 200);
	assert.equal(
		(await f.request("/ws/lobby", "GET", undefined, { Authorization: "Bearer wrong" })).status,
		429,
	);
	f.block("USER_LIMIT");
	assert.equal(
		(await f.request("/api/worlds", "POST", { name: "new", turnstileToken: "token" })).status,
		429,
	);
	assert.ok(f.limits.some(([name, key]) => name === "USER_LIMIT" && key === owner.id));
});

test("each required secret fails closed including operator requests", async t => {
	const f = await setup(t);
	for (const key of [
		"BETTER_AUTH_SECRET",
		"GOOGLE_CLIENT_ID",
		"GOOGLE_CLIENT_SECRET",
		"TURNSTILE_SECRET_KEY",
		"TURNSTILE_SITE_KEY",
	] as const) {
		const saved = f.deps.env[key];
		delete f.deps.env[key];
		for (const path of [
			"/api/me",
			"/ws/lobby",
			"/api/worlds/lobby/metrics",
			"/api/auth/get-session",
		]) {
			assert.equal(
				(await f.request(path, "GET", undefined, { Authorization: "Bearer operator-secret" }))
					.status,
				503,
			);
		}
		f.deps.env[key] = saved;
	}
	assert.deepEqual(f.calls, []);
});

test("DEBUG stays open without secrets and bypasses limiters", async t => {
	const f = await setup(t);
	f.deps.env = { DEBUG: "1" };
	f.block("IP_LIMIT");
	assert.equal(
		(await f.request("/ws/unregistered", "GET", undefined, { "X-MC-User": "spoofed" })).status,
		200,
	);
	assert.match(f.forwarded[0].headers.get("X-MC-User"), /^dev:/);
	assert.equal((await f.request("/api/worlds/unregistered/metrics")).status, 200);
	assert.deepEqual(await (await f.request("/api/worlds/unregistered")).json(), {
		name: "unregistered",
		role: "operator",
		owner: false,
		gameMode: "creative",
	});
	assert.deepEqual(f.limits, []);
	assert.equal((await f.request("/api/debug/scenario?seed=-2026&ticks=1")).status, 200);
	assert.equal((await f.request("/api/debug/scenario?ticks=2001")).status, 400);
	assert.equal((await f.request("/api/debug/scenario", "POST", {})).status, 405);
});

test("me, world lists, JSON size, malformed bodies, and response cache headers", async t => {
	const f = await setup(t);
	f.login(owner);
	const me = await f.request("/api/me");
	assert.equal(me.headers.get("Cache-Control"), "no-store");
	assert.equal((await me.json()).canCreateWorlds, true);
	assert.deepEqual(await (await f.request("/api/worlds")).json(), {
		worlds: [{ name: "lobby", role: "operator", owner: true, gameMode: "creative" }],
	});
	assert.deepEqual(await (await f.request("/api/worlds/lobby")).json(), {
		name: "lobby",
		role: "operator",
		owner: true,
		gameMode: "creative",
	});
	for (const text of [
		"{",
		"[]",
		"null",
		JSON.stringify({ name: "new", turnstileToken: "x".repeat(2048) }),
		JSON.stringify({ name: "new" }),
	]) {
		assert.equal(
			(
				await handle(
					new Request("https://game.example/api/worlds", {
						method: "POST",
						headers: { Origin: "https://game.example" },
						body: text,
					}),
					f.deps,
				)
			).status,
			400,
		);
	}
	assert.equal((await f.request("/api/session")).status, 404);
});

test("member deletion revokes every user ID matching the normalized email", async t => {
	const f = await setup(t);
	f.user("player-alias", "player@example.com");
	f.login(owner);
	const response = await f.request("/api/worlds/lobby/members/PLAYER%40example.com", "DELETE");
	assert.equal(response.status, 200);
	assert.equal(await f.db.member("lobby", "player@example.com"), null);
	assert.deepEqual(f.revocations.sort(), [
		["lobby", "player"],
		["lobby", "player-alias"],
	]);
});

test("member deletion returns 502 after both revoke attempts fail", async t => {
	const f = await setup(t);
	f.login(owner);
	f.failRevocation(2);
	const response = await f.request("/api/worlds/lobby/members/player%40example.com", "DELETE");
	assert.equal(response.status, 502);
	assert.deepEqual(await response.json(), { error: "revoke failed" });
	assert.equal(await f.db.member("lobby", "player@example.com"), null);
	assert.deepEqual(f.revocations, [
		["lobby", player.id],
		["lobby", player.id],
	]);
	assert.equal(
		(await f.request("/api/worlds/lobby/members/player%40example.com", "DELETE")).status,
		200,
	);
	assert.equal(f.revocations.length, 3);
});

test("successful sign-out revokes all memberships and preserves the auth response", async t => {
	const errors = t.mock.method(console, "error", () => {});
	const f = await setup(t);
	await f.db.createWorld("other-world", other.id, other.email.toLowerCase());
	await f.db.putMember("other-world", player.email.toLowerCase(), "player");
	f.login(player);
	f.failRevocation();
	f.deps.auth.handler = async () => {
		f.login(null);
		return Response.json(
			{ signedOut: true },
			{
				status: 202,
				headers: { "Set-Cookie": "session=; Max-Age=0" },
			},
		);
	};
	const response = await f.request("/api/auth/sign-out", "POST", {});
	assert.equal(response.status, 202);
	assert.equal(response.headers.get("Set-Cookie"), "session=; Max-Age=0");
	assert.deepEqual(await response.json(), { signedOut: true });
	assert.deepEqual(f.revocations, [
		["lobby", player.id],
		["other-world", player.id],
		["lobby", player.id],
		["other-world", player.id],
	]);
	assert.deepEqual(
		errors.mock.calls.map(call => call.arguments),
		[
			["revoke failed", "lobby", player.id],
			["revoke failed", "other-world", player.id],
		],
	);
});

test("sign-out preserves the auth response when membership lookup rejects", async t => {
	const errors = t.mock.method(console, "error", () => {});
	const f = await setup(t);
	f.login(player);
	const cause = new Error("membership lookup failed");
	f.deps.db.worlds = async () => {
		throw cause;
	};
	f.deps.auth.handler = async () =>
		Response.json(
			{ signedOut: true },
			{
				status: 202,
				headers: {
					"Set-Cookie": "session=; Max-Age=0",
					"X-Auth-Result": "signed-out",
				},
			},
		);
	const response = await f.request("/api/auth/sign-out", "POST", {});
	assert.equal(response.status, 202);
	assert.equal(response.headers.get("Set-Cookie"), "session=; Max-Age=0");
	assert.equal(response.headers.get("X-Auth-Result"), "signed-out");
	assert.deepEqual(await response.json(), { signedOut: true });
	assert.deepEqual(
		errors.mock.calls.map(call => call.arguments),
		[["sign-out revoke failed", player.id, cause]],
	);
	assert.deepEqual(f.revocations, []);
});

test("failed sign-out does not revoke memberships", async t => {
	const f = await setup(t);
	f.login(player);
	f.deps.auth.handler = async () => Response.json({ error: "failed" }, { status: 400 });
	const response = await f.request("/api/auth/sign-out", "POST", {});
	assert.equal(response.status, 400);
	assert.deepEqual(await response.json(), { error: "failed" });
	assert.deepEqual(f.revocations, []);
	assert.deepEqual(f.calls, []);
});

test("sign-out without a verified user does not revoke memberships", async t => {
	const f = await setup(t);
	for (const user of [null, { ...player, emailVerified: false }]) {
		f.login(user);
		assert.equal((await f.request("/api/auth/sign-out", "POST", {})).status, 200);
	}
	assert.deepEqual(f.revocations, []);
	assert.deepEqual(f.calls, []);
});

test("member deletion retries a single revoke failure and returns 200", async t => {
	const f = await setup(t);
	f.login(owner);
	f.failRevocation(1);
	const response = await f.request("/api/worlds/lobby/members/player%40example.com", "DELETE");
	assert.equal(response.status, 200);
	assert.deepEqual(await response.json(), {});
	assert.deepEqual(f.revocations, [
		["lobby", player.id],
		["lobby", player.id],
	]);
});

test("Worker timestamps authorization before the membership query and removes spoofed timestamps", async t => {
	const f = await setup(t);
	f.login(player);
	let now = 100_000;
	t.mock.method(Date, "now", () => now);
	const member = f.deps.db.member;
	f.deps.db.member = async (name, email) => {
		now = 105_000;
		return member(name, email);
	};
	assert.equal(
		(
			await f.request("/ws/lobby", "GET", undefined, {
				"X-MC-Authorized-At": "9999999999999",
			})
		).status,
		200,
	);
	assert.equal(f.forwarded[0].headers.get("X-MC-Authorized-At"), "100000");
});

test("Worker supplies authorization timestamps for operator and development connections", async t => {
	const f = await setup(t);
	t.mock.method(Date, "now", () => 100_000);
	assert.equal(
		(
			await f.request("/ws/lobby", "GET", undefined, {
				Authorization: "Bearer operator-secret",
				"X-MC-Authorized-At": "spoofed",
			})
		).status,
		200,
	);
	f.deps.env = { DEBUG: "1" };
	assert.equal(
		(
			await f.request("/ws/lobby", "GET", undefined, {
				"X-MC-Authorized-At": "spoofed",
			})
		).status,
		200,
	);
	assert.equal(f.forwarded.length, 2);
	for (const request of f.forwarded) {
		assert.equal(request.headers.get("X-MC-Authorized-At"), "100000");
	}
});

test("debug disconnect is hidden in production and bypasses limits in development", async t => {
	const f = await setup(t);
	const disconnect = () => handle(new Request("https://game.example/api/debug/disconnect?world=lobby", { method: "POST" }), f.deps);
	assert.equal((await disconnect()).status, 404);
	assert.deepEqual(f.calls, []);
	f.deps.env = { DEBUG: "1" };
	f.block("IP_LIMIT");
	assert.equal((await f.request("/api/debug/disconnect?world=lobby")).status, 405);
	assert.equal((await f.request("/api/debug/disconnect?world=BAD", "POST")).status, 400);
	const response = await disconnect();
	assert.equal(response.status, 200);
	assert.deepEqual(await response.json(), { disconnected: 2 });
	assert.deepEqual(f.disconnections, [["lobby", 1012, "debug disconnect"]]);
	assert.deepEqual(f.limits, []);
});

test("debug disconnect rejects a different Origin without disconnecting players", async t => {
	const f = await setup(t);
	f.deps.env = { DEBUG: "1" };
	const response = await f.request("/api/debug/disconnect?world=lobby", "POST", undefined, { Origin: "https://other.example" });
	assert.equal(response.status, 403);
	assert.deepEqual(await response.json(), { error: "forbidden origin" });
	assert.deepEqual(f.calls, []);
	assert.deepEqual(f.disconnections, []);
});

for (const origin of ["https://game.example", null]) {
	test(`debug disconnect accepts ${origin === null ? "no Origin" : "the same Origin"}`, async t => {
		const f = await setup(t);
		f.deps.env = { DEBUG: "1" };
		const response = await handle(new Request("https://game.example/api/debug/disconnect?world=lobby", {
			method: "POST",
			headers: origin === null ? {} : { Origin: origin },
		}), f.deps);
		assert.equal(response.status, 200);
		assert.deepEqual(await response.json(), { disconnected: 2 });
		assert.deepEqual(f.disconnections, [["lobby", 1012, "debug disconnect"]]);
	});
}

test("debug evict is hidden in production and bypasses limits in development", async t => {
	const f = await setup(t);
	const evict = () => handle(new Request("https://game.example/api/debug/evict?world=lobby", { method: "POST" }), f.deps);
	assert.equal((await evict()).status, 404);
	assert.deepEqual(f.calls, []);
	f.deps.env = { DEBUG: "1" };
	f.block("IP_LIMIT");
	assert.equal((await f.request("/api/debug/evict?world=lobby")).status, 405);
	for (const world of ["", "BAD", "a".repeat(33), "bad/name"]) {
		assert.equal((await f.request(`/api/debug/evict?world=${encodeURIComponent(world)}`, "POST")).status, 400);
	}
	assert.deepEqual(f.evictions, []);
	const response = await evict();
	assert.equal(response.status, 200);
	assert.deepEqual(await response.json(), { evicted: true });
	assert.deepEqual(f.evictions, ["lobby"]);
	assert.deepEqual(f.limits, []);
});

test("debug evict rejects a different Origin without evicting the world", async t => {
	const f = await setup(t);
	f.deps.env = { DEBUG: "1" };
	const response = await f.request("/api/debug/evict?world=lobby", "POST", undefined, { Origin: "https://other.example" });
	assert.equal(response.status, 403);
	assert.deepEqual(await response.json(), { error: "forbidden origin" });
	assert.deepEqual(f.calls, []);
	assert.deepEqual(f.evictions, []);
});

for (const origin of ["https://game.example", null]) {
	test(`debug evict accepts ${origin === null ? "no Origin" : "the same Origin"}`, async t => {
		const f = await setup(t);
		f.deps.env = { DEBUG: "1" };
		const response = await handle(new Request("https://game.example/api/debug/evict?world=lobby", {
			method: "POST",
			headers: origin === null ? {} : { Origin: origin },
		}), f.deps);
		assert.equal(response.status, 200);
		assert.deepEqual(await response.json(), { evicted: true });
		assert.deepEqual(f.evictions, ["lobby"]);
	});
}

test("Worker replaces spoofed session IDs with the Better Auth session ID", async t => {
	const f = await setup(t);
	f.login(player);
	await f.request("/ws/lobby", "GET", undefined, { "X-MC-Session": "spoofed-token" });
	assert.equal(f.forwarded[0].headers.get("X-MC-Session"), "session-player");
});

test("Worker strips session IDs from operator and unauthenticated development connections", async t => {
	const f = await setup(t);
	f.login(player);
	await f.request("/ws/lobby", "GET", undefined, {
		Authorization: "Bearer operator-secret", "X-MC-Session": "spoofed",
	});
	f.login(null);
	f.deps.env = { DEBUG: "1" };
	await f.request("/ws/lobby", "GET", undefined, { "X-MC-Session": "spoofed" });
	for (const request of f.forwarded) assert.equal(request.headers.get("X-MC-Session"), null);
	assert.equal(f.forwarded.length, 2);
});

function signOutSession(f) {
	f.sqlite.prepare(
		"INSERT INTO session (id, expiresAt, token, createdAt, updatedAt, userId) VALUES (?, ?, ?, 0, 0, ?)",
	).run("session-player", new Date(Date.now() + 86_400_000).toISOString(), "session-token", player.id);
	f.login(player);
	return () => Response.json({ signedOut: true }, {
		headers: { "Set-Cookie": "session=; Max-Age=0" },
	});
}

for (const verified of [true, false]) {
	test(`sign-out with a remaining session returns 503 without clearing cookies (verified=${verified})`, async t => {
		const errors = t.mock.method(console, "error", () => {});
		const f = await setup(t);
		f.deps.auth.handler = signOutSession(f);
		f.login({ ...player, emailVerified: verified });
		const response = await f.request("/api/auth/sign-out", "POST", {});
		assert.equal(response.status, 503);
		assert.equal(response.headers.has("Set-Cookie"), false);
		assert.equal(response.headers.get("Cache-Control"), "no-store");
		assert.deepEqual(await response.json(), { error: "sign-out incomplete" });
		assert.equal(await f.db.sessionExists("session-player"), true);
		assert.deepEqual(f.revocations, []);
		assert.equal(errors.mock.callCount(), 1);
	});
}

test("sign-out verification failure returns 503 without clearing cookies", async t => {
	const errors = t.mock.method(console, "error", () => {});
	const f = await setup(t);
	f.deps.auth.handler = signOutSession(f);
	const cause = new Error("D1 unavailable");
	f.deps.db.sessionExists = async id => {
		assert.equal(id, "session-player");
		throw cause;
	};
	const response = await f.request("/api/auth/sign-out", "POST", {});
	assert.equal(response.status, 503);
	assert.equal(response.headers.has("Set-Cookie"), false);
	assert.deepEqual(await response.json(), { error: "sign-out incomplete" });
	assert.deepEqual(f.revocations, []);
	assert.deepEqual(errors.mock.calls.map(call => call.arguments), [
		["sign-out verification failed", player.id, cause],
	]);
});

test("retry after incomplete sign-out succeeds once the original session is deleted", async t => {
	t.mock.method(console, "error", () => {});
	const f = await setup(t);
	const authResponse = signOutSession(f);
	f.deps.auth.handler = authResponse;
	assert.equal((await f.request("/api/auth/sign-out", "POST", {})).status, 503);
	f.deps.auth.handler = async () => {
		f.sqlite.prepare("DELETE FROM session WHERE id = ?").run("session-player");
		f.login(null);
		return authResponse();
	};
	const response = await f.request("/api/auth/sign-out", "POST", {});
	assert.equal(response.status, 200);
	assert.equal(response.headers.get("Set-Cookie"), "session=; Max-Age=0");
	assert.deepEqual(await response.json(), { signedOut: true });
	assert.equal(await f.db.sessionExists("session-player"), false);
	assert.deepEqual(f.revocations, [["lobby", player.id]]);
});

test("sign-out without a session preserves the auth response without querying D1", async t => {
	const f = await setup(t);
	f.deps.db.sessionExists = async () => { assert.fail("unexpected session lookup"); };
	f.deps.auth.handler = async () => Response.json({ signedOut: true }, {
		headers: { "Set-Cookie": "session=; Max-Age=0" },
	});
	const response = await f.request("/api/auth/sign-out", "POST", {});
	assert.equal(response.status, 200);
	assert.equal(response.headers.get("Set-Cookie"), "session=; Max-Age=0");
	assert.deepEqual(await response.json(), { signedOut: true });
	assert.deepEqual(f.revocations, []);
});

function skinPng(width = 64, height = 64, color = 6, depth = 8, size?: number) {
	const bytes = new Uint8Array(size ?? 33);
	bytes.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
	const view = new DataView(bytes.buffer);
	view.setUint32(8, 13);
	bytes.set([0x49, 0x48, 0x44, 0x52], 12);
	view.setUint32(16, width);
	view.setUint32(20, height);
	bytes[24] = depth;
	bytes[25] = color;
	return bytes;
}

function memorySkins() {
	const objects = new Map<string, Uint8Array>();
	return {
		objects,
		async put(key: string, value: Uint8Array) {
			objects.set(key, Uint8Array.from(value));
		},
		async get(key: string) {
			const bytes = objects.get(key);
			return bytes ? { arrayBuffer: async () => bytes.slice().buffer } : null;
		},
		async delete(key: string) {
			objects.delete(key);
		},
	};
}

function skinRequest(path: string, method: string, body?: BodyInit, headers: Record<string, string> = {}) {
	return new Request(`https://game.example${path}`, {
		method,
		headers: { Origin: "https://game.example", ...headers },
		body,
	});
}

test("skin settings require a verified login outside development", async t => {
	const f = await setup(t);
	assert.equal((await f.request("/api/skin")).status, 401);
	assert.equal((await f.request("/api/skin", "PUT", { kind: "alex" })).status, 401);
	assert.equal((await f.request("/api/skin", "PUT", { kind: "alex" }, { Origin: "https://other.example" })).status, 403);
	f.login({ ...player, emailVerified: false });
	assert.equal((await f.request("/api/skin")).status, 403);
	f.deps.env = { ...f.deps.env, DEBUG: "1" };
	assert.equal((await f.request("/api/skin")).status, 403);
	assert.deepEqual(await f.db.skin(player.id), { kind: "steve", model: "classic", hash: null });
});

test("steve and alex can be chosen without R2, and a custom PNG cannot", async t => {
	const f = await setup(t);
	f.login(player);
	assert.deepEqual(await (await f.request("/api/skin")).json(), { kind: "steve", model: "classic", hash: null });
	assert.equal((await f.request("/api/skin")).headers.get("Cache-Control"), "no-store");
	const alex = await f.request("/api/skin", "PUT", { kind: "alex" });
	assert.equal(alex.status, 200);
	assert.deepEqual(await alex.json(), { kind: "alex", model: "slim", hash: null });
	assert.deepEqual(await f.db.skin(player.id), { kind: "alex", model: "slim", hash: null });
	assert.equal((await f.request("/api/skin", "PUT", { kind: "custom" })).status, 400);
	assert.deepEqual(await (await f.request("/api/skin", "PUT", { kind: "steve" })).json(), { kind: "steve", model: "classic", hash: null });
	const png = skinPng();
	const custom = await handle(skinRequest("/api/skin?model=slim", "PUT", png, { "Content-Type": "image/png" }), f.deps);
	assert.equal(custom.status, 503);
	assert.deepEqual(await custom.json(), { error: "unavailable" });
	assert.deepEqual(await f.db.skin(player.id), { kind: "steve", model: "classic", hash: null });
	const image = await f.request(`/api/skins/${"ab".repeat(32)}.png`);
	assert.equal(image.status, 503);
	assert.deepEqual(await image.json(), { error: "unavailable" });
});

test("custom PNG is validated before it is stored", async t => {
	const f = await setup(t);
	f.login(player);
	const skins = memorySkins();
	f.deps.skins = skins;
	const put = (bytes: Uint8Array, query = "?model=classic", headers: Record<string, string> = {}) =>
		handle(skinRequest(`/api/skin${query}`, "PUT", bytes, { "Content-Type": "image/png", ...headers }), f.deps);
	assert.deepEqual(await (await put(skinPng(), "")).json(), { error: "腕の型は classic または slim を指定してください" });
	assert.deepEqual(await (await put(skinPng(), "?model=wide")).json(), { error: "腕の型は classic または slim を指定してください" });
	const signature = skinPng();
	signature[0] = 0;
	assert.deepEqual(await (await put(signature)).json(), { error: "PNG の署名が不正です" });
	const idat = skinPng();
	idat.set([0x49, 0x44, 0x41, 0x54], 12);
	assert.deepEqual(await (await put(idat)).json(), { error: "最初のチャンクが IHDR ではありません" });
	assert.deepEqual(await (await put(skinPng(32, 64))).json(), { error: "幅は 64、高さは 64 または 32 である必要があります" });
	assert.deepEqual(await (await put(skinPng(64, 16))).json(), { error: "幅は 64、高さは 64 または 32 である必要があります" });
	assert.deepEqual(await (await put(skinPng(64, 64, 6, 4))).json(), { error: "ビット深度は 8 である必要があります" });
	assert.deepEqual(await (await put(skinPng(64, 64, 0))).json(), { error: "色の種類は RGBA、RGB、パレットのいずれかである必要があります" });
	assert.deepEqual(await (await put(skinPng(64, 64, 4))).json(), { error: "色の種類は RGBA、RGB、パレットのいずれかである必要があります" });
	assert.deepEqual(await (await put(new Uint8Array(16 * 1024 + 1))).json(), { error: "画像は 16 KiB 以下である必要があります" });
	assert.equal(skins.objects.size, 0);
	for (const bytes of [skinPng(64, 32, 2), skinPng(64, 64, 3), skinPng(64, 64, 6, 8, 16 * 1024)]) {
		assert.equal((await put(bytes, "?model=slim", { "Content-Type": "image/png; charset=binary" })).status, 200);
	}
});

test("custom skins remain in R2 after changes and resets and are served only to logged-in users", async t => {
	const f = await setup(t);
	f.login(player);
	const skins = memorySkins();
	f.deps.skins = skins;
	const png = skinPng(64, 32, 2);
	const hash = await sha256Hex(png);
	const saved = await handle(skinRequest("/api/skin?model=classic", "PUT", png, { "Content-Type": "image/png" }), f.deps);
	assert.equal(saved.status, 200);
	assert.deepEqual(await saved.json(), { kind: "custom", model: "classic", hash });
	assert.deepEqual(skins.objects.get(skinObjectKey(hash)), png);
	assert.deepEqual(await f.db.skin(player.id), { kind: "custom", model: "classic", hash });

	f.login(null);
	assert.equal((await f.request(`/api/skins/${hash}.png`)).status, 401);
	assert.equal((await f.request("/api/skins/not-a-hash.png")).status, 401);
	f.login(other);
	assert.equal((await f.request("/api/skins/NOT-A-HASH.png")).status, 400);
	assert.deepEqual(await (await f.request(`/api/skins/${"ab".repeat(32)}.png`)).json(), { error: "not found" });
	const image = await f.request(`/api/skins/${hash}.png`);
	assert.equal(image.status, 200);
	assert.equal(image.headers.get("Content-Type"), "image/png");
	assert.equal(image.headers.get("Cache-Control"), "private, max-age=31536000, immutable");
	assert.equal(image.headers.get("X-Content-Type-Options"), "nosniff");
	assert.deepEqual(new Uint8Array(await image.arrayBuffer()), png);

	const replacement = skinPng(64, 64, 6);
	const next = await sha256Hex(replacement);
	f.login(player);
	assert.equal((await handle(skinRequest("/api/skin?model=slim", "PUT", replacement, { "Content-Type": "image/png" }), f.deps)).status, 200);
	assert.deepEqual(skins.objects.get(skinObjectKey(hash)), png);
	assert.equal((await f.request(`/api/skins/${hash}.png`)).status, 200);
	assert.deepEqual(skins.objects.get(skinObjectKey(next)), replacement);

	f.login(other);
	assert.equal((await handle(skinRequest("/api/skin?model=classic", "PUT", replacement, { "Content-Type": "image/png" }), f.deps)).status, 200);
	f.login(player);
	assert.deepEqual(await (await f.request("/api/skin", "DELETE")).json(), { kind: "steve", model: "classic", hash: null });
	assert.equal(skins.objects.has(skinObjectKey(next)), true);
	f.login(other);
	assert.deepEqual(await (await f.request("/api/skin", "DELETE")).json(), { kind: "steve", model: "classic", hash: null });
	assert.deepEqual(skins.objects.get(skinObjectKey(next)), replacement);
	assert.equal((await f.request(`/api/skins/${next}.png`)).status, 200);
});

test("skin changes are rate limited and a failed upload does not change D1", async t => {
	const errors = t.mock.method(console, "error", () => {});
	const f = await setup(t);
	f.login(player);
	f.block("USER_LIMIT");
	assert.equal((await f.request("/api/skin", "PUT", { kind: "alex" })).status, 429);
	assert.deepEqual(await f.db.skin(player.id), { kind: "steve", model: "classic", hash: null });
	f.block("");
	f.deps.skins = {
		async put() { throw new Error("r2 down"); },
		async get() { return null; },
	};
	const failed = await handle(skinRequest("/api/skin?model=classic", "PUT", skinPng(), { "Content-Type": "image/png" }), f.deps);
	assert.equal(failed.status, 500);
	assert.deepEqual(await failed.json(), { error: "skin upload failed" });
	assert.deepEqual(await f.db.skin(player.id), { kind: "steve", model: "classic", hash: null });
	assert.equal(errors.mock.callCount(), 1);
});

test("skin: anonymous development sockets use the saved dev skin", async t => {
	const f = await setup(t);
	f.deps.env = { ...f.deps.env, DEBUG: "1" };
	const saved = await f.request("/api/skin", "PUT", { kind: "alex" });
	assert.equal(saved.status, 200);
	assert.deepEqual(await saved.json(), { kind: "alex", model: "slim", hash: null });
	assert.deepEqual(await f.db.skin("dev"), { kind: "alex", model: "slim", hash: null });
	assert.equal((await f.request("/ws/lobby", "GET", undefined, {
		"X-MC-Skin": "custom",
		"X-MC-Skin-Model": "slim",
		"X-MC-Skin-Hash": "ab".repeat(32),
	})).status, 200);
	assert.equal(f.forwarded[0].headers.get("X-MC-Skin"), "alex");
	assert.equal(f.forwarded[0].headers.get("X-MC-Skin-Model"), "slim");
	assert.equal(f.forwarded[0].headers.get("X-MC-Skin-Hash"), null);
	assert.match(f.forwarded[0].headers.get("X-MC-User") ?? "", /^dev:/);
});

test("skin: development forwards the saved PNG hash and resets new sockets to steve", async t => {
	const f = await setup(t);
	f.deps.env = { ...f.deps.env, DEBUG: "1" };
	f.deps.skins = memorySkins();
	const png = skinPng();
	const saved = await handle(skinRequest("/api/skin?model=classic", "PUT", png, { "Content-Type": "image/png" }), f.deps);
	assert.equal(saved.status, 200);
	assert.equal((await f.request("/ws/lobby")).status, 200);
	assert.equal(f.forwarded[0].headers.get("X-MC-Skin"), "custom");
	assert.equal(f.forwarded[0].headers.get("X-MC-Skin-Model"), "classic");
	assert.equal(f.forwarded[0].headers.get("X-MC-Skin-Hash"), await sha256Hex(png));

	assert.equal((await f.request("/ws/lobby", "GET", undefined, { Authorization: "Bearer operator-secret" })).status, 200);
	assert.equal(f.forwarded[1].headers.get("X-MC-Skin"), "steve");
	assert.equal(f.forwarded[1].headers.get("X-MC-Skin-Hash"), null);

	assert.equal((await f.request("/api/skin", "DELETE")).status, 200);
	assert.equal((await f.request("/ws/lobby")).status, 200);
	assert.equal(f.forwarded[2].headers.get("X-MC-Skin"), "steve");
	assert.equal(f.forwarded[2].headers.get("X-MC-Skin-Hash"), null);
});

test("the Worker replaces client skin headers with the account skin", async t => {
	const f = await setup(t);
	f.login(player);
	const hash = "ab".repeat(32);
	await f.db.setSkin(player.id, "custom", "slim", hash);
	assert.equal((await f.request("/ws/lobby", "GET", undefined, {
		"X-MC-Skin": "steve",
		"X-MC-Skin-Model": "classic",
		"X-MC-Skin-Hash": "cd".repeat(32),
	})).status, 200);
	assert.equal(f.forwarded[0].headers.get("X-MC-Skin"), "custom");
	assert.equal(f.forwarded[0].headers.get("X-MC-Skin-Model"), "slim");
	assert.equal(f.forwarded[0].headers.get("X-MC-Skin-Hash"), hash);
	assert.equal(f.forwarded[0].headers.get("X-MC-User"), player.id);

	assert.equal((await f.request("/ws/lobby", "GET", undefined, {
		Authorization: "Bearer operator-secret",
		"X-MC-Skin": "custom",
		"X-MC-Skin-Model": "slim",
		"X-MC-Skin-Hash": hash,
	})).status, 200);
	assert.equal(f.forwarded[1].headers.get("X-MC-Skin"), "steve");
	assert.equal(f.forwarded[1].headers.get("X-MC-Skin-Model"), "classic");
	assert.equal(f.forwarded[1].headers.get("X-MC-Skin-Hash"), null);
	assert.match(f.forwarded[1].headers.get("X-MC-User") ?? "", /^ops:/);
});

test("paths are matched as sent, without decoding or a trailing slash", async t => {
	const f = await setup(t);
	f.login(owner);
	assert.equal((await f.request("/api/worlds")).status, 200);
	for (const path of ["/api/worlds/", "/api//worlds", "/api/worlds/lobby/", "/api/worlds/lobby/members/", "/api/me/", "/%61pi/me"]) {
		assert.equal((await f.request(path)).status, 404, path);
	}
	// An encoded spelling of a valid name is not that name.
	assert.equal((await f.request("/api/worlds/%6Cobby")).status, 400);
	assert.equal((await f.request("/ws/%6Cobby")).status, 400);
	assert.equal((await f.request("/ws/lobby/")).status, 404);
	assert.deepEqual(f.forwarded, []);
	// An encoded "/ws" is not the WebSocket route. It reaches nothing and spends no limit.
	f.limits.length = 0;
	assert.equal((await f.request("/%77s/lobby")).status, 404);
	assert.deepEqual(f.limits, []);
	assert.equal((await f.request("/ws/lobby/")).status, 404);
	assert.deepEqual(f.limits, [["IP_LIMIT", "unknown"]]);
});

test("HEAD is answered like GET, without a body", async t => {
	const f = await setup(t);
	f.login(owner);
	const response = await f.request("/api/worlds/lobby", "HEAD");
	assert.equal(response.status, 200);
	assert.equal(await response.text(), "");
	// A route with no GET handler still refuses it.
	assert.equal((await f.request("/api/debug/evict?world=lobby", "HEAD")).status, 404);
	f.deps.env.DEBUG = "1";
	assert.equal((await f.request("/api/debug/evict?world=lobby", "HEAD")).status, 405);
	assert.equal((await f.request("/api/debug/scenario", "HEAD")).status, 200);
	assert.deepEqual(f.evictions, []);
});

test("an exception in a handler is not turned into a response", async t => {
	const f = await setup(t);
	f.login(owner);
	f.deps.db.worlds = async () => {
		throw new Error("database is down");
	};
	await assert.rejects(f.request("/api/worlds"), /database is down/);
});

async function backupSetup(t) {
	const f = await setup(t);
	const path = "/api/worlds/lobby/backups";
	const createdAt = Date.parse("2026-11-29T04:15:23.123Z");
	const data = Uint8Array.of(1, 2, 3);
	const backup = { id: backupId(createdAt), createdAt, size: data.length, chunks: 5 };
	const prefix = backupPrefix("lobby", "instance");
	let currentPrefix: string | null = prefix;
	let outcome: BackupOutcome = { ok: true, backup };
	const backupCalls: [method: "backup" | "backupPrefix", world: string, createdAt?: number][] = [];
	const getByName = f.deps.worlds.getByName;
	f.deps.worlds.getByName = name => ({
		...getByName(name),
		async backup(...args: [world: string, createdAt?: number]) {
			assert.equal(args[0], name);
			backupCalls.push(["backup", ...args]);
			return outcome;
		},
		async backupPrefix(...args: [world: string, createdAt?: number]) {
			assert.equal(args[0], name);
			backupCalls.push(["backupPrefix", ...args]);
			return currentPrefix;
		},
	});
	f.deps.backups = {
		async list(value) {
			assert.equal(value, prefix);
			return [backup];
		},
		async get(key) {
			return key === archiveKey(prefix, backup.id) ? { body: new Response(data).body!, size: data.length } : null;
		},
	};
	return {
		...f, path, download: `${path}/${backup.id}`, backup, data, backupCalls,
		outcome(result: BackupOutcome) { outcome = result; },
		clearPrefix() { currentPrefix = null; },
	};
}

test("backup routes accept world operators, the operator token and DEBUG", async t => {
	const f = await backupSetup(t);
	const routes = [
		[f.path, "GET", 200],
		[f.path, "POST", 201],
		[f.download, "GET", 200],
	] as const;
	for (const [path, method] of routes) assert.equal((await f.request(path, method)).status, 401);
	for (const user of [player, other]) {
		f.login(user);
		for (const [path, method] of routes) assert.equal((await f.request(path, method)).status, 403);
	}
	assert.deepEqual(f.calls, []);
	f.login(owner);
	for (const [path, method, status] of routes) assert.equal((await f.request(path, method)).status, status);
	assert.deepEqual(f.limits.filter(([name]) => name === "USER_LIMIT"), [["USER_LIMIT", owner.id]]);
	assert.deepEqual(f.backupCalls.splice(0), [
		["backupPrefix", "lobby", f.lobby.createdAt],
		["backup", "lobby", f.lobby.createdAt],
		["backupPrefix", "lobby", f.lobby.createdAt],
	]);
	f.login(null);
	for (const [path, method, status] of routes) {
		assert.equal((await f.request(path, method, undefined, { Authorization: "Bearer operator-secret" })).status, status);
	}
	f.deps.env.DEBUG = "1";
	for (const [path, method, status] of routes) assert.equal((await f.request(path, method)).status, status);
	assert.deepEqual(f.backupCalls, [
		["backupPrefix", "lobby"], ["backup", "lobby"], ["backupPrefix", "lobby"],
		["backupPrefix", "lobby"], ["backup", "lobby"], ["backupPrefix", "lobby"],
	]);
	assert.deepEqual(f.limits.filter(([name]) => name === "USER_LIMIT"), [["USER_LIMIT", owner.id]]);
});

test("backup routes check bad token limits, names, membership and POST limits in order", async t => {
	const f = await backupSetup(t);
	const invalid = "/api/worlds/UPPERCASE/backups";
	const headers = { Authorization: "Bearer wrong" };
	f.block("AUTH_LIMIT");
	assert.equal((await f.request(invalid, "GET", undefined, headers)).status, 429);
	assert.equal(f.limits.at(-1)?.[0], "AUTH_LIMIT");
	f.block("");
	assert.equal((await f.request(invalid, "GET", undefined, headers)).status, 400);
	const missing = "/api/worlds/missing/backups";
	assert.equal((await f.request(missing)).status, 401);
	f.login(player);
	assert.equal((await f.request(missing)).status, 404);
	f.login(owner);
	f.block("USER_LIMIT");
	assert.deepEqual(await (await f.request(f.path, "POST")).json(), { error: "rate limited" });
	assert.deepEqual(f.limits.at(-1), ["USER_LIMIT", owner.id]);
	assert.deepEqual(f.calls, []);
});

test("backup creation maps every WorldDO failure and returns the created backup", async t => {
	const f = await backupSetup(t);
	f.login(owner);
	for (const [reason, status, error] of [
		["unavailable", 503, "backups unavailable"],
		["gone", 404, "not found"],
		["busy", 409, "backup in progress"],
		["too-soon", 429, "backup too soon"],
		["empty", 409, "world has no data"],
		["too-large", 413, "world too large"],
		["save-failed", 502, "backup failed"],
		["failed", 502, "backup failed"],
	] as const) {
		f.outcome({ ok: false, reason });
		const response = await f.request(f.path, "POST");
		assert.equal(response.status, status, reason);
		assert.deepEqual(await response.json(), { error });
	}
	f.outcome({ ok: true, backup: f.backup });
	const created = await f.request(f.path, "POST");
	assert.equal(created.status, 201);
	assert.deepEqual(await created.json(), { backup: f.backup });
	f.deps.backups = undefined;
	const unavailable = await f.request(f.path, "POST");
	assert.equal(unavailable.status, 503);
	assert.deepEqual(await unavailable.json(), { error: "backups unavailable" });
});

test("lists current backups and downloads a private archive with its filename and size", async t => {
	const f = await backupSetup(t);
	f.login(owner);
	assert.deepEqual(await (await f.request(f.path)).json(), { backups: [f.backup] });
	const download = await f.request(f.download);
	assert.equal(download.status, 200);
	assert.equal(download.headers.get("Content-Type"), "application/octet-stream");
	assert.equal(download.headers.get("Content-Disposition"), `attachment; filename="lobby-${f.backup.id}.mcworld"`);
	assert.equal(download.headers.get("Content-Length"), String(f.backup.size));
	assert.equal(download.headers.get("Cache-Control"), "private, no-store");
	assert.equal(download.headers.get("X-Content-Type-Options"), "nosniff");
	assert.deepEqual(new Uint8Array(await download.arrayBuffer()), f.data);
	const listHead = await f.request(f.path, "HEAD");
	assert.equal(listHead.status, 200);
	assert.equal(await listHead.text(), "");
	const downloadHead = await f.request(f.download, "HEAD");
	assert.equal(downloadHead.status, 200);
	assert.equal(downloadHead.headers.get("Content-Length"), String(f.backup.size));
	assert.equal(await downloadHead.text(), "");
	assert.equal((await f.request(`${f.path}/${backupId(0)}`)).status, 404);
	for (const invalid of ["invalid", "20260229T041523123Z", "%32" + f.backup.id.slice(1)]) {
		assert.equal((await f.request(`${f.path}/${invalid}`)).status, 400);
	}
	f.clearPrefix();
	assert.deepEqual(await (await f.request(f.path)).json(), { backups: [] });
	assert.equal((await f.request(f.download)).status, 404);
	for (const method of ["PATCH", "DELETE", "OPTIONS"]) {
		assert.equal((await f.request(f.path, method)).status, 405);
		assert.equal((await f.request(f.download, method)).status, 405);
	}
	assert.equal((await f.request(f.download, "POST")).status, 405);
});
