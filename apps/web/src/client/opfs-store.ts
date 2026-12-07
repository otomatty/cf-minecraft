import { decodeArchive, encodeArchive, isRegionName, mapFileNumber, type ArchiveEntry, MAX_ARCHIVE_BYTES } from "../shared/world-archive.ts";
import { CorruptRegionError, RegionCodec } from "../shared/region-codec.ts";
import { parseWeather, type ServerCore } from "../shared/server-core.ts";

export interface Meta {
	gameMode?: "creative" | "survival";
	generator: number;
	seed: string;
	gameTime: string;
	dayTime: string;
	weather?: string;
}

/** Persistence requires cross-tab exclusion, including for imports. */
export function withWorldLock<T>(world: string, fn: () => Promise<T>): Promise<T> {
	if (!navigator.locks) throw new Error("Web Locks are required for OPFS persistence");
	return navigator.locks.request(`mcworld-import-${world}`, fn);
}

export function worldSessionLockName(world: string): string {
	return `mcworld-session-${world}`;
}

/** Region files in OPFS. Sync access handles exist only in workers, which is where we are. */
export class OpfsStore {
	private readonly dir: FileSystemDirectoryHandle;
	private readonly world: string;

	private readonly codec: RegionCodec;
	private queue: Promise<unknown> = Promise.resolve();

	private constructor(world: string, dir: FileSystemDirectoryHandle, codec: RegionCodec) {
		this.world = world;
		this.dir = dir;
		this.codec = codec;
	}

	static async open(world: string, codec: RegionCodec): Promise<OpfsStore | null> {
		if (!navigator.locks) return null;
		const acquired = Promise.withResolvers<void>();
		const session = Promise.withResolvers<void>();
		try {
			// The worker keeps this lock until it terminates.
			void navigator.locks.request(worldSessionLockName(world), { mode: "shared" }, () => {
				acquired.resolve();
				return session.promise;
			}).catch(acquired.reject);
			await acquired.promise;
			const root = await navigator.storage.getDirectory();
			return await withWorldLock(world, async () =>
				new OpfsStore(world, await root.getDirectoryHandle(`world-${world}`, { create: true }), codec));
		} catch {
			session.resolve();
			// Private browsing or an old browser: play without saving.
			return null;
		}
	}

	async list(): Promise<Array<[number, number]>> {
		// Keep the source until both the data and location entry are durable.
		const names: string[] = [];
		for await (const name of this.dir.keys()) names.push(name);
		for (const name of names) {
			const m = /^c\.(-?\d+)\.(-?\d+)$/.exec(name);
			if (!m) continue;
			const cx = Number(m[1]), cz = Number(m[2]);
			if (await this.readChunk(cx, cz) === null) {
				const data = await this.readFile(name);
				if (!data) throw new Error(`Cannot migrate ${name}`);
				await this.writeChunk(cx, cz, data);
			} else {
				await this.flushRegion(cx, cz);
			}
			await this.dir.removeEntry(name);
		}
		const out: Array<[number, number]> = [];
		for await (const name of this.dir.keys()) {
			const m = /^r\.(-?\d+)\.(-?\d+)$/.exec(name);
			if (!m) continue;
			const rx = Number(m[1]), rz = Number(m[2]);
			const indices = await this.region(rx * 32, rz * 32, 0);
			const view = new DataView(indices.buffer, indices.byteOffset, indices.byteLength);
			for (let at = 0; at < indices.length; at += 4) {
				const i = view.getUint32(at, true);
				out.push([rx * 32 + i % 32, rz * 32 + Math.floor(i / 32)]);
			}
		}
		return out;
	}

