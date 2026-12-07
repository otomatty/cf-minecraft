import assert from "node:assert/strict";
import { test } from "node:test";
import { stepSelect } from "./gamepad-nav.ts";
import {
	choosePad, defaultGamepadSettings, lookDelta, NavRepeat, PAD, PAD_ACTION_LABELS, PAD_ACTIONS, padButtonLabel,
	PadButtons, pickNeighbor, radialDeadzone, snapshotPad, stickDirection, stickToMove, triggerPressed, validGamepadSettings,
	type PadLike,
} from "./gamepad.ts";

test("standard buttons, action bindings and display labels", () => {
	assert.deepEqual(PAD, { A: 0, B: 1, X: 2, Y: 3, LB: 4, RB: 5, LT: 6, RT: 7, BACK: 8, START: 9, L3: 10, R3: 11, UP: 12, DOWN: 13, LEFT: 14, RIGHT: 15 });
	assert.deepEqual(PAD_ACTIONS, {
		jump: [0], sneak: [1], pick: [2], inventory: [3], hotbarPrev: [4, 14], hotbarNext: [5, 15],
		use: [6], attack: [7], view: [8], menu: [9], sprint: [10], chat: [12], drop: [13],
	});
	assert.deepEqual(Object.keys(PAD_ACTION_LABELS), Object.keys(PAD_ACTIONS));
	assert.equal(PAD_ACTION_LABELS.view, "視点の切り替え");
	assert.deepEqual(Object.values(PAD).map(padButtonLabel), [
		"A", "B", "X", "Y", "LB", "RB", "LT", "RT", "View", "Menu",
		"L スティック押し込み", "R スティック押し込み", "十字 ↑", "十字 ↓", "十字 ←", "十字 →",
	]);
	assert.equal(padButtonLabel(16), "ボタン 16");
});

test("gamepad settings validate inclusive ranges, types and defaults", () => {
	const settings = defaultGamepadSettings();
	assert.deepEqual(settings, { lookSpeed: 100, invertY: false, deadzone: 15 });
	assert.equal(validGamepadSettings(settings), true);
	assert.equal(validGamepadSettings({ lookSpeed: 25, invertY: true, deadzone: 5 }), true);
	assert.equal(validGamepadSettings({ lookSpeed: 300, invertY: false, deadzone: 40 }), true);
	for (const value of [null, undefined, {}, { ...settings, invertY: 0 }, { ...settings, lookSpeed: "100" },
		{ ...settings, lookSpeed: 24 }, { ...settings, lookSpeed: 301 }, { ...settings, lookSpeed: NaN },
		{ ...settings, deadzone: 4 }, { ...settings, deadzone: 41 }, { ...settings, deadzone: Infinity }]) {
		assert.equal(validGamepadSettings(value), false);
	}
	settings.lookSpeed = 200;
	assert.equal(defaultGamepadSettings().lookSpeed, 100);
});

test("radial deadzone remaps lengths and clamps invalid axes and diagonal tilt", () => {
	assert.deepEqual(radialDeadzone(0.149, 0, 15), [0, 0]);
	assert.deepEqual(radialDeadzone(0.12, 0.09, 15), [0, 0]);
	assert.ok(radialDeadzone(0.151, 0, 15)[0] > 0);
	assert.deepEqual(radialDeadzone(0.625, 0, 25), [0.5, 0]);
	assert.deepEqual(radialDeadzone(NaN, -2, 15), [0, -1]);
	assert.deepEqual(radialDeadzone(Infinity, NaN, 15), [1, 0]);
	const [x, y] = radialDeadzone(2, -2, 15);
	assert.ok(Math.abs(x - Math.SQRT1_2) < 1e-12);
	assert.equal(y, -x);
	assert.ok(Math.hypot(x, y) <= 1);
});

test("left stick maps up and right to positive movement and avoids negative zero", () => {
	assert.deepEqual(stickToMove(0, -1, 15), { forward: 1, strafe: 0 });
	assert.deepEqual(stickToMove(1, 0, 15), { forward: 0, strafe: 1 });
	assert.deepEqual(stickToMove(-0, 0.1, 15), { forward: 0, strafe: 0 });
	const { forward, strafe } = stickToMove(-1, 1, 15);
	assert.ok(forward < 0 && strafe < 0);
	assert.ok(Math.hypot(forward, strafe) <= 1);
});

