import assert from "node:assert/strict";
import { test } from "node:test";
import { cameraDirection, CAMERA_CLEARANCE, clearDistance, followDistance, nextCameraMode, THIRD_PERSON_DISTANCE, viewCamera } from "./camera-view.ts";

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

test("camera stops before a wall and reaches its maximum distance in open space", () => {
	const origin = { x: 0, y: 0, z: 0, yaw: 0, pitch: 0 };
	const direction = cameraDirection(origin, "front");
	assert.equal(clearDistance(origin, direction, THIRD_PERSON_DISTANCE, () => false), THIRD_PERSON_DISTANCE);
	assert.equal(clearDistance(origin, direction, THIRD_PERSON_DISTANCE, () => true), 0);
	const wall = clearDistance(origin, direction, THIRD_PERSON_DISTANCE, (_min, max) => max[2] > 2);
	assert.equal(wall, 2 - CAMERA_CLEARANCE);
	assert.equal(clearDistance(origin, direction, 0.03, (_min, max) => max[2] > 0.22), 0);
});

test("following distance moves inward immediately and outward up to the clear distance", () => {
	assert.equal(followDistance(4, 1, 0), 1);
	assert.equal(followDistance(1, 4, 0.125), 2);
	assert.equal(followDistance(3.75, 4, 0.125), 4);
});

test("camera stops when the clearance box reaches a wall off the center line", () => {
	const wallMin = [-1, 0.1, 2], wallMax = [-0.1, 1, 3];
	const distance = clearDistance({ x: 0, y: 0, z: 0 }, [0, 0, 1], THIRD_PERSON_DISTANCE, (min, max) =>
		wallMin.every((edge, axis) => max[axis] > edge && min[axis] < wallMax[axis]));
	assert.equal(distance, 2 - CAMERA_CLEARANCE);
});
