import type { MobKind, RayHit } from "./client-core.ts";
import { FACE_NORMALS, MIN_Y } from "./client-core.ts";
import { JOB_SITE_BLOCKS } from "./inventory-screen.ts";

export interface BlockStateInfo {
	digTicks?: number | null;
	name: string;
	stateName: string;
	first: number;
	count: number;
	model: "cube" | "boxes" | "cross" | "sunflower_top" | "stairs" | "fence" | "torch" | "lily_pad" | "vine" | "door" | "lantern" | "anvil" | "bell" | "ladder"
		| "grindstone" | "stonecutter" | "lectern" | "cauldron" | "brewing_stand" | "composter";
	occludes: boolean;
	solid: boolean;
	washesAway: boolean;
	waterlogged?: boolean;
	texture: string;
	/** Texture names in mesher order: down, up, north, south, west, east. */
	faces: [string, string, string, string, string, string];
	boxes: [[number, number, number], [number, number, number]][];
}

const farmlandCrops = new Set(["wheat", "carrots", "potatoes", "beetroots", "melon_vine", "pumpkin_vine"]);
const villagerFoodNames = new Set(["bread", "apple", "carrot", "potato", "beetroot"]);
const workstationFacing = new Map([
	["blast_furnace", 2], ["smoker", 2], ["grindstone", 1], ["stonecutter", 1], ["loom", 1], ["lectern", 1],
]);

export const flowerNames = new Set([
	"red_flower", "yellow_flower", "allium", "azure_bluet", "blue_orchid", "cornflower", "lily_of_the_valley",
	"oxeye_daisy", "orange_tulip", "pink_tulip", "red_tulip", "white_tulip",
]);

export function isSapling(name: string): boolean {
	return name.endsWith("_sapling") || name === "mangrove_propagule";
}

const bambooSupports = new Set([
	"bamboo", "grass_block", "dirt", "coarse_dirt", "podzol", "sand", "red_sand", "gravel", "mud", "moss_block",
]);
const saplingSupports = new Set(["grass_block", "dirt", "coarse_dirt", "farmland"]);
const deadBushSupports = new Set(["sand", "red_sand", "coarse_dirt", "terracotta"]);
const berrySoil = new Set(["grass_block", "dirt", "coarse_dirt", "podzol", "moss_block"]);
const gardenSoil = new Set([...berrySoil, "mud"]);
const cactusSupports = new Set(["sand", "red_sand", "cactus"]);
const caneSoil = new Set([...gardenSoil, "sand", "red_sand"]);
const gardenPlants = new Set(["pink_petals", "wildflowers", "leaf_litter", "azalea", "flowering_azalea"]);
const amethystPlants = new Set(["small_amethyst_bud", "medium_amethyst_bud", "large_amethyst_bud", "amethyst_cluster"]);
const maxBuildY = MIN_Y + 384 - 1;

interface BlockEdit {
	x: number;
	y: number;
	z: number;
	state: number;
}

/**
 * Returns a concrete edit, or null if the client cannot place here.
 * Stair facing follows yaw (degrees): 0=south (+Z), 90=west (-X),
 * 180=north (-Z), 270=east (+X). Quadrants start at -45/45/135/225;
 * an exact boundary chooses the next quadrant as yaw increases. Yaw wraps.
 * The high step faces away from the player. Bottom faces place top stairs;
 * top faces place bottom stairs; side hits at local Y >= 0.5 place top stairs.
 * A bed uses the same yaw quadrants and returns the foot state.
 * A door faces the player and returns the closed lower half.
 */
