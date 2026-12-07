import assert from "node:assert/strict";
import test from "node:test";
import { applyMapData, decodeMapData } from "./map-item.ts";

const header = [0x26, 0x12, 0x34, 0xff, 0xff, 0xfe, 0xdc, 0x01, 0x23, 0x45, 0x67];

test("MapData decodes big-endian and signed coordinates from a packet view", () => {
	const data = Uint8Array.of(99, ...header, 126, 127, 2, 1, 7, 127, 99).subarray(1, -1);
	assert.deepEqual(decodeMapData(data), {
		number: 0x1234, ax: -292, az: 0x01234567, x0: 126, z0: 127, w: 2, h: 1,
		pixels: Uint8Array.of(7, 127),
	});
});

test("MapData rejects malformed headers, dimensions and payloads", () => {
	for (const data of [
		header, [0x24, ...header.slice(1), 0, 0, 1, 1, 1],
		[0x26, 0, 0, ...header.slice(3), 0, 0, 1, 1, 1],
		[...header, 0, 0, 0, 1], [...header, 0, 0, 1, 0],
		[...header, 127, 0, 2, 1, 1, 2], [...header, 0, 128, 1, 1, 1],
		[...header, 0, 0, 2, 1, 1], [...header, 0, 0, 1, 1, 1, 2],
	]) assert.equal(decodeMapData(Uint8Array.from(data)), undefined);
});

test("MapData applies row-major deltas only after a full map for the same number", () => {
	const maps = new Map();
	const delta = Uint8Array.of(...header, 126, 126, 2, 2, 4, 5, 6, 7);
	const full = new Uint8Array(15 + 128 * 128);
	full.set([...header, 0, 0, 128, 128]);

	applyMapData(maps, delta);
	assert.equal(maps.size, 0);
	applyMapData(maps, full);
	const original = maps.get(0x1234);
	assert.equal(original.pixels.length, 16384);
	const other = delta.slice();
	other[2]++;
	applyMapData(maps, other);
	assert.equal(maps.size, 1);
	assert.equal(maps.get(0x1234), original);

	applyMapData(maps, delta);
	const updated = maps.get(0x1234);
	assert.notEqual(updated, original);
	assert.deepEqual(updated.pixels.slice(-132, -128), Uint8Array.of(0, 0, 4, 5));
	assert.deepEqual(updated.pixels.slice(-4), Uint8Array.of(0, 0, 6, 7));

	full[6]++;
	full[15] = 123;
	applyMapData(maps, full);
	const replaced = maps.get(0x1234);
	assert.equal(replaced.ax, -291);
	assert.deepEqual(replaced.pixels.slice(-4), new Uint8Array(4));
	assert.equal(replaced.pixels[0], 123);
	full[15] = 0;
	assert.equal(replaced.pixels[0], 123);
});
