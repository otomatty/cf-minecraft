import assert from "node:assert/strict";
import { test } from "node:test";
import { worldDataPoint } from "./analytics.ts";
import type { WorldMetrics } from "./world-do.ts";

const metrics: WorldMetrics = {
	ticking: true,
	seed: "2026",
	gameTime: 1200,
	players: 3,
	tps: 19.5,
	ticksRun: 1170,
	ticksSkipped: 30,
	timerGap: { samples: 1160, meanMs: 51.72, p50Ms: 50, p99Ms: 62, maxMs: 130 },
	loadedChunks: 275,
	storedChunks: 404,
	wasmMemoryBytes: 16_777_216,
	generation: {
		requested: 87, delivered: 75, fallback: 4, inFlight: 8, queued: 12, latencyMean: 2, latencyMax: 10,
	},
};

test("worldDataPoint preserves the Analytics Engine column order", () => {
	assert.deepEqual(worldDataPoint("lobby", metrics), {
		indexes: ["lobby"],
		blobs: ["lobby"],
		doubles: [3, 19.5, 1170, 30, 50, 62, 130, 275, 404, 16_777_216, 8, 12],
	});
});

test("worldDataPoint records zero generation counts when offload is disabled", () => {
	assert.deepEqual(worldDataPoint("lobby", { ...metrics, generation: null }).doubles, [
		3, 19.5, 1170, 30, 50, 62, 130, 275, 404, 16_777_216, 0, 0,
	]);
});
