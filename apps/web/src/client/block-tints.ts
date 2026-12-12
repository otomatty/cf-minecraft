import type { CellTint } from "./tint-map.ts";

/** World fallback colours before the biome colour map is available. */
export const GRASS_TINT = [0x91, 0xbd, 0x59] as const;
export const LEAVES_TINT = [0x70, 0xa8, 0x45] as const;
export const WATER_TINT = [0x44, 0xaf, 0xf5] as const;

export const tintedLeafTextures = [
	"oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove",
].flatMap(wood => [`${wood}_leaves`, `${wood}_leaves_dense`]);

export const leafTextures = [...tintedLeafTextures,
	"cherry_leaves", "cherry_leaves_dense", "pale_oak_leaves", "pale_oak_leaves_dense",
	"azalea_leaves", "azalea_leaves_dense", "azalea_leaves_flowered", "azalea_leaves_flowered_dense",
];

const vineColors = [[92, 164, 54], [117, 175, 56], [149, 183, 58], [185, 191, 63]] as const;

export function vineTint(texture: string): readonly number[] | undefined {
	const age = /^(?:melon|pumpkin)_vine_([0-3])$/.exec(texture)?.[1];
	return age === undefined ? undefined : vineColors[Number(age)];
}

export function fixedBlockTint(texture: string): readonly number[] | undefined {
	if (texture === "leaf_litter") return [0xA2, 0x6E, 0x3C];
	return texture === "waterlily" ? [0x20, 0x80, 0x30] : vineTint(texture);
}

// The carried grass side uses Bedrock's overlay colour. The other multipliers
// fit the average colours of the corresponding carried and untinted textures.
export const CARRIED_GRASS_SIDE_TINT = [121, 192, 90] as const;
export const CARRIED_GRASS_TOP_TINT = [135, 205, 73] as const;
export const CARRIED_SHORT_GRASS_TINT = [131, 199, 69] as const;
export const CARRIED_LEAVES_TINT = [68, 178, 17] as const;

export type BlockItemTint = Pick<CellTint, "grass" | "leaves">;

/** Grass and foliage materials shared by block icons and drops. */
export function blockItemTint(name: string, tint?: BlockItemTint | null): readonly number[] | undefined {
	switch (name) {
		case "grass_block_top": return tint?.grass ?? CARRIED_GRASS_TOP_TINT;
		case "grass_block_side": return tint?.grass ?? CARRIED_GRASS_SIDE_TINT;
		case "short_grass":
		case "bush":
		case "tall_grass_bottom":
		case "tall_grass_top":
		case "large_fern_bottom":
		case "large_fern_top":
		case "fern": return tint?.grass ?? CARRIED_SHORT_GRASS_TINT;
		case "vine": return tint?.leaves ?? CARRIED_LEAVES_TINT;
		default: return tintedLeafTextures.includes(name) ? tint?.leaves ?? CARRIED_LEAVES_TINT : fixedBlockTint(name);
	}
}
