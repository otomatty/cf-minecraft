import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { CorruptRegionError, RegionCodec } from "../shared/region-codec.ts";
import { decodeArchive } from "../shared/world-archive.ts";
import {
	archiveKey, backupId, backupPrefix, backupTime, listBackups, PartWriter, playersKey, pruneBackups,
	writeWorldArchive, type StoredChunk,
} from "./backup.ts";

const wasm = new WebAssembly.Module(readFileSync(new URL("../wasm/server.wasm", import.meta.url)));
const prefix = backupPrefix("lobby", "instance");

function memoryBucket() {
	const objects = new Map<string, { data: Uint8Array; customMetadata?: Record<string, string> }>();
	const partSizes: number[] = [];
	const bucket = {
		async put(key: string, data: Uint8Array, options?: R2PutOptions) {
			objects.set(key, { data: data.slice(), customMetadata: options?.customMetadata });
		},
		async get(key: string) {
			const object = objects.get(key);
			return object ? new Response(object.data).body : null;
		},
		async createMultipartUpload(key: string, options?: R2MultipartOptions) {
			const parts = new Map<number, Uint8Array>();
			return {
				async uploadPart(partNumber: number, data: Uint8Array) {
					partSizes.push(data.length);
					parts.set(partNumber, data.slice());
					return { partNumber, etag: String(partNumber) };
				},
				async complete(uploaded: R2UploadedPart[]) {
					await bucket.put(key, Buffer.concat(uploaded.map(({ partNumber }) => parts.get(partNumber)!)), options);
				},
				async abort() { parts.clear(); },
			};
		},
		async list({ prefix = "", cursor }: R2ListOptions) {
			const keys = [...objects.keys()].sort().filter(key => key.startsWith(prefix) && (cursor === undefined || key > cursor));
			const page = keys.slice(0, 5);
			return {
				objects: page.map(key => {
					const { data, customMetadata } = objects.get(key)!;
					return { key, size: data.length, customMetadata };
				}),
				truncated: keys.length > page.length,
				cursor: page.at(-1),
			};
		},
		async delete(keys: string | string[]) {
			for (const key of [keys].flat()) objects.delete(key);
		},
	};
	return { bucket, partSizes };
}

function regionPayloads(codec: RegionCodec, file: Uint8Array) {
	const input = new Uint8Array(8 + 49152);
	const view = new DataView(input.buffer);
	view.setUint32(0, file.length, true);
	input.set(file.subarray(0, 49152), 8);
	const indices = new Uint32Array(codec.call(0, input).buffer);
	return new Map(Array.from(indices, index => {
		view.setUint32(4, index, true);
		const range = new Uint32Array(codec.call(1, input).buffer);
		const [offset, length] = range;
		return [index, file.subarray(offset, offset + length)] as const;
	}));
}

test("streams saved and legacy chunks without decoding and skips malformed or unknown rows", async t => {
	const codec = new RegionCodec(new WebAssembly.Instance(wasm, {}));
	const first = Uint8Array.of(1, 2, 3);
	const second = Uint8Array.of(4, 5, 6);
	const third = Uint8Array.of(7, 8, 9);
	const badCrc = codec.call(4, third);
	badCrc[5] ^= 1;
	const rows: StoredChunk[] = [
		{ cx: -1, cz: -33, data: codec.call(4, first), format: 1 },
		{ cx: -32, cz: -63, data: second, format: 0 },
		{ cx: 32, cz: 1, data: codec.call(4, third), format: 1 },
		{ cx: 33, cz: 1, data: badCrc, format: 1 },
		{ cx: 34, cz: 1, data: Uint8Array.of(1), format: 1 },
		{ cx: 35, cz: 1, data: codec.call(4, third), format: 2 },
	];
	const calls = t.mock.method(codec, "call");
	const { bucket } = memoryBucket();
	const key = archiveKey(prefix, backupId(0));
	const upload = await bucket.createMultipartUpload(key);
	const writer = new PartWriter(upload, 8192);
	const meta = new TextEncoder().encode(JSON.stringify({ seed: "42", generator: 1, gameMode: "survival", gameTime: "80", dayTime: "66" }));
	let pauses = 0;
	const { size, skipped } = await writeWorldArchive({
		meta, chunks: rows.map(({ cx, cz }) => [cx, cz]), codec,
		readRegion: (rx, rz) => rows.filter(({ cx, cz }) => Math.floor(cx / 32) === rx && Math.floor(cz / 32) === rz),
		maps: [],
		readMap: () => assert.fail("unexpected map read"),
		write: bytes => writer.write(bytes),
		pause: async () => { pauses++; },
	});
	assert.ok(calls.mock.calls.every(({ arguments: [op] }) => op !== 3));
	calls.mock.restore();
	await upload.complete(await writer.finish());
	const bytes = new Uint8Array(await new Response(await bucket.get(key)).arrayBuffer());
	assert.equal(size, bytes.length);
	assert.equal(pauses, 2);
	assert.deepEqual(skipped.sort(([a], [b]) => a - b), [[34, 1], [35, 1]]);
	const entries = decodeArchive(bytes);
	assert.deepEqual(entries.map(({ name }) => name), ["meta.json", "r.-1.-2", "r.1.0"]);
	assert.deepEqual(entries[0].data, meta);
	const west = regionPayloads(codec, entries[1].data);
	assert.deepEqual([...west.keys()], [32, 1023]);
	assert.deepEqual(codec.call(3, west.get(32)!), second);
	assert.deepEqual(codec.call(3, west.get(1023)!), first);
	const east = regionPayloads(codec, entries[2].data);
	assert.deepEqual([...east.keys()], [32, 33]);
	assert.deepEqual(codec.call(3, east.get(32)!), third);
	assert.deepEqual(east.get(33)!.subarray(0, badCrc.length), badCrc);
	assert.throws(() => codec.call(3, east.get(33)!), CorruptRegionError);
});

