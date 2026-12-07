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
	/** Past `maxMs`: the next callback ends the burst, and its growth starts a new one. */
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
		const burst = this.active;
		if (!burst) {
			if (grew > 0) this.start(now, gapMs, grew, before, skipped);
			return null;
		}
		burst.gaps.push(gapMs);
		if (burst.closing) {
			// The callback after the last growth before `maxMs` ends the burst.
			// Growth seen here belongs to the next burst.
			burst.skippedAtEnd = skipped;
			const done = this.finish(burst);
			if (grew > 0) this.start(now, gapMs, grew, before, skipped);
			return done;
		}
		if (grew > 0) {
			burst.chunks += grew;
			burst.lastGrowthAt = now;
			burst.keep = burst.gaps.length + 1;
		}
		if (burst.gaps.length <= burst.keep) burst.skippedAtEnd = skipped;
		if (now - burst.startedAt >= this.maxMs) {
			// Still wait for the callback after the last growth, if it has not come yet.
			if (burst.gaps.length < burst.keep) burst.closing = true;
			else return this.finish(burst);
		}
		return now - burst.lastGrowthAt >= this.quietMs ? this.finish(burst) : null;
	}

	private start(now: number, gapMs: number, grew: number, skippedBefore: number, skipped: number): void {
		this.active = {
			startedAt: now - gapMs, lastGrowthAt: now, chunks: grew, gaps: [gapMs], keep: 2,
			// A first callback gap of `maxMs` or more already reaches the limit.
			skippedAtStart: skippedBefore, skippedAtEnd: skipped, closing: gapMs >= this.maxMs,
		};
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