test("right stick uses quadratic speed and clamps time", () => {
	const settings = defaultGamepadSettings();
	assert.deepEqual(lookDelta(1, 0, 0.05, settings), { yaw: 9, pitch: 0 });
	assert.deepEqual(lookDelta(0, 1, 0.1, settings), { yaw: 0, pitch: 18 });
	assert.deepEqual(lookDelta(0, 1, 0.1, { ...settings, invertY: true }), { yaw: 0, pitch: -18 });
	assert.deepEqual(lookDelta(0, -1, 0.1, settings), { yaw: 0, pitch: -18 });
	assert.deepEqual(lookDelta(0.625, 0, 0.1, { ...settings, deadzone: 25 }), { yaw: 4.5, pitch: 0 });
	assert.deepEqual(lookDelta(1, 0, 1, { ...settings, lookSpeed: 200 }), { yaw: 36, pitch: 0 });
	for (const dt of [-1, 0, NaN]) {
		assert.deepEqual(lookDelta(1, 1, dt, settings), { yaw: 0, pitch: 0 });
	}
	assert.deepEqual(lookDelta(0, 0.15, 0.1, settings), { yaw: 0, pitch: 0 });
});

test("trigger actuation and release use different thresholds", () => {
	assert.equal(triggerPressed(0.49, false), false);
	assert.equal(triggerPressed(0.5, false), true);
	assert.equal(triggerPressed(0.49, true), true);
	assert.equal(triggerPressed(0.3, true), true);
	assert.equal(triggerPressed(0.299, true), false);
});

test("button edges last one frame and resetting clears current and previous presses", () => {
	const buttons = new PadButtons();
	const pressed = [true];
	const state = () => [buttons.down(PAD.A), buttons.up(PAD.A), buttons.held(PAD.A)];
	assert.deepEqual(state(), [false, false, false]);
	buttons.update(pressed);
	assert.deepEqual(state(), [true, false, true]);
	buttons.update(pressed);
	assert.deepEqual(state(), [false, false, true]);
	pressed[0] = false;
	assert.equal(buttons.held(PAD.A), true);
	buttons.update([]);
	assert.deepEqual(state(), [false, true, false]);
	buttons.update([]);
	assert.deepEqual(state(), [false, false, false]);
	buttons.update([true]);
	buttons.reset();
	assert.deepEqual(state(), [false, false, false]);
	buttons.update([true]);
	assert.deepEqual(state(), [true, false, true]);
});

test("snapshots fill missing inputs and use analog hysteresis for both triggers", () => {
	const inputs = Array.from({ length: 18 }, () => ({ pressed: false, value: 0 }));
	inputs[PAD.A] = { pressed: true, value: 0 };
	inputs[PAD.B] = { pressed: false, value: 0.5 };
	inputs[PAD.LT] = { pressed: false, value: 0.3 };
	inputs[PAD.RT] = { pressed: true, value: 0.49 };
	inputs[16] = inputs[17] = { pressed: true, value: 1 };
	const previous = Array(17).fill(false);
	previous[PAD.LT] = true;
	const { buttons, axes } = snapshotPad({ buttons: inputs, axes: [0.2, -0.4, 0.6, -0.8, 1] }, previous);
	assert.deepEqual(buttons, Array.from({ length: 17 }, (_, i) => [PAD.A, PAD.B, PAD.LT, 16].includes(i)));
	assert.deepEqual(axes, [0.2, -0.4, 0.6, -0.8]);
	assert.deepEqual(snapshotPad({ buttons: [], axes: [0.2] }, buttons), {
		buttons: Array(17).fill(false), axes: [0.2, 0, 0, 0],
	});
});

