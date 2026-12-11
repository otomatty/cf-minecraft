import { digVertices, type RenderDig } from "./dig.ts";
// WebGPU renderer for chunk sections.
//
// Fidelity notes (what matches the game, what does not yet):
// * Colour maths happen in gamma space with nearest-neighbour magnification
//   and linear mip blending, like the original fixed pipeline.
// * Directional face shading 1.0 / 0.5 / 0.8 / 0.6 and the ambient occlusion
//   brightness steps are the game's values.
// * Per-vertex sky/block light samples a time-dependent lightmap.
//
// Precision: vertices are small integers relative to their section, and the
// section origin is subtracted from the camera's block position in integer
// arithmetic before anything becomes a float. Rendering stays exact at the
// world border.

import { fishingSprites, flameVertices, ITEM_VERTEX_FLOATS, itemVertices, limitRenderItems, MAX_RENDER_ITEMS, mobInFrustum, mobVertices, prepareEntityModels, selectPlayerSkin, type RenderFishing, type RenderItem, type RenderMob, type RenderPlayer, type RenderSprite } from "./entities.ts";
import { MAX_CUSTOM_SKINS, PlayerSkinCache, SKIN_SIZE } from "./mobs/player-skins.ts";
import type { TintRect } from "./tint-map.ts";
import { fixedBlockTint, leafTextures, tintedLeafTextures } from "./block-tints.ts";
import { flowerNames, isSapling } from "./placement.ts";
import { quadCenters, sortSections, sortedQuadIndices, splitMeshLayers, updateTranslucentSort, type LayerCounts, type Point } from "./mesh-layers.ts";
import { MAX_PARTICLES, particleVertices, type Particle } from "./particles.ts";
import { DEFAULT_BRIGHTNESS, lightmap, skyState } from "./sky.ts";
import { cloudMesh, CLOUD_TEXTURE_SIZE, CLOUD_VERTEX_FLOATS, visibleCloudTiles } from "./cloud-mesh.ts";
import { MAX_PRECIPITATION_VERTICES, PRECIPITATION_VERTEX_FLOATS, PRECIPITATION_VERTICES_PER_DROP, precipitationVertices, type PrecipitationField } from "./precipitation.ts";
import { type RayHit, MIN_Y, WORDS_PER_QUAD } from "./client-core.ts";
import { boxInFrustum, forward, right, frustumPlanes, viewProjection, type Vec3 } from "./math.ts";
import { downsample, missingTile, TEX_SIZE, WATER_FRAME_COUNT, type TextureLayout } from "./textures.ts";
import { crackPaths, effectNames, moonSheetOrder, type EffectName, type TexturePack } from "./texture-pack.ts";
import type { PlayerNames } from "./player-names.ts";

const MAX_SECTIONS = 16384;
/** A fence has a post and up to eight rails, with six faces per box. */
const MAX_QUADS = 4096 * 54;
const GLOBALS_BYTES = 272;
const MIP_LEVELS = 5;

export const FOV_Y = 70;
const NEAR = 0.05;
export const CLOUD_HEIGHT = 192;
export const CLOUD_THICKNESS = 4;

export interface CloudSide {
	before: boolean;
	after: boolean;
	clipY?: number;
}

/** Draw a section on both sides of the cloud pass when it straddles the split height. */
export function translucentCloudSide(sectionY: number, cameraY: number,
	base = CLOUD_HEIGHT, top = CLOUD_HEIGHT + CLOUD_THICKNESS): CloudSide {
	if (cameraY >= base && cameraY < top) return { before: true, after: false };
	const cameraBelow = cameraY < base;
	const plane = cameraBelow ? base : top;
	if (sectionY < plane && plane < sectionY + 16) return { before: true, after: true, clipY: plane };
	const before = cameraBelow ? sectionY >= plane : sectionY + 16 <= plane;
	return { before, after: !before };
}