	private region(cx: number, cz: number, op: 1): Promise<Uint8Array | null>;
	private region(cx: number, cz: number, op: 0 | 2, data?: Uint8Array): Promise<Uint8Array>;
	private region(cx: number, cz: number, op: number, data: Uint8Array = new Uint8Array()): Promise<Uint8Array | null> {
		const run = this.queue.then(async () => {
			const name = `r.${Math.floor(cx / 32)}.${Math.floor(cz / 32)}`;
			let handle: FileSystemFileHandle;
			try {
				handle = await this.dir.getFileHandle(name, { create: op === 2 });
			} catch (error) {
				if (op !== 2 && error instanceof DOMException && error.name === "NotFoundError") return op === 1 ? null : new Uint8Array();
				throw error;
			}
			const access = await this.acquireAccess(handle);
			try {
				const headerSize = 49152;
				const size = access.getSize();
				if (size > 0xffffffff) throw new Error("Region exceeds 4 GiB");
				const input = new Uint8Array(8 + headerSize + data.length);
				const view = new DataView(input.buffer);
				view.setUint32(0, size, true);
				view.setUint32(4, ((cz % 32 + 32) % 32) * 32 + (cx % 32 + 32) % 32, true);
				this.readAt(access, input.subarray(8, 8 + Math.min(size, headerSize)), 0);
				input.set(data, 8 + headerSize);
				const result = this.codec.call(op, input);
				const resultView = new DataView(result.buffer, result.byteOffset, result.byteLength);
				if (op === 1) {
					if (!result.length) return null;
					const bytes = new Uint8Array(resultView.getUint32(4, true));
					this.readAt(access, bytes, resultView.getUint32(0, true));
					return this.codec.call(3, bytes);
				}
				if (op === 2) {
					for (let at = 0; at < result.length;) {
						const offset = resultView.getUint32(at, true);
						const length = resultView.getUint32(at + 4, true);
						const bytes = result.subarray(at + 8, at + 8 + length);
						let written = 0;
						while (written < length) {
							const n = access.write(bytes.subarray(written), { at: offset + written });
							if (n === 0) throw new Error("Short region write");
							written += n;
						}
						access.flush();
						at += 8 + length;
					}
				}
				return result;
			} finally {
				access.close();
			}
		});
		this.queue = run.catch(() => {});
		return run;
	}

	private flushRegion(cx: number, cz: number): Promise<void> {
		const run = this.queue.then(async () => {
			const handle = await this.dir.getFileHandle(`r.${Math.floor(cx / 32)}.${Math.floor(cz / 32)}`);
			const access = await this.acquireAccess(handle);
			try {
				// A previous table write may be readable even though its flush failed.
				access.flush();
			} finally {
				access.close();
			}
		});
		this.queue = run.catch(() => {});
		return run;
	}

	private async acquireAccess(handle: FileSystemFileHandle): Promise<FileSystemSyncAccessHandle> {
		for (let attempt = 0; ; attempt++) {
			try {
				return await handle.createSyncAccessHandle();
			} catch (error) {
				if (attempt === 5) throw error;
				await new Promise((resolve) => setTimeout(resolve, Math.min(50 * 2 ** attempt, 2000)));
			}
		}
	}

	private readAt(access: FileSystemSyncAccessHandle, bytes: Uint8Array, at: number): void {
		let read = 0;
		while (read < bytes.length) {
			const n = access.read(bytes.subarray(read), { at: at + read });
			if (n === 0) throw new Error("Short region read");
			read += n;
		}
	}

	private async readFile(name: string): Promise<Uint8Array | null> {
		try {
			const handle = await this.dir.getFileHandle(name);
			return new Uint8Array(await (await handle.getFile()).arrayBuffer());
		} catch {
			return null;
		}
	}

	private async writeFile(name: string, data: Uint8Array): Promise<void> {
		const handle = await this.dir.getFileHandle(name, { create: true });
		const access = await this.acquireAccess(handle);
		try {
			access.truncate(0);
			let written = 0;
			while (written < data.length) {
				const n = access.write(data.subarray(written), { at: written });
				if (n === 0) throw new Error("Short file write");
				written += n;
			}
			access.flush();
		} finally {
			access.close();
		}
	}