export function placementState(
	registry: readonly BlockStateInfo[], selected: number, hit: RayHit, yaw: number,
	getBlock: (x: number, y: number, z: number) => number,
	torchPlacement?: (hit: RayHit) => number,
	hasFullFace?: (x: number, y: number, z: number, face: number) => boolean,
): (BlockEdit & { upper?: BlockEdit; lower?: BlockEdit }) | null {
	const block = registry[selected];
	const normal = FACE_NORMALS[hit.face];
	if (!block || block.name === "air" || !normal || !Number.isFinite(hit.hitY)) return null;
	const slab = block.count === 3;
	const stairs = block.model === "stairs";
	const bed = block.name === "bed";
	const door = block.model === "door";
	const axial = block.model === "anvil" || block.model === "bell";
	const facingStride = workstationFacing.get(block.name);
	if ((stairs || bed || door || axial || facingStride) && !Number.isFinite(yaw)) return null;
	const target = getBlock(hit.x, hit.y, hit.z);
	if (registry[block.first].stateName.endsWith("[half=lower]")) {
		const [x, y, z] = registry[target]?.name === "short_grass"
			? [hit.x, hit.y, hit.z]
			: [hit.x + normal[0], hit.y + normal[1], hit.z + normal[2]];
		const replaceable = ["air", "short_grass"];
		if (y < MIN_Y || y >= maxBuildY
			|| !replaceable.includes(registry[getBlock(x, y, z)]?.name)
			|| !replaceable.includes(registry[getBlock(x, y + 1, z)]?.name)
			|| !registry[getBlock(x, y - 1, z)]?.occludes) return null;
		return { x, y, z, state: block.first, upper: { x, y: y + 1, z, state: block.first + 1 } };
	}
	if (slab && registry[target]?.first === block.first
		&& ((target === block.first && hit.face === 1) || (target === block.first + 1 && hit.face === 0))) {
		return { x: hit.x, y: hit.y, z: hit.z, state: block.first + 2 };
	}
	const [x, y, z] = [hit.x + normal[0], hit.y + normal[1], hit.z + normal[2]];
	const current = getBlock(x, y, z);
	const currentName = registry[current]?.name;
	const below = registry[getBlock(x, y - 1, z)];
	let supported: boolean | undefined;
	if (block.name === "cactus") {
		supported = cactusSupports.has(below?.name) && FACE_NORMALS.slice(2).every(([dx, , dz]) =>
			!registry[getBlock(x + dx, y, z + dz)]?.solid);
	} else if (block.name === "cactus_flower") {
		supported = below?.name === "cactus";
	} else if (block.name === "sugar_cane") {
		supported = below?.name === "sugar_cane" || (caneSoil.has(below?.name) && FACE_NORMALS.slice(2).some(([dx, , dz]) => {
			const name = registry[getBlock(x + dx, y - 1, z + dz)]?.name;
			return name === "water" || name === "flowing_water";
		}));
	} else if (block.name === "sweet_berry_bush") {
		supported = berrySoil.has(below?.name) || below?.name === "farmland";
	} else if (gardenPlants.has(block.name)) {
		supported = gardenSoil.has(below?.name);
	} else if (amethystPlants.has(block.name) || block.name === "bush" || block.name === "firefly_bush") {
		supported = amethystPlants.has(block.name) ? !!below?.solid : !!below?.occludes;
	}
	if (supported !== undefined) {
		return supported && currentName === "air" && y >= MIN_Y && y <= maxBuildY
			? { x, y, z, state: block.first } : null;
	}
	if (block.name === "lily_pad" || block.name === "vine") {
		if (currentName !== "air" || y < MIN_Y || y > maxBuildY) return null;
		if (block.name === "lily_pad") {
			return registry[getBlock(x, y - 1, z)]?.name === "water" ? { x, y, z, state: block.first } : null;
		}
		const support = registry[target];
		if (hit.face >= 2 && (support?.occludes || support?.name.endsWith("_leaves"))) {
			// The vine faces the clicked block, opposite the hit face normal.
			return { x, y, z, state: block.first + ((hit.face ^ 1) - 2) };
		}
		const above = getBlock(x, y + 1, z);
		if (registry[above]?.name === "vine") return { x, y, z, state: above };
		return null;
	}
	if (block.name === "bamboo") {
		// Mirrors blocks::supports_bamboo: bamboo, soil, sand and gravel.
		if ((currentName !== "air" && currentName !== "short_grass") || y < MIN_Y || y > maxBuildY) return null;
		const below = registry[getBlock(x, y - 1, z)]?.name;
		return below !== undefined && bambooSupports.has(below) ? { x, y, z, state: block.first } : null;
	}
	if (block.name === "pointed_dripstone" || block.name === "moss_carpet" || block.name === "cave_vines") {
		if (currentName !== "air" || y < MIN_Y || y > maxBuildY) return null;
		if (block.name === "moss_carpet") {
			return registry[getBlock(x, y - 1, z)]?.occludes ? { x, y, z, state: block.first } : null;
		}
		if (block.name === "pointed_dripstone") {
			const down = registry.findIndex(state => state.stateName === "pointed_dripstone[direction=down]");
			const up = registry.findIndex(state => state.stateName === "pointed_dripstone[direction=up]");
			if (hit.face === 0) {
				const above = registry[getBlock(x, y + 1, z)];
				if (above?.occludes || above?.stateName === "pointed_dripstone[direction=down]") {
					return { x, y, z, state: down };
				}
			} else if (hit.face === 1) {
				const below = registry[getBlock(x, y - 1, z)];
				if (below?.occludes || below?.stateName === "pointed_dripstone[direction=up]") {
					return { x, y, z, state: up };
				}
			}
			return null;
		}
		if (hit.face !== 0) return null;
		const head = registry.findIndex(state => state.stateName === "cave_vines[part=head]");
		const body = registry.findIndex(state => state.stateName === "cave_vines[part=body]");
		const above = registry[getBlock(x, y + 1, z)];
		if (above?.occludes) return { x, y, z, state: head };
		if (above?.name === "cave_vines") {
			const placed = { x, y, z, state: head };
			return above.stateName.endsWith("[part=head]")
				? { ...placed, upper: { x, y: y + 1, z, state: body } }
				: placed;
		}
		return null;
	}
	if (block.waterlogged) {
		if (currentName !== "water" || y < MIN_Y || y > maxBuildY || block.name === "kelp_plant") return null;
		const below = registry[getBlock(x, y - 1, z)];
		if (below?.occludes) return { x, y, z, state: block.first };
		if (block.name !== "kelp") return null;
		if (below?.name === "kelp_plant") return { x, y, z, state: block.first };
		if (below?.name === "kelp") {
			const stem = registry.findIndex(state => state.name === "kelp_plant");
			if (stem >= 0) return { x, y, z, state: block.first, lower: { x, y: y - 1, z, state: stem } };
		}
		return null;
	}
	if (block.model === "torch") {
		if (!["air", "short_grass", "water", "flowing_water"].includes(currentName)) return null;
		const state = torchPlacement?.(hit);
		return state ? { x, y, z, state } : null;
	}
	if (block.model === "ladder" || block.model === "lantern") {
		if (!["air", "short_grass", "water", "flowing_water"].includes(currentName)) return null;
		if (block.model === "ladder") {
			if (hit.face < 2 || !hasFullFace?.(hit.x, hit.y, hit.z, hit.face)) return null;
			return { x, y, z, state: block.first + hit.face - 2 };
		}
		const hanging = hit.face === 0;
		if (!hasFullFace?.(x, y + (hanging ? 1 : -1), z, hanging ? 0 : 1)) return null;
		return { x, y, z, state: block.first + Number(hanging) };
	}
	let state = block.stateName.endsWith("[persistent=true]") ? selected : block.first;
	if (stairs || bed || door || axial || facingStride) {
		const normalized = ((yaw % 360) + 360) % 360;
		const quadrant = Math.floor((normalized + 45) / 90) % 4;
		// Door offsets reverse the facing used by stairs and beds.
		state += axial ? 1 - quadrant % 2 : door || facingStride
			? [0, 3, 1, 2][quadrant] * (facingStride ?? 4) : [2, 4, 0, 6][quadrant];
	}
	if (block.name === "barrel") state += (hit.face < 2 ? hit.face ^ 1 : hit.face) * 2;
	if (door && (y < MIN_Y || y >= maxBuildY || getBlock(x, y + 1, z) !== 0)) return null;
	if (slab || stairs) state += hit.face === 0 || (hit.face > 1 && hit.hitY >= 0.5) ? 1 : 0;
	if (slab && registry[current]?.first === block.first && current < block.first + 2 && current !== state) {
		state = block.first + 2;
	} else if (!["air", "water", "flowing_water"].includes(currentName) && !(door && currentName === "short_grass")) {
		return null;
	}
	if (block.model === "cross") {
		const below = registry[getBlock(x, y - 1, z)];
		if (farmlandCrops.has(block.name)) {
			if ((block.name !== "wheat" && hit.face !== 1) || currentName !== "air" || below?.name !== "farmland") return null;
		} else if (isSapling(block.name)) {
			if (!saplingSupports.has(below?.name)) return null;
		} else if (block.name === "dead_bush") {
			if (!below || (!deadBushSupports.has(below.name) && !below.name.endsWith("_terracotta"))) return null;
		} else if (!below?.occludes) return null;
	}
	return { x, y, z, state };
}

