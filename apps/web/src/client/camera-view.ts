import { isLava, isWater } from "./audio/events.ts";
import { forward, type Vec3 } from "./math.ts";
import type { BlockStateInfo } from "./placement.ts";

export type CameraMode = "first" | "back" | "front";
type CameraEye = { x: number; y: number; z: number; yaw: number; pitch: number };
type SolidAt = (x: number, y: number, z: number) => boolean;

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

export function clearDistance(eye: Pick<CameraEye, "x" | "y" | "z">, direction: readonly number[], max: number, solidAt: SolidAt): number {
	const [dx, dy, dz] = direction;
	const r = CAMERA_CLEARANCE;
	let previous = 0;
	for (let step = 0; ; step++) {
		const distance = Math.min(max, step * CAMERA_PROBE_STEP);
		const x = eye.x + dx * distance, y = eye.y + dy * distance, z = eye.z + dz * distance;
		if (solidAt(x, y, z) || solidAt(x - r, y, z) || solidAt(x + r, y, z)
			|| solidAt(x, y - r, z) || solidAt(x, y + r, z)
			|| solidAt(x, y, z - r) || solidAt(x, y, z + r)) return previous;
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

export function blockSolidAt(registry: readonly Pick<BlockStateInfo, "name" | "model" | "boxes">[], getBlock: (x: number, y: number, z: number) => number): SolidAt {
	return (x, y, z) => {
		const bx = Math.floor(x), by = Math.floor(y), bz = Math.floor(z);
		const state = registry[getBlock(bx, by, bz)];
		// The render registry also includes boxes for fluids and crossed plants.
		if (!state || state.model === "cross" || isWater(state.name) || isLava(state.name)) return false;
		const px = (x - bx) * 16, py = (y - by) * 16, pz = (z - bz) * 16;
		return state.boxes.some(([min, max]) => px >= min[0] && px <= max[0]
			&& py >= min[1] && py <= max[1] && pz >= min[2] && pz <= max[2]);
	};
}