test("pad selection prefers a matching index and skips nonstandard and disconnected pads", () => {
	const first: PadLike = { index: 4, connected: true, mapping: "standard", buttons: [], axes: [] };
	const second = { ...first, index: 9 };
	const disconnected = { ...first, index: 1, connected: false };
	const nonstandard = { ...first, index: 2, mapping: "" };
	const pads = [null, nonstandard, disconnected, first, second];
	assert.equal(choosePad(pads, 9), second);
	for (const preferred of [null, 1, 2, 10]) assert.equal(choosePad(pads, preferred), first);
	assert.equal(choosePad([null, nonstandard, disconnected], 1), null);
});

test("stick navigation uses the dominant axis and includes the threshold", () => {
	assert.equal(stickDirection(0.49, -0.49), null);
	assert.equal(stickDirection(0.5, 0), "right");
	assert.equal(stickDirection(-0.8, 0.6), "left");
	assert.equal(stickDirection(0.6, -0.8), "up");
	assert.equal(stickDirection(-0.1, 0.25, 0.25), "down");
	assert.equal(stickDirection(-0.5, 0.5), "left");
});

test("navigation repeats after 350 ms, then every 120 ms, and restarts on a new direction", () => {
	const repeat = new NavRepeat();
	assert.equal(repeat.next(null, 0), null);
	assert.equal(repeat.next("up", 100), "up");
	assert.equal(repeat.next("up", 449), null);
	assert.equal(repeat.next("up", 450), "up");
	assert.equal(repeat.next("up", 569), null);
	assert.equal(repeat.next("up", 570), "up");
	assert.equal(repeat.next("up", 690), "up");
	assert.equal(repeat.next("right", 691), "right");
	assert.equal(repeat.next("right", 1040), null);
	assert.equal(repeat.next(null, 1041), null);
	assert.equal(repeat.next("right", 1042), "right");
	assert.equal(repeat.next("right", 1391), null);
	assert.equal(repeat.next("right", 1392), "right");
	assert.equal(repeat.next("right", 1643), "right");
	assert.equal(repeat.next("right", 1643), null);
	assert.equal(repeat.next("right", 1751), null);
	assert.equal(repeat.next("right", 1752), "right");
});

test("select steps past disabled options and emits input then change only when the selection moves", () => {
	const option = (value: string, disabled = false) => ({
		value,
		matches: (selector: string) => selector === ":disabled" && disabled,
	});
	const select = Object.assign(new EventTarget(), {
		options: [option("creative"), option("disabled", true), option("disabled-group", true), option("survival")],
		selectedIndex: 0,
	});
	const events: unknown[][] = [];
	for (const type of ["input", "change"]) {
		select.addEventListener(type, event => {
			events.push([event.type, event.bubbles, select.options[select.selectedIndex].value]);
		});
	}
	const step = (delta: -1 | 1) => stepSelect(select as unknown as HTMLSelectElement, delta);
	step(-1);
	step(1);
	assert.equal(select.selectedIndex, 3);
	step(1);
	step(-1);
	assert.equal(select.selectedIndex, 0);
	assert.deepEqual(events, [
		["input", true, "survival"],
		["change", true, "survival"],
		["input", true, "creative"],
		["change", true, "creative"],
	]);
});

test("neighbor selection removes the offset penalty for overlap and filters by center direction", () => {
	const from = { left: 0, top: 0, right: 10, bottom: 10 };
	const diagonal = { left: 12, top: 12, right: 22, bottom: 22 };
	const overlapping = { left: 23, top: 9, right: 33, bottom: 31 };
	const left = { left: -12, top: 0, right: -2, bottom: 10 };
	const up = { left: 0, top: -12, right: 10, bottom: -2 };
	const down = { left: 9, top: 23, right: 31, bottom: 33 };
	const onePixelRight = { ...from, left: 1, right: 11 };
	const candidates = [diagonal, overlapping, left, up, down, onePixelRight, from];
	assert.equal(pickNeighbor(from, candidates, "right"), 1);
	assert.equal(pickNeighbor(from, candidates, "left"), 2);
	assert.equal(pickNeighbor(from, candidates, "up"), 3);
	assert.equal(pickNeighbor(from, candidates, "down"), 4);
	assert.equal(pickNeighbor(from, [onePixelRight, from, left], "right"), -1);
	assert.equal(pickNeighbor(from, [], "right"), -1);
});
