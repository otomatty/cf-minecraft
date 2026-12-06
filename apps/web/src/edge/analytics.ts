import type { GenerationBurst } from "./gen-burst.ts";
import type { WorldMetrics } from "./world-do.ts";

/** How chunks were generated when a point was written. */
export type GenerationMode = "external" | "sync" | "failed";

// Analytics Engine assigns blobN and doubleN by position. See docs/metrics.md.
// blob1 world, blob2 generation mode, blob3 point kind, blob4 deployed version.

export function worldDataPoint(world: string, metrics: WorldMetrics, version = ""): AnalyticsEngineDataPoint {
	const generation = metrics.generation;
	const doubles = [
		metrics.players,
		metrics.tps,
		metrics.ticksRun,
		metrics.ticksSkipped,
		metrics.timerGap.p50Ms,
		metrics.timerGap.p99Ms,
		metrics.timerGap.maxMs,
		metrics.loadedChunks,
		metrics.storedChunks,
		metrics.wasmMemoryBytes,
		generation?.inFlight ?? 0,
		generation?.queued ?? 0,
		generation?.requested ?? 0,
		generation?.delivered ?? 0,
		generation?.fallback ?? 0,
		generation?.latencyMean ?? 0,
		generation?.latencyMax ?? 0,
		metrics.generationIsolates.same,
		metrics.generationIsolates.other,
	];
	return { indexes: [world], blobs: [world, metrics.generationMode, "periodic", version], doubles };
}

export function burstDataPoint(
	world: string, players: number, burst: GenerationBurst, mode: GenerationMode, version = "",
): AnalyticsEngineDataPoint {
	const doubles = [
		players,
		burst.durationMs,
		burst.chunks,
		burst.timerGap.p50Ms,
		burst.timerGap.p99Ms,
		burst.timerGap.maxMs,
		burst.ticksSkipped,
	];
	return { indexes: [world], blobs: [world, mode, "burst", version], doubles };
}
