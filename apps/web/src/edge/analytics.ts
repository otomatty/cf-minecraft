import type { WorldMetrics } from "./world-do.ts";

export function worldDataPoint(world: string, metrics: WorldMetrics): AnalyticsEngineDataPoint {
	// Analytics Engine assigns double1 through double12 by position. See docs/metrics.md.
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
		metrics.generation?.inFlight ?? 0,
		metrics.generation?.queued ?? 0,
	];
	return { indexes: [world], blobs: [world], doubles };
}
