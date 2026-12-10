import type { ArrowEntity, MobKind } from "../client-core.ts";
import type { BlockStateInfo } from "../placement.ts";
import type { InventoryScreenKind } from "../inventory-screen.ts";
import { right, type Vec3 } from "../math.ts";

export type Material = "stone" | "wood" | "earth" | "sand" | "gravel" | "snow" | "glass" | "wool" | "plant" | "water" | "lava";

export function materialFor(block: string): Material {
	if (/(^|_)water$/.test(block)) return "water";
	if (/(^|_)lava$/.test(block)) return "lava";
	if (block.endsWith("_coral") || /(seagrass|kelp|leaves|flower|sapling|short_grass|tall_grass|wheat|fern|carrots|potatoes|beetroots|melon_vine|pumpkin_vine)(_|$)/.test(block)) return "plant";
	if (block === "sand" || block === "gravel") return block;
	if (block === "snow_block") return "snow";
	if (/(glass|ice)(_|$)/.test(block)) return "glass";
	if (/(^|_)wool$/.test(block)) return "wool";
	if (/(^|_)(grass_block|dirt|farmland)$/.test(block)) return "earth";
	if (/(^|_)(oak|spruce|birch|jungle|acacia|mangrove|cherry|wood|log|planks|torch)(_|$)/.test(block)
		|| block === "crafting_table" || block === "melon" || block === "pumpkin") return "wood";
	return "stone";
}

type BlockSound = { kind: "break" | "place" | "dig" | "step" | "jump" | "land"; material: Material };
type MobSound = { kind: "mobAmbient" | "mobHurt" | "mobDeath"; mob: MobKind };
export const armorMaterials = { leather: "leather", copper: "copper", iron: "iron", golden: "gold", diamond: "diamond" } as const;
type ArmorMaterial = typeof armorMaterials[keyof typeof armorMaterials] | "generic";
export type AmbientSound = { kind: "lavaPop" | "lavaAmbient" | "waterAmbient" | "fire" | "cave" };
export type SynthesizedSound = BlockSound | MobSound | { kind: "armorEquip"; material: ArmorMaterial } | {
	kind: "playerHurt" | "eat" | "death" | "pickup" | "arrowShoot" | "arrowStick" | "arrowHit" | "eggThrow" | "eggBreak" | "fuse" | "explosion" | "toolBreak" | "shear" | "dye" | "swordSwing" | "click";
} | {
	kind: "fallBig" | "fallSmall" | "splash" | "chestOpen" | "chestClose";
} | {
	kind: "bubblePop" | "screenOpen" | "screenClose" | "pageTurn";
} | {
	kind: "doorOpen" | "doorClose"; cherry: boolean;
};
export type Sound = SynthesizedSound | AmbientSound | { kind: "fizz" | "villagerYes" };

export function shouldPlayBubblePop(before: number | null, after: number, dead: boolean): boolean {
	return !dead && before !== null && after < before;
}

export function inventoryScreenSounds(before: InventoryScreenKind | null, after: InventoryScreenKind | null): Sound[] {
	const group = (kind: InventoryScreenKind | null) => kind === 3 ? "chest" : kind === null ? null : "inventory";
	const previousGroup = group(before), nextGroup = group(after);
	if (previousGroup === nextGroup) return [];
	const sounds: Sound[] = [];
	if (previousGroup) sounds.push({ kind: previousGroup === "chest" ? "chestClose" : "screenClose" });
	if (nextGroup) sounds.push({ kind: nextGroup === "chest" ? "chestOpen" : "screenOpen" });
	return sounds;
}

export function containsWater(block?: Pick<BlockStateInfo, "name" | "waterlogged">): boolean {
	return block?.waterlogged === true || block?.name === "water" || block?.name === "flowing_water";
}

export function isLava(block?: string): boolean {
	return block === "lava" || block === "flowing_lava";
}

export function blockSound(before: string | undefined, after: string | undefined, lavaFizz = false): Sound | null {
	if (!before || !after || before === after) return null;
	if (lavaFizz && isLava(before) && /^(obsidian|cobblestone|stone)$/.test(after)) return { kind: "fizz" };
	// The fluid simulation creates and removes flowing cells without a player edit.
	if (after.startsWith("flowing_") || (after === "air" && before.startsWith("flowing_"))) return null;
	return after === "air"
		? { kind: "break", material: materialFor(before) }
		: { kind: "place", material: materialFor(after) };
}

