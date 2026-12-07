// World backups in R2.
//
// A backup is two objects under worlds/<world>/<instance>/:
//   <id>.mcworld       the archive that single player imports: meta.json, region files, and maps
//   <id>.players.json  every player's saved position and inventory
// <instance> is a random id kept in the world's own storage. A world that is
// deleted and created again under the same name starts with a new one, so it
// never sees the backups of the world before it.

import { CorruptRegionError, type RegionCodec } from "../shared/region-codec.ts";
import { archiveHeader, entryHeader, MAX_ARCHIVE_BYTES } from "../shared/world-archive.ts";

/** R2 wants every part of a multipart upload but the last to be the same size, 5 MiB or more. */
export const BACKUP_PART_BYTES = 8 * 1024 * 1024;
// Packing an 8 MiB region uses about 40 MiB: two JS inputs, the WASM input and
// output, and the JS output copy. Measured terrain averages about 1.3 KiB per
// chunk (about 1.4 MiB for 1024 chunks).
export const BACKUP_REGION_MAX_BYTES = 8 * 1024 * 1024;
/** Older backups are deleted when a new one succeeds. */
export const MAX_BACKUPS_PER_WORLD = 10;
/** One backup per world in this time, whoever asks. */
export const BACKUP_MIN_INTERVAL_MS = 60_000;

const ARCHIVE_SUFFIX = ".mcworld";
const PLAYERS_SUFFIX = ".players.json";

export interface BackupInfo {
	id: string;
	/** Milliseconds since the epoch; the same instant the id spells. */
	createdAt: number;
	/** Bytes of the .mcworld object. */
	size: number;
	/** Stored chunks when the backup started. */
	chunks: number;
}

export type BackupFailure = "unavailable" | "gone" | "busy" | "too-soon" | "empty" | "save-failed" | "too-large" | "failed";
export type BackupOutcome = { ok: true; backup: BackupInfo } | { ok: false; reason: BackupFailure };

/** 2026-11-29T04:15:23.123Z becomes 20261129T041523123Z. Ids sort by time. */
export function backupId(time: number): string {
	return new Date(time).toISOString().replace(/[-:.]/g, "");
}

/** The time an id spells, or NaN when it is not an id `backupId` writes. */
export function backupTime(id: string): number {
	const match = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})(\d{3})Z$/.exec(id);
	if (!match) return NaN;
	const [, year, month, day, hour, minute, second, ms] = match;
	const time = Date.parse(`${year}-${month}-${day}T${hour}:${minute}:${second}.${ms}Z`);
	// Date.parse accepts some rollover dates, which do not have canonical ids.
	return Number.isFinite(time) && backupId(time) === id ? time : NaN;
}

export function backupPrefix(world: string, instance: string): string {
	return `worlds/${world}/${instance}/`;
}

export const archiveKey = (prefix: string, id: string) => `${prefix}${id}${ARCHIVE_SUFFIX}`;
export const playersKey = (prefix: string, id: string) => `${prefix}${id}${PLAYERS_SUFFIX}`;

export interface SavedPlayer {
	user: string;
	x: number;
	y: number;
	z: number;
	savedAt: number;
	inventory: Uint8Array | null;
}

/** JSON, so that a backup can be read without this code. Inventories are base64. */
export function encodePlayers(players: readonly SavedPlayer[]): Uint8Array {
	return new TextEncoder().encode(JSON.stringify({
		version: 1,
		players: players.map(({ inventory, ...player }) => {
			let bytes = "";
			if (inventory) for (const byte of inventory) bytes += String.fromCharCode(byte);
			return { ...player, inventory: inventory === null ? null : btoa(bytes) };
		}),
	}));
}

/** Collects written bytes into parts of one size and uploads each as it fills. */
export class PartWriter {
	private readonly upload: R2MultipartUpload;
	private readonly buffer: Uint8Array<ArrayBuffer>;
	private used = 0;
	private readonly parts: R2UploadedPart[] = [];

