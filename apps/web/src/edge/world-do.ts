import { DurableObject } from "cloudflare:workers";

import {
	LOGGED_IN_ELSEWHERE, ACCESS_REVOKED, TOO_MANY_PACKETS, BAD_PACKET, PROTOCOL_MISMATCH, WORLD_FULL, SERVICE_RESTART, WORLD_DELETED,
} from "../shared/close-codes.ts";
import { RegionCodec } from "../shared/region-codec.ts";
import { DEFAULT_GENERATOR, type DirtyChunk, Generator, parseWeather, type PlayerSkin, ServerCore } from "../shared/server-core.ts";
import { ClockProbe, summarize, TICK_MS, TickPacer } from "../shared/tick-pacer.ts";
import { GenerationDispatcher, type GenerationStats } from "../shared/gen-dispatch.ts";
import { burstDataPoint, type GenerationMode, worldDataPoint } from "./analytics.ts";
import {
	archiveKey, BACKUP_MIN_INTERVAL_MS, BACKUP_REGION_MAX_BYTES, backupId, backupPrefix, BackupTooLargeError, encodePlayers,
	PartWriter, playersKey, pruneBackups, writeWorldArchive, type BackupOutcome,
} from "./backup.ts";
import { createDB, type GameMode, type Role } from "./db.ts";
import { BurstTracker, type GenerationBurst } from "./gen-burst.ts";
import type { GeneratedChunk } from "./index.ts";
import { isolateId } from "./isolate.ts";
import serverWasm from "../wasm/server.wasm";

// One world = one Durable Object: the dedicated server.
//
// While players are connected the object stays in memory and runs the core at
// 20 ticks per second from a timer. All game state lives in the WebAssembly
// instance; SQLite holds edited chunks, maps, the clock, and player snapshots.
//
// Durability: snapshots are written every AUTOSAVE_TICKS, and when
// the last player leaves. If the object is evicted or redeployed in between,
// changes since the last successful save can be lost when players reconnect.

// Limit generation work between ticks when RPCs share the same process to reduce timer jitter.
const MAX_GENERATION_IN_FLIGHT = 8;
const MAX_PLAYERS = 16;
const MAX_PACKET_BYTES = 256;
// Protocol 24 C2S Chat: one tag byte, a two-byte VarInt and up to 1024 UTF-8 bytes.
const CHAT_TAG = 0x12;
const MAX_CHAT_PACKET_BYTES = 1 + 2 + 1024;
/** Packets accepted per client per tick before the connection is dropped. */
const MAX_PACKETS_PER_TICK = 100;
const AUTOSAVE_TICKS = 100;
// The current inventory format is version 8: 279 bytes, or 291 with a respawn point.
const MAX_SAVED_INVENTORY_BYTES = 4096;
/** Ticks without any player before the loop stops and the object may sleep. */
const IDLE_STOP_TICKS = 100;
// Bound how long an in-flight authorization can admit a connection.
const AUTHORIZATION_MAX_AGE_MS = 30_000;
// Allow for clock differences between the Worker and Durable Object hosts.
const CLOCK_SKEW_MS = 2_000;
/** Recheck connected Better Auth sessions and membership every minute. */
const ACCESS_RECHECK_MS = 60_000;
const METRICS_WRITE_MS = 60_000;

export interface WorldMetrics {
	ticking: boolean;
	generation: GenerationStats | null;
	generationMode: GenerationMode;
	/** External generations that ran in this isolate, and in another one (issue #76). */
	generationIsolates: { same: number; other: number };
	seed: string | null;
	gameTime: number;
	players: number;
	loadedChunks: number;
	storedChunks: number;
	wasmMemoryBytes: number;
	ticksRun: number;
	/** Ticks dropped because the loop fell too far behind. Does not show lag when the clock is `frozen` (issue #25). */
	ticksSkipped: number;
	/** Achieved ticks per second over the sampled window. */
	tps: number;
	/** Wall-clock gap between timer callbacks. Does not show lag when the clock is `frozen` (issue #25). */
	timerGap: ReturnType<typeof summarize>;
	/** Whether `Date.now()` advanced during tick work. `frozen` means timerGap and ticksSkipped do not show lag (issue #25). */
	clock: { state: "advancing" | "frozen" | "unknown"; samples: number; advanced: number };
}

interface RoleRefreshes {
	callers: number;
	latest: PromiseWithResolvers<void> | { changed: number } | { error: unknown };
}

interface PlayerState {
	position: [number, number, number] | undefined;
	inventory: Uint8Array | undefined;
}

function isEphemeralUser(user: string): boolean {
	return user.startsWith("ops:") || user.startsWith("dev:");
}

function skinFromHeaders(user: string, headers: Headers): PlayerSkin {
	if (user.startsWith("ops:")) return { kind: "steve", model: "classic" };
	const kind = headers.get("X-MC-Skin");
	const model = headers.get("X-MC-Skin-Model");
	if (kind === "alex" && model === "slim") return { kind: "alex", model: "slim" };
	if (kind === "custom" && (model === "classic" || model === "slim")) {
		const hash = headers.get("X-MC-Skin-Hash");
		if (hash && /^[0-9a-f]{64}$/.test(hash)) {
			const bytes = new Uint8Array(32);
			for (let i = 0; i < 32; i++) bytes[i] = Number.parseInt(hash.slice(i * 2, i * 2 + 2), 16);
			return { kind: "custom", model, hash: bytes };
		}
	}
	return { kind: "steve", model: "classic" };
}

