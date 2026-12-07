import assert from "node:assert/strict";
import { test } from "node:test";
import { BurstTracker } from "./gen-burst.ts";

test("BurstTracker reports nothing while the loaded count is flat", () => {
	const tracker = new BurstTracker(10, 0);
	for (let t = 50; t <= 5000; t += 50) assert.equal(tracker.observe(t, 50, 10, 0), null);
});

test("BurstTracker reports a burst after a quiet second", () => {
	const tracker = new BurstTracker(0, 0);
	assert.equal(tracker.observe(50, 50, 0, 0), null);
	assert.equal(tracker.observe(100, 50, 4, 0), null);
	assert.equal(tracker.observe(400, 300, 9, 2), null); // A slow callback that dropped two ticks.
	assert.equal(tracker.observe(700, 300, 9, 5), null); // The callback after the last growth is kept.
	let burst = null;
	for (let t = 750; !burst; t += 50) {
		burst = tracker.observe(t, 50, 9, 5);
		assert.ok(t <= 1400);
	}
	assert.deepEqual(burst, {
		durationMs: 350,
		chunks: 9,
		timerGap: { samples: 3, meanMs: 216.67, p50Ms: 300, p99Ms: 300, maxMs: 300 },
		ticksSkipped: 5,
	});
	assert.equal(tracker.observe(2000, 50, 9, 5), null, "a new burst needs new growth");
});

test("BurstTracker ignores unloads and splits bursts longer than the limit", () => {
	const tracker = new BurstTracker(20, 0, 1000, 500);
	assert.equal(tracker.observe(50, 50, 15, 0), null);
	assert.equal(tracker.observe(100, 50, 18, 0), null);
	let burst = null;
	for (let t = 150; !burst; t += 50) burst = tracker.observe(t, 50, 18 + t / 50, 0);
	// The burst passes 500 ms at t=550 and closes on the next callback.
	assert.equal(burst.durationMs, 550);
	assert.equal(burst.timerGap.samples, 11);
	assert.equal(burst.ticksSkipped, 0);
});

test("BurstTracker flushes an unfinished burst once", () => {
	const tracker = new BurstTracker(0, 0);
	assert.equal(tracker.flush(), null);
	tracker.observe(50, 50, 3, 0);
	assert.deepEqual(tracker.flush()?.chunks, 3);
	assert.equal(tracker.flush(), null);
	assert.equal(tracker.observe(2000, 50, 3, 0), null);
});