const TERRAIN_WGSL = /* wgsl */ `
struct Globals {
	viewProj: mat4x4<f32>,
	camBlock: vec4<i32>,
	camFrac: vec4<f32>,
	fogColor: vec4<f32>,
	fogRange: vec4<f32>,
	waterLayers: vec4<u32>,
	skyColor: vec4<f32>,
	sunset: vec4<f32>,
	celestial: vec4<f32>,
	forward: vec4<f32>,
	right: vec4<f32>,
	up: vec4<f32>,
	skyCamera: vec4<f32>,
	cloudOrigin: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> origins: array<vec4<i32>>;
@group(0) @binding(2) var tex: texture_2d_array<f32>;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var lightTex: texture_2d<f32>;
@group(0) @binding(5) var lightSampler: sampler;
@group(0) @binding(6) var tintTex: texture_2d_array<f32>;
@group(0) @binding(7) var tintSampler: sampler;
@group(0) @binding(8) var<storage, read> materialLayers: array<u32>;
@group(0) @binding(9) var texOverflow: texture_2d_array<f32>;
@group(0) @binding(10) var texLast: texture_2d_array<f32>;

fn materialLayer(layer: u32) -> u32 {
	if (layer < arrayLength(&materialLayers)) { return materialLayers[layer]; }
	return layer;
}

struct VOut {
	@builtin(position) pos: vec4<f32>,
	@location(0) uv: vec2<f32>,
	@location(1) shade: f32,
	@location(2) rel: vec3<f32>,
	@location(3) @interpolate(flat) layer: u32,
	@location(4) @interpolate(perspective, center) tintColor: vec3<f32>,
	@location(5) light: vec2<f32>,
};

// Recover the owning cube from its face and unrotated UV, so all four vertices
// choose the same turn, including faces on section boundaries and at negative coordinates.
fn rotatedBlockUV(world: vec3<i32>, face: u32, uv: vec2<f32>) -> vec2<f32> {
	var corner: vec3<f32>;
	switch face {
		case 0u: { corner = vec3<f32>(uv.x, 0.0, 1.0 - uv.y); }
		case 1u: { corner = vec3<f32>(uv.x, 1.0, uv.y); }
		case 2u: { corner = vec3<f32>(1.0 - uv.x, 1.0 - uv.y, 0.0); }
		case 3u: { corner = vec3<f32>(uv.x, 1.0 - uv.y, 1.0); }
		case 4u: { corner = vec3<f32>(0.0, 1.0 - uv.y, uv.x); }
		default: { corner = vec3<f32>(1.0, 1.0 - uv.y, 1.0 - uv.x); }
	}
	let p = bitcast<vec3<u32>>(world - vec3<i32>(corner));
	let seed = (p.x * 374761393u) ^ (p.y * 668265263u) ^ (p.z * 2246822519u) ^ face;
	switch (((seed ^ (seed >> 13u)) * 1274126177u) >> 30u) {
		case 1u: { return vec2<f32>(1.0 - uv.y, uv.x); }
		case 2u: { return vec2<f32>(1.0) - uv; }
		case 3u: { return vec2<f32>(uv.y, 1.0 - uv.x); }
		default: { return uv; }
	}
}

fn sunflowerAngle(celestial: f32) -> f32 {
	let a = celestial * 6.283185307;
	let sunHeight = cos(a);
	let restAngle = 0.34906585; // 20 degrees above east.
	if (sunHeight <= -0.2) { return restAngle; }
	let sunAngle = atan2(max(0.0, sunHeight), -sin(a));
	return mix(restAngle, sunAngle, smoothstep(-0.2, 0.0, sunHeight));
}

@vertex
fn vs(@location(0) a: vec2<u32>, @builtin(instance_index) section: u32) -> VOut {
	var local = vec3<f32>(f32(a.x & 511u), f32((a.x >> 9u) & 511u), f32((a.x >> 18u) & 511u)) / 16.0;
	local.y -= f32(a.y >> 31u) / 9.0;
	let face = (a.x >> 27u) & 7u;
	let ao = (a.x >> 30u) & 3u;
	let flower = face >= 6u;
	var uv = vec2<f32>(f32((a.y >> 21u) & 31u), f32((a.y >> 26u) & 31u)) / 16.0;

	// Direction order: down, up, north, south, west, east.
	var faceShade = array<f32, 6>(0.5, 1.0, 0.8, 0.8, 0.6, 0.6);
	var aoShade = array<f32, 4>(0.4, 0.6, 0.8, 1.0);
	var shade: f32;
	if (flower) {
		let angle = sunflowerAngle(g.celestial.x);
		let normal = vec2<f32>(cos(angle), sin(angle));
		// The packed east-facing plane encodes its stem pivot in x, y and v.
		let offsetY = 0.5 - uv.y;
		let pivot = vec2<f32>(local.x, local.y - offsetY);
		let xy = pivot + vec2<f32>(-normal.y, normal.x) * offsetY;
		local = vec3<f32>(xy, local.z);
		let normalY = select(normal.y, -normal.y, face == 7u);
		shade = faceShade[5] * normal.x * normal.x
			+ select(faceShade[0], faceShade[1], normalY >= 0.0) * normalY * normalY;
	} else {
		shade = faceShade[face];
		// Crop water side UVs at the displaced height, including a strip's lower edge.
		if (face >= 2u) { uv.y += f32(a.y >> 31u) / 9.0; }
	}

	let rel = vec3<f32>(origins[section].xyz - g.camBlock.xyz) + local - g.camFrac.xyz;
	var out: VOut;
	out.pos = g.viewProj * vec4<f32>(rel, 1.0);
	out.uv = uv;
	out.shade = shade * aoShade[ao];
	out.rel = rel;
	let layer = a.y & 4095u;
	out.layer = materialLayer(layer);
	if (!flower && (__ISOTROPIC_FACE__)) {
		out.uv = rotatedBlockUV(origins[section].xyz + vec3<i32>(local), face, out.uv);
	}
	out.tintColor = vec3<f32>(1.0);
	if (((a.y >> 12u) & 1u) == 1u && out.layer == layer) {
		switch out.layer {
			__FIXED_TINT_CASES__
			default: {
				var tintLayer = 0;
				if (__LEAVES_LAYERS__) { tintLayer = 1; }
				if (out.layer == __WATER_LAYER__u || out.layer == __FLOW_LAYER__u) {
					tintLayer = 2;
					out.layer = select(g.waterLayers.x, g.waterLayers.y, out.layer == __FLOW_LAYER__u);
				}
				let worldXZ = vec2<f32>(origins[section].xz & vec2<i32>(1023)) + local.xz;
				let uv = worldXZ / 4.0 / 256.0;
				let step = 1.0 / 256.0;
				out.tintColor = (
					textureSampleLevel(tintTex, tintSampler, uv + vec2<f32>(-step, -step), tintLayer, 0.0).rgb +
					textureSampleLevel(tintTex, tintSampler, uv + vec2<f32>(step, -step), tintLayer, 0.0).rgb +
					textureSampleLevel(tintTex, tintSampler, uv + vec2<f32>(-step, step), tintLayer, 0.0).rgb +
					textureSampleLevel(tintTex, tintSampler, uv + vec2<f32>(step, step), tintLayer, 0.0).rgb
				) * 0.25;
			}
		}
	}
	out.light = (vec2<f32>(f32((a.y >> 17u) & 15u), f32((a.y >> 13u) & 15u)) + vec2<f32>(0.5)) / 16.0;
	return out;
}

override renderLayer: u32 = 0u;
// 0 = terrain, 1 = drops and cracks, 2 = mob skins, 3 = particles, 4 = custom player skins.
override entityPass: u32 = 0u;
// 0 = no clipping, 1 = keep below cloudClipY, 2 = keep at or above cloudClipY.
override cloudClip: u32 = 0u;
override cloudClipY: f32 = 0.0;

fn entityVertex(pos: vec3<f32>, uv: vec2<f32>, shade: f32, layer: f32, light: vec2<f32>) -> VOut {
	var out: VOut;
	out.pos = g.viewProj * vec4<f32>(pos, 1.0);
	out.rel = pos;
	out.uv = uv;
	out.shade = shade;
	out.layer = u32(layer);
	out.light = light;
	out.tintColor = vec3<f32>(1.0);
	return out;
}

@vertex
fn vsEntity(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) shade: f32, @location(3) layer: f32, @location(4) light: vec2<f32>) -> VOut {
	return entityVertex(pos, uv, shade, layer, light);
}

@vertex
fn vsDrop(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) shade: f32, @location(3) layer: f32, @location(4) light: vec2<f32>, @location(5) tint: f32) -> VOut {
	var out = entityVertex(pos, uv, shade, layer, light);
	out.layer = materialLayer(out.layer);
	if (tint > 0.0 && out.layer == u32(layer)) {
		out.tintColor = unpack4x8unorm(u32(tint) - 1u).rgb;
	}
	return out;
}

fn sampleAtlas(uv: vec2<f32>, layer: u32) -> vec4<f32> {
	let firstLayers = textureNumLayers(tex);
	let secondLayers = textureNumLayers(texOverflow);
	let thirdStart = firstLayers + secondLayers;
	let firstLayer = min(layer, firstLayers - 1u);
	let secondLayer = min(max(layer, firstLayers) - firstLayers, secondLayers - 1u);
	let thirdLayer = min(max(layer, thirdStart) - thirdStart, textureNumLayers(texLast) - 1u);
	// Sample the arrays in uniform control flow for implicit mip selection.
	let first = textureSample(tex, samp, uv, firstLayer);
	let second = textureSample(texOverflow, samp, uv, secondLayer);
	let third = textureSample(texLast, samp, uv, thirdLayer);
	return select(select(first, second, layer >= firstLayers), third, layer >= thirdStart);
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
	var pixel: vec4<f32>;
	if (entityPass == 3u) {
		// A layer holds 8 by 8 isolated frames. Clamp to the frame's own texels.
		let cell = vec2<u32>(in.layer % 8u, (in.layer / 8u) % 8u);
		let frameSize = textureDimensions(tex) / 8u;
		let texel = min(vec2<u32>(in.uv * vec2<f32>(frameSize)), frameSize - 1u);
		pixel = textureLoad(tex, vec2<i32>(cell * frameSize + texel), i32(in.layer / 64u), 0);
	} else {
		pixel = sampleAtlas(in.uv, in.layer);
	}
	// A negative shade in the item pass marks the solid fishing line.
	if (entityPass == 1u && in.shade < 0.0) { pixel = vec4<f32>(0.24, 0.24, 0.24, 1.0); }
	var color = pixel.rgb;
	var shade = in.shade;
	var grassSide = false;
	if (entityPass == 2u || entityPass == 4u) {
		// |shade| above 1.5 is the creeper's white flash, stacked on the red hurt tint.
		if (abs(shade) > 1.5) {
			color = mix(color, vec3<f32>(1.0), 0.5);
			shade = shade - sign(shade) * 2.0;
		}
		if (shade < 0.0) { color = mix(color, vec3<f32>(1.0, 0.12, 0.12), 0.5); }
	} else if (entityPass == 3u) {
		color *= shade;
	} else if (in.layer == __GRASS_SIDE_LAYER__u) {
		// RGB carries bare soil; alpha carries the turf's grayscale intensity.
		color += pixel.a * in.tintColor;
		grassSide = true;
	} else {
		color = color * in.tintColor;
	}
	if (entityPass != 3u) {
		color *= abs(shade);
	}
	if ((entityPass != 2u && entityPass != 3u) || in.light.x < 1.0) {
		color *= textureSampleLevel(lightTex, lightSampler, in.light, 0.0).rgb;
	}
	if (renderLayer == 1u && !(entityPass == 1u && grassSide) && select(pixel.a < 0.5, __DROP_ALPHA_TEST__, entityPass == 1u)) { discard; }
	if (cloudClip != 0u) {
		let worldY = in.rel.y + f32(g.camBlock.y) + g.camFrac.y;
		if ((cloudClip == 1u && worldY >= cloudClipY) || (cloudClip == 2u && worldY < cloudClipY)) { discard; }
	}
	let dist = max(length(in.rel.xz), abs(in.rel.y));
	let fog = smoothstep(g.fogRange.x, g.fogRange.y, dist);
	return vec4<f32>(mix(color, g.fogColor.rgb, fog), select(1.0, pixel.a, renderLayer == 2u));
}
`;

/** Resolve tint layers from the same ordered names used to upload the texture array. */
export function terrainShader({ names: textureNames, spriteStart }: TextureLayout): string {
	const matches = (names: string[]) => textureNames.flatMap((name, layer) =>
		names.includes(name) ? [`out.layer == ${layer}u`] : []).join(" || ") || "false";
	// Bedrock's blocks.json marks these cube faces as isotropic.
	const allFaces = matches(["dirt", "coarse_dirt", "sand", "snow_block"]);
	const caps = matches(["grass_block_top", "sandstone_top", "sandstone_bottom", ...leafTextures]);
	const fixedTintCases = textureNames.flatMap((name, layer) => {
		const tint = fixedBlockTint(name);
		if (!tint) return [];
		const rgb = tint.map(channel => (channel / 255).toFixed(6)).join(", ");
		return [`case ${layer}u: { out.tintColor = vec3<f32>(${rgb}); }`];
	}).join("\n");
	// Missing names use an impossible packed texture index rather than tinting layer zero.
	return TERRAIN_WGSL
		.replace("__ISOTROPIC_FACE__", `${allFaces} || (face <= 1u && (${caps}))`)
		.replace("__GRASS_SIDE_LAYER__", String(textureNames.indexOf("grass_block_side") >>> 0))
		.replace("__DROP_ALPHA_TEST__", dropAlphaTest({ names: textureNames, spriteStart }))
		.replace("__LEAVES_LAYERS__", matches([...tintedLeafTextures, "vine"]))
		.replace("__FIXED_TINT_CASES__", fixedTintCases)
		.replaceAll("__FLOW_LAYER__", String(textureNames.indexOf("water_flow") >>> 0))
		.replace("__WATER_LAYER__", String(textureNames.indexOf("water") >>> 0));
}

const cutoutBlockTextures = new Set([
	"glass", ...leafTextures, ...flowerNames, "short_grass",
	"fern", "deadbush", "short_dry_grass", "mushroom_brown", "mushroom_red",
	"sunflower_bottom", "sunflower_top", "sunflower_front", "sunflower_back", "tall_grass_bottom", "tall_grass_top",
	"large_fern_bottom", "large_fern_top", "rose_bush_bottom", "rose_bush_top",
	"seagrass_short", "kelp_top", "kelp_a", "waterlily", "vine", "bamboo_leaf",
	"pointed_dripstone_down_tip", "pointed_dripstone_up_tip", "cave_vines_body", "cave_vines_head_berries",
	"tube_coral", "brain_coral", "bubble_coral", "fire_coral", "horn_coral",
	"cactus_top", "cactus_side", "cactus_bottom", "cactus_flower", "reeds",
	"lilac_bottom", "lilac_top", "peony_bottom", "peony_top", "pink_petals", "wildflowers", "leaf_litter",
	"bush", "firefly_bush", "azalea_top", "azalea_side", "flowering_azalea_top", "flowering_azalea_side",
	"tube_coral_fan", "brain_coral_fan", "bubble_coral_fan", "fire_coral_fan", "horn_coral_fan",
	"small_amethyst_bud", "medium_amethyst_bud", "large_amethyst_bud", "amethyst_cluster",
	"wheat_sprout", "wheat_shoot", "wheat_green", "wheat_ripe",
	"lantern", "ladder",
	"grindstone_pivot", "grindstone_round", "grindstone_side",
	"stonecutter2_side", "stonecutter2_saw", "cauldron_top", "cauldron_bottom", "brewing_stand",
	"composter_top", "compost", "compost_ready",
]);

