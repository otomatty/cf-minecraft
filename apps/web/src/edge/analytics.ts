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
		// Clock during tick work: advancing 1, frozen 0, unknown -1 (issue #25).
		metrics.clock.state === "advancing" ? 1 : metrics.clock.state === "frozen" ? 0 : -1,
	];
	return { indexes: [world], blobs: [world, metrics.generationMode, "periodic", version], doubles };
}

/** External generation counters at the end of a burst. Cumulative since the world's core started. */
export interface BurstGeneration {
	isolates: { same: number; other: number };
	latencyMean: number;
}

export function burstDataPoint(
	world: string, players: number, burst: GenerationBurst, mode: GenerationMode, version = "",
	generation: BurstGeneration = { isolates: { same: 0, other: 0 }, latencyMean: 0 },
): AnalyticsEngineDataPoint {
	const doubles = [
		players,
		burst.durationMs,
		burst.chunks,
		burst.timerGap.p50Ms,
		burst.timerGap.p99Ms,
		burst.timerGap.maxMs,
		burst.ticksSkipped,
		// Also here, because a short probe can leave before the first periodic point.
		generation.isolates.same,
		generation.isolates.other,
		generation.latencyMean,
	];
	return { indexes: [world], blobs: [world, mode, "burst", version], doubles };
}
