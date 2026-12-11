import type { ArmorSlot, ItemInfo, MobKind } from "../client-core.ts";
import type { MobBone, MobCube, Vec3 } from "./model.ts";

export const fishNames = ["cod", "salmon", "pufferfish"] as const;
export const fishHitboxes = {
	18: { width: 0.5, height: 0.3 },
	19: { width: 0.7, height: 0.4 },
	20: { width: 0.7, height: 0.7 },
} as const;

export function isFishKind(kind: MobKind): kind is keyof typeof fishHitboxes {
	return Object.hasOwn(fishHitboxes, kind);
}

/** MobKind follows protocol order. */
export const mobNames = ["cow", "pig", "chicken", "sheep", "zombie", "skeleton", "creeper", "spider", "squid", "bat", "villager",
	"husk", "stray", "drowned", "cave_spider", "mooshroom", "glow_squid", "zombie_villager", ...fishNames] as const;
export const variantMobBases = {
	husk: "zombie", stray: "skeleton", drowned: "zombie", cave_spider: "spider", mooshroom: "cow",
	glow_squid: "squid", zombie_villager: "zombie",
} as const satisfies Partial<Record<typeof mobNames[number], typeof mobNames[number]>>;
export const entityNames = [...mobNames, "player", "fishing_hook"] as const;
export type EntityName = typeof entityNames[number];
// IDs match the protocol's VillagerProfession and VillagerBiome.
export const villagerProfessions = ["unemployed", "armorer", "weaponsmith", "toolsmith", "butcher",
	"cartographer", "fletcher", "librarian", "stonemason", "leatherworker", "fisherman", "shepherd", "farmer", "cleric"] as const;
export const villagerBiomes = ["plains", "desert", "jungle", "savanna", "snow", "swamp", "taiga"] as const;
export const villagerProfessionAssets = villagerProfessions.slice(1).map(name => `villager/professions/${name}` as const);
export const villagerBiomeAssets = villagerBiomes.map(name => `villager/biomes/biome_${name}` as const);
export const villagerClothingAssets = [...villagerProfessionAssets, ...villagerBiomeAssets];
export const babyVillagerBiomeAssets = villagerBiomes.map(name => `villager/baby/biome_${name}` as const);
export const babyVillagerAssets = ["villager/baby", ...babyVillagerBiomeAssets] as const;

export const entityAssetKeys = [...entityNames, "sheep/sheared", "sheep/baby", "player/slim", ...villagerClothingAssets, ...babyVillagerAssets] as const;
export type EntityAssetKey = typeof entityAssetKeys[number];

const armorMaterials = ["leather", "copper", "iron", "gold", "diamond"] as const;
type ArmorMaterial = typeof armorMaterials[number];
export type ArmorSkin = `models/armor/${ArmorMaterial}_${1 | 2}`;
export const armorSkinSize = [64, 32] as const;
const armorSkin = (material: ArmorMaterial, sheet: 1 | 2): ArmorSkin => `models/armor/${material}_${sheet}`;
export const armorSkins = armorMaterials.flatMap(material => [armorSkin(material, 1), armorSkin(material, 2)]);

export function itemArmorSkin({ name, armor }: ItemInfo): ArmorSkin | undefined {
	if (!armor) return;
	const prefix = name.split("_", 1)[0];
	const material = armorMaterials.find(material => material === (prefix === "golden" ? "gold" : prefix));
	if (material) return armorSkin(material, armor.slot === 2 ? 2 : 1);
}

const headUv = [0, 0] as const, bodyUv = [16, 16] as const;
const armUv = [40, 16] as const, legUv = [0, 16] as const;
const armorParts: ReadonlyMap<string, readonly (readonly [ArmorSlot, number, readonly [number, number]])[]> = new Map([
	["head", [[0, 1, headUv]]],
	["body", [[1, 1.01, bodyUv], [2, 0.5, bodyUv]]],
	["rightArm", [[1, 1, armUv]]], ["leftArm", [[1, 1, armUv]]],
	["rightLeg", [[2, 0.49, legUv], [3, 1, legUv]]],
	["leftLeg", [[2, 0.49, legUv], [3, 1, legUv]]],
]);

export function playerArmorCubes(bone: MobBone): { slot: ArmorSlot; cube: MobCube }[] {
	const parts = armorParts.get(bone.name);
	if (!parts || bone.neverRender) return [];
	return (bone.cubes ?? []).flatMap(cube => parts.map(([slot, inflate, uv]) => ({
		slot, cube: { ...cube, inflate, uv, mirror: bone.name.startsWith("left") },
	})));
}

const quadrupedWalk = (pitch: number) => ({ leg0: pitch, leg1: -pitch, leg2: -pitch, leg3: pitch });
const humanoidWalk = (leg: number, arm: number) =>
	({ rightLeg: leg, leftLeg: -leg, rightArm: -arm, leftArm: arm });