	constructor(upload: R2MultipartUpload, partBytes = BACKUP_PART_BYTES) {
		this.upload = upload;
		this.buffer = new Uint8Array(partBytes);
	}

	async write(bytes: Uint8Array): Promise<void> {
		for (let at = 0; at < bytes.length;) {
			const length = Math.min(bytes.length - at, this.buffer.length - this.used);
			this.buffer.set(bytes.subarray(at, at + length), this.used);
			this.used += length;
			at += length;
			if (this.used === this.buffer.length) await this.flush();
		}
	}

	/** Uploads what is left and returns the parts for `complete`. */
	async finish(): Promise<R2UploadedPart[]> {
		if (this.used > 0) await this.flush();
		return this.parts;
	}

	private async flush(): Promise<void> {
		// The buffer is reused, and nothing is written into it until this upload has finished.
		this.parts.push(await this.upload.uploadPart(this.parts.length + 1, this.buffer.subarray(0, this.used)));
		this.used = 0;
	}
}

export interface StoredChunk {
	cx: number;
	cz: number;
	data: Uint8Array;
	/** 0: the bare chunk, from before compression. 1: the region payload. */
	format: number;
}

export class BackupTooLargeError extends Error {
	constructor() {
		super("The world does not fit in one archive");
		this.name = "BackupTooLargeError";
	}
}

const regionOf = (c: number) => Math.floor(c / 32);
const slotOf = (cx: number, cz: number) => ((cz % 32 + 32) % 32) * 32 + (cx % 32 + 32) % 32;

/** Input of RegionCodec operation 5: index u32, length u32 and payload for each chunk. */
function packInput(payloads: readonly { index: number; data: Uint8Array }[]): Uint8Array {
	const bytes = new Uint8Array(payloads.reduce((n, { data }) => n + 8 + data.length, 0));
	const view = new DataView(bytes.buffer);
	let at = 0;
	for (const { index, data } of payloads) {
		view.setUint32(at, index, true);
		view.setUint32(at + 4, data.length, true);
		bytes.set(data, at + 8);
		at += 8 + data.length;
	}
	return bytes;
}

/**
 * Copy compressed payloads as stored. Operation 5 checks their framing.
 * Content and CRC checks happen when a reader decompresses a chunk.
 */
export function packRegion(codec: RegionCodec, rows: readonly StoredChunk[]): { file: Uint8Array; skipped: [number, number][] } {
	const skipped: [number, number][] = [];
	const payloads: { cx: number; cz: number; index: number; data: Uint8Array }[] = [];
	for (const { cx, cz, data, format } of rows) {
		if (format !== 0 && format !== 1) {
			skipped.push([cx, cz]);
			continue;
		}
		try {
			payloads.push({ cx, cz, index: slotOf(cx, cz), data: format === 1 ? data : codec.call(4, data) });
		} catch (error) {
			if (!(error instanceof CorruptRegionError)) throw error;
			skipped.push([cx, cz]);
		}
	}
	// Release legacy and skipped blobs before allocating the packed input.
	rows = [];
	try {
		return { file: codec.call(5, packInput(payloads)), skipped };
	} catch (error) {
		if (!(error instanceof CorruptRegionError)) throw error;
	}
	const intact = payloads.filter(payload => {
		try {
			codec.call(5, packInput([payload]));
			return true;
		} catch (error) {
			if (!(error instanceof CorruptRegionError)) throw error;
			skipped.push([payload.cx, payload.cz]);
			return false;
		}
	});
	return { file: codec.call(5, packInput(intact)), skipped };
}

