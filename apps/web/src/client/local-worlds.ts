import { withWorldLock, worldSessionLockName, type Meta } from "./opfs-store.ts";

const WORLD_PREFIX = "world-";
const WORLD_NAME = /^[a-z0-9][a-z0-9_-]{0,31}$/;

export interface LocalWorld {
	name: string;
	gameMode?: Meta["gameMode"];
}

async function readGameMode(dir: FileSystemDirectoryHandle): Promise<LocalWorld["gameMode"]> {
	try {
		const handle = await dir.getFileHandle("meta.json");
		const meta: unknown = JSON.parse(await (await handle.getFile()).text());
		if (meta === null || typeof meta !== "object" || Array.isArray(meta)) return undefined;
		if (!("gameMode" in meta)) return "creative";
		if (meta.gameMode === "creative" || meta.gameMode === "survival") return meta.gameMode;
	} catch {
		// Incomplete worlds can still be listed and removed.
	}
}

export async function listLocalWorlds(): Promise<LocalWorld[] | null> {
	if (!navigator.locks) return null;
	try {
		const root = await navigator.storage.getDirectory();
		const worlds: LocalWorld[] = [];
		for await (const [entryName, entry] of root.entries()) {
			if (entry.kind !== "directory" || !entryName.startsWith(WORLD_PREFIX)) continue;
			const name = entryName.slice(WORLD_PREFIX.length);
			if (WORLD_NAME.test(name)) worlds.push({ name, gameMode: await readGameMode(entry) });
		}
		return worlds.sort((a, b) => a.name.localeCompare(b.name));
	} catch {
		return null;
	}
}

export async function deleteLocalWorld(name: string): Promise<void> {
	if (!WORLD_NAME.test(name)) throw new Error("ワールド名の形式が正しくありません");
	await navigator.locks.request(worldSessionLockName(name), { mode: "exclusive", ifAvailable: true }, async lock => {
		if (!lock) throw new Error("ほかのタブでこのワールドを遊んでいるため削除できません。そのタブを閉じてからお試しください");
		await withWorldLock(name, async () => {
			try {
				const root = await navigator.storage.getDirectory();
				await root.removeEntry(`${WORLD_PREFIX}${name}`, { recursive: true });
			} catch (error) {
				if (!(error instanceof DOMException)) throw error;
				if (error.name !== "NotFoundError") {
					throw new Error("ワールドを削除できませんでした。開いているタブを閉じてからお試しください", { cause: error });
				}
			}
		});
	});
}