	readChunk(cx: number, cz: number): Promise<Uint8Array | null> {
		return this.region(cx, cz, 1);
	}

	writeChunk(cx: number, cz: number, data: Uint8Array): Promise<void> {
		return this.region(cx, cz, 2, data).then(() => {});
	}

	/**
	 * Persist the choice under the same world lock as imports, before generation.
	 * Web Locks are required; the final read confirms the saved metadata while
	 * the world lock is still held.
	 */
	async initializeMeta(seed: string, generator: number, gameMode: "creative" | "survival" = "creative"): Promise<Meta> {
		return withWorldLock(this.world, async () => {
			// Do not enqueue this callback: writeMeta itself awaits the write queue.
			await this.queue;
			const existing = await this.readMeta();
			if (existing) return existing;
			await this.writeMeta({ seed, generator, gameMode, gameTime: "0", dayTime: "0" });
			const saved = await this.readMeta();
			if (!saved) throw new Error("Cannot read initialized world metadata");
			return saved;
		});
	}

	async readMeta(): Promise<Meta | null> {
		const bytes = await this.readFile("meta.json");
		if (!bytes) return null;
		try { return parseMeta(bytes, false); } catch { return null; }
	}

	/** Read a snapshot inside the same queue as region and metadata writes. */
	exportArchive(): Promise<Uint8Array<ArrayBuffer>> {
		const run = this.queue.then(async () => {
			const entries: ArchiveEntry[] = [];
			let size = 12;
			for await (const name of this.dir.keys()) {
				if (name !== "meta.json" && name !== "player.dat" && !isRegionName(name) && mapFileNumber(name) === null) continue;
				const file = await (await this.dir.getFileHandle(name)).getFile();
				size += 10 + new TextEncoder().encode(name).length + file.size;
				if (size > MAX_ARCHIVE_BYTES) throw new Error("アーカイブは 1 GiB 以下にしてください");
				entries.push({ name, data: new Uint8Array(await file.arrayBuffer()) });
			}
			return encodeArchive(entries);
		});
		this.queue = run.catch(() => {});
		return run;
	}

	async importArchive(world: string, bytes: Uint8Array): Promise<void> {
		if (!/^[a-z0-9][a-z0-9_-]{0,31}$/.test(world)) throw new Error("ワールド名は英小文字・数字で始まる32文字以内の英小文字・数字・_・-にしてください");
		const entries = decodeArchive(bytes);
		const meta = parseMeta(entries.find(entry => entry.name === "meta.json")!.data, true);
		for (const { name, data } of entries) {
			if (!isRegionName(name)) continue;
			const input = new Uint8Array(8 + 49152);
			new DataView(input.buffer).setUint32(0, data.length, true);
			input.set(data.subarray(0, 49152), 8);
			try {
				this.codec.call(0, input);
			} catch (error) {
				if (error instanceof CorruptRegionError) throw new Error(`リージョンファイル ${name} が壊れています`, { cause: error });
				throw error;
			}
		}
		// When available, a cross-tab lock closes the existence-check/create race.
		await withWorldLock(world, async () => {
			const root = await navigator.storage.getDirectory();
			const name = `world-${world}`;
			for await (const existing of root.keys()) {
				if (existing === name) throw new Error("同じ名前のワールドが既に存在します");
			}
			const dir = await root.getDirectoryHandle(name, { create: true });
			const target = new OpfsStore(world, dir, this.codec);
			try {
				for (const entry of entries) if (entry.name !== "meta.json") await target.writeFile(entry.name, entry.data);
				await target.writeMeta(meta);
			} catch (error) {
				await root.removeEntry(name, { recursive: true });
				throw error;
			}
		});
	}

	async readPlayer(): Promise<Uint8Array | null> {
		let handle: FileSystemFileHandle;
		try {
			handle = await this.dir.getFileHandle("player.dat");
		} catch (error) {
			if (error instanceof DOMException && error.name === "NotFoundError") return null;
			throw error;
		}
		const access = await this.acquireAccess(handle);
		try {
			const bytes = new Uint8Array(access.getSize());
			this.readAt(access, bytes, 0);
			return bytes;
		} finally {
			access.close();
		}
	}

