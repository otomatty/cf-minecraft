import assert from "node:assert/strict";
import { test } from "node:test";
import { cloudMesh, CLOUD_VERTEX_FLOATS, visibleCloudTiles } from "./cloud-mesh.ts";

const size = 4;
const color = [64, 128, 255, 26];
const faceStride = 6 * CLOUD_VERTEX_FLOATS;

function meshFor(texels: readonly (readonly [x: number, z: number, rgba?: readonly number[]])[]) {
	const rgba = new Uint8Array(size * size * 4);
	for (const [x, z, pixel = color] of texels) rgba.set(pixel, (z * size + x) * 4);
	return cloudMesh(rgba, size);
}

function facesOf(mesh: Float32Array) {
	assert.equal(mesh.length % faceStride, 0);
	return Array.from({ length: mesh.length / faceStride }, (_, face) =>
		Array.from({ length: 6 }, (_, vertex) => {
			const offset = face * faceStride + vertex * CLOUD_VERTEX_FLOATS;
			return [...mesh.subarray(offset, offset + CLOUD_VERTEX_FLOATS)];
		}));
}

test("an isolated texel has six faces with local coordinates, per-face shades and normalized RGBA", () => {
	const faces = facesOf(meshFor([[1, 2]]));
	const expected = new Map([
		["0:1", 0.9], ["0:2", 0.9], ["1:0", 0.7], ["1:1", 1.0], ["2:2", 0.8], ["2:3", 0.8],
	]);
	const normalized = color.map(channel => Math.fround(channel / 255));
	assert.equal(faces.length, expected.size);
	for (const face of faces) {
		const axis = [0, 1, 2].find(axis => face.every(v => v[axis] === face[0][axis]));
		assert.ok(axis !== undefined);
		const plane = `${axis}:${face[0][axis]}`;
		const shade = expected.get(plane);
		assert.ok(shade !== undefined);
		expected.delete(plane);
		for (const [x, y, z, brightness, ...rgba] of face) {
			assert.ok(Number.isInteger(x) && x >= 0 && x <= size);
			assert.ok(Number.isInteger(z) && z >= 0 && z <= size);
			assert.ok(y === 0 || y === 1);
			assert.equal(brightness, Math.fround(shade));
			assert.deepEqual(rgba, normalized);
		}
	}
});

test("adjacent texels of the same color share a top and bottom and omit their internal face", () => {
	const faces = facesOf(meshFor([[1, 2], [2, 2]]));
	assert.equal(faces.length, 8);
	const caps = faces.filter(face => face.every(v => v[1] === face[0][1]));
	assert.equal(caps.length, 2);
	for (const cap of caps) assert.deepEqual([...new Set(cap.map(v => v[0]))].sort(), [1, 3]);
	assert.equal(faces.filter(face => face.every(v => v[0] === 2)).length, 0);
});

test("adjacent texels of different RGBA keep separate caps and omit their internal face", () => {
	for (const other of [[32, 128, 255, 26], [64, 128, 255, 255]]) {
		const faces = facesOf(meshFor([[1, 2], [2, 2, other]]));
		assert.equal(faces.length, 10);
		const caps = faces.filter(face => face.every(v => v[1] === face[0][1]));
		assert.equal(caps.length, 4);
		assert.equal(caps.filter(face => face.every(v => v[4] === Math.fround(other[0] / 255)
			&& v[7] === Math.fround(other[3] / 255))).length, 2);
		assert.equal(faces.filter(face => face.every(v => v[0] === 2)).length, 0);
	}
});

test("neighbors wrap across both axes and omit side faces at the tile seams", () => {
	for (const [axis, texels] of [
		[0, [[0, 1], [size - 1, 1]]],
		[2, [[1, 0], [1, size - 1]]],
	] as const) {
		const faces = facesOf(meshFor(texels));
		assert.equal(faces.length, 10);
		assert.equal(faces.filter(face => face.every(v => v[axis] === 0 || v[axis] === size)).length, 0);
	}
});

test("an entirely transparent texture produces no vertices", () => {
	assert.equal(meshFor([]).length, 0);
	assert.equal(meshFor([[1, 2, [255, 255, 255, 25]]]).length, 0);
});

test("the fog circle overlaps four cloud tiles at a corner and one at the center", () => {
	assert.deepEqual(visibleCloudTiles(0, 0, 1024, 384), [0, 1, 3, 4]);
	assert.deepEqual(visibleCloudTiles(512, 512, 1024, 384), [4]);
});

test("cloud tiles are selected by circular distance with one block of margin", () => {
	assert.deepEqual(visibleCloudTiles(700, 700, 1024, 384), [4, 5, 7]);
	assert.deepEqual(visibleCloudTiles(639, 512, 1024, 384), [4, 5]);
	assert.deepEqual(visibleCloudTiles(638.5, 512, 1024, 384), [4]);
});

test("cloud tiles cover the fog circle at a negative origin with unique instance indices", () => {
	const originX = -300, originZ = 700, period = 1024, radius = 384;
	const ids = visibleCloudTiles(originX, originZ, period, radius);
	assert.ok(ids.every(id => Number.isInteger(id) && id >= 0 && id < 9));
	assert.equal(new Set(ids).size, ids.length);
	const corners = ids.map(id => [
		(Math.floor(originX / period) + id % 3 - 1) * period - originX,
		(Math.floor(originZ / period) + Math.floor(id / 3) - 1) * period - originZ,
	]);
	for (let z = -radius; z <= radius; z += 16) {
		for (let x = -radius; x <= radius; x += 16) {
			if (x * x + z * z > radius * radius) continue;
			assert.ok(corners.some(([minX, minZ]) =>
				minX <= x && x <= minX + period && minZ <= z && z <= minZ + period), `uncovered point (${x}, ${z})`);
		}
	}
});