export function usesCutoutMips(layout: TextureLayout, layer: number): boolean {
	const name = layout.names[layer];
	return (layer >= layout.spriteStart && layer < layout.names.length) || cutoutBlockTextures.has(name)
		|| name?.endsWith("_stained_glass")
		|| isSapling(name ?? "")
		|| /^(door_.*_(lower|upper)|(cherry|mangrove)_door_(bottom|top))$/.test(name)
		|| /^(carrots|potatoes|beetroots|melon_vine|pumpkin_vine|sweet_berry_bush)_[0-3]$/.test(name);
}

export function dropAlphaTest({ names, spriteStart }: TextureLayout): string {
	return spriteStart < names.length
		? `(pixel.a <= 0.0 || (pixel.a < 0.5 && in.layer >= ${spriteStart}u && in.layer < ${names.length}u))`
		: "pixel.a <= 0.0";
}

const waterNames = ["water", "water_flow"];
const DEFAULT_MAX_TEXTURE_ARRAY_LAYERS = 256;
export const BLOCK_ATLAS_LABELS = ["block atlas", "block atlas overflow", "block atlas overflow 2"] as const;

export function textureArrayLayerCount(names: readonly string[]): number {
	const waterLayers = waterNames.some(name => names.includes(name)) ? waterNames.length * WATER_FRAME_COUNT : 0;
	return names.length + crackPaths.length + waterLayers + 1;
}

export function planTextureArrays(needed: number, adapterLimit: number) {
	if (needed > BLOCK_ATLAS_LABELS.length * adapterLimit) {
		throw new Error(`ブロック用テクスチャに ${needed} 層必要ですが、この WebGPU アダプターの上限は ${adapterLimit} 層です。`);
	}
	const firstLayers = Math.min(needed, adapterLimit);
	return {
		layers: Array.from({ length: Math.ceil(needed / adapterLimit) },
			(_, i) => Math.min(needed - i * adapterLimit, adapterLimit)),
		requiredLimit: firstLayers > DEFAULT_MAX_TEXTURE_ARRAY_LAYERS ? firstLayers : undefined,
	};
}

/** Resolve all pack-dependent renderer input before it is uploaded to WebGPU. */
export function preparePackTextures(names: readonly string[], pack?: TexturePack) {
	const tiles = names.map(name => pack?.tiles.get(name) ?? missingTile);
	const cracks = crackPaths.map(path => pack?.art.get(path));
	const water = waterNames.some(name => names.includes(name)) ? waterNames.flatMap(name => {
		const frames = pack?.waterFrames.get(name);
		return Array.from({ length: WATER_FRAME_COUNT }, (_, frame) =>
			frames?.length ? frames[frame % frames.length] : missingTile);
	}) : [];
	return {
		tiles, cracks, water,
		sun: pack?.art.get("environment/sun"),
		moon: pack?.art.get("environment/moon_phases"),
		clouds: pack?.art.get("environment/clouds"),
	};
}

const OUTLINE_WGSL = /* wgsl */ `
struct Globals {
	viewProj: mat4x4<f32>,
	camBlock: vec4<i32>,
	camFrac: vec4<f32>,
	fogColor: vec4<f32>,
	fogRange: vec4<f32>,
	waterLayers: vec4<u32>,
	skyColor: vec4<f32>,
	sunset: vec4<f32>,
	celestial: vec4<f32>,
	forward: vec4<f32>,
	right: vec4<f32>,
	up: vec4<f32>,
	skyCamera: vec4<f32>,
	cloudOrigin: vec4<f32>,
};
@group(0) @binding(0) var<uniform> g: Globals;

@vertex
fn vs(@location(0) rel: vec3<f32>) -> @builtin(position) vec4<f32> {
	return g.viewProj * vec4<f32>(rel, 1.0);
}

@fragment
fn fs() -> @location(0) vec4<f32> {
	return vec4<f32>(0.0, 0.0, 0.0, 0.4);
}
`;

// Fullscreen sky rays and the cloud mesh share the camera and fog uniforms.
const SKY_WGSL = TERRAIN_WGSL.slice(0, TERRAIN_WGSL.indexOf("@group(0) @binding(1)")) + /* wgsl */ `
@group(0) @binding(1) var art: texture_2d_array<f32>;
@group(0) @binding(2) var artSampler: sampler;
struct SkyOut {
	@builtin(position) pos: vec4<f32>,
	@location(0) ray: vec3<f32>,
};
@vertex fn vsSky(@builtin(vertex_index) id: u32) -> SkyOut {
	let p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
	var out: SkyOut;
	out.pos = vec4<f32>(p[id], 1.0, 1.0);
	out.ray = g.forward.xyz + g.right.xyz * p[id].x * g.skyCamera.x * g.skyCamera.y + g.up.xyz * p[id].y * g.skyCamera.x;
	return out;
}
// Integer hash with a fixed seed: stable world-space star positions on spherical cells.
fn hash(cell: vec2<u32>) -> u32 {
	var h = cell.x * 374761393u + cell.y * 668265263u + 10842u;
	h = (h ^ (h >> 13u)) * 1274126177u;
	return h ^ (h >> 16u);
}
fn body(ray: vec3<f32>, direction: vec3<f32>, tangent: vec3<f32>, size: f32, layer: i32) -> vec4<f32> {
	let facing = dot(ray, direction);
	let uv = vec2<f32>(dot(ray, vec3<f32>(0.0, 0.0, 1.0)), dot(ray, tangent)) / max(facing * size, 0.0001) * 0.5 + 0.5;
	let pixel = textureSampleLevel(art, artSampler, uv, layer, 0.0);
	if (facing <= 0.0 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { return vec4<f32>(0.0); }
	return pixel;
}
@fragment fn fsSky(in: SkyOut) -> @location(0) vec4<f32> {
	let ray = normalize(in.ray);
	var color = mix(g.fogColor.rgb, g.skyColor.rgb, smoothstep(0.0, 0.45, ray.y));
	let a = g.celestial.x * 6.283185307;
	let sun = vec3<f32>(-sin(a), cos(a), 0.0);
	let tangent = vec3<f32>(cos(a), sin(a), 0.0);
	let horizon = exp(-abs(ray.y) * 12.0);
	let facing = max(0.0, ray.x * sign(sun.x));
	color = mix(color, g.sunset.rgb, g.sunset.a * horizon * facing * facing);
	// Rotate star coordinates with the same celestial angle as the sun and moon.
	let rotated = vec3<f32>(dot(ray.xy, vec2<f32>(cos(a), sin(a))), dot(ray.xy, vec2<f32>(-sin(a), cos(a))), ray.z);
	let coord = vec2<f32>(atan2(rotated.z, rotated.x) / 6.283185307 + 0.5, acos(clamp(rotated.y, -1.0, 1.0)) / 3.141592654) * vec2<f32>(512.0, 256.0);
	let cell = vec2<u32>(floor(coord));
	let seed = hash(cell);
	let offset = vec2<f32>(f32((seed >> 8u) & 255u), f32((seed >> 16u) & 255u)) / 255.0;
	let point = 1.0 - smoothstep(0.04, 0.18, length(fract(coord) - (0.2 + offset * 0.6)));
	if ((seed & 127u) == 0u) { color += vec3<f32>(point * g.celestial.y * smoothstep(0.0, 0.12, ray.y)); }
	let visible = smoothstep(-0.03, 0.03, ray.y);
	// Emissive bodies add light, like the stars above; they never darken the sky.
	if (g.celestial.w > 0.0) {
		let pixel = body(ray, sun, tangent, g.celestial.w, 0);
		color += pixel.rgb * pixel.a * visible * g.up.w;
	}
	if (g.forward.w > 0.0) {
		let pixel = body(ray, -sun, -tangent, g.forward.w, 1 + i32(g.celestial.z));
		color += pixel.rgb * pixel.a * visible * g.up.w;
	}
	return vec4<f32>(color, 1.0);
}
struct CloudOut {
	@builtin(position) @invariant pos: vec4<f32>,
	@location(0) rel: vec3<f32>,
	@location(1) @interpolate(flat) shade: f32,
	@location(2) @interpolate(flat) pixel: vec4<f32>,
};
@vertex fn vsCloud(@builtin(instance_index) id: u32, @location(0) localPosition: vec3<f32>,
	@location(1) shade: f32, @location(2) pixel: vec4<f32>) -> CloudOut {
	let period = g.right.w;
	let origin = g.cloudOrigin.xy + vec2<f32>(g.skyCamera.w, 0.0);
	// The tile containing the camera and its eight neighbors cover the entire fog radius.
	let tile = floor(origin / period) + vec2<f32>(f32(id % 3u), f32(id / 3u)) - vec2<f32>(1.0);
	let p = localPosition.xz * (period / ${CLOUD_TEXTURE_SIZE.toFixed(1)}) + tile * period - origin;
	var out: CloudOut;
	out.rel = vec3<f32>(p.x, ${CLOUD_HEIGHT.toFixed(1)} + localPosition.y * ${CLOUD_THICKNESS.toFixed(1)} - g.skyCamera.z, p.y);
	out.pos = g.viewProj * vec4<f32>(out.rel, 1.0);
	out.shade = shade;
	out.pixel = pixel;
	return out;
}
@fragment fn fsCloud(in: CloudOut) -> @location(0) vec4<f32> {
	// Clouds extend beyond terrain: preserve nearby opacity, then fade into the sky.
	let fog = smoothstep(g.cloudOrigin.z, g.cloudOrigin.w, max(length(in.rel.xz), abs(in.rel.y)));
	let alpha = in.pixel.a * (1.0 - fog);
	if (alpha <= 0.0) { discard; }
	let color = vec3<f32>(0.16 + g.skyColor.a * 0.84);
	return vec4<f32>(color * in.pixel.rgb * in.shade, alpha);
}
`;

