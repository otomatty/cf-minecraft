import assert from "node:assert/strict";
import { test } from "node:test";
import { blockSolidAt, cameraDirection, CAMERA_CLEARANCE, CAMERA_PROBE_STEP, clearDistance, followDistance, nextCameraMode, THIRD_PERSON_DISTANCE, viewCamera } from "./camera-view.ts";

const eye = { x: 1, y: 2, z: 3, yaw: -90, pitch: 30 };

test("camera mode cycles from first to back to front and back to first", () => {
	assert.equal(nextCameraMode("first"), "back");
	assert.equal(nextCameraMode("back"), "front");
	assert.equal(nextCameraMode("front"), "first");
});

test("back and front offset along the look direction and front looks back at the eye", () => {
	assert.equal(viewCamera(eye, "first", 4), eye);
	const back = viewCamera(eye, "back", 4);
	assert.ok(Math.abs(back.x - (1 - 2 * Math.sqrt(3))) < 1e-9);
	assert.ok(Math.abs(back.y - 4) < 1e-9);
	assert.ok(Math.abs(back.z - 3) < 1e-9);
	assert.equal(back.yaw, eye.yaw);
	assert.equal(back.pitch, eye.pitch);

	const front = viewCamera(eye, "front", 4);
	assert.ok(Math.abs(front.x - (1 + 2 * Math.sqrt(3))) < 1e-9);
	assert.ok(Math.abs(front.y) < 1e-9);
	assert.ok(Math.abs(front.z - 3) < 1e-9);
	assert.equal(front.yaw, 90);
	assert.equal(front.pitch, -30);
	assert.equal(viewCamera({ ...eye, yaw: -270 }, "front", 4).yaw, 270);
});

test("camera probes stop before a wall, including clearance off the center line", () => {
	const origin = { x: 0, y: 0, z: 0, yaw: 0, pitch: 0 };
	const direction = cameraDirection(origin, "front");
	assert.equal(clearDistance(origin, direction, THIRD_PERSON_DISTANCE, () => false), THIRD_PERSON_DISTANCE);
	assert.equal(clearDistance(origin, direction, THIRD_PERSON_DISTANCE, () => true), 0);
	const wall = clearDistance(origin, direction, THIRD_PERSON_DISTANCE, (_x, _y, z) => z >= 2);
	assert.ok(wall < 2 - CAMERA_CLEARANCE && wall >= 2 - CAMERA_CLEARANCE - CAMERA_PROBE_STEP);
	const sideWall = clearDistance(origin, direction, THIRD_PERSON_DISTANCE, (x, _y, z) => x <= -CAMERA_CLEARANCE && z >= 2);
	assert.ok(Math.abs(sideWall - (2 - CAMERA_PROBE_STEP)) < 1e-9);
	assert.equal(clearDistance(origin, direction, 0.03, (_x, _y, z) => z > 0.22), 0);
});

test("following distance moves inward immediately and outward up to the clear distance", () => {
	assert.equal(followDistance(4, 1, 0), 1);
	assert.equal(followDistance(1, 4, 0.125), 2);
	assert.equal(followDistance(3.75, 4, 0.125), 4);
});

test("block probes use cell-relative sixteenths and ignore empty boxes", () => {
	const solidAt = blockSolidAt([
		{ name: "air", model: "cube", boxes: [] },
		{ name: "stone_slab", model: "boxes", boxes: [[[0, 0, 0], [16, 8, 16]]] },
		{ name: "water", model: "cube", boxes: [[[0, 0, 0], [16, 16, 16]]] },
		{ name: "red_flower", model: "cross", boxes: [[[0, 0, 0], [16, 16, 16]]] },
	], x => x === -1 ? 1 : x);
	assert.equal(solidAt(-0.5, -0.75, 0.5), true);
	assert.equal(solidAt(-0.5, -0.25, 0.5), false);
	assert.equal(solidAt(0.5, 0.25, 0.5), false);
	assert.equal(solidAt(2.5, 0.25, 0.5), false);
	assert.equal(solidAt(3.5, 0.25, 0.5), false);
	assert.equal(solidAt(4.5, 0.25, 0.5), false);
	assert.equal(clearDistance({ x: 0.5, y: 0.5, z: 0.5 }, [0, 0, 1], THIRD_PERSON_DISTANCE, solidAt), THIRD_PERSON_DISTANCE);
});
