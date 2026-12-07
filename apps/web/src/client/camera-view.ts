import { forward, type Vec3 } from "./math.ts";

export type CameraMode = "first" | "back" | "front";
type CameraEye = { x: number; y: number; z: number; yaw: number; pitch: number };
type Blocked = (min: Vec3, max: Vec3) => boolean;

/** Maximum distance from the player's eye, in blocks. */
export const THIRD_PERSON_DISTANCE = 4;
/** Clearance around the camera along each axis, in blocks. */
export const CAMERA_CLEARANCE = 0.2;
/** Distance between wall probes, in blocks. */
export const CAMERA_PROBE_STEP = 0.05;
/** Speed away from the player after a wall clears, in blocks per second. */
export const CAMERA_RETURN_SPEED = 8;
/** Hide the local model below this distance to avoid seeing inside it. */
export const HIDE_SELF_DISTANCE = 0.8;
/** Remote connection IDs are unsigned. */
export const SELF_PLAYER_ID = -1;

export function nextCameraMode(mode: CameraMode): CameraMode {
	return mode === "first" ? "back" : mode === "back" ? "front" : "first";
}

export function clearDistance(eye: Pick<CameraEye, "x" | "y" | "z">, direction: readonly number[], max: number, blocked: Blocked): number {
	const [dx, dy, dz] = direction;
	const r = CAMERA_CLEARANCE;
	let previous = 0;
	for (let step = 0; ; step++) {
		const distance = Math.min(max, step * CAMERA_PROBE_STEP);
		const x = eye.x + dx * distance, y = eye.y + dy * distance, z = eye.z + dz * distance;
		if (blocked([x - r, y - r, z - r], [x + r, y + r, z + r])) return previous;
		if (distance === max) return max;
		previous = distance;
	}
}

export function followDistance(previous: number, clear: number, dtSeconds: number): number {
	return clear < previous ? clear : Math.min(clear, previous + CAMERA_RETURN_SPEED * dtSeconds);
}

export function cameraDirection(eye: Pick<CameraEye, "yaw" | "pitch">, mode: CameraMode): Vec3 {
	const [x, y, z] = forward(eye.yaw, eye.pitch);
	return mode === "back" ? [-x, -y, -z] : [x, y, z];
}

export function viewCamera(eye: CameraEye, mode: CameraMode, distance: number): CameraEye {
	if (mode === "first") return eye;
	const [dx, dy, dz] = cameraDirection(eye, mode);
	return {
		x: eye.x + dx * distance, y: eye.y + dy * distance, z: eye.z + dz * distance,
		yaw: mode === "front" ? (((eye.yaw + 180) % 360) + 360) % 360 : eye.yaw,
		pitch: mode === "front" ? -eye.pitch : eye.pitch,
	};
}