export class WorldDO extends DurableObject<Env> {
	private core: ServerCore | null = null;
	private generation: GenerationDispatcher | null = null;
	private generationIsolates = { same: 0, other: 0 };
	private bursts: BurstTracker | null = null;
	/** True while onTimer runs its ticks. */
	private stepping = false;
	/** `Date.now()` captured at the start of the current `onTimer` callback. */
	private stepStartedAt = 0;
	private generationFailed = false;
	private codec: RegionCodec | null = null;
	private readonly pendingChunks = new Map<string, DirtyChunk>();
	private readonly pendingMaps = new Map<number, Uint8Array>();
	private pendingClock: { gameTime: bigint; dayTime: bigint; weather: bigint } | null = null;
	private backingUp = false;
	private storageEpoch = 0;
	private seed: bigint | null = null;
	private generator: number = DEFAULT_GENERATOR;
	private readonly sockets = new Map<number, WebSocket>();
	private readonly users = new Map<number, string>();
	// Reconnects use the latest disconnected snapshot or the cached SQLite row.
	private readonly pendingPlayers = new Map<string, PlayerState>();
	private readonly savedPlayers = new Map<string, PlayerState | null>();
	private readonly sessions = new Map<number, string>();
	private readonly roleVersions = new Map<string, number>();
	private readonly roleRefreshes = new Map<string, RoleRefreshes>();
	private worldName: string | null = null;
	private lastAccessCheck = Date.now();
	private lastMetricsWrite = Date.now();
	private accessCheck: Promise<void> | null = null;
	private readonly packetCounts = new Map<number, number>();
	private nextClient = 1;
	private timer: ReturnType<typeof setInterval> | null = null;
	private pacer: TickPacer | null = null;
	private clockProbe: ClockProbe | null = null;
	private idleTicks = 0;
	private lastMetrics: Pick<WorldMetrics, "ticksRun" | "ticksSkipped" | "tps" | "timerGap" | "clock"> | null = null;

	constructor(ctx: DurableObjectState, env: Env) {
		super(ctx, env);
		this.initializeTables();
	}

	private initializeTables(): void {
		// Synchronous SQLite: no awaits, so no request can interleave with setup.
		const { sql } = this.ctx.storage;
		sql.exec(`
			CREATE TABLE IF NOT EXISTS chunks (
				cx INTEGER NOT NULL,
				cz INTEGER NOT NULL,
				data BLOB NOT NULL,
				format INTEGER NOT NULL DEFAULT 0,
				PRIMARY KEY (cx, cz)
			) WITHOUT ROWID;
			CREATE TABLE IF NOT EXISTS maps (
				number INTEGER PRIMARY KEY,
				data BLOB NOT NULL,
				saved_at INTEGER NOT NULL
			);
			CREATE TABLE IF NOT EXISTS revocations (
				user_id TEXT PRIMARY KEY,
				at INTEGER NOT NULL
			) WITHOUT ROWID;
			CREATE TABLE IF NOT EXISTS role_changes (
				user_id TEXT PRIMARY KEY,
				role TEXT NOT NULL,
				at INTEGER NOT NULL
			) WITHOUT ROWID;
			CREATE TABLE IF NOT EXISTS meta (
				key TEXT PRIMARY KEY,
				value TEXT NOT NULL
			) WITHOUT ROWID;
			CREATE TABLE IF NOT EXISTS players (
				user_id TEXT PRIMARY KEY,
				x REAL NOT NULL,
				y REAL NOT NULL,
				z REAL NOT NULL,
				inventory BLOB,
				saved_at INTEGER NOT NULL
			) WITHOUT ROWID;
		`);
		const columns = sql.exec<{ name: string }>("PRAGMA table_info(chunks)").toArray();
		if (!columns.some((column) => column.name === "format")) {
			sql.exec("ALTER TABLE chunks ADD COLUMN format INTEGER NOT NULL DEFAULT 0");
		}
	}

	private meta(key: string): string | null {
		const rows = this.ctx.storage.sql.exec<{ value: string }>("SELECT value FROM meta WHERE key = ?", key).toArray();
		return rows.length > 0 ? rows[0].value : null;
	}

	private setMeta(key: string, value: string): void {
		this.ctx.storage.sql.exec(
			"INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
			key,
			value,
		);
	}

	private ensureCore(): ServerCore {
		if (this.core) return this.core;
		let seedText = this.meta("seed");
		const isNew = seedText === null;
		if (seedText === null) {
			// The host chooses the seed; from here on the core is deterministic.
			seedText = crypto.getRandomValues(new BigInt64Array(1))[0].toString();
		}
		this.generator = isNew ? DEFAULT_GENERATOR : Number(this.meta("generator") ?? Generator.DebugHills);
		// Persist the generator for new worlds and for legacy worlds that only had a seed.
		this.ctx.storage.transactionSync(() => {
			this.setMeta("seed", seedText!);
			this.setMeta("generator", String(this.generator));
		});
		this.seed = BigInt(seedText);
		const instance = new WebAssembly.Instance(serverWasm, {});
		const core = new ServerCore(instance);
		this.codec = new RegionCodec(instance);
		core.start(this.seed, this.generator);
		this.loadStoredMaps(core);
		const gameMode = this.meta("gamemode") ?? "creative";
		this.setMeta("gamemode", gameMode);
		core.setGameMode(gameMode === "survival" ? "survival" : "creative");
		core.setTime(
			this.pendingClock?.gameTime ?? BigInt(this.meta("gameTime") ?? "0"),
			this.pendingClock?.dayTime ?? BigInt(this.meta("dayTime") ?? "0"),
		);
		const weather = this.pendingClock?.weather ?? parseWeather(this.meta("weather"));
		if (weather !== null) core.setWeather(weather);
		const stored = this.ctx.storage.sql.exec<{ cx: number; cz: number }>("SELECT cx, cz FROM chunks").toArray();
		core.setStored([...stored, ...this.pendingChunks.values()].map(({ cx, cz }) => [cx, cz] as const));
		this.core = core;
		this.generationFailed = false;
		const isolates = this.generationIsolates = { same: 0, other: 0 };
		if (this.offloadRequested) {
			try {
				const entry = (this.ctx.exports as unknown as { ChunkGen?: { generate(seed: string, generator: number, cx: number, cz: number): Promise<GeneratedChunk> } }).ChunkGen;
				if (!entry) throw new Error("ChunkGen entrypoint unavailable");
				const seed = this.seed.toString();
				const generator = this.generator;
				this.generation = new GenerationDispatcher(async (cx, cz) => {
					try {
						if (this.generationFailed) throw new Error("Generation offload disabled");
						const chunk = await entry.generate(seed, generator, cx, cz);
						if (chunk.isolate === isolateId()) isolates.same++;
						else isolates.other++;
						return chunk.bytes;
					}
					catch (error) {
						if (this.core === core) {
							if (!this.generationFailed) console.warn("Generation offload disabled", error);
							this.generationFailed = true;
						}
						throw error;
					}
				}, MAX_GENERATION_IN_FLIGHT, 5000);
				core.setExternalGeneration(MAX_GENERATION_IN_FLIGHT);
			} catch (error) { console.warn("Generation offload unavailable", error); }
		}
		return core;
	}