/** Right-click uses interactive blocks before placement, including with an empty hand. */
export function blockInteraction(blockName: string | undefined, shift: boolean): "open" | "place" {
    return (blockName === "crafting_table" || blockName === "furnace" || blockName === "chest"
        || blockName === "blast_furnace" || blockName === "smoker" || blockName === "barrel"
        || blockName === "bed" || blockName?.endsWith("_door") || JOB_SITE_BLOCKS.has(blockName ?? "")) && !shift ? "open" : "place";
}

export function canTill(heldName: string | undefined, blockName: string | undefined, aboveName: string | undefined): boolean {
	return (blockName === "grass_block" || blockName === "dirt") && aboveName === "air"
		&& heldName !== undefined && /^(wooden|stone|copper|iron|golden|diamond)_hoe$/.test(heldName);
}

export function canStrip(heldName: string | undefined, blockName: string | undefined): boolean {
	return heldName !== undefined && /^(wooden|stone|copper|iron|golden|diamond)_axe$/.test(heldName)
		&& blockName !== undefined && /^(oak|spruce|birch|jungle|acacia|dark_oak|cherry|mangrove|pale_oak)_log$/.test(blockName);
}

export function canFertilize(heldName: string | undefined, blockName: string | undefined, aboveName: string | undefined): boolean {
	return heldName === "bone_meal" && blockName !== undefined
		&& (isSapling(blockName) || (blockName === "grass_block" && aboveName === "air"));
}