interface SectionMesh {
	slot: number;
	buffer: GPUBuffer;
	quads: number;
	counts: LayerCounts;
	origin: Point;
	centers: Float32Array;
	translucentIndices: GPUBuffer | null;
	sortedAt: string;
	cx: number;
	sy: number;
	cz: number;
}

export interface Camera {
	x: number;
	y: number;
	z: number;
	yaw: number;
	pitch: number;
}

const PRECIPITATION_WGSL = TERRAIN_WGSL.slice(0, TERRAIN_WGSL.indexOf("@group(0) @binding(1)")) + /* wgsl */ `
struct DropOut {
	@builtin(position) pos: vec4<f32>,
	@location(0) rel: vec3<f32>,
	@location(1) color: vec4<f32>,
};
@vertex fn vs(@location(0) rel: vec3<f32>, @location(1) color: vec4<f32>) -> DropOut {
	return DropOut(g.viewProj * vec4<f32>(rel, 1.0), rel, color);
}
@fragment fn fs(in: DropOut) -> @location(0) vec4<f32> {
	let dist = max(length(in.rel.xz), abs(in.rel.y));
	let fog = smoothstep(g.fogRange.x, g.fogRange.y, dist);
	return vec4<f32>(mix(in.color.rgb, g.fogColor.rgb, fog), in.color.a);
}
`;

export interface FrameStats {
	sections: number;
	drawn: number;
	quads: number;
	skyBrightness: number;
	precipitation: number;
	babyVillagersDrawn: number;
	lambsDrawn: number;
	selfDrawn: boolean;
}

/** Shared by all terrain layers and translucent sorting. null disables culling. */
export function filterVisibleSections<T>(sections: ReadonlyMap<string, T>, visible: ReadonlySet<string> | null): T[] {
	const result: T[] = [];
	for (const [k, mesh] of sections) {
		if (visible === null || visible.has(k)) result.push(mesh);
	}
	return result;
}

const key = (cx: number, sy: number, cz: number) => `${cx},${sy},${cz}`;

interface RendererOptions {
	signal: AbortSignal;
	onError: (error: Error) => void;
}

export class Renderer {
	readonly adapterInfo: string;
	brightness = DEFAULT_BRIGHTNESS;
	private readonly device: GPUDevice;
	private readonly context: GPUCanvasContext;
	private readonly canvas: HTMLCanvasElement;
	private readonly format: GPUTextureFormat;
	private readonly sky: GPURenderPipeline;
	private readonly cloudDepth: GPURenderPipeline;
	private readonly cloudColor: GPURenderPipeline;
	private readonly skyBind: GPUBindGroup;
	private readonly precipitationPipeline: GPURenderPipeline;
	private readonly precipitationBind: GPUBindGroup;
	private readonly precipitationBuffer: GPUBuffer;
	private readonly terrain: GPURenderPipeline;
	private readonly items: GPURenderPipeline;
	private readonly mobs: GPURenderPipeline;
	private readonly customPlayers: GPURenderPipeline;
	private readonly customSkinBind: GPUBindGroup;
	private readonly customSkinCache: PlayerSkinCache;
	private readonly flames: GPURenderPipeline;
	private readonly cracks: GPURenderPipeline;
	private readonly crackBuffer: GPUBuffer;
	private readonly crackTextureBase: number;
	private readonly itemBuffer: GPUBuffer;
	private mobBuffer: GPUBuffer | null = null;
	private mobBind?: GPUBindGroup;
	private effectBind?: GPUBindGroup;
	private entityModels!: ReturnType<typeof prepareEntityModels>;
	private readonly playerNames: PlayerNames;
	private readonly cutout: GPURenderPipeline;
	private readonly translucent: GPURenderPipeline;
	private readonly translucentCloudClips: ReadonlyMap<number, { below: GPURenderPipeline; atOrAbove: GPURenderPipeline }>;
	private readonly outline: GPURenderPipeline;
	private readonly globals: GPUBuffer;
	private readonly origins: GPUBuffer;
	private readonly quadIndices: GPUBuffer;
	private readonly quadIndexData: Uint32Array<ArrayBuffer>;
	private readonly outlineVertices: GPUBuffer;
	private readonly terrainBind: GPUBindGroup;
	private readonly lightTexture: GPUTexture;
	private readonly tintTexture: GPUTexture;
	private readonly outlineBind: GPUBindGroup;
	private depth: GPUTexture | null = null;
	visibleSections: ReadonlySet<string> | null = null;
	private readonly sections = new Map<string, SectionMesh>();
	private readonly freeSlots: number[] = [];
	private nextSlot = 0;
	private readonly globalsData = new ArrayBuffer(GLOBALS_BYTES);
	private readonly globalsF32 = new Float32Array(this.globalsData);
	private readonly globalsI32 = new Int32Array(this.globalsData);
	private readonly firstWaterFrame: number;
	private effectFrames = new Map<EffectName, readonly [number, number]>();
	private sunSize = 0;
	private moonSize = 0;
	private hasClouds = false;
	private cloudBuffer?: GPUBuffer;
	private crackStages: readonly (Uint8Array | undefined)[] = [];
	private readonly cloudPeriod = 1024;
	readonly applyTexturePack: (pack?: TexturePack) => void;
	/** Pixels of every texture layer, for UI thumbnails. */
	readonly texturePixels = new Map<string, Uint8Array>();
	lost: string | null = null;
	private disposed = false;

	private readonly heldItemTextures: ReadonlyMap<string, number>;

