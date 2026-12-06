import type { BlockItemTint } from "./block-tints.ts";
import type { BlockStateInfo } from "./placement.ts";
import { missingTile, TEX_SIZE, textureIconPixels } from "./textures.ts";

export const ICON_SIZE = 40;
const texel = (uv: number) => Math.max(0, Math.min(TEX_SIZE - 1, Math.floor(uv)));

/** Orthographic inventory view of the same boxes and cropped faces used in the world. */
export function blockIconPixels(info: BlockStateInfo, atlas: ReadonlyMap<string, Uint8Array>, tint?: BlockItemTint | null, bedHead?: BlockStateInfo): Uint8ClampedArray<ArrayBuffer> {
	const icon = new Uint8ClampedArray(ICON_SIZE * ICON_SIZE * 4);
	const tile = (name: string) => textureIconPixels(name, atlas.get(name) ?? missingTile, tint);
	if (info.model === "cross") {
		const plant = tile(info.faces[1]);
		for (let y = 0; y < 32; y++) for (let x = 0; x < 32; x++) {
			const src = ((y >> 1) * TEX_SIZE + (x >> 1)) * 4;
			icon.set(plant.subarray(src, src + 4), ((y + 4) * ICON_SIZE + x + 4) * 4);
		}
		return icon;
	}

	// The base bed state faces north, so its head is one block towards -Z.
	const facingNorth = info.stateName.includes("facing=north");
	const sideways = /facing=(west|east)/.test(info.stateName);
	const parts = (bedHead ? [[info, 0], [bedHead, -16]] as const : [[info, 0]] as const)
		.flatMap(([part, offset]) => part.boxes.map(([min, max], index) => {
			let [top, south, east] = [part.faces[1], part.faces[3], part.faces[5]];
			if (part.model === "grindstone") {
				if (index < 4) top = south = east = part.faces[index < 2 ? 0 : 2];
				else [south, east] = sideways ? [east, top] : [top, east];
			} else if (part.model === "lectern") {
				if (index === 0) top = south = east = part.faces[0];
				if (index === 1) top = part.faces[3];
			} else if (part.model === "composter" && index === 0) {
				top = part.faces[0];
			} else if (part.model === "cube" && facingNorth && ["blast_furnace", "smoker", "loom"].includes(part.name)) {
				south = part.faces[2];
			}
			const blade = part.model === "stonecutter" && index === 1;
			return { min, max, index, offset, blade, top: tile(top),
				south: tile(blade ? "stonecutter2_saw" : south), east: tile(blade ? "stonecutter2_saw" : east) };
		}));
	const anvil = info.model === "anvil";
	const anvilRunsAlongX = anvil && info.stateName === "anvil[axis=x]";
	const scale = bedHead ? 1.25 : 1;
	const center = bedHead ? 8 : 0;
	// Screen projection: (x-z, (x+z-16)/2 - (y-8)*1.25), centred on (8,8,8).
	// At any pixel, z is the ray parameter and increases towards the viewer.
	const rise = 1 / 1.25;
	for (let py = 0; py < ICON_SIZE; py++) for (let px = 0; px < ICON_SIZE; px++) {
		const x0 = (px + 0.5 - ICON_SIZE / 2) * scale + center;
		const y0 = 8 + ((x0 - 16 + center) / 2 - (py + 0.5 - ICON_SIZE / 2) * scale) / 1.25;
		let closest = -Infinity;
		for (const { min, max, index, offset, blade, top, south, east } of parts) {
			const enter = Math.max(min[0] - x0, (min[1] - y0) / rise, min[2] + offset);
			const exitX = max[0] - x0, exitY = (max[1] - y0) / rise;
			const z = Math.min(exitX, exitY, max[2] + offset);
			if (z < enter || (z === enter && !blade) || z <= closest) continue;
			const x = x0 + z, y = y0 + rise * z;
			const isTop = z === exitY, isEast = !isTop && z === exitX;
			const anvilTop = anvil && isTop && index === info.boxes.length - 1;
			const pixels = isTop && (!anvil || anvilTop) ? top : isEast ? east : south;
			let u = isEast ? (bedHead ? z - offset : 16 - z) : x, v = isTop ? z - offset : 16 - y;
			if (anvilTop && anvilRunsAlongX) [u, v] = [v, 16 - u];
			if (blade) v += 9;
			if (info.model === "grindstone" && index >= 2) {
				u -= isEast ? 16 - max[2] : min[0];
				v -= isTop ? min[2] : 16 - max[1];
				if (isTop && (index === 4 ? sideways : !sideways)) [u, v] = [v, u];
			}
			const src = (texel(v) * TEX_SIZE + texel(u)) * 4;
			if (!pixels[src + 3]) continue;
			const shade = isTop ? 1 : isEast ? 0.68 : 0.84;
			const dst = (py * ICON_SIZE + px) * 4;
			for (let c = 0; c < 3; c++) icon[dst + c] = pixels[src + c] * shade;
			icon[dst + 3] = pixels[src + 3];
			closest = z;
		}
	}
	return icon;
}
