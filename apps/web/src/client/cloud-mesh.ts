export const CLOUD_TEXTURE_SIZE = 256;
export const CLOUD_VERTEX_FLOATS = 8;
export const CLOUD_FACE_SHADE = { top: 1, bottom: 0.7, x: 0.9, z: 0.8 } as const;

type Corner = readonly [x: number, y: number, z: number];
const TRIANGLE_CORNERS = [0, 1, 2, 0, 2, 3];

/** Build one periodic tile with interleaved position, shade and normalized RGBA. */
export function cloudMesh(rgba: Uint8Array, size = CLOUD_TEXTURE_SIZE): Float32Array<ArrayBuffer> {
	const vertices: number[] = [];
	const offset = (x: number, z: number) => (z * size + x) * 4;
	const occupied = (x: number, z: number) => rgba[offset((x + size) % size, (z + size) % size) + 3] >= 26;
	const sameColor = (a: number, b: number) => rgba[a] === rgba[b] && rgba[a + 1] === rgba[b + 1]
		&& rgba[a + 2] === rgba[b + 2] && rgba[a + 3] === rgba[b + 3];
	const face = (pixel: number, shade: number, corners: readonly [Corner, Corner, Corner, Corner]) => {
		const r = rgba[pixel] / 255, g = rgba[pixel + 1] / 255, b = rgba[pixel + 2] / 255, a = rgba[pixel + 3] / 255;
		for (const corner of TRIANGLE_CORNERS) {
			const [x, y, z] = corners[corner];
			vertices.push(x, y, z, shade, r, g, b, a);
		}
	};

	for (let z = 0; z < size; z++) {
		const nextZ = z + 1;
		for (let x = 0; x < size;) {
			if (!occupied(x, z)) {
				x++;
				continue;
			}
			const pixel = offset(x, z);
			let end = x + 1;
			while (end < size && sameColor(pixel, offset(end, z))) end++;
			face(pixel, CLOUD_FACE_SHADE.top, [[x, 1, z], [x, 1, nextZ], [end, 1, nextZ], [end, 1, z]]);
			face(pixel, CLOUD_FACE_SHADE.bottom, [[x, 0, z], [end, 0, z], [end, 0, nextZ], [x, 0, nextZ]]);
			// Only the ends of a run can expose X faces. Neighbors still wrap at tile edges.
			if (!occupied(x - 1, z)) face(pixel, CLOUD_FACE_SHADE.x, [[x, 0, z], [x, 0, nextZ], [x, 1, nextZ], [x, 1, z]]);
			if (!occupied(end, z)) face(pixel, CLOUD_FACE_SHADE.x, [[end, 0, z], [end, 1, z], [end, 1, nextZ], [end, 0, nextZ]]);
			for (; x < end; x++) {
				const nextX = x + 1;
				if (!occupied(x, z - 1)) face(pixel, CLOUD_FACE_SHADE.z, [[x, 0, z], [x, 1, z], [nextX, 1, z], [nextX, 0, z]]);
				if (!occupied(x, nextZ)) face(pixel, CLOUD_FACE_SHADE.z, [[x, 0, nextZ], [nextX, 0, nextZ], [nextX, 1, nextZ], [x, 1, nextZ]]);
			}
		}
	}
	return new Float32Array(vertices);
}

/** Select instance indices from the same 3x3 grid as vsCloud. */
export function visibleCloudTiles(originX: number, originZ: number, period: number, radius: number): number[] {
	const firstX = Math.floor(originX / period) - 1;
	const firstZ = Math.floor(originZ / period) - 1;
	// Allow one block for rounding near the fog boundary.
	const radiusSquared = (radius + 1) ** 2;
	const visible: number[] = [];
	for (let id = 0; id < 9; id++) {
		const minX = (firstX + id % 3) * period - originX;
		const minZ = (firstZ + Math.floor(id / 3)) * period - originZ;
		const dx = Math.max(0, minX, -(minX + period));
		const dz = Math.max(0, minZ, -(minZ + period));
		if (dx * dx + dz * dz <= radiusSquared) visible.push(id);
	}
	return visible;
}