	private constructor(canvas: HTMLCanvasElement, device: GPUDevice, adapterInfo: string, layout: TextureLayout,
		{ layers: atlasLayers }: ReturnType<typeof planTextureArrays>, playerNames: PlayerNames, pack?: TexturePack, options?: RendererOptions) {
		const { names: textureNames } = layout;
		this.playerNames = playerNames;
		this.heldItemTextures = new Map(textureNames.map((name, index) => [name, index]));
		this.crackTextureBase = textureNames.length;
		this.canvas = canvas;
		this.device = device;
		this.adapterInfo = adapterInfo;
		this.context = canvas.getContext("webgpu") as GPUCanvasContext;
		this.format = navigator.gpu.getPreferredCanvasFormat();
		device.lost.then((info) => {
			this.lost = info.message || "GPU device lost";
			if (!this.disposed) options?.onError(new Error(this.lost));
		});
		// Validation errors are otherwise silent: surface them in the console.
		device.addEventListener("uncapturederror", (event) => {
			if (this.disposed) return;
			if (options) {
				event.preventDefault();
				options.onError(new Error(event.error.message));
			} else console.error(`WebGPU: ${event.error.message}`);
		});

		this.globals = device.createBuffer({ size: GLOBALS_BYTES, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
		this.origins = device.createBuffer({ size: MAX_SECTIONS * 16, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST });
		this.outlineVertices = device.createBuffer({ size: 24 * 12, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });

		// Every quad uses the same two triangles, so one index buffer serves all sections.
		const indices = new Uint32Array(MAX_QUADS * 6);
		for (let q = 0; q < MAX_QUADS; q++) {
			indices.set([q * 4, q * 4 + 1, q * 4 + 2, q * 4, q * 4 + 2, q * 4 + 3], q * 6);
		}
		this.quadIndexData = indices;
		this.quadIndices = device.createBuffer({ size: indices.byteLength, usage: GPUBufferUsage.INDEX | GPUBufferUsage.COPY_DST });
		device.queue.writeBuffer(this.quadIndices, 0, indices);

		this.firstWaterFrame = this.crackTextureBase + crackPaths.length;
		const layerCount = textureArrayLayerCount(textureNames);
		const missingLayer = layerCount - 1;
		const materialLayers = device.createBuffer({
			size: Math.max(1, textureNames.length) * 4, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
		});
		const createBlockArray = (layers: number, label: string) => device.createTexture({
			label,
			size: [TEX_SIZE, TEX_SIZE, layers],
			format: "rgba8unorm",
			mipLevelCount: MIP_LEVELS,
			textureBindingViewDimension: "2d-array",
			usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
		});
		const textures = atlasLayers.map((layers, i) => createBlockArray(layers, BLOCK_ATLAS_LABELS[i]));
		const dummyAtlas = device.createTexture({
			size: [1, 1, 1], format: "rgba8unorm", textureBindingViewDimension: "2d-array",
			usage: GPUTextureUsage.TEXTURE_BINDING,
		}).createView({ dimension: "2d-array" });
		const uploadAtlas = (texture: GPUTexture, layers: Uint8Array[], start: number) => {
			const cutouts = layers.map((_, layer) => usesCutoutMips(layout, start + layer));
			for (let level = 0, size = TEX_SIZE; level < MIP_LEVELS; level++, size >>= 1) {
				const tileBytes = size * size * 4;
				const mip = new Uint8Array(layers.length * tileBytes);
				layers.forEach((pixels, layer) => {
					mip.set(pixels, layer * tileBytes);
					if (size > 1) layers[layer] = downsample(pixels, size, cutouts[layer]);
				});
				device.queue.writeTexture({ texture, mipLevel: level }, mip,
					{ bytesPerRow: size * 4, rowsPerImage: size }, [size, size, layers.length]);
			}
		};
		const skyArt = device.createTexture({ size: [32, 32, 9], format: "rgba8unorm", usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
		const transparent = new Uint8Array(TEX_SIZE ** 2 * 4);
		const solidEffect = new Uint8Array(TEX_SIZE ** 2 * 4);
		for (let i = 0; i < solidEffect.length; i += 4) solidEffect.set([150, 150, 150, 255], i);
		let mobSkins: GPUTexture | undefined, effectArt: GPUTexture | undefined;
		this.applyTexturePack = pack => {
			this.entityModels = prepareEntityModels(pack?.entities, pack?.art);
			const { width, height, skins } = this.entityModels;
			const nextSkins = device.createTexture({
				size: [width, height, Math.max(2, skins.length)], format: "rgba8unorm",
				usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
			});
			for (const [layer, skin] of skins.entries()) {
				device.queue.writeTexture({ texture: nextSkins, origin: [0, 0, layer] }, skin.pixels,
					{ bytesPerRow: skin.width * 4, rowsPerImage: skin.height }, [skin.width, skin.height, 1]);
			}
			this.mobBind = bindAtlas(nextSkins);
			mobSkins?.destroy();
			mobSkins = nextSkins;
			const { tiles, cracks, water, sun, moon, clouds } = preparePackTextures(textureNames, pack);
			this.crackStages = cracks;
			for (const [layer, name] of textureNames.entries()) this.texturePixels.set(name, tiles[layer]);
			// Remap missing surfaces to a shared layer so grass masks and biome tint skip the marker.
			if (tiles.length) device.queue.writeBuffer(materialLayers, 0,
				Uint32Array.from(tiles, (pixels, layer) => pixels === missingTile ? missingLayer : layer));
			const effects: Uint8Array[] = [solidEffect];
			this.effectFrames.clear();
			for (const name of effectNames) {
				const frames = pack?.effects.get(name) ?? [];
				this.effectFrames.set(name, [effects.length, frames.length]);
				effects.push(...frames);
				// Burning mobs retain their fallback sprite.
				if (name === "fire" && !frames.length) effects.push(missingTile);
			}
			const effectSide = TEX_SIZE * 8;
			const nextEffects = device.createTexture({
				size: [effectSide, effectSide, Math.max(2, Math.ceil(effects.length / 64))], format: "rgba8unorm",
				usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
			});
			for (const [frame, pixels] of effects.entries()) {
				const origin = [frame % 8 * TEX_SIZE, Math.floor(frame / 8) % 8 * TEX_SIZE, Math.floor(frame / 64)];
				device.queue.writeTexture({ texture: nextEffects, origin }, pixels,
					{ bytesPerRow: TEX_SIZE * 4 }, [TEX_SIZE, TEX_SIZE, 1]);
			}
			this.effectBind = bindAtlas(nextEffects);
			effectArt?.destroy();
			effectArt = nextEffects;

			const layers = [...tiles, ...cracks.map(pixels => pixels ?? transparent), ...water, missingTile];
			let start = 0;
			for (const [i, texture] of textures.entries()) {
				uploadAtlas(texture, layers.slice(start, start + atlasLayers[i]), start);
				start += atlasLayers[i];
			}
			// The luminous core occupies roughly 10 of the 32 source pixels.
			this.sunSize = sun ? 0.13 * 3 : 0;
			this.moonSize = moon ? 0.10 * 3 : 0;
			this.hasClouds = Boolean(clouds);
			if (sun) device.queue.writeTexture({ texture: skyArt }, sun, { bytesPerRow: 128 }, [32, 32, 1]);
			if (moon) {
				for (const [phase, cell] of moonSheetOrder.entries()) {
					const offset = (Math.floor(cell / 4) * 32 * 128 + cell % 4 * 32) * 4;
					device.queue.writeTexture({ texture: skyArt, origin: [0, 0, phase + 1] }, moon,
						{ offset, bytesPerRow: 512 }, [32, 32, 1]);
				}
			}
			const cloudVertices = clouds && cloudMesh(clouds);
			const nextCloudBuffer = cloudVertices?.length ? device.createBuffer({
				label: "clouds", size: cloudVertices.byteLength, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
			}) : undefined;
			if (nextCloudBuffer && cloudVertices) device.queue.writeBuffer(nextCloudBuffer, 0, cloudVertices);
			this.cloudBuffer?.destroy();
			this.cloudBuffer = nextCloudBuffer;
		};
		const sampler = device.createSampler({
			magFilter: "nearest",
			minFilter: "nearest",
			mipmapFilter: "linear",
			addressModeU: "clamp-to-edge",
			addressModeV: "clamp-to-edge",
		});
		const skyModule = device.createShaderModule({ code: SKY_WGSL });
		const skyLayout = device.createBindGroupLayout({ entries: [
			{ binding: 0, visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT, buffer: { type: "uniform" } },
			{ binding: 1, visibility: GPUShaderStage.FRAGMENT, texture: { viewDimension: "2d-array" } },
			{ binding: 2, visibility: GPUShaderStage.FRAGMENT, sampler: {} },
		] });
		const skyPipelineLayout = device.createPipelineLayout({ bindGroupLayouts: [skyLayout] });
		this.sky = device.createRenderPipeline({
			layout: skyPipelineLayout,
			vertex: { module: skyModule, entryPoint: "vsSky" },
			fragment: { module: skyModule, entryPoint: "fsSky", targets: [{ format: this.format }] },
			depthStencil: { format: "depth24plus", depthWriteEnabled: false, depthCompare: "always" },
		});
		const cloudPipeline = (depthOnly: boolean) => device.createRenderPipeline({
			layout: skyPipelineLayout,
			vertex: {
				module: skyModule, entryPoint: "vsCloud",
				buffers: [{ arrayStride: CLOUD_VERTEX_FLOATS * 4, attributes: [
					{ shaderLocation: 0, offset: 0, format: "float32x3" },
					{ shaderLocation: 1, offset: 12, format: "float32" },
					{ shaderLocation: 2, offset: 16, format: "float32x4" },
				] }],
			},
			fragment: {
				module: skyModule, entryPoint: "fsCloud",
				targets: [depthOnly ? { format: this.format, writeMask: 0 } : { format: this.format, blend: {
					color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha" },
					alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha" },
				} }],
			},
			primitive: { cullMode: "none" },
			depthStencil: { format: "depth24plus", depthWriteEnabled: depthOnly, depthCompare: depthOnly ? "less-equal" : "equal" },
		});
		this.cloudDepth = cloudPipeline(true);
		this.cloudColor = cloudPipeline(false);
		this.skyBind = device.createBindGroup({ layout: skyLayout, entries: [
			{ binding: 0, resource: { buffer: this.globals } },
			{ binding: 1, resource: skyArt.createView({ dimension: "2d-array" }) },
			{ binding: 2, resource: sampler },
		] });

		const terrainModule = device.createShaderModule({ code: terrainShader(layout) });
		// Explicit shared layout permits the same bind group in all three pipelines.
		const terrainLayout = device.createBindGroupLayout({ entries: [
			{ binding: 0, visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT, buffer: { type: "uniform" } },
			{ binding: 1, visibility: GPUShaderStage.VERTEX, buffer: { type: "read-only-storage" } },
			{ binding: 2, visibility: GPUShaderStage.FRAGMENT, texture: { viewDimension: "2d-array" } },
			{ binding: 3, visibility: GPUShaderStage.FRAGMENT, sampler: {} },
			{ binding: 4, visibility: GPUShaderStage.FRAGMENT, texture: {} },
			{ binding: 5, visibility: GPUShaderStage.FRAGMENT, sampler: {} },
			{ binding: 6, visibility: GPUShaderStage.VERTEX, texture: { viewDimension: "2d-array" } },
			{ binding: 7, visibility: GPUShaderStage.VERTEX, sampler: {} },
			{ binding: 8, visibility: GPUShaderStage.VERTEX, buffer: { type: "read-only-storage" } },
			{ binding: 9, visibility: GPUShaderStage.FRAGMENT, texture: { viewDimension: "2d-array" } },
			{ binding: 10, visibility: GPUShaderStage.FRAGMENT, texture: { viewDimension: "2d-array" } },
		] });
		const pipelineLayout = device.createPipelineLayout({ bindGroupLayouts: [terrainLayout] });
		const terrainPipeline = (layer: number, constants: Record<string, number> = { renderLayer: layer }) => device.createRenderPipeline({
			layout: pipelineLayout,
			vertex: {
				module: terrainModule, entryPoint: "vs",
				buffers: [{ arrayStride: 8, attributes: [{ shaderLocation: 0, offset: 0, format: "uint32x2" }] }],
			},
			fragment: { module: terrainModule, entryPoint: "fs", constants, targets: [{
				format: this.format,
				...(layer === 2 ? { blend: {
					color: { srcFactor: "src-alpha" as const, dstFactor: "one-minus-src-alpha" as const },
					alpha: { srcFactor: "one" as const, dstFactor: "one-minus-src-alpha" as const },
				} } : {}),
			}] },
			primitive: { topology: "triangle-list", cullMode: layer === 2 ? "none" : "back", frontFace: "ccw" },
			depthStencil: { format: "depth24plus", depthWriteEnabled: layer !== 2, depthCompare: "less" },
		});
		const entityPipeline = (kind: "drops" | "cracks" | "mobs" | "flames" | "customPlayers"): GPURenderPipeline => device.createRenderPipeline({
			layout: pipelineLayout,
			vertex: {
				module: terrainModule, entryPoint: kind === "drops" ? "vsDrop" : "vsEntity",
				buffers: [{ arrayStride: kind === "drops" ? ITEM_VERTEX_FLOATS * 4 : 36, attributes: [
					{ shaderLocation: 0, offset: 0, format: "float32x3" },
					{ shaderLocation: 1, offset: 12, format: "float32x2" },
					{ shaderLocation: 2, offset: 20, format: "float32" },
					{ shaderLocation: 3, offset: 24, format: "float32" },
					{ shaderLocation: 4, offset: 28, format: "float32x2" },
					...(kind === "drops" ? [{ shaderLocation: 5, offset: 36, format: "float32" as const }] : []),
				] }],
			},
			fragment: {
				module: terrainModule, entryPoint: "fs",
				constants: { renderLayer: kind === "cracks" ? 2 : 1,
					entityPass: { drops: 1, cracks: 1, mobs: 2, flames: 3, customPlayers: 4 }[kind] },
				targets: [{
					format: this.format,
					...(kind === "cracks" ? { blend: {
						color: { srcFactor: "src-alpha" as const, dstFactor: "one-minus-src-alpha" as const },
						alpha: { srcFactor: "one" as const, dstFactor: "one-minus-src-alpha" as const },
					} } : {}),
				}],
			},
			primitive: { topology: "triangle-list", cullMode: kind === "mobs" || kind === "customPlayers" ? "none" : "back", frontFace: "ccw" },
			depthStencil: { format: "depth24plus", depthWriteEnabled: kind !== "cracks", depthCompare: "less" },
		});
		this.items = entityPipeline("drops");
		this.cracks = entityPipeline("cracks");
		this.mobs = entityPipeline("mobs");
		this.flames = entityPipeline("flames");
		this.customPlayers = entityPipeline("customPlayers");
		this.crackBuffer = device.createBuffer({ size: MAX_RENDER_ITEMS * 36 * 36, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
		// Each drop uses up to 36 vertices and each held item uses up to 12.
		const itemBytes = MAX_RENDER_ITEMS * (36 + 12) * ITEM_VERTEX_FLOATS * 4;
		// Each burning mob uses two double-sided quads and each particle uses one.
		const effectBytes = MAX_RENDER_ITEMS * 24 * 36 + MAX_PARTICLES * 12 * ITEM_VERTEX_FLOATS * 4;
		this.itemBuffer = device.createBuffer({ size: itemBytes + effectBytes, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
		this.terrain = terrainPipeline(0);
		this.cutout = terrainPipeline(1);
		this.translucent = terrainPipeline(2);
		this.translucentCloudClips = new Map([CLOUD_HEIGHT, CLOUD_HEIGHT + CLOUD_THICKNESS].map(cloudClipY => [cloudClipY, {
			below: terrainPipeline(2, { renderLayer: 2, cloudClip: 1, cloudClipY }),
			atOrAbove: terrainPipeline(2, { renderLayer: 2, cloudClip: 2, cloudClipY }),
		}]));
		this.lightTexture = device.createTexture({ size: [16, 16], format: "rgba8unorm", usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
		this.tintTexture = device.createTexture({ size: [256, 256, 3], format: "rgba8unorm", usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
		const lightSampler = device.createSampler({ minFilter: "linear", magFilter: "linear" });
		const tintSampler = device.createSampler({ addressModeU: "repeat", addressModeV: "repeat", minFilter: "linear", magFilter: "linear" });
		const bindAtlas = (atlas: GPUTexture, overflow?: GPUTexture, last?: GPUTexture) => device.createBindGroup({
			layout: terrainLayout,
			entries: [
				{ binding: 0, resource: { buffer: this.globals } },
				{ binding: 1, resource: { buffer: this.origins } },
				{ binding: 2, resource: atlas.createView({ dimension: "2d-array" }) },
				{ binding: 3, resource: sampler },
				{ binding: 4, resource: this.lightTexture.createView() },
				{ binding: 5, resource: lightSampler },
				{ binding: 6, resource: this.tintTexture.createView({ dimension: "2d-array" }) },
				{ binding: 7, resource: tintSampler },
				{ binding: 8, resource: { buffer: materialLayers } },
				{ binding: 9, resource: overflow?.createView({ dimension: "2d-array" }) ?? dummyAtlas },
				{ binding: 10, resource: last?.createView({ dimension: "2d-array" }) ?? dummyAtlas },
			],
		});
		this.terrainBind = bindAtlas(textures[0], textures[1], textures[2]);
		const customSkins = device.createTexture({
			size: [SKIN_SIZE, SKIN_SIZE, MAX_CUSTOM_SKINS], format: "rgba8unorm",
			usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
		});
		this.customSkinBind = bindAtlas(customSkins);
		this.customSkinCache = new PlayerSkinCache((layer, pixels) => {
			device.queue.writeTexture({ texture: customSkins, origin: [0, 0, layer] }, pixels,
				{ bytesPerRow: SKIN_SIZE * 4, rowsPerImage: SKIN_SIZE }, [SKIN_SIZE, SKIN_SIZE, 1]);
		});
		this.applyTexturePack(pack);

		const precipitationModule = device.createShaderModule({ code: PRECIPITATION_WGSL });
		const precipitationStride = PRECIPITATION_VERTEX_FLOATS * 4;
		this.precipitationPipeline = device.createRenderPipeline({
			layout: "auto",
			vertex: {
				module: precipitationModule, entryPoint: "vs",
				buffers: [{ arrayStride: precipitationStride, attributes: [
					{ shaderLocation: 0, offset: 0, format: "float32x3" },
					{ shaderLocation: 1, offset: 12, format: "float32x4" },
				] }],
			},
			fragment: { module: precipitationModule, entryPoint: "fs", targets: [{ format: this.format, blend: {
				color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha" },
				alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha" },
			} }] },
			depthStencil: { format: "depth24plus", depthWriteEnabled: false, depthCompare: "less-equal" },
		});
		this.precipitationBind = device.createBindGroup({
			layout: this.precipitationPipeline.getBindGroupLayout(0),
			entries: [{ binding: 0, resource: { buffer: this.globals } }],
		});
		this.precipitationBuffer = device.createBuffer({
			size: MAX_PRECIPITATION_VERTICES * precipitationStride,
			usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
		});

		const outlineModule = device.createShaderModule({ code: OUTLINE_WGSL });
		this.outline = device.createRenderPipeline({
			layout: "auto",
			vertex: {
				module: outlineModule,
				entryPoint: "vs",
				buffers: [{ arrayStride: 12, attributes: [{ shaderLocation: 0, offset: 0, format: "float32x3" }] }],
			},
			fragment: {
				module: outlineModule,
				entryPoint: "fs",
				targets: [
					{
						format: this.format,
						blend: {
							color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha" },
							alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha" },
						},
					},
				],
			},
			primitive: { topology: "line-list" },
			depthStencil: { format: "depth24plus", depthWriteEnabled: false, depthCompare: "less-equal" },
		});
		this.outlineBind = device.createBindGroup({
			layout: this.outline.getBindGroupLayout(0),
			entries: [{ binding: 0, resource: { buffer: this.globals } }],
		});
		this.context.configure({ device, format: this.format, alphaMode: "opaque" });
	}

	writeTints(rects: readonly TintRect[]): void {
		for (const r of rects) this.device.queue.writeTexture(
			{ texture: this.tintTexture, origin: [r.x, r.y, 0] }, r.data,
			{ bytesPerRow: r.width * 4, rowsPerImage: r.height }, [r.width, r.height, 3]);
	}

	static async create(canvas: HTMLCanvasElement, layout: TextureLayout, playerNames: PlayerNames, pack?: TexturePack, options?: RendererOptions): Promise<Renderer> {
		if (!("gpu" in navigator)) {
			throw new Error("このブラウザはWebGPUに対応していません。最新のChrome、Edge、Safari、Firefoxをお試しください。");
		}
		const adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
		options?.signal.throwIfAborted();
		if (!adapter) throw new Error("WebGPUアダプターを取得できませんでした。");
		const plan = planTextureArrays(textureArrayLayerCount(layout.names), adapter.limits.maxTextureArrayLayers);
		const device = await adapter.requestDevice(plan.requiredLimit !== undefined
			? { requiredLimits: { maxTextureArrayLayers: plan.requiredLimit } }
			: undefined);
		const info = adapter.info;
		const label = [info.vendor, info.architecture, info.description].filter(Boolean).join(" ") || "unknown adapter";
		let renderer: Renderer | undefined;
		try {
			options?.signal.throwIfAborted();
			if (options) device.pushErrorScope("validation");
			renderer = new Renderer(canvas, device, label, layout, plan, playerNames, pack, options);
			if (options) {
				const current = renderer;
				options.signal.addEventListener("abort", () => current.dispose(), { once: true });
				const error = await device.popErrorScope();
				options.signal.throwIfAborted();
				if (error) throw new Error(error.message);
			}
			return renderer;
		} catch (error) {
			if (renderer) renderer.dispose();
			else device.destroy();
			throw error;
		}
	}

	dispose(): void {
		if (this.disposed) return;
		this.disposed = true;
		this.customSkinCache.dispose();
		this.context.unconfigure();
		this.device.destroy();
		this.sections.clear();
	}

	/** Replaces (or removes, when empty) the mesh of one section. */
	setSection(cx: number, sy: number, cz: number, words: Uint32Array, counts: LayerCounts): void {
		const k = key(cx, sy, cz);
		const old = this.sections.get(k);
		const layers = splitMeshLayers(words, counts);
		const quads = words.length / WORDS_PER_QUAD;
		if (quads > MAX_QUADS) throw new Error("Section mesh exceeds model quad limit");
		if (quads === 0) {
			if (old) this.dropSection(k, old);
			return;
		}
		const byteLength = quads * WORDS_PER_QUAD * 4;
		const buffer = this.device.createBuffer({ size: byteLength, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
		this.device.queue.writeBuffer(buffer, 0, words.buffer, words.byteOffset, byteLength);

		let slot: number;
		if (old) {
			slot = old.slot;
			old.buffer.destroy();
			old.translucentIndices?.destroy();
		} else {
			const free = this.freeSlots.pop();
			if (free !== undefined) slot = free;
			else if (this.nextSlot < MAX_SECTIONS) slot = this.nextSlot++;
			else {
				buffer.destroy();
				return;
			}
			this.device.queue.writeBuffer(this.origins, slot * 16, new Int32Array([cx * 16, MIN_Y + sy * 16, cz * 16, 0]));
		}
		const translucentIndices = counts[2] ? this.device.createBuffer({ size: counts[2] * 24, usage: GPUBufferUsage.INDEX | GPUBufferUsage.COPY_DST }) : null;
		// Initial order is valid even before this section receives its budgeted sort.
		if (translucentIndices) this.device.queue.writeBuffer(translucentIndices, 0, this.quadIndexData.subarray(0, counts[2] * 6));
		this.sections.set(k, { slot, buffer, quads, counts, origin: [cx * 16, MIN_Y + sy * 16, cz * 16], centers: quadCenters(layers[2]), translucentIndices, sortedAt: "", cx, sy, cz });
	}

	private dropSection(k: string, mesh: SectionMesh): void {
		mesh.buffer.destroy();
		mesh.translucentIndices?.destroy();
		this.freeSlots.push(mesh.slot);
		this.sections.delete(k);
	}

	removeChunk(cx: number, cz: number): void {
		for (const [k, mesh] of this.sections) {
			if (mesh.cx === cx && mesh.cz === cz) this.dropSection(k, mesh);
		}
	}

	private resize(): void {
		const dpr = Math.min(window.devicePixelRatio || 1, 2);
		const width = Math.max(1, Math.floor(this.canvas.clientWidth * dpr));
		const height = Math.max(1, Math.floor(this.canvas.clientHeight * dpr));
		if (this.canvas.width !== width || this.canvas.height !== height || !this.depth) {
			this.canvas.width = width;
			this.canvas.height = height;
			this.depth?.destroy();
			this.depth = this.device.createTexture({
				size: [width, height],
				format: "depth24plus",
				usage: GPUTextureUsage.RENDER_ATTACHMENT,
			});
		}
	}

	/**
	 * Draws one frame. `target` is the block to outline, if any.
	 * `viewDistance` is in chunks and drives fog and the far plane.
	 * `dayTime` includes the presentation-only partial tick from time packet arrivals.
	 */
	render(camera: Camera, viewDistance: number, target: RayHit | null, fovY = FOV_Y, dayTime = 6000, items: readonly RenderItem[] = [], now = 0, digs: readonly RenderDig[] = [], mobs: readonly RenderMob[] = [], particles: readonly Particle[] = [], players: readonly RenderPlayer[] = [], weather?: PrecipitationField & { eye?: Vec3 }, fishing: readonly RenderFishing[] = []): FrameStats {
		this.resize();
		const sky = skyState(dayTime, viewDistance, weather?.strength);
		this.device.queue.writeTexture({ texture: this.lightTexture }, lightmap(sky.skylight, this.brightness), { bytesPerRow: 64 }, [16, 16]);
		const cloudFogEnd = Math.max(256, viewDistance * 16 * 2);
		// Twice the fog radius covers the cloud volume through its entire fade, including diagonal views.
		const far = Math.max((viewDistance + 2) * 16 * 2, cloudFogEnd * 2);
		const viewProj = viewProjection(camera.yaw, camera.pitch, fovY, this.canvas.width / this.canvas.height, NEAR, far);
		const planes = frustumPlanes(viewProj);
		const block = [Math.floor(camera.x), Math.floor(camera.y), Math.floor(camera.z)];
		const frac = [camera.x - block[0], camera.y - block[1], camera.z - block[2]];

		const f = this.globalsF32;
		const i = this.globalsI32;
		f.set(viewProj, 0);
		i.set([block[0], block[1], block[2], 0], 16);
		f.set([frac[0], frac[1], frac[2], 0], 20);
		f.set([...sky.fogColor, 1], 24);
		const fogEnd = viewDistance * 16;
		f.set([fogEnd * 0.75, fogEnd, 0, 0], 28);
		const tick = Math.floor(dayTime);
		i[32] = this.firstWaterFrame + Math.floor(tick / 2) % WATER_FRAME_COUNT;
		i[33] = this.firstWaterFrame + WATER_FRAME_COUNT + tick % WATER_FRAME_COUNT;
		f.set([...sky.skyColor, sky.skyBrightness], 36);
		f.set([...sky.sunsetColor, sky.sunsetStrength], 40);
		f.set([sky.angle, sky.starBrightness, sky.moonPhase, this.sunSize], 44);
		const look = forward(camera.yaw, camera.pitch);
		const side = right(camera.yaw);
		const up: Vec3 = [side[1] * look[2] - side[2] * look[1], side[2] * look[0] - side[0] * look[2], side[0] * look[1] - side[1] * look[0]];
		f.set([...look, this.moonSize], 48);
		f.set([...side, this.cloudPeriod], 52);
		f.set([...up, sky.celestial], 56);
		// Match the f32 uniforms and the shader's addition when selecting cloud tiles.
		const cloudDrift = Math.fround((dayTime * 0.015) % this.cloudPeriod);
		const cloudOriginX = Math.fround(camera.x % this.cloudPeriod);
		const cloudOriginZ = Math.fround(camera.z % this.cloudPeriod);
		f.set([Math.tan(fovY * Math.PI / 360), this.canvas.width / this.canvas.height, camera.y, cloudDrift], 60);
		// xy: repeating cloud texture origin; zw: cloud-only cylindrical fog range.
		f.set([cloudOriginX, cloudOriginZ, cloudFogEnd * 0.65, cloudFogEnd], 64);
		this.device.queue.writeBuffer(this.globals, 0, this.globalsData);

		if (target) {
			this.device.queue.writeBuffer(this.outlineVertices, 0, outlineBox(target, block, frac));
		}

		const crackData = digVertices(digs.filter(dig => this.crackStages[dig.stage]).slice(0, MAX_RENDER_ITEMS), [camera.x, camera.y, camera.z], this.crackTextureBase);
		if (crackData.length) this.device.queue.writeBuffer(this.crackBuffer, 0, crackData);
		const heldItems: RenderSprite[] = [];
		const eye: Vec3 = [camera.x, camera.y, camera.z];
		const weatherEye = weather?.eye ?? eye;
		const precipitation = weather && weather.strength > 0 ? precipitationVertices(weather, weatherEye, side, now / 1000, sky.skyBrightness) : null;
		const dx = weatherEye[0] - eye[0], dy = weatherEye[1] - eye[1], dz = weatherEye[2] - eye[2];
		if (precipitation && (dx || dy || dz)) {
			// Keep the weather field centered on the player and draw it relative to the view.
			for (let i = 0; i < precipitation.length; i += PRECIPITATION_VERTEX_FLOATS) {
				precipitation[i] += dx;
				precipitation[i + 1] += dy;
				precipitation[i + 2] += dz;
			}
		}
		const precipitationVertexCount = (precipitation?.length ?? 0) / PRECIPITATION_VERTEX_FLOATS;
		if (precipitation?.length) this.device.queue.writeBuffer(this.precipitationBuffer, 0, precipitation);
		const visibleMobs = mobs.filter(mob => mobInFrustum(mob, eye, planes)).slice(0, MAX_RENDER_ITEMS);
		const visiblePlayers = players.filter(({ position: [x, y, z] }) => boxInFrustum(planes,
			x - eye[0] - 0.75, y - eye[1] - 0.1, z - eye[2] - 0.75, 1.5, 2.4, 1.5))
			.slice(0, MAX_RENDER_ITEMS - visibleMobs.length);
		const selfDrawn = visiblePlayers.some(player => player.self);
		this.playerNames.update(players.filter(player => !player.self), visiblePlayers.filter(player => !player.self), eye, viewProj);
		const hashes = new Set<string>();
		for (const { skin } of visiblePlayers) {
			if (skin.kind === "custom" && skin.hash) hashes.add(skin.hash);
		}
		const layers = this.customSkinCache.layersFor(hashes);
		const playerSkins = new Map<number, ReturnType<typeof selectPlayerSkin>>();
		const packEntities: (RenderMob | RenderPlayer)[] = [...visibleMobs];
		const customPlayers: RenderPlayer[] = [];
		for (const player of visiblePlayers) {
			const { skin } = player;
			const draw = selectPlayerSkin(this.entityModels, skin, skin.hash ? layers.get(skin.hash) : undefined);
			playerSkins.set(player.id, draw);
			if (draw.custom) customPlayers.push(player);
			else packEntities.push(player);
		}
		const armorVertices: number[] = [];
		const mobData = mobVertices(this.entityModels, packEntities, eye, now, { output: heldItems, textures: this.heldItemTextures }, playerSkins, armorVertices);
		const customData = mobVertices(this.entityModels, customPlayers, eye, now, undefined, playerSkins, armorVertices);
		const armorData = new Float32Array(armorVertices);
		const fishingArt = fishing.flatMap(bobber => fishingSprites(bobber, eye, side, up));
		const itemData = itemVertices(limitRenderItems(items, fishingArt.length), eye, now, [...fishingArt, ...heldItems]);
		const flameData = flameVertices(visibleMobs, eye, now, ...(this.effectFrames.get("fire") ?? [0, 0] as const));
		const { effects, fragments } = particleVertices(particles, eye, side, up, now, this.effectFrames);
		if (itemData.length) this.device.queue.writeBuffer(this.itemBuffer, 0, itemData);
		if (fragments.length) this.device.queue.writeBuffer(this.itemBuffer, itemData.byteLength, fragments);
		const effectOffset = itemData.byteLength + fragments.byteLength;
		if (flameData.length) this.device.queue.writeBuffer(this.itemBuffer, effectOffset, flameData);
		if (effects.length) this.device.queue.writeBuffer(this.itemBuffer, effectOffset + flameData.byteLength, effects);
		const packEntityBytes = mobData.byteLength + armorData.byteLength;
		const entityBytes = packEntityBytes + customData.byteLength;
		if (entityBytes) {
			if (!this.mobBuffer || this.mobBuffer.size < entityBytes) {
				this.mobBuffer?.destroy();
				this.mobBuffer = this.device.createBuffer({
					size: entityBytes,
					usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
				});
			}
			if (mobData.length) this.device.queue.writeBuffer(this.mobBuffer, 0, mobData);
			if (armorData.length) this.device.queue.writeBuffer(this.mobBuffer, mobData.byteLength, armorData);
			if (customData.length) this.device.queue.writeBuffer(this.mobBuffer, packEntityBytes, customData);
		}
		const encoder = this.device.createCommandEncoder();
		const pass = encoder.beginRenderPass({
			colorAttachments: [
				{
					view: this.context.getCurrentTexture().createView(),
					clearValue: { r: sky.fogColor[0], g: sky.fogColor[1], b: sky.fogColor[2], a: 1 },
					loadOp: "clear",
					storeOp: "store",
				},
			],
			depthStencilAttachment: {
				view: this.depth!.createView(),
				depthClearValue: 1,
				depthLoadOp: "clear",
				depthStoreOp: "store",
			},
		});

		// Sky -> additive stars/sun/moon, without writing depth; terrain occludes them.
		pass.setPipeline(this.sky);
		pass.setBindGroup(0, this.skyBind);
		pass.draw(3);

		const visible = filterVisibleSections(this.sections, this.visibleSections).filter(mesh => boxInFrustum(planes,
			mesh.origin[0] - block[0] - frac[0], mesh.origin[1] - block[1] - frac[1], mesh.origin[2] - block[2] - frac[2], 16));
		const cameraPoint: Point = [camera.x, camera.y, camera.z];
		const transparent = sortSections(visible.filter(mesh => mesh.counts[2] > 0), cameraPoint);
		updateTranslucentSort(transparent, cameraPoint, (mesh, local) => {
			this.device.queue.writeBuffer(mesh.translucentIndices!, 0, sortedQuadIndices(mesh.centers, local));
		});
		// Resolve the nearest visible cloud face before blending its color.
		const drawClouds = (cloudBuffer: GPUBuffer) => {
			const vertexCount = cloudBuffer.size / (CLOUD_VERTEX_FLOATS * 4);
			const tiles = visibleCloudTiles(Math.fround(cloudOriginX + cloudDrift), cloudOriginZ, this.cloudPeriod, cloudFogEnd);
			pass.setPipeline(this.cloudDepth);
			pass.setBindGroup(0, this.skyBind);
			pass.setVertexBuffer(0, cloudBuffer);
			for (const id of tiles) pass.draw(vertexCount, 1, 0, id);
			pass.setPipeline(this.cloudColor);
			for (const id of tiles) pass.draw(vertexCount, 1, 0, id);
		};
		const drawTerrainLayer = (layer: number, pipeline: GPURenderPipeline, meshes: readonly SectionMesh[]) => {
			pass.setPipeline(pipeline);
			pass.setBindGroup(0, this.terrainBind);
			for (const mesh of meshes) {
				const count = mesh.counts[layer];
				if (!count) continue;
				const offset = layer === 0 ? 0 : layer === 1 ? mesh.counts[0] : mesh.counts[0] + mesh.counts[1];
				pass.setVertexBuffer(0, mesh.buffer);
				pass.setIndexBuffer(layer === 2 ? mesh.translucentIndices! : this.quadIndices, "uint32");
				pass.drawIndexed(count * 6, 1, layer === 2 ? 0 : offset * 6, layer === 2 ? offset * 4 : 0, mesh.slot);
			}
		};
		for (const [layer, pipeline] of [this.terrain, this.cutout, this.translucent].entries()) {
			if (layer === 2) {
				if (itemData.length || fragments.length) {
					pass.setPipeline(this.items);
					pass.setBindGroup(0, this.terrainBind);
					pass.setVertexBuffer(0, this.itemBuffer);
					pass.draw((itemData.length + fragments.length) / ITEM_VERTEX_FLOATS);
				}
				if (this.mobBind && this.mobBuffer && packEntityBytes) {
					pass.setPipeline(this.mobs);
					pass.setBindGroup(0, this.mobBind);
					pass.setVertexBuffer(0, this.mobBuffer);
					pass.draw((mobData.length + armorData.length) / 9);
				}
				if (this.mobBuffer && customData.length) {
					pass.setPipeline(this.customPlayers);
					pass.setBindGroup(0, this.customSkinBind);
					pass.setVertexBuffer(0, this.mobBuffer, packEntityBytes);
					pass.draw(customData.length / 9);
				}
				const effectVertices = (flameData.length + effects.length) / 9;
				if (effectVertices && this.effectBind) {
					pass.setPipeline(this.flames);
					pass.setBindGroup(0, this.effectBind);
					pass.setVertexBuffer(0, this.itemBuffer, effectOffset);
					pass.draw(effectVertices);
				}
				if (this.hasClouds && this.cloudBuffer) {
					type Batch = { pipeline: GPURenderPipeline; meshes: SectionMesh[] };
					const before: Batch[] = [], after: Batch[] = [];
					const appendSection = (batches: Batch[], pipeline: GPURenderPipeline, mesh: SectionMesh) => {
						const last = batches.at(-1);
						// Only batch consecutive sections so far-to-near order is preserved.
						if (last?.pipeline === pipeline) last.meshes.push(mesh);
						else batches.push({ pipeline, meshes: [mesh] });
					};
					for (const mesh of transparent) {
						const side = translucentCloudSide(mesh.origin[1], camera.y);
						if (side.clipY !== undefined) {
							const { below, atOrAbove } = this.translucentCloudClips.get(side.clipY)!;
							const cameraBelow = camera.y < CLOUD_HEIGHT;
							appendSection(before, cameraBelow ? atOrAbove : below, mesh);
							appendSection(after, cameraBelow ? below : atOrAbove, mesh);
						} else if (side.before) {
							appendSection(before, pipeline, mesh);
						} else if (side.after) {
							appendSection(after, pipeline, mesh);
						}
					}
					for (const batch of before) drawTerrainLayer(layer, batch.pipeline, batch.meshes);
					drawClouds(this.cloudBuffer);
					for (const batch of after) drawTerrainLayer(layer, batch.pipeline, batch.meshes);
				} else {
					drawTerrainLayer(layer, pipeline, transparent);
				}
			} else {
				drawTerrainLayer(layer, pipeline, visible);
			}
		}
		const drawn = visible.length;
		const quads = visible.reduce((sum, mesh) => sum + mesh.quads, 0);

		if (precipitationVertexCount) {
			pass.setPipeline(this.precipitationPipeline);
			pass.setBindGroup(0, this.precipitationBind);
			pass.setVertexBuffer(0, this.precipitationBuffer);
			pass.draw(precipitationVertexCount);
		}

		if (crackData.length) {
			pass.setPipeline(this.cracks);
			pass.setBindGroup(0, this.terrainBind);
			pass.setVertexBuffer(0, this.crackBuffer);
			pass.draw(crackData.length / 9);
		}

		if (target) {
			pass.setPipeline(this.outline);
			pass.setBindGroup(0, this.outlineBind);
			pass.setVertexBuffer(0, this.outlineVertices);
			pass.draw(24);
		}
		pass.end();
		this.device.queue.submit([encoder.finish()]);
		return { sections: this.sections.size, drawn, quads, skyBrightness: sky.skyBrightness, precipitation: precipitationVertexCount / PRECIPITATION_VERTICES_PER_DROP, selfDrawn,
			babyVillagersDrawn: visibleMobs.filter(mob => mob.kind === 10 && mob.baby).length,
			lambsDrawn: visibleMobs.filter(mob => mob.kind === 3 && mob.baby).length };
	}
}

/** Twelve edges of the selected box, slightly enlarged and relative to the camera. */
export function outlineBox(target: RayHit, block: number[], frac: number[]): Float32Array<ArrayBuffer> {
	const e = 0.002;
	const position = [target.x, target.y, target.z];
	const lo = position.map((v, a) => v + target.min[a] - block[a] - frac[a] - e);
	const hi = position.map((v, a) => v + target.max[a] - block[a] - frac[a] + e);
	const corner = (n: number) => [n & 1 ? hi[0] : lo[0], n & 2 ? hi[1] : lo[1], n & 4 ? hi[2] : lo[2]];
	const edges = [0, 1, 2, 3, 4, 5, 6, 7, 0, 2, 1, 3, 4, 6, 5, 7, 0, 4, 1, 5, 2, 6, 3, 7];
	const out = new Float32Array(24 * 3);
	edges.forEach((n, i) => out.set(corner(n), i * 3));
	return out;
}
