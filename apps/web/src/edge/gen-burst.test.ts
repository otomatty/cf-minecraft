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
	assert.equal(burst.durationMs, 500);
	assert.equal(burst.timerGap.samples, 11);
	assert.equal(burst.ticksSkipped, 0);
	// Growth up to t=550 (29 loaded, from 15); the growth at t=600 starts the next burst.
	assert.equal(burst.chunks, 14);
	assert.equal(tracker.observe(650, 50, 31, 0), null);
	const next = tracker.flush();
	assert.equal(next?.chunks, 2);
	assert.equal(next?.durationMs, 100);
	assert.equal(next?.timerGap.samples, 2);
});

test("BurstTracker keeps the callback after the last growth when the limit cuts a burst", () => {
	const tracker = new BurstTracker(0, 0, 1000, 500);
	assert.equal(tracker.observe(50, 50, 1, 0), null);
	assert.equal(tracker.observe(550, 500, 2, 0), null); // Past the limit, but the next callback is still due.
	const burst = tracker.observe(850, 300, 5, 4); // Ends the burst; its growth goes to the next one.
	assert.deepEqual(burst, {
		durationMs: 550,
		chunks: 2,
		timerGap: { samples: 3, meanMs: 283.33, p50Ms: 300, p99Ms: 300, maxMs: 500 },
		ticksSkipped: 4,
	});
	assert.equal(tracker.flush()?.chunks, 3);
});

test("BurstTracker closes a burst whose first callback gap reaches the limit", () => {
	const tracker = new BurstTracker(0, 0, 1000, 500);
	assert.equal(tracker.observe(600, 600, 2, 0), null);
	const burst = tracker.observe(650, 50, 5, 0); // Ends the burst; its growth goes to the next one.
	assert.equal(burst?.chunks, 2);
	assert.equal(burst?.durationMs, 600);
	assert.equal(burst?.timerGap.samples, 2);
	assert.equal(tracker.flush()?.chunks, 3);
});

test("BurstTracker flushes an unfinished burst once", () => {
	const tracker = new BurstTracker(0, 0);
	assert.equal(tracker.flush(), null);
	tracker.observe(50, 50, 3, 0);
	assert.deepEqual(tracker.flush()?.chunks, 3);
	assert.equal(tracker.flush(), null);
	assert.equal(tracker.observe(2000, 50, 3, 0), null);
});