export interface ArchiveSource {
	/** The bytes of meta.json. */
	meta: Uint8Array;
	/** Coordinates of every stored chunk. */
	chunks: readonly (readonly [number, number])[];
	/** The stored rows of one region, read in one synchronous step. */
	readRegion(rx: number, rz: number): StoredChunk[];
	/** Map numbers in ascending order. */
	maps: readonly number[];
	readMap(number: number): Uint8Array;
	codec: RegionCodec;
	write(bytes: Uint8Array): Promise<void>;
	/** Awaited after each region, so the caller can let other work run. */
	pause(): Promise<void>;
}

/** Streams a .mcworld archive with metadata, regions, and maps. */
export async function writeWorldArchive(source: ArchiveSource): Promise<{ size: number; skipped: [number, number][] }> {
	const regions = new Map<string, [number, number]>();
	for (const [cx, cz] of source.chunks) {
		const rx = regionOf(cx), rz = regionOf(cz);
		regions.set(`${rx},${rz}`, [rx, rz]);
	}
	let size = 0;
	const write = async (bytes: Uint8Array) => {
		size += bytes.length;
		// Single player refuses a larger file, so there is no point in storing one.
		if (size > MAX_ARCHIVE_BYTES) throw new BackupTooLargeError();
		await source.write(bytes);
	};
	const entry = async (name: string, data: Uint8Array) => {
		await write(entryHeader(name, data));
		await write(data);
	};
	let header: Uint8Array;
	try {
		header = archiveHeader(1 + regions.size + source.maps.length);
	} catch {
		throw new BackupTooLargeError();
	}
	await write(header);
	await entry("meta.json", source.meta);
	const skipped: [number, number][] = [];
	for (const [rx, rz] of [...regions.values()].sort((a, b) => a[0] - b[0] || a[1] - b[1])) {
		const region = packRegion(source.codec, source.readRegion(rx, rz));
		skipped.push(...region.skipped);
		await entry(`r.${rx}.${rz}`, region.file);
		await source.pause();
	}
	for (const number of source.maps) {
		await entry(`map.${number}.dat`, source.readMap(number));
	}
	return { size, skipped };
}

/** Backups under a prefix, newest first. */
export async function listBackups(bucket: R2Bucket, prefix: string): Promise<BackupInfo[]> {
	const backups: BackupInfo[] = [];
	let cursor: string | undefined;
	do {
		const page = await bucket.list({ prefix, cursor, include: ["customMetadata"] });
		for (const object of page.objects) {
			const name = object.key.slice(prefix.length);
			if (!name.endsWith(ARCHIVE_SUFFIX)) continue;
			const id = name.slice(0, -ARCHIVE_SUFFIX.length);
			const createdAt = backupTime(id);
			if (Number.isNaN(createdAt)) continue;
			const chunks = Number(object.customMetadata?.chunks);
			backups.push({ id, createdAt, size: object.size, chunks: Number.isSafeInteger(chunks) && chunks >= 0 ? chunks : 0 });
		}
		cursor = page.truncated ? page.cursor : undefined;
	} while (cursor !== undefined);
	return backups.sort((a, b) => b.createdAt - a.createdAt);
}

/**
 * Keeps the newest `keep` backups and deletes every other object under the
 * prefix, including a players file whose archive was never completed.
 * Call it only while no backup of this world is being written.
 */
export async function pruneBackups(bucket: R2Bucket, prefix: string, keep = MAX_BACKUPS_PER_WORLD): Promise<number> {
	const kept = new Set((await listBackups(bucket, prefix)).slice(0, keep).map(backup => backup.id));
	const stale: string[] = [];
	let cursor: string | undefined;
	do {
		const page = await bucket.list({ prefix, cursor });
		for (const { key } of page.objects) {
			const name = key.slice(prefix.length);
			if (!kept.has(name.slice(0, name.indexOf(".")))) stale.push(key);
		}
		cursor = page.truncated ? page.cursor : undefined;
	} while (cursor !== undefined);
	// R2 deletes at most 1000 keys in one call.
	for (let at = 0; at < stale.length; at += 1000) await bucket.delete(stale.slice(at, at + 1000));
	return stale.length;
}
