import { blockItemTint, type BlockItemTint } from "./block-tints.ts";
import type { ItemInfo, MobKind, PlayerSkin, RayHit, WoolColor } from "./client-core.ts";
import { boxInFrustum, forward, right } from "./math.ts";
import type { BlockStateInfo } from "./placement.ts";

import { armorSkins, armorSkinSize, babyVillagerBiomeAssets, entityPoses, fishHitboxes, fishNames, fleeceColors, isFishKind, mobNames, playerArmorCubes, sheepPixels, skeletonBow, spiderPixels, variantMobBases, villagerBiomeAssets, villagerProfessionAssets, type ArmorSkin, type EntityName } from "./mobs/catalog.ts";
import { cubeFaces, type MobAsset, type MobBone, type MobCube, type NativeImage, type Vec3 } from "./mobs/model.ts";
import { SKIN_SIZE, type SkinLayer } from "./mobs/player-skins.ts";
import { missingTile, TEX_SIZE } from "./textures.ts";

/** Interpolate in double precision before converting camera-relative vertices to f32. */
export function interpolateEntity(previous: readonly number[], current: readonly number[], elapsedMs: number): [number, number, number] {
	const t = Math.max(0, Math.min(1, elapsedMs / 50));
	return [0, 1, 2].map(axis => previous[axis] + (current[axis] - previous[axis]) * t) as [number, number, number];
}

// Foot-centered hitboxes, matching the server's MobSpec.
const mobHitboxes = [
	{ width: 0.9, height: 1.3 },
	{ width: 0.9, height: 0.9 },
	{ width: 0.4, height: 0.7 },
	{ width: 0.9, height: 1.3 },
	{ width: 0.6, height: 1.95 },
	{ width: 0.6, height: 1.99 },
	{ width: 0.6, height: 1.7 },
	{ width: 1.4, height: 0.9 },
	{ width: 0.8, height: 0.8 },
	{ width: 0.5, height: 0.9 },
	{ width: 0.6, height: 1.95 },
	{ width: 0.6, height: 1.95 },
	{ width: 0.6, height: 1.99 },
	{ width: 0.6, height: 1.95 },
	{ width: 0.7, height: 0.5 },
	{ width: 0.9, height: 1.3 },
	{ width: 0.8, height: 0.8 },
	{ width: 0.6, height: 1.95 },
	fishHitboxes[18], fishHitboxes[19], fishHitboxes[20],
] as const satisfies Record<MobKind, { width: number; height: number }>;

const babyVillagerHitbox = { width: 0.4, height: 0.95 };
const lambHitbox = { width: 0.45, height: 0.85 };

function mobHitbox({ kind, baby }: { kind: MobKind; baby?: boolean }) {
	if (baby && kind === 3) return lambHitbox;
	return kind === 10 && baby ? babyVillagerHitbox : mobHitboxes[kind];
}

interface TargetPosition {
	id: number;
	position: readonly [number, number, number];
}

interface MobPosition extends TargetPosition {
	kind: MobKind;
	baby?: boolean;
}

/** Find the first mob hit by a unit ray, using the server's foot-centered hitbox. */
export function aimedMob(origin: readonly number[], dir: readonly number[], mobs: readonly MobPosition[], reach: number): { id: number; distance: number } | null {
	return aimedEntity(origin, dir, mobs, reach, mobHitbox);
}

function aimedEntity<T extends TargetPosition>(origin: readonly number[], dir: readonly number[], entities: readonly T[], reach: number, hitbox: (entity: T) => { width: number; height: number }): { id: number; distance: number } | null {
	let closest: { id: number; distance: number } | null = null;
	for (const entity of entities) {
		const { id, position: [x, y, z] } = entity;
		const { width, height } = hitbox(entity);
		const half = width / 2;
		const min = [x - half, y, z - half];
		const max = [x + half, y + height, z + half];
		let near = 0;
		let far = reach;
		for (let axis = 0; axis < 3; axis++) {
			if (dir[axis] === 0) {
				if (origin[axis] < min[axis] || origin[axis] > max[axis]) far = -1;
			} else {
				const a = (min[axis] - origin[axis]) / dir[axis];
				const b = (max[axis] - origin[axis]) / dir[axis];
				near = Math.max(near, Math.min(a, b));
				far = Math.min(far, Math.max(a, b));
			}
			if (near > far) break;
		}
		if (near <= far && (!closest || near < closest.distance)) closest = { id, distance: near };
	}
	return closest;
}

export function mobBeforeBlock(origin: readonly number[], dir: readonly number[], mobs: readonly MobPosition[], reach: number, block: RayHit | null): number | null {
	const mob = aimedMob(origin, dir, mobs, reach);
	return mob && mob.distance < blockDistance(origin, dir, block) ? mob.id : null;
}