	writePlayer(bytes: Uint8Array): Promise<void> {
		const run = this.queue.then(() => this.writeFile("player.dat", bytes));
		this.queue = run.catch(() => {});
		return run;
	}

	async loadMaps(core: Pick<ServerCore, "loadMap">): Promise<void> {
		const numbers: number[] = [];
		for await (const name of this.dir.keys()) {
			const number = mapFileNumber(name);
			if (number !== null) numbers.push(number);
		}
		numbers.sort((a, b) => a - b);
		for (const number of numbers) {
			const name = `map.${number}.dat`;
			const file = await (await this.dir.getFileHandle(name)).getFile();
			if (!core.loadMap(number, new Uint8Array(await file.arrayBuffer()))) console.warn(`Corrupt OPFS map ${name}; skipping`);
		}
	}

	writeMap(number: number, data: Uint8Array): Promise<void> {
		const run = this.queue.then(() => this.writeFile(`map.${number}.dat`, data));
		this.queue = run.catch(() => {});
		return run;
	}

	writeMeta(meta: Meta): Promise<void> {
		const run = this.queue.then(() => this.writeFile("meta.json", new TextEncoder().encode(JSON.stringify(meta))));
		this.queue = run.catch(() => {});
		return run;
	}
}

/** Shared validation for saved and imported metadata. */
export function parseMeta(bytes: Uint8Array, strictTimes: boolean): Meta {
	const meta = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes)) as Partial<Meta> | null;
	if (!meta || typeof meta.seed !== "string" || !/^-?\d{1,19}$/.test(meta.seed)) throw new Error("meta.json のシードが不正です");
	const time = (value: unknown): string => {
		if (value === undefined || value === null) return "0";
		if (typeof value === "string" && /^-?\d{1,20}$/.test(value)) return BigInt.asIntN(64, BigInt(value)).toString();
		if (strictTimes) throw new Error("meta.json の時刻が不正です");
		return "0";
	};
	if (meta.generator !== undefined && (!Number.isInteger(meta.generator) || meta.generator < 0 || meta.generator > 0xffffffff)) throw new Error("meta.json のジェネレーターが不正です");
	if (meta.gameMode !== undefined && meta.gameMode !== "creative" && meta.gameMode !== "survival") throw new Error("meta.json のゲームモードが不正です");
	const weather = parseWeather(meta.weather) === null ? undefined : meta.weather;
	if (strictTimes && meta.weather !== undefined && weather === undefined) throw new Error("meta.json の天候が不正です");
	return {
		gameMode: meta.gameMode ?? "creative",
		generator: meta.generator ?? 1,
		seed: BigInt.asIntN(64, BigInt(meta.seed)).toString(),
		gameTime: time(meta.gameTime),
		dayTime: time(meta.dayTime),
		...(weather === undefined ? {} : { weather }),
	};
}

interface PendingChunk {
	cx: number;
	cz: number;
	data: Uint8Array;
}

interface PendingMap {
	number: number;
	data: Uint8Array;
}

/** Keeps drained worker snapshots readable and retryable until their writes succeed. */
export class PendingChunkSaves {
	private readonly store: OpfsStore;
	private readonly pending = new Map<string, PendingChunk>();
	private readonly pendingMaps = new Map<number, PendingMap>();
	private saving: Promise<void> = Promise.resolve();
	retrying = false;

	constructor(store: OpfsStore) {
		this.store = store;
	}

	readChunk(cx: number, cz: number): Promise<Uint8Array | null> {
		const chunk = this.pending.get(`${cx},${cz}`);
		return chunk ? Promise.resolve(chunk.data) : this.store.readChunk(cx, cz);
	}

