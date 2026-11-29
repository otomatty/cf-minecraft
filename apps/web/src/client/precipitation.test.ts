import assert from "node:assert/strict";
import { test } from "node:test";
import { PRECIPITATION_VERTEX_FLOATS, PRECIPITATION_VERTICES_PER_DROP, precipitationVertices, type Precipitation } from "./precipitation.ts";

const floatsPerDrop = PRECIPITATION_VERTEX_FLOATS * PRECIPITATION_VERTICES_PER_DROP;
const time = 0.25;

function column(kind: Precipitation, height: number | null, strength = 1, eyeX = -1.5) {
	return precipitationVertices({
		strength,
		kindAt: (x, z) => x === 0 && z === 0 ? kind : "none",
		rainHeight: () => height,
	}, [eyeX, 0, 0.5], [1, 0, 0], time, 1);
}

test("clear weather, none biomes, unloaded columns and high roofs produce no vertices", () => {
	assert.equal(column("rain", -64, 0).length, 0);
	assert.equal(column("none", -64).length, 0);
	assert.equal(column("snow", null).length, 0);
	assert.equal(column("rain", 13).length, 0);
});

test("rain and snow beyond the near fade generate six deterministic quads with their original opacity and size", () => {
	for (const [kind, width, height, opacity] of [["rain", 0.03, 0.6, 0.45], ["snow", 0.08, 0.08, 0.85]] as const) {
		const vertices = column(kind, -64);
		assert.deepEqual(vertices, column(kind, -64));
		assert.equal(vertices.length, 6 * floatsPerDrop);
		for (let drop = 0; drop < vertices.length; drop += floatsPerDrop) {
			const second = drop + PRECIPITATION_VERTEX_FLOATS;
			const third = second + PRECIPITATION_VERTEX_FLOATS;
			assert.ok(Math.abs(vertices[second] - vertices[drop] - width) < 1e-6);
			assert.ok(Math.abs(vertices[third + 1] - vertices[drop + 1] - height) < 1e-6);
			assert.equal(vertices[drop + 6], Math.fround(opacity));
		}
	}
});

test("rain and snow skip the camera column and fade linearly from 0.75 to 1.5 blocks", () => {
	for (const [kind, opacity] of [["rain", 0.45], ["snow", 0.85]] as const) {
		assert.equal(column(kind, -64, 1, 0.5).length, 0);

		const vertices = column(kind, -64, 1, -0.75);
		assert.equal(vertices.length, 6 * floatsPerDrop);
		for (let drop = 0; drop < vertices.length; drop += floatsPerDrop) {
			const centerX = (vertices[drop] + vertices[drop + PRECIPITATION_VERTEX_FLOATS]) / 2;
			const distance = Math.hypot(centerX, vertices[drop + 2]);
			assert.ok(distance > 0.75 && distance < 1.5);
			assert.ok(Math.abs(vertices[drop + 6] - opacity * (distance - 0.75) / 0.75) < 1e-6);
		}
	}
});

test("a roof clips the part of a drop that crosses its height", () => {
	const exposed = column("rain", -64);
	// Raise the clipping plane halfway through the first drop.
	const roof = (exposed[1] + exposed[2 * PRECIPITATION_VERTEX_FLOATS + 1]) / 2;
	const vertices = column("rain", roof);
	assert.ok(vertices.length >= floatsPerDrop);
	const ys = vertices.filter((_, i) => i % PRECIPITATION_VERTEX_FLOATS === 1);
	assert.equal(Math.min(...ys), Math.fround(roof));
	assert.ok(Math.max(...ys) <= 12);
});