	private loadStoredMaps(core: ServerCore): void {
		const load = (number: number, data: Uint8Array) => {
			if (!core.loadMap(number, data)) console.warn("Corrupt stored map; skipping", this.worldName, number);
		};
		// After a failed eviction save, a pending record takes precedence over SQLite.
		const pending = [...this.pendingMaps].sort(([a], [b]) => a - b).values();
		let next = pending.next();
		const rows = this.ctx.storage.sql.exec<{ number: number; data: ArrayBuffer }>("SELECT number, data FROM maps ORDER BY number");
		for (const { number, data } of rows) {
			while (!next.done && next.value[0] < number) {
				load(...next.value);
				next = pending.next();
			}
			if (!this.pendingMaps.has(number)) load(number, new Uint8Array(data));
		}
		while (!next.done) {
			load(...next.value);
			next = pending.next();
		}
	}

	override async fetch(request: Request): Promise<Response> {
		const user = request.headers.get("X-MC-User");
		if (!user) return new Response("Forbidden", { status: 403 });
		const authorization = request.headers.get("X-MC-Authorized-At");
		const authorizedAt = Number(authorization);
		if (
			authorization === null ||
			!/^-?\d+$/.test(authorization) ||
			!Number.isSafeInteger(authorizedAt) ||
			Date.now() - authorizedAt > AUTHORIZATION_MAX_AGE_MS
		) {
			return new Response("Forbidden", { status: 403 });
		}
		// Reject authorizations from before the world was reset, allowing for clock skew.
		const resetAt = this.parseInteger(this.meta("reset_at"));
		if (resetAt !== null && authorizedAt <= resetAt + CLOCK_SKEW_MS) {
			return new Response("Forbidden", { status: 403 });
		}
		const revocations = this.ctx.storage.sql.exec<{ at: number }>(
			"SELECT at FROM revocations WHERE user_id = ?",
			user,
		).toArray();
		if (revocations.length > 0 && authorizedAt <= revocations[0].at + CLOCK_SKEW_MS) {
			return new Response("Forbidden", { status: 403 });
		}
		if (request.headers.get("Upgrade")?.toLowerCase() !== "websocket") {
			return new Response("Expected a WebSocket upgrade", { status: 426 });
		}
		const [roleChange] = this.ctx.storage.sql.exec<{ role: string; at: number }>(
			"SELECT role, at FROM role_changes WHERE user_id = ?",
			user,
		).toArray();
		const role = roleChange && authorizedAt <= roleChange.at + CLOCK_SKEW_MS
			? roleChange.role
			: request.headers.get("X-MC-Role");
		// Apply before this socket is tracked, so a mode change disconnects current players only.
		const gameMode = request.headers.get("X-MC-Game-Mode");
		const revision = this.parseInteger(request.headers.get("X-MC-Game-Mode-Revision"));
		if ((gameMode === "creative" || gameMode === "survival") && revision !== null) this.applyGameMode(gameMode, revision);
		const previous = [...this.users].find(([, identity]) => identity === user)?.[0];
		if (this.sockets.size - (previous === undefined ? 0 : 1) >= MAX_PLAYERS) {
			const pair = new WebSocketPair();
			pair[1].accept();
			pair[1].close(WORLD_FULL, "world is full");
			return new Response(null, { status: 101, webSocket: pair[0] });
		}
		const core = this.ensureCore();
		if (previous !== undefined) {
			this.sockets.get(previous)?.close(LOGGED_IN_ELSEWHERE, "logged in elsewhere");
			this.releaseClient(previous);
		}
		const pair = new WebSocketPair();
		const client = pair[0];
		const server = pair[1];
		// A plain accept(), not the hibernation API: the tick loop needs the
		// object in memory for as long as anyone is connected.
		server.accept();
		server.send(JSON.stringify({ type: "worldInfo", generator: this.generator }));
		// Newer compatibility dates deliver binary frames as Blobs unless told otherwise.
		server.binaryType = "arraybuffer";

		const id = this.nextClient++;
		let displayName: string | undefined;
		const encodedName = request.headers.get("X-MC-Name");
		if (encodedName !== null) {
			try { displayName = decodeURIComponent(encodedName); }
			catch { /* Use the core's default name when decoding fails. */ }
		}
		const ephemeral = isEphemeralUser(user);
		const player = ephemeral ? undefined : this.pendingPlayers.get(user) ?? this.loadPlayer(user);
		core.connect(id, ephemeral, player?.position, player?.inventory, displayName, skinFromHeaders(user, request.headers));
		core.setOperator(id, role === "operator");
		this.sockets.set(id, server);
		this.users.set(id, user);
		const session = request.headers.get("X-MC-Session");
		if (session) this.sessions.set(id, session);
		// The router forwards /ws/:world to its named DO.
		this.worldName = new URL(request.url).pathname.split("/").filter(Boolean)[1];

		const drop = () => {
			if (this.sockets.get(id) === server) this.releaseClient(id);
		};
		server.addEventListener("message", (event) => {
			if (this.sockets.get(id) !== server) return;
			const data = event.data instanceof ArrayBuffer ? new Uint8Array(event.data) : null;
			const limit = data?.[0] === CHAT_TAG ? MAX_CHAT_PACKET_BYTES : MAX_PACKET_BYTES;
			if (!data || data.byteLength > limit) {
				server.close(BAD_PACKET, "binary packets only");
				drop();
				return;
			}
			const count = (this.packetCounts.get(id) ?? 0) + 1;
			this.packetCounts.set(id, count);
			if (count > MAX_PACKETS_PER_TICK) {
				server.close(TOO_MANY_PACKETS, "too many packets");
				drop();
				return;
			}
			core.packet(id, data);
		});
		server.addEventListener("close", drop);
		server.addEventListener("error", drop);

		this.startTicking();
		return new Response(null, { status: 101, webSocket: client });
	}