interface Pose {
	walkPitch: Readonly<Partial<Record<string, number>>>;
	walkYaw?: Readonly<Partial<Record<string, number>>>;
	restRotation?: Readonly<Partial<Record<string, Vec3>>>;
	feetY?: number;
}

const basePoses = {
	cow: { walkPitch: quadrupedWalk(80) },
	pig: { walkPitch: quadrupedWalk(80) },
	chicken: { walkPitch: { leg0: 80, leg1: -80 } },
	sheep: { walkPitch: quadrupedWalk(0.32 * 180 / Math.PI) },
	zombie: {
		walkPitch: { rightLeg: 25, leftLeg: -25 },
		restRotation: { rightArm: [-90, -5.73, 2.865], leftArm: [-90, 5.73, -2.865] },
	},
	skeleton: { walkPitch: humanoidWalk(30, 21), restRotation: { rightArm: [-18, 0, 0] } },
	creeper: { walkPitch: quadrupedWalk(23) },
	spider: {
		walkPitch: {},
		// Opposite legs share an angle, so their tips sweep in opposite directions.
		walkYaw: { leg0: 18, leg1: 18, leg2: -18, leg3: -18, leg4: 18, leg5: 18, leg6: -18, leg7: -18 },
		restRotation: {
			leg0: [0, -45, 45], leg1: [0, 45, -45],
			leg2: [0, -22.5, 33.3], leg3: [0, 22.5, -33.3],
			leg4: [0, 22.5, 33.3], leg5: [0, -22.5, -33.3],
			leg6: [0, 45, 45], leg7: [0, -45, -45],
		},
	},
	squid: {
		// The model origin is the center of the body, 0.4 blocks above the hitbox floor.
		feetY: -6.4,
		walkPitch: Object.fromEntries(Array.from({ length: 8 }, (_, i) => [`tentacle${i + 1}`, 30])),
	},
	bat: {
		// Keep the tilted wingtips above the hitbox floor throughout their stroke.
		feetY: -2.25,
		walkPitch: {},
		walkYaw: { rightWing: 40, leftWing: -40, rightWingTip: 30, leftWingTip: -30 },
		restRotation: { body: [40, 0, 0] },
	},
	villager: { walkPitch: { leg0: 32, leg1: -32 }, restRotation: { arms: [-43, 0, 0], brim: [-90, 0, 0] } },
	cod: { walkPitch: {} },
	salmon: { walkPitch: {} },
	pufferfish: { walkPitch: {} },
	fishing_hook: { walkPitch: {}, feetY: 0 },
	player: { walkPitch: humanoidWalk(25, 20) },
} satisfies Record<Exclude<EntityName, keyof typeof variantMobBases>, Pose>;

export const entityPoses: Readonly<Record<EntityName, Pose>> = {
	...basePoses,
	husk: basePoses.zombie,
	stray: basePoses.skeleton,
	drowned: basePoses.zombie,
	cave_spider: basePoses.spider,
	mooshroom: basePoses.cow,
	glow_squid: basePoses.squid,
	zombie_villager: basePoses.zombie,
};

export const skeletonBow = { bone: "rightItem", texture: "bow", grip: [5.5, 6.5], rotation: [28, 24, 0] as Vec3 } as const;

// Index = WoolColor. Each value is the mean of the official wool block image divided by the white wool mean, times 255.
export const fleeceColors = [
	[255, 255, 255], [68, 74, 77], [125, 77, 44], [22, 23, 28],
	[255, 127, 21], [207, 74, 194], [63, 189, 234], [255, 214, 43],
	[122, 200, 28], [255, 153, 186], [155, 153, 145], [23, 149, 157],
	[133, 46, 186], [58, 62, 170], [93, 118, 30], [176, 42, 37],
] as const;

export function sheepPixels(source: Uint8Array, woolColor: number): Uint8Array {
	const color = fleeceColors[woolColor] ?? fleeceColors[0];
	const pixels = source.slice();
	for (let i = 0; i < pixels.length; i += 4) {
		// The sheep TGA uses alpha as a dye mask. 0 is empty, 255 accepts color,
		// and low nonzero values mark visible, mostly untinted face and hoof pixels.
		const mask = pixels[i + 3];
		if (mask === 0) continue;
		for (let channel = 0; channel < 3; channel++) {
			pixels[i + channel] = Math.round(pixels[i + channel] * (1 - (mask / 255) * (1 - color[channel] / 255)));
		}
		pixels[i + 3] = 255;
	}
	return pixels;
}

export function spiderPixels(source: Uint8Array): Uint8Array {
	const pixels = source.slice();
	// Bedrock's spider TGA gives its red eyes an alpha of 3. Keep them visible in the shared cutout shader.
	for (let i = 3; i < pixels.length; i += 4) {
		if (pixels[i] === 3) pixels[i] = 255;
	}
	return pixels;
}