const playerHitbox = { width: 0.6, height: 1.8 };

export function playerBeforeTargets(origin: readonly number[], dir: readonly number[], players: readonly TargetPosition[], mobs: readonly MobPosition[], reach: number, block: RayHit | null): number | null {
	const player = aimedEntity(origin, dir, players, reach, () => playerHitbox);
	if (!player || player.distance >= blockDistance(origin, dir, block)) return null;
	const mob = aimedMob(origin, dir, mobs, reach);
	return !mob || player.distance < mob.distance ? player.id : null;
}

function blockDistance(origin: readonly number[], dir: readonly number[], block: RayHit | null): number {
	if (!block) return Infinity;
	// Recover the ray distance from the face of the selection box hit by Wasm.
	const axis = [1, 2, 0][block.face >> 1];
	const cell = [block.x, block.y, block.z];
	const face = (block.face & 1 ? block.max : block.min)[axis];
	return (cell[axis] + face - origin[axis]) / dir[axis];
}

export interface RenderItem {
	position: [number, number, number];
	texture: number;
	blockFaces?: readonly { name: string; texture: number }[];
	cellTint?: BlockItemTint | null;
	flat?: boolean;
	centered?: boolean;
	velocity?: Vec3;
	/** Sky light first, block light second; lightmap UVs use the reverse order. */
	light: [sky: number, block: number];
}

export interface RenderSprite {
	corners: readonly Vec3[];
	texture: number;
	shade?: number;
	light: readonly [number, number];
	uv?: readonly [number, number, number, number];
	tint?: readonly number[];
}

export interface RenderFishing {
	position: Vec3;
	tip?: Vec3;
	texture: number;
	biting: boolean;
	light: RenderItem["light"];
}

export function fishingRodTip(origin: Vec3, yaw: number, pitch: number, own: boolean): Vec3 {
	const [rx, , rz] = right(yaw);
	const [fx, fy, fz] = forward(yaw, own ? pitch : 0);
	const reach = own ? 0.72 : 0.16;
	return [origin[0] + rx * 0.34 + fx * reach,
		origin[1] + (own ? -0.24 : 0.95) + fy * reach,
		origin[2] + rz * 0.34 + fz * reach];
}

export function fishingSprites(bobber: RenderFishing, eye: Vec3, side: Vec3, up: Vec3): RenderSprite[] {
	const { position, tip, texture, biting, light } = bobber;
	const center: Vec3 = [position[0] - eye[0], position[1] - eye[1] - (biting ? 0.13 : 0), position[2] - eye[2]];
	const halfSize = 0.125;
	const corners: Vec3[] = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([x, y]) => [
		center[0] + halfSize * (x * side[0] + y * up[0]),
		center[1] + halfSize * (x * side[1] + y * up[1]),
		center[2] + halfSize * (x * side[2] + y * up[2]),
	]);
	const sprites = [{ corners, texture, light }];
	if (!tip) return sprites;

	const start: Vec3 = [tip[0] - eye[0], tip[1] - eye[1], tip[2] - eye[2]];
	const [dx, dy, dz] = center.map((value, axis) => value - start[axis]);
	// Cross the line with the view ray to keep the narrow quad facing the viewer.
	const [x, y, z] = start;
	const across: Vec3 = [dy * z - dz * y, dz * x - dx * z, dx * y - dy * x];
	const width = Math.hypot(...across);
	if (width < 1e-6) return sprites;
	const edge = (point: Vec3, sign: number): Vec3 => {
		const offset = sign * 0.008 / width;
		return [point[0] + offset * across[0], point[1] + offset * across[1], point[2] + offset * across[2]];
	};
	return [...sprites, {
		corners: [edge(start, -1), edge(center, -1), edge(center, 1), edge(start, 1)],
		texture, light, shade: -1,
	}];
}

export const MAX_RENDER_ITEMS = 1024;
export const ITEM_VERTEX_FLOATS = 10;

/** Biome-tinted drops use the item texture or the block's face materials. */
export function dropBlockFaces(item: ItemInfo, registry: readonly BlockStateInfo[], textureNames: readonly string[]): RenderItem["blockFaces"] {
	const faces = item.texture !== null ? [item.texture] : item.block === null ? undefined : registry[item.block]?.faces;
	if (!faces?.some(name => blockItemTint(name))) return undefined;
	return faces.map(name => ({ name, texture: textureNames.indexOf(name) }));
}

/** Preserve input order while leaving room for priority sprites. */
export function limitRenderItems(items: readonly RenderItem[], reservedSprites = 0): readonly RenderItem[] {
	return items.slice(0, Math.max(0, MAX_RENDER_ITEMS - reservedSprites));
}