	save(chunks: PendingChunk[], meta: Meta, player?: Uint8Array, maps: PendingMap[] = []): Promise<void> {
		for (const chunk of chunks) this.pending.set(`${chunk.cx},${chunk.cz}`, chunk);
		for (const map of maps) this.pendingMaps.set(map.number, map);
		this.saving = this.saving.then(async () => {
			for (const [key, chunk] of this.pending) {
				await this.store.writeChunk(chunk.cx, chunk.cz, chunk.data);
				// A newer snapshot may have arrived while this write was in progress.
				if (this.pending.get(key) === chunk) this.pending.delete(key);
			}
			for (const [number, map] of this.pendingMaps) {
				await this.store.writeMap(number, map.data);
				if (this.pendingMaps.get(number) === map) this.pendingMaps.delete(number);
			}
			if (player) await this.store.writePlayer(player);
			await this.store.writeMeta(meta);
			this.retrying = false;
		}).catch((error) => {
			this.retrying = true;
			console.warn("Failed to save OPFS world state; will retry on next save", error);
		});
		return this.saving;
	}
}

interface ChunkReadTarget {
	loadChunk(cx: number, cz: number, data: Uint8Array): unknown;
	chunkMissing(cx: number, cz: number): void;
}

/** Leave transient failures requested in the core until a later tick can answer them. */
export class PendingChunkReads {
	private readonly read: (cx: number, cz: number) => Promise<Uint8Array | null>;
	private readonly pending = new Map<string, readonly [number, number]>();
	private readonly active = new Map<string, Promise<void>>();
	private flushInProgress: Promise<void> | null = null;

	constructor(read: (cx: number, cz: number) => Promise<Uint8Array | null>) {
		this.read = read;
	}

	get retrying(): boolean {
		return this.pending.size > 0;
	}

	get flushing(): boolean {
		return this.flushInProgress !== null;
	}

	/** Resolve reads that may apply deferred chunk edits before the save snapshot. */
	flush(target: ChunkReadTarget & { takeRequests(): Array<readonly [number, number]> }): Promise<void> {
		return this.flushInProgress ??= this.flushReads(target).finally(() => { this.flushInProgress = null; });
	}

	private async flushReads(target: ChunkReadTarget & { takeRequests(): Array<readonly [number, number]> }): Promise<void> {
		let retried = false;
		while (true) {
			if (this.active.size) {
				await Promise.all(this.active.values());
				continue;
			}
			if (retried && this.retrying) throw new Error("チャンクを読み込めないため保存できません。もう一度お試しください");
			const requests = target.takeRequests();
			if (!requests.length && !this.retrying) return;
			retried ||= this.retrying;
			await this.serve(requests, target, true);
		}
	}

	async serve(requests: Array<readonly [number, number]>, target: ChunkReadTarget, retryPending = false): Promise<void> {
		const coords = retryPending ? [...this.pending.values(), ...requests] : requests;
		const reads: Promise<void>[] = [];
		for (const [cx, cz] of coords) {
			const key = `${cx},${cz}`;
			if (this.active.has(key)) continue;
			const read = this.load(cx, cz, key, target).finally(() => { this.active.delete(key); });
			this.active.set(key, read);
			reads.push(read);
		}
		await Promise.all(reads);
	}

	private async load(cx: number, cz: number, key: string, target: ChunkReadTarget): Promise<void> {
		let data: Uint8Array | null;
		try {
			data = await this.read(cx, cz);
		} catch (error) {
			if (error instanceof CorruptRegionError) {
				console.warn(`Corrupt OPFS chunk (${cx}, ${cz}); regenerating`, error);
				this.pending.delete(key);
				target.chunkMissing(cx, cz);
			} else {
				console.warn(`Failed to read OPFS chunk (${cx}, ${cz}); will retry`, error);
				this.pending.set(key, [cx, cz]);
			}
			return;
		}
		this.pending.delete(key);
		if (data === null) target.chunkMissing(cx, cz);
		else target.loadChunk(cx, cz, data);
	}
}