	private releaseClient(id: number): void {
		if (!this.sockets.delete(id)) return;
		const core = this.ensureCore();
		core.returnCrafting(id);
		this.rememberPosition(core, id);
		this.users.delete(id);
		this.sessions.delete(id);
		this.packetCounts.delete(id);
		core.disconnect(id);
	}

	private rememberPosition(core: ServerCore, id: number): void {
		const user = this.users.get(id);
		if (user === undefined || isEphemeralUser(user)) return;
		const position = core.clientPosition(id);
		const inventory = core.inventoryData(id);
		if (position !== undefined) this.pendingPlayers.set(user, { position, inventory });
	}

	private loadPlayer(user: string): PlayerState | null {
		const cached = this.savedPlayers.get(user);
		if (cached !== undefined) return cached;
		const [row] = this.ctx.storage.sql.exec<{ x: number; y: number; z: number; inventory: ArrayBuffer | null }>(
			"SELECT x, y, z, inventory FROM players WHERE user_id = ?", user,
		).toArray();
		let player: PlayerState | null = null;
		if (row) {
			const position: [number, number, number] = [row.x, row.y, row.z];
			player = {
				position: position.every(Number.isFinite) ? position : undefined,
				inventory: row.inventory instanceof ArrayBuffer && row.inventory.byteLength <= MAX_SAVED_INVENTORY_BYTES
					? new Uint8Array(row.inventory) : undefined,
			};
		}
		this.savedPlayers.set(user, player);
		return player;
	}

	revoke(userId: string): number {
		const now = Date.now();
		this.ctx.storage.sql.exec(
			"INSERT INTO revocations (user_id, at) VALUES (?, ?) " +
				"ON CONFLICT(user_id) DO UPDATE SET at = excluded.at",
			userId,
			now,
		);
		this.ctx.storage.sql.exec(
			"DELETE FROM revocations WHERE at < ?",
			now - AUTHORIZATION_MAX_AGE_MS - CLOCK_SKEW_MS,
		);
		let revoked = 0;
		for (const [id, user] of this.users) {
			if (user !== userId) continue;
			this.sockets.get(id)?.close(ACCESS_REVOKED, "access revoked");
			this.releaseClient(id);
			revoked++;
		}
		return revoked;
	}

	private checkWorld(world: string): void {
		if (this.worldName !== null && this.worldName !== world) throw new Error("World name mismatch");
	}

	backupPrefix(world: string, createdAt?: number): string | null {
		this.checkWorld(world);
		if (!this.matchesWorldGeneration(createdAt)) return null;
		const instance = this.meta("instance");
		return instance === null ? null : backupPrefix(world, instance);
	}

	async backup(world: string, worldCreatedAt?: number): Promise<BackupOutcome> {
		this.checkWorld(world);
		if (!this.matchesWorldGeneration(worldCreatedAt)) return { ok: false, reason: "gone" };
		const bucket = this.env.BACKUPS;
		if (!bucket) return { ok: false, reason: "unavailable" };
		if (this.backingUp) return { ok: false, reason: "busy" };
		const createdAt = Date.now();
		const lastBackupStarted = this.parseInteger(this.meta("backup_started_at"));
		if (lastBackupStarted !== null && createdAt - lastBackupStarted < BACKUP_MIN_INTERVAL_MS) {
			return { ok: false, reason: "too-soon" };
		}
		const seed = this.meta("seed");
		if (seed === null) return { ok: false, reason: "empty" };
		if (this.save() === null) return { ok: false, reason: "save-failed" };

		this.backingUp = true;
		const storageEpoch = this.storageEpoch;
		const checkStorageEpoch = () => {
			if (this.storageEpoch !== storageEpoch) throw new Error("World storage reset during backup");
		};
		let upload: R2MultipartUpload | undefined;
		let playersObject: string | undefined;
		let archiveObject: string | undefined;
		try {
			this.setMeta("backup_started_at", String(createdAt));
			let instance = this.meta("instance");
			if (instance === null) {
				instance = crypto.randomUUID();
				this.setMeta("instance", instance);
			}
			const prefix = backupPrefix(world, instance);
			const id = backupId(createdAt);
			const key = archiveKey(prefix, id);
			const weather = this.meta("weather");
			const meta = new TextEncoder().encode(JSON.stringify({
				seed,
				generator: Number(this.meta("generator") ?? Generator.DebugHills),
				gameMode: this.getGameMode(),
				gameTime: this.meta("gameTime") ?? "0",
				dayTime: this.meta("dayTime") ?? "0",
				weather: parseWeather(weather) === null ? undefined : weather,
			}));
			const sql = this.ctx.storage.sql;
			const players = sql.exec<{
				user: string; x: number; y: number; z: number; savedAt: number; inventory: ArrayBuffer | null;
			}>("SELECT user_id AS user, x, y, z, saved_at AS savedAt, inventory FROM players").toArray();
			const chunks = sql.exec<{ cx: number; cz: number }>("SELECT cx, cz FROM chunks").toArray();
			const maps = sql.exec<{ number: number }>("SELECT number FROM maps ORDER BY number").toArray();
			const playerData = encodePlayers(players.map(({ inventory, ...player }) => ({
				...player, inventory: inventory === null ? null : new Uint8Array(inventory),
			})));
			playersObject = playersKey(prefix, id);
			await bucket.put(playersObject, playerData);
			upload = await bucket.createMultipartUpload(key, { customMetadata: { chunks: String(chunks.length) } });
			const writer = new PartWriter(upload);
			const { size, skipped } = await writeWorldArchive({
				meta,
				chunks: chunks.map(({ cx, cz }) => [cx, cz]),
				maps: maps.map(({ number }) => number),
				readMap: number => {
					checkStorageEpoch();
					const { data } = sql.exec<{ data: ArrayBuffer }>("SELECT data FROM maps WHERE number = ?", number).one();
					return new Uint8Array(data);
				},
				readRegion: (rx, rz) => {
					checkStorageEpoch();
					const bounds = [rx * 32, (rx + 1) * 32, rz * 32, (rz + 1) * 32];
					const withinRegion = "cx >= ? AND cx < ? AND cz >= ? AND cz < ?";
					const { bytes } = sql.exec<{ bytes: number }>(
						`SELECT COALESCE(SUM(length(data)), 0) AS bytes FROM chunks WHERE ${withinRegion}`,
						...bounds,
					).one();
					if (bytes > BACKUP_REGION_MAX_BYTES) throw new BackupTooLargeError();
					return sql.exec<{ cx: number; cz: number; data: ArrayBuffer; format: number }>(
						`SELECT cx, cz, data, format FROM chunks WHERE ${withinRegion}`,
						...bounds,
					).toArray().map(row => ({ ...row, data: new Uint8Array(row.data) }));
				},
				codec: new RegionCodec(new WebAssembly.Instance(serverWasm, {})),
				write: bytes => writer.write(bytes),
				pause: () => new Promise(resolve => setTimeout(resolve, 0)),
			});
			const parts = await writer.finish();
			checkStorageEpoch();
			await upload.complete(parts);
			upload = undefined;
			archiveObject = key;
			checkStorageEpoch();
			try {
				await pruneBackups(bucket, prefix);
			} catch (error) {
				console.warn("Failed to prune old world backups", world, error);
			}
			checkStorageEpoch();
			if (skipped.length) console.warn("Skipped corrupt chunks in world backup", world, skipped);
			return { ok: true, backup: { id, createdAt, size, chunks: chunks.length } };
		} catch (error) {
			try { await upload?.abort(); } catch {}
			try {
				if (playersObject) await bucket.delete(archiveObject ? [archiveObject, playersObject] : playersObject);
			} catch {}
			console.error("Failed to back up world", world, error);
			return { ok: false, reason: error instanceof BackupTooLargeError ? "too-large" : "failed" };
		} finally {
			this.backingUp = false;
		}
	}

