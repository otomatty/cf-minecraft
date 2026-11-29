import type { Vec3 } from "./math.ts";

export type Precipitation = "none" | "rain" | "snow";

export interface PrecipitationField {
	strength: number;
	kindAt(x: number, z: number): Precipitation;
	rainHeight(x: number, z: number): number | null;
}

const RADIUS = 10;
const HALF_HEIGHT = 12;
const DROPS_PER_COLUMN = 6;
export const PRECIPITATION_VERTEX_FLOATS = 7;
export const PRECIPITATION_VERTICES_PER_DROP = 6;
export const MAX_PRECIPITATION_VERTICES = (2 * RADIUS + 1) ** 2 * DROPS_PER_COLUMN * PRECIPITATION_VERTICES_PER_DROP;

const particles = {
	rain: { width: 0.03, length: 0.6, speed: 18, color: [0.55, 0.62, 0.85], opacity: 0.45 },
	snow: { width: 0.08, length: 0.08, speed: 1.5, color: [1, 1, 1], opacity: 0.85 },
};

function unitHash(seed: number): number {
	let hash = Math.imul(seed ^ (seed >>> 16), 0x7feb352d);
	hash = Math.imul(hash ^ (hash >>> 15), 0x846ca68b);
	return ((hash ^ (hash >>> 16)) >>> 0) / 2 ** 32;
}

function wrap(value: number, period: number): number {
	const remainder = value % period;
	return remainder < 0 ? remainder + period : remainder;
}

function writeVertex(vertices: Float32Array, offset: number, x: number, y: number, z: number, r: number, g: number, b: number, alpha: number): number {
	vertices[offset] = x;
	vertices[offset + 1] = y;
	vertices[offset + 2] = z;
	vertices[offset + 3] = r;
	vertices[offset + 4] = g;
	vertices[offset + 5] = b;
	vertices[offset + 6] = alpha;
	return offset + PRECIPITATION_VERTEX_FLOATS;
}

/** Camera-relative quads, with position followed by RGBA for every vertex. */
export function precipitationVertices(field: PrecipitationField, eye: Vec3, side: Vec3, seconds: number, skyBrightness: number): Float32Array<ArrayBuffer> {
	if (field.strength <= 0) return new Float32Array(0);
	const vertices = new Float32Array(MAX_PRECIPITATION_VERTICES * PRECIPITATION_VERTEX_FLOATS);
	let offset = 0;
	const [eyeX, eyeY, eyeZ] = eye;
	const cx = Math.floor(eyeX), cz = Math.floor(eyeZ);
	const minY = eyeY - HALF_HEIGHT, maxY = eyeY + HALF_HEIGHT;
	const brightness = 0.3 + 0.7 * skyBrightness;
	for (let z = cz - RADIUS; z <= cz + RADIUS; z++) for (let x = cx - RADIUS; x <= cx + RADIUS; x++) {
		const kind = field.kindAt(x, z);
		if (kind === "none") continue;
		const height = field.rainHeight(x, z);
		if (height === null || height >= maxY) continue;
		const { width, length, speed, color, opacity } = particles[kind];
		const r = color[0] * brightness, g = color[1] * brightness, b = color[2] * brightness;
		const bottom = Math.max(height, minY);
		const halfX = side[0] * width / 2, halfZ = side[2] * width / 2;
		for (let drop = 0; drop < DROPS_PER_COLUMN; drop++) {
			const seed = Math.imul(x, 0x1f123bb5) ^ Math.imul(z, 0x5f356495) ^ Math.imul(drop + 1, 0x9e3779b9);
			const phase = unitHash(seed + 2);
			const drift = kind === "snow" ? Math.sin(seconds * 1.2 + phase * 2 * Math.PI) * 0.15 : 0;
			const px = x - eyeX + 0.2 + unitHash(seed) * 0.6 + drift;
			const pz = z - eyeZ + 0.2 + unitHash(seed + 1) * 0.6;
			const distance = Math.hypot(px, pz);
			if (distance <= 0.75 || distance >= RADIUS) continue;
			const nearFade = Math.min(1, (distance - 0.75) / 0.75);
			const farFade = Math.min(1, (RADIUS - distance) / 3);
			const centerY = minY + wrap(phase * 2 * HALF_HEIGHT - seconds * speed - minY, 2 * HALF_HEIGHT);
			const low = Math.max(centerY - length / 2, bottom) - eyeY;
			const high = Math.min(centerY + length / 2, maxY) - eyeY;
			if (high <= low) continue;
			const left = px - halfX, right = px + halfX;
			const near = pz - halfZ, far = pz + halfZ;
			const alpha = opacity * field.strength * nearFade * farFade;
			offset = writeVertex(vertices, offset, left, low, near, r, g, b, alpha);
			offset = writeVertex(vertices, offset, right, low, far, r, g, b, alpha);
			offset = writeVertex(vertices, offset, right, high, far, r, g, b, alpha);
			offset = writeVertex(vertices, offset, left, low, near, r, g, b, alpha);
			offset = writeVertex(vertices, offset, right, high, far, r, g, b, alpha);
			offset = writeVertex(vertices, offset, left, high, near, r, g, b, alpha);
		}
	}
	return vertices.subarray(0, offset);
}