const corners = [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1], [0, 1, 0], [1, 1, 0], [1, 1, 1], [0, 1, 1]];
// Down, up, north, south, west, east; counterclockwise from outside each face.
const faces = [[0, 1, 2, 3], [7, 6, 5, 4], [1, 0, 4, 5], [3, 2, 6, 7], [0, 3, 7, 4], [2, 1, 5, 6]];

export function writeSprite(out: number[], { corners, texture, light, shade = 1, uv = [0, 0, 1, 1], tint }: RenderSprite, drop = false): void {
	const [u0, v0, u1, v1] = uv;
	const packedTint = tint ? 1 + (tint[0] | tint[1] << 8 | tint[2] << 16) : 0;
	for (const index of [0, 1, 2, 0, 2, 3, 1, 0, 3, 1, 3, 2]) {
		out.push(...corners[index], [u0, u1, u1, u0][index], [v1, v1, v0, v0][index], shade, texture,
			(light[1] + 0.5) / 16, (light[0] + 0.5) / 16);
		if (drop) out.push(packedTint);
	}
}

function arrowCorners(position: Vec3, velocity: Vec3, camera: readonly number[]): Vec3[] {
	const [vx, vy, vz] = velocity;
	const length = Math.hypot(vx, vy, vz);
	const forward: Vec3 = length ? [vx / length, vy / length, vz / length] : [0, 0, 1];
	const origin: Vec3 = [position[0] - camera[0], position[1] - camera[1], position[2] - camera[2]];
	const across = ([x, y, z]: Vec3): Vec3 =>
		[forward[1] * z - forward[2] * y, forward[2] * x - forward[0] * z, forward[0] * y - forward[1] * x];
	let side = across(origin);
	if (Math.hypot(...side) < 1e-6) side = across(Math.abs(forward[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0]);
	const scale = 0.4 / Math.SQRT2;
	const sideLength = Math.hypot(...side);
	// The texture's shaft runs from bottom left to top right. Anchor the tip at the projectile.
	return [[0, 1], [1, 1], [1, 0], [0, 0]].map(([u, v]) => {
		const along = scale * (u - v - 0.75);
		const offset = scale * (u + v - 1) / sideLength;
		const coordinate = (axis: number) => origin[axis] + forward[axis] * along + side[axis] * offset;
		return [coordinate(0), coordinate(1), coordinate(2)];
	});
}

/** Visual animation only. Subtract the camera in f64 before writing f32 vertices. */
export function itemVertices(items: readonly RenderItem[], camera: readonly number[], timeMs: number, sprites: readonly RenderSprite[] = []): Float32Array {
	const out: number[] = [];
	const angle = timeMs / 2000, c = Math.cos(angle), s = Math.sin(angle);
	for (const item of items) {
		if (item.velocity) {
			writeSprite(out, { ...item, corners: arrowCorners(item.position, item.velocity, camera) }, true);
			continue;
		}
		const itemCorners = item.flat ? [[0,0,.5],[1,0,.5],[1,1,.5],[0,1,.5]] : corners;
		const itemFaces = item.flat ? [[0,1,2,3],[1,0,3,2]] : faces;
		const y = item.position[1] - camera[1];
		for (const [face, indices] of itemFaces.entries()) {
			const material = item.flat ? item.blockFaces?.[1] ?? item.blockFaces?.[0] : item.blockFaces?.[face];
			const rgb = material && blockItemTint(material.name, item.cellTint);
			// Zero marks untinted vertices. All RGB8 values plus one fit exactly in f32.
			const tint = rgb ? 1 + (rgb[0] | rgb[1] << 8 | rgb[2] << 16) : 0;
			for (const i of [0, 1, 2, 0, 2, 3]) {
				const vertex = itemCorners[indices[i]];
				const x = (vertex[0] - 0.5) * 0.25, z = (vertex[2] - 0.5) * 0.25;
				out.push(
					item.position[0] - camera[0] + x * c - z * s,
					item.centered ? y + (vertex[1] - 0.5) * 0.25 : y + vertex[1] * 0.25 + 0.04 + Math.sin(timeMs / 500) * 0.03,
					item.position[2] - camera[2] + x * s + z * c,
					[0, 1, 1, 0][i], [1, 1, 0, 0][i], (item.flat ? 1 : [0.5, 1, 0.8, 0.8, 0.6, 0.6][face]), material?.texture ?? item.texture,
					(item.light[1] + 0.5) / 16, (item.light[0] + 0.5) / 16, tint,
				);
			}
		}
	}
	for (const sprite of sprites.slice(0, MAX_RENDER_ITEMS - items.length)) writeSprite(out, sprite, true);
	return new Float32Array(out);
}

interface RenderPose {
	position: [number, number, number];
	yaw: number;
	moving: boolean;
	light: readonly [number, number];
	uv?: readonly [number, number, number, number];
	tint?: readonly number[];
}

export interface RenderMob extends RenderPose {
	kind: MobKind;
	swimming?: boolean;
	hurt: boolean;
	fuse?: number;
	burning?: boolean;
	woolColor?: WoolColor;
	sheared?: boolean;
	profession?: number;
	villagerBiome?: number;
	baby?: boolean;
}

export interface RenderPlayer extends RenderPose {
	id: number;
	self?: boolean;
	name: string;
	pitch: number;
	skin: PlayerSkin;
	armor?: readonly (ArmorSkin | undefined)[];
}

export function mobInFrustum(mob: RenderMob, eye: readonly number[], planes: Float32Array): boolean {
	const { kind, position: [x, y, z] } = mob;
	const { width, height } = mobHitbox(mob);
	// Animated limbs, held items and swelling can extend past the hitbox.
	const half = width / 2 + 1;
	const below = kind === 8 || kind === 16 ? 1.25 : 0.125;
	return boxInFrustum(planes, x - eye[0] - half, y - eye[1] - below, z - eye[2] - half,
		2 * half, height + 0.5 + below, 2 * half);
}

/** Cross two cutout sprites through the hitbox, leaving the upper body visible between tongues. */
export function flameVertices(mobs: readonly RenderMob[], camera: readonly number[], timeMs: number, firstFrame: number, frameCount: number): Float32Array {
	const out: number[] = [];
	const frame = Math.floor(timeMs / 90);
	for (const mob of mobs) {
		const { burning, position } = mob;
		if (!burning) continue;
		const [x, y, z] = position.map((value, axis) => value - camera[axis]);
		const { width, height } = mobHitbox(mob);
		const half = width * 0.62;
		for (const direction of [-1, 1]) {
			const dz = direction * half;
			writeSprite(out, {
				corners: [[x - half, y, z - dz], [x + half, y, z + dz],
					[x + half, y + height, z + dz], [x - half, y + height, z - dz]],
				texture: firstFrame + (frameCount ? (frame + (direction === 1 ? 1 : 0)) % frameCount : 0),
				light: [16, 16], // Above the lightmap range for emissive sprites.
			});
		}
	}
	return new Float32Array(out);
}

// Corners for each face in image order: top-left, top-right, bottom-right, bottom-left.
// The six rectangles in a Bedrock box UV net are west, front, east, back, top, bottom.
const skinFaceCorners = [
	[7, 4, 0, 3], [4, 5, 1, 0], [5, 6, 2, 1], [6, 7, 3, 2], [7, 6, 5, 4], [0, 1, 2, 3],
];
const skinFaceShades = [0.6, 0.8, 0.6, 0.8, 1, 0.5];

function compileCube(cube: MobCube, bone: MobBone, uvWidth: number, uvHeight: number, wideArmUv = false) {
	const inflate = cube.inflate ?? bone.inflate ?? 0;
	const points: Vec3[] = corners.map(([x, y, z]) =>
		[cube.origin[0] + x * (cube.size[0] + 2 * inflate) - inflate,
			cube.origin[1] + y * (cube.size[1] + 2 * inflate) - inflate,
			cube.origin[2] + z * (cube.size[2] + 2 * inflate) - inflate]);
	const bindPose = rotate(bone.pivot, bone.bind_pose_rotation, 0, point => point);
	const [x, y, z] = cube.origin, [w, h, d] = cube.size;
	const pose = rotate(cube.pivot ?? [x + w / 2, y + h / 2, z + d / 2], cube.rotation, 0, bindPose);
	// Legacy skins and armor pack four-pixel arm faces, even on a three-pixel arm.
	const rects = cubeFaces(wideArmUv ? { ...cube, size: [4, h, d] } : cube, bone.mirror);
	const vertices = skinFaceCorners.flatMap((indices, face) => {
		const rect = rects[face];
		if (!rect) return [];
		const [left, top, width, height] = rect;
		// Model -Z becomes game +Z. Reverse the winding so these quads still face out.
		return [0, 3, 2, 0, 2, 1].map(i => ({
			corner: indices[i], shade: skinFaceShades[face],
			u: (left + (i === 1 || i === 2 ? width : 0)) / uvWidth,
			v: (top + (i >= 2 ? height : 0)) / uvHeight,
		}));
	});
	return { points: points.map(pose), vertices };
}

type Transform = (point: Vec3) => Vec3;
const radians = Math.PI / 180;

function rotate(pivot: Vec3, rotation: Vec3 | undefined, stridePitch: number, parent: Transform, strideYaw = 0): Transform {
	const [pitch, yaw, roll] = rotation ?? [0, 0, 0];
	if (pitch + stridePitch === 0 && yaw + strideYaw === 0 && roll === 0) return parent;
	const [px, py, pz] = pivot;
	const rx = -(pitch + stridePitch) * radians, ry = -(yaw + strideYaw) * radians, rz = roll * radians;
	const cx = Math.cos(rx), sx = Math.sin(rx), cy = Math.cos(ry), sy = Math.sin(ry);
	const cz = Math.cos(rz), sz = Math.sin(rz);
	return ([x, y, z]) => {
		x -= px; y -= py; z -= pz;
		const y1 = cx * y - sx * z, z1 = sx * y + cx * z;
		const x2 = cy * x + sy * z1, z2 = cy * z1 - sy * x;
		return parent([px + cz * x2 - sz * y1, py + sz * x2 + cz * y1, pz + z2]);
	};
}

const playerOverlays = new Set(["hat", "jacket", "rightSleeve", "leftSleeve", "rightPants", "leftPants"]);

function compileMob(asset: MobAsset, name: EntityName, { height, width }: { height: number; width: number },
	atlasWidth: number, atlasHeight: number, layer: number,
	{ marker = false, fitHeight = false, custom }: { marker?: boolean; fitHeight?: boolean; custom?: "standard" | "legacySlim" }) {
	const animation = entityPoses[name];
	const poses: Transform[] = [];
	const restPoints: Vec3[] = [];
	const bones = asset.bones.map(bone => {
		const parent = asset.bones.findIndex(other => other.name === bone.parent);
		const [x, y, z] = bone.rotation ?? [0, 0, 0];
		const rest = animation.restRotation;
		const [pitch, yaw, roll] = rest && Object.hasOwn(rest, bone.name) ? rest[bone.name]! : [0, 0, 0];
		const rotation: Vec3 = [x + pitch, y + yaw, z + roll];
		const walkPitch = Object.hasOwn(animation.walkPitch, bone.name) ? animation.walkPitch[bone.name]! : 0;
		const tail = fishNames.some(fish => fish === name) && bone.name.toLowerCase().includes("tail");
		const walkYaw = tail ? 25 : animation.walkYaw && Object.hasOwn(animation.walkYaw, bone.name) ? animation.walkYaw[bone.name]! : 0;
		const swimYaw = (name === "squid" || name === "glow_squid") && walkPitch ? Math.atan2(-bone.pivot[0], bone.pivot[2]) / radians : undefined;
		const pose = rotate(bone.pivot, rotation, 0, poses[parent] ?? (point => point));
		poses.push(pose);
		const uvWidth = custom ? SKIN_SIZE : asset.uvWidth * atlasWidth / asset.texture.width;
		const uvHeight = custom ? SKIN_SIZE : asset.uvHeight * atlasHeight / asset.texture.height;
		const arm = bone.name === "rightArm" || bone.name === "leftArm";
		const legacyArm = custom === "legacySlim" && arm;
		const cubes = bone.neverRender ? [] : (bone.cubes ?? []).map(cube => compileCube(cube, bone, uvWidth, uvHeight, legacyArm));
		const clothing = name === "villager" && !marker && !bone.neverRender ? [0.06, 0.12].map(offset =>
			(bone.cubes ?? []).map(cube => compileCube({
				...cube, inflate: (cube.inflate ?? bone.inflate ?? 0) + offset,
			}, bone, uvWidth, uvHeight))) : [];
		const armor = name === "player" ? playerArmorCubes(bone).map(({ slot, cube }) => ({
			slot, cube: compileCube(cube, bone, atlasWidth, atlasHeight, arm),
		})) : [];
		for (const cube of cubes) restPoints.push(...cube.points.map(pose));
		return { bone, parent, rotation, walkPitch, walkYaw, swimYaw, cubes, armor, clothing };
	});
	const floats = bones.reduce((sum, { cubes }) => sum +
		cubes.reduce((count, cube) => count + cube.vertices.length * 9, 0), 0);
	const ys = restPoints.map(point => point[1]), zs = restPoints.map(point => point[2]);
	const floor = (marker ? undefined : animation.feetY) ?? Math.min(...ys);
	const modelScale = (name === "cave_spider" ? width / mobHitboxes[7].width : 1) / 16;
	const scale = marker ? 1 : fitHeight ? Math.min(modelScale, height / (Math.max(...ys) - floor)) : modelScale;
	const front = Math.min(...zs), back = Math.max(...zs);
	// Centre long models over the interaction box so a side view can target the head.
	const centerZ = Math.max(-front, back) * scale > width / 2 ? (front + back) / 2 : 0;
	// Blend the outer layer over the opaque body, while keeping the bone hierarchy in pose order.
	const drawOrder = bones.map((_, index) => index);
	if (custom) drawOrder.sort((a, b) => Number(playerOverlays.has(bones[a].bone.name)) - Number(playerOverlays.has(bones[b].bone.name)));
	return { bones, drawOrder, floats, scale, floor, centerZ, layer, marker, headScale: 1, hasBow: (name === "skeleton" || name === "stray") && !marker };
}

const markerSkin = { width: TEX_SIZE, height: TEX_SIZE, pixels: missingTile };
const fullUv = { uv: [0, 0] as const, uv_size: [TEX_SIZE, TEX_SIZE] as const };
const markerUv = { west: fullUv, north: fullUv, east: fullUv, south: fullUv, up: fullUv, down: fullUv };

function classicPlayerAsset(asset: MobAsset): MobAsset {
	// Previously imported packs also contain the merged legacy humanoid cubes and flags.
	const inheritedHat = asset.bones.some(bone => bone.name === "hat" && bone.neverRender && bone.cubes?.length === 2);
	if (!inheritedHat || !asset.bones.some(bone => bone.name === "jacket")) return asset;
	const replaced = new Set(["body", "head", "hat", "rightArm", "leftArm", "rightLeg", "leftLeg"]);
	return { ...asset, bones: asset.bones.map(bone => replaced.has(bone.name) && bone.cubes?.length === 2
		? { ...bone, cubes: bone.cubes.slice(1), mirror: false, neverRender: false }
		: bone) };
}

export function prepareEntityModels(assets: ReadonlyMap<string, MobAsset> = new Map(), art?: ReadonlyMap<string, Uint8Array>) {
	const [armorWidth, armorHeight] = armorSkinSize;
	const availableArmor = armorSkins.flatMap(path => {
		const pixels = art?.get(path);
		return pixels ? [[path, pixels] as const] : [];
	});
	const width = Math.max(availableArmor.length ? armorWidth : TEX_SIZE, ...Array.from(assets.values(), ({ texture }) => texture.width));
	const height = Math.max(availableArmor.length ? armorHeight : TEX_SIZE, ...Array.from(assets.values(), ({ texture }) => texture.height));
	const skins: NativeImage[] = [markerSkin];
	const classic = assets.get("player");
	const classicAsset = classic && classicPlayerAsset(classic);
	const slimAsset = assets.get("player/slim");
	const compile = (name: EntityName, hitbox: { width: number; height: number }, key: string = name, asset = assets.get(key)) => {
		if (!asset) {
			const { width: w, height: h } = hitbox;
			return compileMob({ texture: markerSkin, uvWidth: TEX_SIZE, uvHeight: TEX_SIZE, bones: [
				{ name: "marker", pivot: [0, 0, 0], cubes: [{ origin: [-w / 2, 0, -w / 2], size: [w, h, w], uv: markerUv }] },
			] }, name, hitbox, width, height, 0, { marker: true });
		}
		const layer = skins.length;
		if (name === "sheep") {
			const count = key === "sheep/sheared" ? 1 : fleeceColors.length;
			for (let color = 0; color < count; color++) {
				skins.push({ ...asset.texture, pixels: sheepPixels(asset.texture.pixels, color) });
			}
		} else if (name === "spider" || name === "cave_spider") {
			skins.push({ ...asset.texture, pixels: spiderPixels(asset.texture.pixels) });
		} else skins.push(asset.texture);
		return compileMob(asset, name, hitbox, width, height, layer, { fitHeight: name === "player" || name === "bat" || name === "villager" });
	};
	const mobs: ReturnType<typeof compile>[] = [];
	for (const [kind, name] of mobNames.entries()) {
		if (!assets.has(name) && Object.hasOwn(variantMobBases, name)) {
			const base = variantMobBases[name as keyof typeof variantMobBases];
			const model = mobs[mobNames.indexOf(base)];
			if (!model.marker) {
				mobs.push(name === "cave_spider" ? { ...model, scale: model.scale * mobHitboxes[14].width / mobHitboxes[7].width } : model);
				continue;
			}
		}
		mobs.push(compile(name, mobHitboxes[kind]));
	}
	const adultVillager = mobs[10];
	const babyVillager = assets.has("villager/baby") || adultVillager.marker
		? compile("villager", babyVillagerHitbox, "villager/baby")
		: { ...adultVillager, scale: adultVillager.scale * 0.5, headScale: 1.4 };
	const adultSheep = mobs[3];
	const lamb = assets.has("sheep/baby") || adultSheep.marker
		? compile("sheep", lambHitbox, "sheep/baby")
		: { ...adultSheep, scale: adultSheep.scale * 0.5, headScale: 1.4 };
	const clothingLayer = (key: string, baseKey = "villager") => {
		const texture = assets.get(key)?.texture;
		const base = assets.get(baseKey)?.texture;
		if (!texture || !base || texture.width !== base.width || texture.height !== base.height) return undefined;
		return skins.push(texture) - 1;
	};
	const babyVillagerBiomes = babyVillagerBiomeAssets.map(key => clothingLayer(key, "villager/baby"));
	const villagerBiomes = villagerBiomeAssets.map(key => clothingLayer(key));
	const villagerProfessions = villagerProfessionAssets.map(key => clothingLayer(key));
	const player = compile("player", playerHitbox, "player", classicAsset);
	const slimPlayer = slimAsset ? compile("player", playerHitbox, "player/slim", slimAsset) : player;
	const shearedSheep = compile("sheep", mobHitboxes[3], "sheep/sheared");
	const customModel = (asset: MobAsset, layout: "standard" | "legacySlim" = "standard") =>
		compileMob(asset, "player", playerHitbox, width, height, 0, { fitHeight: true, custom: layout });
	const customClassic = classicAsset && customModel(classicAsset);
	// The Bedrock slim template mirrors its left leg. Java skins use the UV as authored in the PNG.
	const slimCustomAsset = slimAsset && { ...slimAsset,
		bones: slimAsset.bones.map(bone => bone.name === "leftLeg" ? { ...bone, mirror: false } : bone),
	};
	const customSlim = slimCustomAsset && customModel(slimCustomAsset);
	const customSlimLegacy = slimCustomAsset && customModel(slimCustomAsset, "legacySlim");
	const armorLayers = new Map<ArmorSkin, number>();
	for (const [path, source] of availableArmor) {
		let pixels = source;
		if (path.startsWith("models/armor/leather_")) {
			pixels = pixels.slice();
			for (let i = 0; i < pixels.length; i += 4) {
				pixels[i] = Math.round(pixels[i] * 0x8b / 255);
				pixels[i + 1] = Math.round(pixels[i + 1] * 0x5a / 255);
				pixels[i + 2] = Math.round(pixels[i + 2] * 0x2b / 255);
			}
		}
		armorLayers.set(path, skins.length);
		skins.push({ width: armorWidth, height: armorHeight, pixels });
	}
	return { width, height, skins, armorLayers, mobs, player, slimPlayer, customClassic, customSlim, customSlimLegacy,
		shearedSheep, lamb, babyVillager, babyVillagerBiomes, villagerBiomes, villagerProfessions };
}

export function selectPlayerSkin(models: ReturnType<typeof prepareEntityModels>, skin: PlayerSkin, customLayer?: SkinLayer) {
	const slim = skin.kind === "alex" || (skin.kind === "custom" && skin.model === "slim");
	const custom = slim ? (customLayer?.legacy ? models.customSlimLegacy : models.customSlim) : models.customClassic;
	if (skin.kind === "custom" && skin.hash && custom && customLayer) {
		return { model: custom, layer: customLayer.layer, custom: true };
	}
	const model = slim ? models.slimPlayer : models.player;
	return { model, layer: model.layer, custom: false };
}

export function mobVertices(models: ReturnType<typeof prepareEntityModels>,
	mobs: readonly (RenderMob | RenderPlayer)[], camera: readonly number[], timeMs: number,
	sprites?: { output: RenderSprite[]; textures: ReadonlyMap<string, number> },
	playerSkins?: ReadonlyMap<number, ReturnType<typeof selectPlayerSkin>>, armorVertices?: number[]): Float32Array {
	const draws = mobs.map(mob => {
		if (!("kind" in mob)) return { ...(playerSkins?.get(mob.id) ?? selectPlayerSkin(models, mob.skin)), overlays: [] };
		if (mob.kind === 10 && mob.baby) {
			const model = models.babyVillager;
			return { model, layer: model.layer, overlays: [models.babyVillagerBiomes[mob.villagerBiome ?? 0]] };
		}
		if (mob.kind === 3 && mob.baby) {
			const model = models.lamb;
			return { model, overlays: [], layer: model.layer + (model.layer ? mob.woolColor ?? 0 : 0) };
		}
		const model = mob.kind === 3 && mob.sheared ? models.shearedSheep : models.mobs[mob.kind];
		const overlays = mob.kind === 10 ? [models.villagerBiomes[mob.villagerBiome ?? 0]] : [];
		if (mob.kind === 10 && mob.profession) overlays.push(models.villagerProfessions[mob.profession - 1]);
		return { model, overlays, layer: model.layer + (model.layer && mob.kind === 3 && !mob.sheared ? mob.woolColor ?? 0 : 0) };
	});
	const out = new Float32Array(draws.reduce((sum, { model, overlays }) => sum + model.floats * (1 + overlays.filter(layer => layer !== undefined).length), 0));
	let i = 0;
	for (const [index, mob] of mobs.entries()) {
		const { model: { bones, drawOrder, scale, floor, centerZ, marker, headScale, hasBow }, layer: skinLayer, overlays } = draws[index];
		const headPitch = "pitch" in mob ? mob.pitch : 0;
		const fuse = Math.min(("fuse" in mob ? mob.fuse : undefined) ?? 0, 30);
		const swell = marker ? 1 : 1 + 0.2 * fuse / 30;
		const flash = Math.floor(fuse / 4) % 2 === 1;
		const drawn = scale * swell;
		const yaw = marker ? 0 : mob.yaw * radians;
		const c = Math.cos(yaw) * drawn, s = Math.sin(yaw) * drawn;
		const [ox, oy, oz] = mob.position.map((value, axis) => value - camera[axis]);
		const world: Transform = ([x, y, z]) => [ox + c * x + s * (z - centerZ), oy + (y - floor) * drawn, oz + s * x - c * (z - centerZ)];
		const glowSquid = "kind" in mob && mob.kind === 16;
		const squid = glowSquid || ("kind" in mob && mob.kind === 8);
		const bat = "kind" in mob && mob.kind === 9;
		const stride = "kind" in mob && isFishKind(mob.kind) ? (mob.swimming ? Math.sin(timeMs * 2 * Math.PI / 500) : 0)
			: bat ? Math.sin(timeMs * 2 * Math.PI / 250)
			: mob.moving ? (squid ? (1 - Math.cos(timeMs / 100)) / 2 : Math.sin(timeMs / 100)) : 0;
		const shadeSign = "hurt" in mob && mob.hurt ? -1 : 1;
		// Like emissive sprites, a coordinate above the lightmap range bypasses lighting.
		const blockLight = glowSquid ? 1 : (mob.light[1] + 0.5) / 16;
		const skyLight = (mob.light[0] + 0.5) / 16;
		const poses: Transform[] = [];
		for (const { bone, parent, rotation, walkPitch, walkYaw, swimYaw } of bones) {
			const pitch = walkPitch * stride + (bone.name === "head" ? headPitch : 0);
			const base = parent < 0 ? world : poses[parent];
			let pose: Transform;
			if (swimYaw !== undefined && pitch !== 0) {
				// Pitch away from the body while preserving the pack's rest rotation.
				const spread = rotate(bone.pivot, [0, swimYaw, 0], pitch, base);
				const radial = rotate(bone.pivot, [0, -swimYaw, 0], 0, spread);
				pose = rotate(bone.pivot, rotation, 0, radial);
			} else {
				pose = rotate(bone.pivot, rotation, pitch, base, walkYaw * stride);
			}
			if (headScale !== 1 && bone.name === "head") {
				const headPose = pose;
				const [px, py, pz] = bone.pivot;
				pose = ([x, y, z]) => headPose([px + (x - px) * headScale, py + (y - py) * headScale, pz + (z - pz) * headScale]);
			}
			poses.push(pose);
			if (sprites && hasBow && bone.name === skeletonBow.bone) {
				const texture = sprites.textures.get(skeletonBow.texture);
				if (texture !== undefined) {
					const [x, y, z] = bone.pivot;
					const [u, v] = skeletonBow.grip;
					const gripPose = rotate(bone.pivot, skeletonBow.rotation, 0, pose);
					sprites.output.push({
						corners: [[0, 16], [16, 16], [16, 0], [0, 0]].map(([col, row]) =>
							gripPose([x, y + v - row, z + col - u])),
						texture, light: mob.light,
					});
				}
			}
		}
		const armor = "armor" in mob ? mob.armor : undefined;
		const writeCube = (cube: ReturnType<typeof compileCube>, pose: Transform, layer: number, target: Float32Array | number[], offset: number) => {
			const points = cube.points.map(pose);
			for (const vertex of cube.vertices) {
				const [x, y, z] = points[vertex.corner];
				target[offset++] = x;
				target[offset++] = y;
				target[offset++] = z;
				target[offset++] = vertex.u;
				target[offset++] = vertex.v;
				const shade = vertex.shade * shadeSign;
				target[offset++] = flash ? shade + Math.sign(shade) * 2 : shade;
				target[offset++] = layer;
				target[offset++] = blockLight;
				target[offset++] = skyLight;
			}
			return offset;
		};
		for (const boneIndex of drawOrder) {
			const bone = bones[boneIndex];
			const pose = poses[boneIndex];
			for (const cube of bone.cubes) i = writeCube(cube, pose, skinLayer, out, i);
			if (!armor || !armorVertices) continue;
			for (const { slot, cube } of bone.armor) {
				const skin = armor[slot];
				const layer = skin && models.armorLayers.get(skin);
				if (layer !== undefined) writeCube(cube, pose, layer, armorVertices, armorVertices.length);
			}
		}
		for (const [overlay, layer] of overlays.entries()) {
			if (layer === undefined) continue;
			for (const boneIndex of drawOrder) {
				for (const cube of bones[boneIndex].clothing[overlay] ?? []) {
					i = writeCube(cube, poses[boneIndex], layer, out, i);
				}
			}
		}
	}
	return out;
}