	async refreshRole(userId: string, world: string): Promise<number> {
		this.checkWorld(world);
		this.roleVersions.set(userId, (this.roleVersions.get(userId) ?? 0) + 1);
		const at = Date.now();
		const current = Promise.withResolvers<void>();
		const refreshes = this.roleRefreshes.get(userId) ?? { callers: 0, latest: current };
		const previous = refreshes.latest;
		refreshes.latest = current;
		refreshes.callers++;
		this.roleRefreshes.set(userId, refreshes);
		// Wake callers already waiting on the previous query so they can follow this one.
		if (previous !== current && "promise" in previous) previous.resolve();

		try {
			try {
				const role = await this.readRole(userId, world);
				if (this.roleRefreshes.get(userId) === refreshes && refreshes.latest === current) {
					// The first WebSocket connection may have set the name during the query.
					this.checkWorld(world);
					refreshes.latest = { changed: this.applyRole(userId, role, at) };
				}
			} catch (error) {
				if (refreshes.latest === current) refreshes.latest = { error };
			} finally {
				current.resolve();
			}

			for (;;) {
				if (this.roleRefreshes.get(userId) !== refreshes) return 0;
				const latest = refreshes.latest;
				if ("error" in latest) throw latest.error;
				this.checkWorld(world);
				if ("promise" in latest) {
					await latest.promise;
					continue;
				}
				return latest.changed;
			}
		} finally {
			// Retain the outcome only while overlapping callers still need it.
			if (--refreshes.callers === 0 && this.roleRefreshes.get(userId) === refreshes) {
				this.roleRefreshes.delete(userId);
			}
		}
	}

	private async readRole(userId: string, world: string): Promise<Role> {
		const result = await this.env.DB.prepare(
			'SELECT m.role FROM "user" u JOIN world_member m ON m.email = lower(u.email) ' +
				"WHERE m.world = ? AND u.id = ? AND u.emailVerified = 1",
		).bind(world, userId).all<{ role: string }>();
		if (!result.success) throw new Error("Role refresh query failed");
		return result.results[0]?.role === "operator" ? "operator" : "player";
	}

	private applyRole(userId: string, role: Role, at: number): number {
		this.ctx.storage.sql.exec(
			"INSERT INTO role_changes (user_id, role, at) VALUES (?, ?, ?) " +
				"ON CONFLICT(user_id) DO UPDATE SET role = excluded.role, at = excluded.at",
			userId,
			role,
			at,
		);
		this.ctx.storage.sql.exec(
			"DELETE FROM role_changes WHERE at < ?",
			at - AUTHORIZATION_MAX_AGE_MS - CLOCK_SKEW_MS,
		);
		const operator = role === "operator";
		let changed = 0;
		for (const [id, user] of this.users) {
			if (user !== userId) continue;
			this.core?.setOperator(id, operator);
			changed++;
		}
		return changed;
	}

	getGameMode(): GameMode {
		return this.meta("gamemode") === "survival" ? "survival" : "creative";
	}

	getGameModeRevision(): number {
		return this.gameModeRevision();
	}

	private parseInteger(value: string | null): number | null {
		if (value === null || !/^-?\d+$/.test(value)) return null;
		const integer = Number(value);
		return Number.isSafeInteger(integer) ? integer : null;
	}

	/** Stored revision, or 0 when the meta row is missing or not an integer. */
	private gameModeRevision(): number {
		const revision = this.parseInteger(this.meta("gamemode_revision"));
		return revision !== null && revision >= 0 ? revision : 0;
	}

	private matchesWorldGeneration(createdAt?: number): boolean {
		if (createdAt === undefined) return true;
		// Older worlds may lack generation metadata.
		const current = this.parseInteger(this.meta("world_created_at"));
		return current === null || current === createdAt;
	}

	async setGameMode(mode: GameMode, revision?: number, createdAt?: number): Promise<void> {
		if (!this.matchesWorldGeneration(createdAt)) return;
		// Debug calls omit the revision and move one step past whatever is stored.
		this.applyGameMode(mode, revision ?? this.gameModeRevision() + 1);
	}

	private applyGameMode(mode: GameMode, revision: number): void {
		// A late join can carry an older revision than a mode change that already landed.
		if (!Number.isSafeInteger(revision) || revision <= this.gameModeRevision()) return;
		const previous = this.meta("gamemode");
		this.ctx.storage.transactionSync(() => {
			this.setMeta("gamemode", mode);
			this.setMeta("gamemode_revision", String(revision));
		});
		if (mode === (previous === "survival" ? "survival" : "creative")) return;
		this.core?.setGameMode(mode);
		this.disconnectAll(SERVICE_RESTART, "ゲームモードが変わりました");
	}

