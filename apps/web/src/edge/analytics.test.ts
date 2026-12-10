import assert from "node:assert/strict";
import { test } from "node:test";
import { burstDataPoint, worldDataPoint } from "./analytics.ts";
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
	clock: { state: "frozen", samples: 1160, advanced: 0 },
	loadedChunks: 275,
	storedChunks: 404,
	wasmMemoryBytes: 16_777_216,
	generation: {
		requested: 87, delivered: 75, fallback: 4, inFlight: 8, queued: 12, latencyMean: 2, latencyMax: 10,
	},
	generationMode: "external",
	generationIsolates: { same: 70, other: 5 },
};

test("worldDataPoint preserves the Analytics Engine column order", () => {
	assert.deepEqual(worldDataPoint("lobby", metrics, "v1"), {
		indexes: ["lobby"],
		blobs: ["lobby", "external", "periodic", "v1"],
		doubles: [3, 19.5, 1170, 30, 50, 62, 130, 275, 404, 16_777_216, 8, 12, 87, 75, 4, 2, 10, 70, 5, 0],
	});
});

test("worldDataPoint records zero generation counts when offload is disabled", () => {
	const point = worldDataPoint("lobby", {
		...metrics, generation: null, generationMode: "sync", generationIsolates: { same: 0, other: 0 },
	});
	assert.deepEqual(point.blobs, ["lobby", "sync", "periodic", ""]);
	assert.deepEqual(point.doubles, [
		3, 19.5, 1170, 30, 50, 62, 130, 275, 404, 16_777_216, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
	]);
});

test("worldDataPoint encodes clock state as the last double", () => {
	const last = (state: WorldMetrics["clock"]["state"]) =>
		worldDataPoint("lobby", { ...metrics, clock: { state, samples: 1, advanced: state === "advancing" ? 1 : 0 } }).doubles?.at(-1);
	assert.equal(last("advancing"), 1);
	assert.equal(last("frozen"), 0);
	assert.equal(last("unknown"), -1);
});

test("burstDataPoint records one loading burst", () => {
	const burst = {
		durationMs: 4200, chunks: 169, ticksSkipped: 3,
		timerGap: { samples: 80, meanMs: 55, p50Ms: 50, p99Ms: 180, maxMs: 240 },
	};
	assert.deepEqual(burstDataPoint("lobby", 2, burst, "external", "v1", { isolates: { same: 160, other: 9 }, latencyMean: 25 }), {
		indexes: ["lobby"],
		blobs: ["lobby", "external", "burst", "v1"],
		doubles: [2, 4200, 169, 50, 180, 240, 3, 160, 9, 25],
	});
	assert.deepEqual(burstDataPoint("lobby", 2, burst, "sync").doubles.slice(7), [0, 0, 0]);
});