export function playerSounds(before: { health: number; food: number; dead: boolean },
	after: { health: number; food: number; dead: boolean }, sinceLanding = Infinity): Sound[] {
	if (before.dead) return [];
	const sounds: Sound[] = [];
	const damage = before.health - after.health;
	if (damage > 0) sounds.push({ kind: sinceLanding >= 0 && sinceLanding <= 400
		? damage >= 4 ? "fallBig" : "fallSmall" : "playerHurt" });
	if (after.food > before.food) sounds.push({ kind: "eat" });
	if (after.dead) sounds.push({ kind: "death" });
	return sounds;
}

export function creeperIgnited(before: number, after: number): boolean {
	// A newly streamed creeper can already have a partly burned fuse.
	return before === 0 && after === 1;
}

export function mobRemovalSound(mob: { kind: MobKind; fuse: number }, sinceHurt: number): Sound | null {
	if (mob.kind === 6 && mob.fuse >= 29) return { kind: "explosion" };
	if (sinceHurt <= 750) return { kind: "mobDeath", mob: mob.kind };
	return null;
}

export function arrowStopped(before: ArrowEntity, after: ArrowEntity): boolean {
	// A block impact keeps the flight direction for rendering. In flight the
	// velocity changes every tick through drag and gravity.
	return before.velocity.some(v => v !== 0) &&
		(after.velocity.every(v => v === 0) || after.velocity.every((v, i) => v === before.velocity[i]));
}

export function arrowHitPosition(arrow: ArrowEntity, targets: readonly Vec3[]): Vec3 | null {
	const [x, y, z] = arrow.position;
	const [dx, dy, dz] = arrow.velocity;
	const speedSquared = dx * dx + dy * dy + dz * dz;
	if (speedSquared === 0) return null;
	let closest: Vec3 | null = null;
	let bestDistance = 1.1;
	for (const [tx, ty, tz] of targets) {
		const t = Math.max(0, Math.min(1, ((tx - x) * dx + (ty - y) * dy + (tz - z) * dz) / speedSquared));
		const point: Vec3 = [x + dx * t, y + dy * t, z + dz * t];
		const distance = Math.hypot(tx - point[0], ty - point[1], tz - point[2]);
		if (distance < bestDistance) {
			bestDistance = distance;
			closest = point;
		}
	}
	return closest;
}

export const VOLUME_CONTROLS = ["master", "effects", "music"] as const;
export type Volumes = Record<typeof VOLUME_CONTROLS[number], number>;
export const DEFAULT_VOLUMES: Readonly<Volumes> = { master: 80, effects: 100, music: 60 };

export function effectKindGain(kind: Sound["kind"]): number {
	switch (kind) {
		case "dig": return 0.44;
		case "step":
		case "mobAmbient": return 0.55;
		case "place": return 0.82;
		case "bubblePop":
		case "jump":
		case "lavaAmbient":
		case "fire":
		case "cave": return 0.5;
		case "screenOpen":
		case "screenClose":
		case "land": return 0.7;
		case "pageTurn":
		case "lavaPop": return 0.6;
		case "waterAmbient": return 0.35;
		default: return 1;
	}
}

export function distanceGain(distance: number): number {
	return Math.max(0, 1 - distance / 32);
}

export function soundGain(volumes: Volumes, channel: "effects" | "music", distance = 0): number {
	return (volumes.master / 100) * (volumes[channel] / 100) * distanceGain(distance);
}

export function spatialSound(camera: { x: number; y: number; z: number; yaw: number }, source: Vec3) {
	const dx = source[0] - camera.x, dy = source[1] - camera.y, dz = source[2] - camera.z;
	const distance = Math.hypot(dx, dy, dz);
	const [rx, , rz] = right(camera.yaw);
	const lateral = dx * rx + dz * rz;
	return { distance, pan: lateral ? Math.max(-1, Math.min(1, lateral / distance)) : 0 };
}

export const MAX_VOICES = 24;

/** Number of existing voices to stop before starting one more. */
export function voicesToStop(active: number): number {
	return Math.max(0, active + 1 - MAX_VOICES);
}