	/** Disconnect everyone using the same cleanup as revoke. */
	disconnectAll(code: number, reason: string): number {
		const count = this.sockets.size;
		for (const [id, socket] of this.sockets) {
			socket.close(code, reason);
			this.releaseClient(id);
		}
		return count;
	}

	/** RPC (debug): force the next connection to restore the core from SQLite. */
	evict(): void {
		this.disconnectAll(SERVICE_RESTART, "debug evict");
		this.save();
		// Like pending chunks, disconnected snapshots survive a failed save for retry.
		this.savedPlayers.clear();
		this.resetCore();
	}

	async createWorld(name: string, userId: string, email: string, gameMode: GameMode): Promise<"created" | "exists" | "limit" | "reset failed"> {
		return this.ctx.blockConcurrencyWhile(async () => {
			try {
				const db = createDB(this.env.DB);
				if (await db.world(name)) return "exists";
				await this.resetStorage();
				const result = await db.createWorld(name, userId, email, gameMode);
				if (result !== "created") return result;
				try {
					const world = await db.world(name);
					if (!world) throw new Error("created world missing");
					this.setMeta("world_created_at", String(world.createdAt));
				} catch (cause) {
					// Leave the name available for a retry.
					await db.deleteWorld(name);
					throw cause;
				}
				return result;
			} catch (cause) {
				console.error("world reset failed", name, cause);
				return "reset failed";
			}
		});
	}

	async deleteWorld(name: string, ownerId: string, createdAt: number): Promise<"deleted" | "not found" | "forbidden" | "data deletion failed"> {
		return this.ctx.blockConcurrencyWhile(async () => {
			try {
				const db = createDB(this.env.DB);
				const world = await db.world(name);
				if (!world || world.createdAt !== createdAt) return "not found";
				if (world.owner_id !== ownerId) return "forbidden";
				await db.deleteWorld(name);
				for (let attempt = 1; attempt <= 2; attempt++) {
					try {
						await this.resetStorage();
						return "deleted";
					} catch (cause) {
						if (attempt === 2) throw cause;
					}
				}
			} catch (cause) {
				console.error("world data deletion failed", name, cause);
			}
			return "data deletion failed";
		});
	}

	private async resetStorage(): Promise<void> {
		this.storageEpoch++;
		this.disconnectAll(WORLD_DELETED, "world deleted");
		this.resetCore();
		this.pendingChunks.clear();
		this.pendingMaps.clear();
		this.pendingClock = null;
		this.pendingPlayers.clear();
		this.savedPlayers.clear();
		this.roleVersions.clear();
		for (const { latest } of this.roleRefreshes.values()) {
			if ("promise" in latest) latest.resolve();
		}
		this.roleRefreshes.clear();
		this.worldName = null;
		this.lastAccessCheck = Date.now();
		this.lastMetricsWrite = this.lastAccessCheck;
		this.accessCheck = null;
		this.nextClient = 1;
		this.generator = DEFAULT_GENERATOR;
		this.generationFailed = false;
		await this.ctx.storage.deleteAll();
		this.initializeTables();
		this.setMeta("reset_at", String(Date.now()));
	}

	private resetCore(): void {
		this.stopTicking();
		this.generation?.reset();
		this.generation = null;
		this.core = null;
		this.codec = null;
		this.seed = null;
		this.idleTicks = 0;
		this.lastMetrics = null;
	}

	private async recheckAccess(): Promise<void> {
		const connections = [...this.sessions].map(([id, session]) => {
			const user = this.users.get(id);
			const socket = this.sockets.get(id);
			const roleVersion = user === undefined ? undefined : this.roleVersions.get(user);
			return { id, session, user, socket, roleVersion };
		});
		if (connections.length === 0) return;
		try {
			// At most MAX_PLAYERS session IDs: one query, below D1's bind limit.
			// Better Auth's SQLite adapter stores dates as ISO 8601 strings.
			// Owners need membership too, exactly as at the router's entrance.
			const result = await this.env.DB.prepare(
				'SELECT s.id, s.userId, s.expiresAt, m.role FROM session s JOIN "user" u ON u.id = s.userId ' +
					"JOIN world_member m ON m.email = lower(u.email) " +
					"JOIN world w ON w.name = m.world " +
					`WHERE m.world = ? AND u.emailVerified = 1 AND s.id IN (${connections.map(() => "?").join(",")})`,
			).bind(this.worldName, ...connections.map(connection => connection.session))
				.all<{ id: string; userId: string; expiresAt: string; role: string }>();
			if (!result.success) throw new Error("Access recheck query failed");
			const now = Date.now();
			for (const connection of connections) {
				// An old query must never revoke a replacement connection.
				if (this.sockets.get(connection.id) !== connection.socket ||
					this.sessions.get(connection.id) !== connection.session) continue;
				const row = result.results.find(row =>
					row.id === connection.session && row.userId === connection.user &&
					new Date(row.expiresAt).getTime() > now
				);
				if (!row) {
					this.sockets.get(connection.id)?.close(ACCESS_REVOKED, "access revoked");
					this.releaseClient(connection.id);
					continue;
				}
				if (this.roleVersions.get(row.userId) === connection.roleVersion) {
					this.core?.setOperator(connection.id, row.role === "operator");
				}
			}
		} catch (error) {
			console.error("access recheck failed", this.worldName, error);
		}
	}

	private startTicking(): void {
		this.idleTicks = 0;
		if (this.timer !== null) return;
		this.lastAccessCheck = Date.now();
		this.lastMetricsWrite = Date.now();
		this.pacer = new TickPacer(Date.now());
		this.clockProbe = new ClockProbe();
		this.bursts = new BurstTracker(this.core?.loadedChunks ?? 0, 0);
		this.timer = setInterval(() => this.onTimer(), TICK_MS);
	}