export function usesFluidSourceRay(heldName: string | undefined): boolean {
	return heldName === "bucket" || heldName === "lily_pad";
}

export function canUseBerryBush(block: BlockStateInfo | undefined, state: number, heldName: string | undefined): boolean {
	if (block?.name !== "sweet_berry_bush") return false;
	const age = state - block.first;
	return age >= 2 || (age < 3 && heldName === "bone_meal");
}

/** Empty buckets use a fluid-source-inclusive hit. Filled buckets use a normal hit. */
export function bucketTarget(
    heldName: string, hit: RayHit | null,
    blockAt: (x: number, y: number, z: number) => Pick<BlockStateInfo, "name" | "washesAway"> | undefined,
    shift: boolean,
): [number, number, number] | null {
    if (!hit) return null;
    const { x, y, z, face } = hit;
    const target = blockAt(x, y, z);
    if (!shift && target?.name === "cauldron" && (heldName === "bucket" || heldName === "water_bucket")) return [x, y, z];
    if (heldName === "bucket") return target?.name === "water" || target?.name === "lava" ? [x, y, z] : null;
    const normal = FACE_NORMALS[face];
    const flow = heldName === "water_bucket" ? "flowing_water" : heldName === "lava_bucket" ? "flowing_lava" : null;
    if (!flow || !normal || blockInteraction(target?.name, shift) === "open") return null;
    if (target?.washesAway) return [x, y, z];
    const adjacent: [number, number, number] = [x + normal[0], y + normal[1], z + normal[2]];
    const current = blockAt(...adjacent);
    return current?.name === "air" || current?.name === flow || current?.washesAway ? adjacent : null;
}

const dyeNames = new Set(["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
	"light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"].map(color => `${color}_dye`));

/** Mob interactions take priority over block and item actions. */
export function useEntityTarget(held: string | undefined,
	target?: { id: number; kind: MobKind; baby?: boolean; profession?: number }): number | null {
	if (!target) return null;
	if (target.kind === 3) {
		// The server validates the rest. A lamb takes dye but cannot be sheared or fed.
		if (held === undefined) return null;
		return dyeNames.has(held) || (!target.baby && (held === "shears" || held === "wheat")) ? target.id : null;
	}
	if (target.kind === 10) {
		if (target.baby) return null;
		if (target.profession || (held !== undefined && villagerFoodNames.has(held))) return target.id;
	}
	if (target.kind === 15 && held === "bowl" && !target.baby) return target.id;
	return held === "shears" ? target.id : null;
}