test("multipart parts are equal sized before the final part, with no trailing empty part", async () => {
	for (const tail of [0, 1]) {
		const { bucket, partSizes } = memoryBucket();
		const upload = await bucket.createMultipartUpload("archive");
		const writer = new PartWriter(upload, 4);
		const bytes = Uint8Array.from({ length: 8 + tail }, (_, i) => i);
		await writer.write(bytes.subarray(0, 3));
		await writer.write(bytes.subarray(3));
		await upload.complete(await writer.finish());
		assert.deepEqual(partSizes, tail ? [4, 4, 1] : [4, 4]);
		assert.deepEqual(new Uint8Array(await new Response(await bucket.get("archive")).arrayBuffer()), bytes);
	}
});

test("backup ids round trip and reject invalid or noncanonical times", () => {
	const time = Date.parse("2026-11-29T04:15:23.123Z");
	assert.equal(backupId(time), "20261129T041523123Z");
	for (const value of [time, 0, Date.parse("0099-01-01T00:00:00.000Z")]) {
		assert.equal(backupTime(backupId(value)), value);
	}
	for (const id of ["", "../archive", "20261129T041523123Z\n", "20260229T041523123Z", "20261129T241500000Z", "20261129T046023123Z", "20261329T041523123Z"]) {
		assert.ok(Number.isNaN(backupTime(id)), id);
	}
});

test("lists newest first and prunes older pairs and orphaned players across pages", async () => {
	const { bucket } = memoryBucket();
	const start = Date.parse("2026-11-29T04:15:00.000Z");
	const backups = [];
	for (let i = 0; i < 12; i++) {
		const createdAt = start + i * 60_000;
		const id = backupId(createdAt);
		await bucket.put(archiveKey(prefix, id), new Uint8Array(i + 1), { customMetadata: { chunks: String(i) } });
		await bucket.put(playersKey(prefix, id), Uint8Array.of(i));
		backups.unshift({ id, createdAt, size: i + 1, chunks: i });
	}
	const orphan = playersKey(prefix, backupId(start + 12 * 60_000));
	const other = archiveKey(backupPrefix("lobby", "other-instance"), backups[0].id);
	await bucket.put(orphan, new Uint8Array());
	await bucket.put(other, new Uint8Array());
	assert.deepEqual(await listBackups(bucket, prefix), backups);
	assert.equal(await pruneBackups(bucket, prefix), 5);
	assert.deepEqual(await listBackups(bucket, prefix), backups.slice(0, 10));
	assert.equal(await bucket.get(orphan), null);
	for (const { id } of backups.slice(10)) assert.equal(await bucket.get(playersKey(prefix, id)), null);
	for (const { id } of backups.slice(0, 10)) assert.ok(await bucket.get(playersKey(prefix, id)));
	assert.ok(await bucket.get(other));
});