	private stopTicking(): void {
		if (this.timer === null) return;
		clearInterval(this.timer);
		this.timer = null;
		// Snapshot the in-flight callback before loopMetrics freezes the probe.
		if (this.stepping) this.clockProbe?.observe(this.stepStartedAt, Date.now());
		this.lastMetrics = this.loopMetrics();
		// A tick that stops the loop runs before onTimer observes its callback.
		// A stop from outside the timer has nothing new to observe.
		const pacer = this.pacer;
		if (pacer && this.stepping) this.observeBurst(Date.now(), pacer.gaps.at(-1) ?? 0, pacer.skipped);
		this.pacer = null;
		this.clockProbe = null;
		// Record a load that was still in progress when the loop stopped.
		const burst = this.bursts?.flush();
		this.bursts = null;
		if (burst) this.writeBurst(burst);
	}

	private onTimer(): void {
		const pacer = this.pacer;
		if (!pacer) return;
		const now = Date.now();
		this.stepStartedAt = now;
		const due = pacer.due(now);
		this.stepping = true;
		try {
			for (let i = 0; i < due; i++) this.step();
		} finally {
			this.stepping = false;
		}
		// due === 0 did no work, so it says nothing about whether the clock moves during a tick.
		// stopTicking already observed this callback and cleared clockProbe, so this does not double-count.
		if (due > 0) this.clockProbe?.observe(now, Date.now());
		this.observeBurst(now, pacer.gaps.at(-1) ?? 0, pacer.skipped);
	}

	/** Writes one point per chunk loading burst, so loading can be compared with and without offload. */
	private observeBurst(now: number, gapMs: number, skipped: number): void {
		const burst = this.bursts?.observe(now, gapMs, this.core?.loadedChunks ?? 0, skipped);
		if (burst) this.writeBurst(burst);
	}

	private writeBurst(burst: GenerationBurst): void {
		if (this.worldName === null) return;
		try {
			this.env.METRICS?.writeDataPoint(burstDataPoint(this.worldName, this.sockets.size, burst, this.generationMode(), this.versionId(), {
				isolates: this.generationIsolates, latencyMean: this.generation?.stats().latencyMean ?? 0,
			}));
		} catch (error) {
			console.warn("Failed to write generation burst", this.worldName, error);
		}
	}

	private get offloadRequested(): boolean {
		return (this.env.GEN_OFFLOAD as string | undefined) !== "0";
	}

	private generationMode(): GenerationMode {
		if (this.generationFailed) return "failed";
		if (this.generation) return "external";
		// Offload was requested but the entrypoint was unavailable.
		return this.core && this.offloadRequested ? "failed" : "sync";
	}

	private versionId(): string {
		return (this.env as { VERSION?: { id?: string } }).VERSION?.id ?? "";
	}

	private pumpGeneration(core: ServerCore): void {
		this.generation?.pump(core);
		if (this.generation?.failed && !this.generationFailed) {
			console.warn("Generation offload disabled: request timed out");
			this.generationFailed = true;
		}
		if (this.generationFailed) core.setExternalGeneration(0);
	}

	private step(): void {
		const core = this.core;
		if (!core) return;
		this.pumpGeneration(core);
		core.tick();
		for (const id of core.takeProtocolMismatches()) {
			this.sockets.get(id)?.close(PROTOCOL_MISMATCH, "protocol mismatch");
			this.releaseClient(id);
		}
		this.pumpGeneration(core);
		const now = Date.now();
		if (!this.accessCheck && now - this.lastAccessCheck >= ACCESS_RECHECK_MS) {
			this.lastAccessCheck = now;
			const check = this.recheckAccess();
			this.accessCheck = check;
			void check.finally(() => { if (this.accessCheck === check) this.accessCheck = null; });
		}
		if (this.worldName !== null && this.sockets.size > 0 && now - this.lastMetricsWrite >= METRICS_WRITE_MS) {
			this.lastMetricsWrite = now;
			try {
				this.env.METRICS?.writeDataPoint(worldDataPoint(this.worldName, this.metrics(), this.versionId()));
			} catch (error) {
				console.warn("Failed to write world metrics", this.worldName, error);
			}
		}
		if (core.gameTime % 20n === 0n) {
			for (const [client, socket] of this.sockets) {
				try {
					socket.send(JSON.stringify({ type: "stats", stats: {
						biome: core.clientBiome(client), gameTime: Number(core.gameTime),
						tps: this.pacer?.measuredTps ?? 0,
						// Workers clocks do not advance during synchronous work, so MSPT is unavailable.
						msptMean: null, msptMax: null,
						generation: this.generation?.stats() ?? null,
						loadedChunks: core.loadedChunks, persistence: "sqlite", memoryBytes: core.memoryBytes,
					} }));
				} catch { /* Close event cleans up the socket. */ }
			}
		}
		this.packetCounts.clear();

		for (const { client, data } of core.takeOutbox()) {
			const socket = this.sockets.get(client);
			if (!socket) continue;
			try {
				socket.send(data);
			} catch {
				// The peer went away; its close event cleans up.
			}
		}

		for (const [cx, cz] of core.takeRequests()) {
			const pending = this.pendingChunks.get(`${cx},${cz}`);
			if (pending) {
				core.loadChunk(cx, cz, pending.data);
				continue;
			}
			const rows = this.ctx.storage.sql
				.exec<{ data: ArrayBuffer; format: number }>("SELECT data, format FROM chunks WHERE cx = ? AND cz = ?", cx, cz)
				.toArray();
			if (rows.length === 0) {
				core.chunkMissing(cx, cz);
				continue;
			}
			let data: Uint8Array = new Uint8Array(rows[0].data);
			if (rows[0].format !== 0) {
				try {
					if (rows[0].format !== 1) throw new Error("Unknown chunk format");
					data = this.codec!.call(3, data);
				} catch (error) {
					console.warn("Corrupt stored chunk", cx, cz, error);
					core.chunkMissing(cx, cz);
					continue;
				}
			}
			core.loadChunk(cx, cz, data);
		}

		this.idleTicks = this.sockets.size === 0 ? this.idleTicks + 1 : 0;
		if (this.idleTicks >= IDLE_STOP_TICKS) {
			if (this.save() === null) this.idleTicks = 0;
			else this.stopTicking();
		} else if (core.gameTime % BigInt(AUTOSAVE_TICKS) === 0n) {
			this.save(false);
		}
	}

