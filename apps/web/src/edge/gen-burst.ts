import { type GapSummary, summarize } from "../shared/tick-pacer.ts";

/** One stretch of chunk loading, measured from the tick loop (issue #76). */
export interface GenerationBurst {
	/** From the timer callback before the first growth to the last growth, in ms. */
	durationMs: number;
	/** Chunks added to the loaded set during the burst. */
	chunks: number;
	/** Timer callback gaps during the burst, including the callback after the last growth. */
	timerGap: GapSummary;
	/** Ticks dropped during the burst, including the callback after the last growth. */
	ticksSkipped: number;
}

interface Active {
	startedAt: number;
	lastGrowthAt: number;
	chunks: number;
	gaps: number[];
	/** Number of gaps to keep: through the callback after the last growth. */
	keep: number;
	skippedAtStart: number;
	/** Past `maxMs`: growth no longer extends the kept callbacks, so the burst closes. */
	closing: boolean;
	/** Skipped ticks through the kept callbacks. */
	skippedAtEnd: number;
}

/**
 * Detects loading bursts from the loaded chunk count, so synchronous and
 * external generation are measured the same way. A burst starts when the
 * count grows and ends after `quietMs` without growth, or after `maxMs`.
 * Chunks read back from storage also count; measure on new worlds.
 */
export class BurstTracker {
	private loaded: number;
	private skipped: number;
	private active: Active | null = null;
	private readonly quietMs: number;
	private readonly maxMs: number;

	constructor(loaded: number, skipped: number, quietMs = 1_000, maxMs = 60_000) {
		this.loaded = loaded;
		this.skipped = skipped;
		this.quietMs = quietMs;
		this.maxMs = maxMs;
	}

	/** Call once per timer callback, after its ticks ran. Returns a burst when one ends. */
	observe(now: number, gapMs: number, loaded: number, skipped: number): GenerationBurst | null {
		const grew = Math.max(0, loaded - this.loaded);
		this.loaded = loaded;
		const before = this.skipped;
		this.skipped = skipped;
		let burst = this.active;
		if (!burst) {
			if (grew === 0) return null;
			burst = this.active = {
				startedAt: now - gapMs, lastGrowthAt: now, chunks: 0, gaps: [], keep: 0,
				skippedAtStart: before, skippedAtEnd: skipped, closing: false,
			};
		}
		burst.gaps.push(gapMs);
		if (grew > 0) {
			burst.chunks += grew;
			burst.lastGrowthAt = now;
			if (!burst.closing) burst.keep = burst.gaps.length + 1;
		}
		if (burst.gaps.length <= burst.keep) burst.skippedAtEnd = skipped;
		if (now - burst.startedAt >= this.maxMs) burst.closing = true;
		const quiet = now - burst.lastGrowthAt >= this.quietMs;
		// A long burst still waits for the callback after its last kept growth.
		if (!quiet && !(burst.closing && burst.gaps.length >= burst.keep)) return null;
		return this.finish(burst);
	}

	/** Ends the current burst early, e.g. when the tick loop stops. */
	flush(): GenerationBurst | null {
		return this.active ? this.finish(this.active) : null;
	}

	private finish(burst: Active): GenerationBurst {
		this.active = null;
		return {
			durationMs: burst.lastGrowthAt - burst.startedAt,
			chunks: burst.chunks,
			timerGap: summarize(burst.gaps.slice(0, burst.keep)),
			ticksSkipped: burst.skippedAtEnd - burst.skippedAtStart,
		};
	}
}