	private save(includeEntityChanges = true): number | null {
		const core = this.core;
		if (!core) return 0;
		try {
			if (includeEntityChanges) core.flushEntityChanges();
			// The core can unload a chunk as soon as takeDirty returns it.
			for (let chunk = core.takeDirty(); chunk !== null; chunk = core.takeDirty()) {
				this.pendingChunks.set(`${chunk.cx},${chunk.cz}`, chunk);
			}
			for (const { number, data } of core.takeDirtyMaps()) this.pendingMaps.set(number, data);
			const clock = { gameTime: core.gameTime, dayTime: core.dayTime, weather: core.weather };
			this.pendingClock = clock;
			// The backup reads SQLite between awaits. Keep any newer changes for the next save.
			if (this.backingUp) return null;
			const players = new Map(this.pendingPlayers);
			for (const [id, user] of this.users) {
				if (isEphemeralUser(user)) continue;
				const position = core.clientPosition(id);
				if (position !== undefined) players.set(user, { position, inventory: core.inventoryData(id) });
			}
			const writtenPlayers = new Map<string, PlayerState>();
			const savedAt = Date.now();
			// No simulation step can interleave with this synchronous transaction.
			this.ctx.storage.transactionSync(() => {
				for (const chunk of this.pendingChunks.values()) {
					const data = this.codec!.call(4, chunk.data);
					const blob = data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
					this.ctx.storage.sql.exec(
						"INSERT INTO chunks (cx, cz, data, format) VALUES (?, ?, ?, 1) ON CONFLICT (cx, cz) DO UPDATE SET data = excluded.data, format = excluded.format",
						chunk.cx,
						chunk.cz,
						blob,
					);
				}
				for (const [number, data] of this.pendingMaps) {
					const blob = data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
					this.ctx.storage.sql.exec("INSERT OR REPLACE INTO maps (number, data, saved_at) VALUES (?, ?, ?)", number, blob, savedAt);
				}
				this.setMeta("gameTime", clock.gameTime.toString());
				this.setMeta("dayTime", clock.dayTime.toString());
				this.setMeta("weather", clock.weather.toString());
				for (const [user, { position, inventory: snapshot }] of players) {
					if (!position) continue;
					let inventory = snapshot;
					if (inventory && inventory.byteLength > MAX_SAVED_INVENTORY_BYTES) {
						console.warn("Player inventory exceeds the save size limit", this.worldName, user, inventory.byteLength);
						inventory = undefined;
					}
					const previous = this.loadPlayer(user);
					const previousPosition = previous?.position;
					if (previousPosition && position.every((value, i) => value === previousPosition[i])) {
						const bytes = previous?.inventory;
						if (inventory === bytes || (inventory && bytes &&
							inventory.byteLength === bytes.byteLength && inventory.every((byte, i) => byte === bytes[i]))) continue;
					}
					const blob = inventory?.buffer.slice(inventory.byteOffset, inventory.byteOffset + inventory.byteLength);
					this.ctx.storage.sql.exec(
						"INSERT INTO players (user_id, x, y, z, inventory, saved_at) VALUES (?, ?, ?, ?, ?, ?) " +
							"ON CONFLICT (user_id) DO UPDATE SET x = excluded.x, y = excluded.y, z = excluded.z, " +
							"inventory = excluded.inventory, saved_at = excluded.saved_at",
						user, ...position, blob ?? null, savedAt,
					);
					writtenPlayers.set(user, { position, inventory });
				}
			});
			const saved = this.pendingChunks.size;
			this.pendingChunks.clear();
			this.pendingMaps.clear();
			this.pendingClock = null;
			this.pendingPlayers.clear();
			for (const [user, player] of writtenPlayers) this.savedPlayers.set(user, player);
			return saved;
		} catch (error) {
			console.warn("Failed to save Durable Object world state; will retry on next save", this.worldName, error);
			return null;
		}
	}

	private loopMetrics(): Pick<WorldMetrics, "ticksRun" | "ticksSkipped" | "tps" | "timerGap" | "clock"> {
		const pacer = this.pacer;
		if (!pacer) {
			return this.lastMetrics ?? {
				ticksRun: 0, ticksSkipped: 0, tps: 0, timerGap: summarize([]),
				clock: { state: "unknown", samples: 0, advanced: 0 },
			};
		}
		const probe = this.clockProbe;
		return {
			ticksRun: pacer.ticksRun,
			ticksSkipped: pacer.skipped,
			tps: pacer.measuredTps,
			timerGap: summarize(pacer.gaps),
			clock: { state: probe?.state ?? "unknown", samples: probe?.samples ?? 0, advanced: probe?.advanced ?? 0 },
		};
	}

	/** RPC: live numbers for the tick loop. */
	metrics(): WorldMetrics {
		const stored = this.ctx.storage.sql.exec<{ n: number }>("SELECT COUNT(*) AS n FROM chunks").one().n;
		return {
			ticking: this.timer !== null,
			generation: this.generation?.stats() ?? null,
			generationMode: this.generationMode(),
			generationIsolates: { ...this.generationIsolates },
			seed: this.seed?.toString() ?? this.meta("seed"),
			gameTime: Number(this.core?.gameTime ?? BigInt(this.meta("gameTime") ?? "0")),
			players: this.sockets.size,
			loadedChunks: this.core?.loadedChunks ?? 0,
			storedChunks: stored,
			wasmMemoryBytes: this.core?.memoryBytes ?? 0,
			...this.loopMetrics(),
		};
	}

	/** RPC (debug): the determinism scenario, run inside this runtime. */
	scenario(seed: string, ticks: number): { host: string; seed: string; ticks: number; hash: string; noise: string; terrain: string; terrain2: string; villages: string; villages2: string; wild: string; flora: string } {
		const core = ServerCore.fromModule(serverWasm);
		const worldSeed = BigInt(seed);
		return {
			host: "workerd-durable-object", seed, ticks,
			hash: core.runScenario(worldSeed, ticks),
			noise: core.noiseFingerprint(worldSeed),
			terrain: core.terrainFingerprint(worldSeed),
			terrain2: core.terrain2Fingerprint(worldSeed),
			villages: core.villagesFingerprint(worldSeed),
			villages2: core.villages2Fingerprint(worldSeed),
			wild: core.wildFingerprint(worldSeed),
			flora: core.floraFingerprint(worldSeed),
		};
	}
}
