import { BlobReader, ZipReader, type FileEntry } from "@zip.js/zip.js/lib/zip-core-custom.js";
import { decodeFsb, MAX_FSB_BYTES } from "./audio/fsb.ts";
import { packSoundAliases, packSoundEvents } from "./audio/pack-events.ts";
import { MAX_PACK_SOUND_BYTES, MAX_SOUND_VARIANTS, soundRanges, type PackSound, type PackSounds } from "./audio/pack-sounds.ts";
import { armorSkins, armorSkinSize, babyVillagerAssets, babyVillagerBiomeAssets, entityNames, fishNames, villagerClothingAssets, type EntityAssetKey } from "./mobs/catalog.ts";
import { geometryDefinitions, imageDimensions, record, resolveGeometry, vector, type GeometryDefinition, type MobAsset, type NativeImage } from "./mobs/model.ts";
import { bowPullingTextures, castRodTexture, fishingHookTexture, missingTile, TEX_SIZE, WATER_FRAME_COUNT, type TextureLayout } from "./textures.ts";

const MiB = 1024 ** 2;
const maxArchive = 256 * MiB, maxExpanded = 512 * MiB, maxSelected = 32 * MiB;
const maxEntries = 32_768;
export interface TexturePack {
	version: string;
	tiles: Map<string, Uint8Array>;
	/** Each water strip's first frame is also its tile for thumbnails and drops. */
	waterFrames: Map<string, Uint8Array[]>;
	/** Native-size RGBA pixels, keyed by path within the textures directory. */
	art: Map<string, Uint8Array>;
	entities: Map<EntityAssetKey, MobAsset>;
	effects: Map<EffectName, Uint8Array[]>;
	sounds?: PackSounds;
	/** Asset keys the game needed when this pack was imported. */
	requested?: string[];
}

export const crackPaths = Array.from({ length: 10 }, (_, stage) => "environment/destroy_stage_" + stage);
const hudImages = [
	"heart", "heart_half", "heart_background", "heart_blink",
	"hunger_full", "hunger_half", "hunger_background", "hunger_blink", "bubble", "bubble_empty", "bubble_pop",
	"armor_full", "armor_half", "armor_empty",
] as const;
export const hotbarSlotPaths = Array.from({ length: 9 }, (_, slot) => "ui/hotbar_" + slot);
export const emptyArmorSlotImages = ["helmet", "chestplate", "leggings", "boots"]
	.map(part => `empty_armor_slot_${part}`);
export const packArtDimensions: ReadonlyMap<string, readonly [number, number]> = new Map<string, readonly [number, number]>([
	...crackPaths.map(path => [path, [TEX_SIZE, TEX_SIZE]] as const),
	["environment/sun", [32, 32]], ["environment/moon_phases", [128, 64]], ["environment/clouds", [256, 256]],
	...hudImages.map(name => ["ui/" + name, [9, 9]] as const),
	["gui/icons", [256, 256]],
	["map/map_background", [64, 64]], ["map/map_icons", [64, 64]],
	...hotbarSlotPaths.map(path => [path, [20, 22]] as const),
	["ui/hotbar_start_cap", [1, 22]], ["ui/hotbar_end_cap", [1, 22]],
	["ui/selected_hotbar_slot", [24, 24]],
	["ui/item_cell", [16, 16]], ["ui/dialog_background_opaque", [16, 16]],
	["ui/arrow_large", [22, 15]],
	["ui/flame_empty_image", [13, 13]], ["ui/flame_full_image", [13, 13]],
	["ui/arrow_inactive", [22, 15]], ["ui/arrow_active", [22, 15]],
	...emptyArmorSlotImages.map(name => ["ui/" + name, [16, 16]] as const),
	...armorSkins.map(path => [path, armorSkinSize] as const),
]);

/** The sheet wanes on the left first. In-game phases illuminate the right first. */
export const moonSheetOrder = [0, 7, 6, 5, 4, 3, 2, 1] as const;

// Internal name -> Bedrock atlas key, conventional image basename, variant index.
type Binding = readonly [key: string, filename: string, variant?: number];
const bindings = new Map<string, Binding>([
	["grass_block_side", ["grass_side", "grass_side"]], ["grass_block_top", ["grass_top", "grass_top"]],
	["oak_planks", ["oak_planks", "planks_oak"]], ["oak_log", ["oak_log_side", "log_oak"]],
	["oak_log_top", ["oak_log_top", "log_oak_top"]], ["bricks", ["brick", "brick"]],
	["lamp_block", ["redstone_lamp_on", "redstone_lamp_on"]],
	["oak_leaves", ["oak_leaves", "leaves_oak"]], ["oak_leaves_dense", ["oak_leaves", "leaves_oak_opaque", 1]],
	["spruce_leaves_dense", ["spruce_leaves", "leaves_spruce_opaque", 1]],
	["birch_leaves_dense", ["birch_leaves", "leaves_birch_opaque", 1]],
	["jungle_leaves_dense", ["jungle_leaves", "leaves_jungle_opaque", 1]],
	["acacia_leaves_dense", ["acacia_leaves", "leaves_acacia_opaque", 1]],
	["dark_oak_leaves", ["big_oak_leaves", "leaves_big_oak"]],
	["dark_oak_leaves_dense", ["big_oak_leaves", "leaves_big_oak_opaque", 1]],
	["cherry_leaves_dense", ["cherry_leaves", "cherry_leaves_opaque", 1]],
	["mangrove_leaves_dense", ["mangrove_leaves", "mangrove_leaves_opaque", 1]],
	["pale_oak_leaves_dense", ["pale_oak_leaves", "pale_oak_leaves_opaque", 1]],
	["azalea_leaves_dense", ["azalea_leaves", "azalea_leaves_opaque", 1]],
	["azalea_leaves_flowered_dense", ["azalea_leaves_flowered", "azalea_leaves_flowered_opaque", 1]],
	["reeds_item", ["reeds", "reeds"]],
	["water", ["still_water_grey", "water_still_grey"]], ["water_flow", ["flowing_water_grey", "water_flow_grey"]],
	["lava", ["still_lava", "lava_still"]], ["red_flower", ["red_flower", "flower_rose"]],
	["yellow_flower", ["yellow_flower", "flower_dandelion"]], ["short_grass", ["tallgrass", "tallgrass"]],
	["red_sand", ["sand", "red_sand", 1]], ["fern", ["tallgrass", "fern", 2]],
	["sunflower_front", ["sunflower_additional", "double_plant_sunflower_front", 0]],
	["sunflower_back", ["sunflower_additional", "double_plant_sunflower_back", 1]],
	["mushroom_block_skin_red", ["mushroom_block", "mushroom_block_skin_red", 1]],
	["mushroom_block_skin_brown", ["mushroom_block", "mushroom_block_skin_brown", 0]],
	["seagrass_short", ["seagrass_short", "seagrass"]],
	["pointed_dripstone_down_tip", ["pointed_dripstone_tip", "pointed_dripstone_down_tip", 0]],
	["pointed_dripstone_up_tip", ["pointed_dripstone_tip", "pointed_dripstone_up_tip", 1]],
	["cave_vines_body", ["cave_vines_body", "cave_vines_body", 0]],
	["cave_vines_head_berries", ["cave_vines_head", "cave_vines_head_berries", 1]],
	["tube_coral_block", ["coral_block", "coral_blue", 0]],
	["brain_coral_block", ["coral_block", "coral_pink", 1]],
	["bubble_coral_block", ["coral_block", "coral_purple", 2]],
	["fire_coral_block", ["coral_block", "coral_red", 3]],
	["horn_coral_block", ["coral_block", "coral_yellow", 4]],
	["tube_coral", ["coral", "coral_plant_blue", 0]],
	["brain_coral", ["coral", "coral_plant_pink", 1]],
	["bubble_coral", ["coral", "coral_plant_purple", 2]],
	["fire_coral", ["coral", "coral_plant_red", 3]],
	["horn_coral", ["coral", "coral_plant_yellow", 4]],
	["mushroom_block_skin_stem", ["mushroom_block", "mushroom_block_skin_stem", 3]],
	["snow_block", ["snow", "snow"]], ["sandstone", ["sandstone_side", "sandstone_normal"]],
	["coarse_dirt", ["coarse_dirt", "coarse_dirt"]], ["crafting_table_bottom", ["crafting_table_bottom", "planks_oak"]],
	["chest_top", ["chest_inventory", "chest_top", 0]], ["chest_side", ["chest_inventory", "chest_side", 1]],
	["chest_front", ["chest_inventory", "chest_front", 2]],
	["furnace_front", ["furnace_front", "furnace_front_off"]], ["farmland_dry", ["farmland", "farmland_dry", 1]],
	["farmland_moist", ["farmland", "farmland_wet"]], ["white_wool", ["wool", "wool_colored_white"]],
	["gray_wool", ["wool_colored_gray", "wool_colored_gray"]],
	["brown_wool", ["wool_colored_brown", "wool_colored_brown"]], ["black_wool", ["wool_colored_black", "wool_colored_black"]],
	["torch", ["torch_on", "torch_on"]], ["torch_item", ["torch", "torch"]],
	["lantern_item", ["lantern", "lantern"]],
	["cauldron_item", ["cauldron", "cauldron"]],
	["brewing_stand_item", ["brewing_stand", "brewing_stand"]],
	["wheat_seeds", ["seeds_wheat", "seeds_wheat"]], ["bow", ["bow_standby", "bow_standby"]],
	["book", ["book_normal", "book_normal"]],
	["fishing_rod", ["fishing_rod", "fishing_rod", 0]],
	[castRodTexture, ["fishing_rod", castRodTexture, 1]],
	["cod", ["fish", "fish"]],
	["cooked_cod", ["cooked_fish", "cooked_fish"]],
	["tropical_fish", ["clownfish", "clownfish"]],
	["golden_apple", ["apple_golden", "apple_golden"]],
	["golden_carrot", ["carrot_golden", "carrot_golden"]],
	["string", ["string", "string"]],
	["ink_sac", ["dye_powder", "dye_powder_black", 0]],
	["bucket", ["bucket", "bucket_empty"]], ["water_bucket", ["bucket", "bucket_water", 2]],
	["lava_bucket", ["bucket", "bucket_lava", 3]],
	["baked_potato", ["potato_baked", "potato_baked"]],
	["beetroot_seeds", ["seeds_beetroot", "seeds_beetroot"]],
	["melon_slice", ["melon", "melon"]],
	["melon_seeds", ["seeds_melon", "seeds_melon"]],
	["pumpkin_seeds", ["seeds_pumpkin", "seeds_pumpkin"]],
	["bone_meal", ["dye_powder", "dye_powder_white", 15]],
	["white_dye", ["dye_powder", "dye_powder_white_new", 19]],
	["orange_dye", ["dye_powder", "dye_powder_orange", 14]],
	["magenta_dye", ["dye_powder", "dye_powder_magenta", 13]],
	["light_blue_dye", ["dye_powder", "dye_powder_light_blue", 12]],
	["yellow_dye", ["dye_powder", "dye_powder_yellow", 11]],
	["lime_dye", ["dye_powder", "dye_powder_lime", 10]],
	["pink_dye", ["dye_powder", "dye_powder_pink", 9]],
	["gray_dye", ["dye_powder", "dye_powder_gray", 8]],
	["light_gray_dye", ["dye_powder", "dye_powder_silver", 7]],
	["cyan_dye", ["dye_powder", "dye_powder_cyan", 6]],
	["purple_dye", ["dye_powder", "dye_powder_purple", 5]],
	["blue_dye", ["dye_powder", "dye_powder_blue_new", 18]],
	["brown_dye", ["dye_powder", "dye_powder_brown_new", 17]],
	["green_dye", ["dye_powder", "dye_powder_green", 2]],
	["red_dye", ["dye_powder", "dye_powder_red", 1]],
	["black_dye", ["dye_powder", "dye_powder_black_new", 16]],
]);
bowPullingTextures.forEach((name, index) => bindings.set(name, ["bow_pulling", name, index]));
for (const [prefix, material, index] of [
	["wooden", "wood", 0], ["stone", "stone", 1], ["iron", "iron", 2], ["copper", "copper", 6],
	["golden", "gold", 3], ["diamond", "diamond", 4],
] as const) {
	for (const tool of ["pickaxe", "axe", "shovel", "hoe", "sword"]) {
		bindings.set(`${prefix}_${tool}`, [tool, `${material}_${tool}`, index]);
	}
}
for (const [prefix, material, index] of [
	["leather", "leather", 0], ["iron", "iron", 2], ["golden", "gold", 3],
	["diamond", "diamond", 4], ["copper", "copper", 6],
] as const) {
	for (const part of ["helmet", "chestplate", "leggings", "boots"]) {
		bindings.set(`${prefix}_${part}`, [part, `${material}_${part}`, index]);
	}
}
for (const [stage, index] of [["sprout", 0], ["shoot", 2], ["green", 5], ["ripe", 7]] as const) {
	bindings.set("wheat_" + stage, ["wheat", "wheat_stage_" + index, index]);
}
for (let age = 0; age < 4; age++) {
	for (const [crop, key] of [["carrots", "carrots"], ["potatoes", "potatoes"], ["beetroots", "beetroot"]]) {
		bindings.set(`${crop}_${age}`, [key, `${crop}_stage_${age}`, age]);
	}
	for (const fruit of ["melon", "pumpkin"]) {
		bindings.set(`${fruit}_vine_${age}`, [`${fruit}_stem`, `${fruit}_stem_disconnected`, 0]);
	}
}
for (const meat of ["beef", "porkchop", "chicken", "mutton"]) {
	for (const state of ["raw", "cooked"]) bindings.set(`${state}_${meat}`, [`${meat}_${state}`, `${meat}_${state}`]);
}

// Current Bedrock block-face keys that differ from our names and the older variant arrays.
const currentBlockKeys = new Map([
	["stone", "flattened_stone"], ["dirt", "flattened_dirt"], ["sand", "flattened_sand"],
	["sandstone", "flattened_sandstone"], ["sandstone_top", "flattened_sandstone_top"],
	["sandstone_bottom", "flattened_sandstone_bottom"], ["white_wool", "wool_colored_white"],
	["furnace_front", "furnace_front_off"],
]);

function parseJson(bytes: Uint8Array): unknown {
	// Bedrock Samples uses JSON with comments. Preserve quoted strings (including URLs).
	const json = new TextDecoder("utf-8", { fatal: true }).decode(bytes)
		.replace(/"(?:\\.|[^"\\])*"|\/\/[^\r\n]*|\/\*[\s\S]*?\*\//g, token => token[0] === '"' ? token : " ");
	return JSON.parse(json);
}

export function parseAtlas(bytes: Uint8Array): Record<string, unknown> {
	const atlas = parseJson(bytes);
	if (!record(atlas) || !record(atlas.texture_data)) throw new Error("texture_data の形式が正しくありません");
	return atlas.texture_data;
}

function imagePath(name: string, atlas: Record<string, unknown>, item: boolean): string | undefined {
	const [key, basename, index = 0] = bindings.get(name) ?? [name, name];
	const atlasKey = [item ? undefined : currentBlockKeys.get(name), name, key]
		.find(candidate => candidate !== undefined && Object.hasOwn(atlas, candidate));
	let path: unknown = `textures/${item ? "items" : "blocks"}/${basename}`;
	if (atlasKey !== undefined) {
		const entry = atlas[atlasKey];
		const variant = atlasKey === key ? index : 0;
		if (!record(entry) || (variant > 0 && !Array.isArray(entry.textures))) return;
		path = Array.isArray(entry.textures) ? entry.textures[variant] : entry.textures;
		if (record(path)) path = path.path;
	}
	return texturePath(path);
}

function validAssetPath(path: unknown, prefix: string): path is string {
	return typeof path === "string" && path.startsWith(prefix)
		&& path.split("/").every(part => /^[\w.-]+$/.test(part) && part !== "." && part !== "..");
}

function texturePath(path: unknown): string | undefined {
	return validAssetPath(path, "textures/") ? path.replace(/\.(png|tga)$/, "") : undefined;
}

function soundNumber(value: unknown, [min, max]: readonly [number, number]): number {
	return typeof value === "number" && Number.isFinite(value) ? Math.max(min, Math.min(max, value)) : 1;
}

function soundVariants(document: unknown, fileFor: (name: string) => FileEntry | undefined) {
	const events = new Map<string, { entry: FileEntry; settings: Omit<PackSound, "bytes"> }[]>();
	const entries = new Set<FileEntry>();
	if (!record(document) || !record(document.sound_definitions)) return { events, entries };
	for (const event of packSoundEvents) {
		const alias = packSoundAliases[event];
		const definition = document.sound_definitions[event] ?? (alias ? document.sound_definitions[alias] : undefined);
		if (!record(definition) || !Array.isArray(definition.sounds)) continue;
		const variants = [];
		for (const sound of definition.sounds) {
			const fields: Record<string, unknown> = record(sound) ? sound : { name: sound };
			if (!validAssetPath(fields.name, "sounds/")) continue;
			const entry = fileFor(fields.name);
			if (!entry || entry.uncompressedSize > MAX_FSB_BYTES) continue;
			const volume = soundNumber(fields.volume, soundRanges.volume);
			const pitch = soundNumber(fields.pitch, soundRanges.pitch);
			const weight = soundNumber(fields.weight, soundRanges.weight);
			variants.push({ entry, settings: { volume, pitch, weight } });
			entries.add(entry);
		}
		if (variants.length) events.set(event, variants);
	}
	return { events, entries };
}

async function readEntry(entry: FileEntry, limit: number): Promise<Uint8Array<ArrayBuffer>> {
	if (entry.encrypted || ![0, 8].includes(entry.compressionMethod) || entry.uncompressedSize > limit) {
		throw new Error("対象ファイルのサイズまたは圧縮形式に対応していません");
	}
	const bytes = new Uint8Array(entry.uncompressedSize);
	let used = 0;
	await entry.getData(new WritableStream<Uint8Array>({
		write(chunk) {
			if (chunk.length > bytes.length - used) throw new Error("展開サイズが宣言と一致しません");
			bytes.set(chunk, used);
			used += chunk.length;
		},
	}), { checkSignature: true, useWebWorkers: false });
	if (used !== bytes.length) throw new Error("展開サイズが宣言と一致しません");
	return bytes;
}

function pngDimensions(bytes: Uint8Array): [number, number] {
	const signature = [137, 80, 78, 71, 13, 10, 26, 10];
	if (bytes.length < 33 || !signature.every((byte, i) => bytes[i] === byte)) throw new Error("PNG が破損しています");
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	const width = view.getUint32(16), height = view.getUint32(20);
	if (view.getUint32(8) !== 13 || view.getUint32(12) !== 0x49484452 || !imageDimensions(width, height)) {
		throw new Error("PNG の寸法に対応していません");
	}
	return [width, height];
}

function staticPng(bytes: Uint8Array): boolean {
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	for (let at = 8; at < bytes.length;) {
		if (bytes.length - at < 12) throw new Error("PNG が破損しています");
		const length = view.getUint32(at);
		if (length > bytes.length - at - 12) throw new Error("PNG が破損しています");
		if (view.getUint32(at + 4) === 0x6163544c) return false;
		at += length + 12;
	}
	return true;
}

export function pngTileWidth(bytes: Uint8Array): number | undefined {
	const [width, height] = pngDimensions(bytes);
	if (height % width === 0 && staticPng(bytes)) return width;
}

async function decodeTile(bytes: Uint8Array<ArrayBuffer>, width: number, frame: number): Promise<Uint8Array> {
	const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }), 0, frame * width, width, width);
	try {
		const canvas = new OffscreenCanvas(TEX_SIZE, TEX_SIZE);
		const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
		ctx.imageSmoothingEnabled = false;
		ctx.drawImage(bitmap, 0, 0, TEX_SIZE, TEX_SIZE);
		return new Uint8Array(ctx.getImageData(0, 0, TEX_SIZE, TEX_SIZE).data.buffer);
	} finally { bitmap.close(); }
}

async function decodeArt(bytes: Uint8Array<ArrayBuffer>, width: number, height: number): Promise<Uint8Array> {
	const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
	try {
		const canvas = new OffscreenCanvas(width, height);
		const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
		ctx.drawImage(bitmap, 0, 0);
		return new Uint8Array(ctx.getImageData(0, 0, width, height).data.buffer);
	} finally { bitmap.close(); }
}

function prepareArt(path: string, pixels: Uint8Array): Uint8Array {
	const celestial = path === "environment/sun" || path === "environment/moon_phases";
	if (!celestial && !path.startsWith("environment/destroy_stage_")) return pixels;
	for (let i = 0; i < pixels.length; i += 4) {
		if (celestial) {
			// Black contributes no light. Fade the low-intensity halo into the sky.
			const brightness = Math.max(pixels[i], pixels[i + 1], pixels[i + 2]);
			pixels[i + 3] = Math.round(pixels[i + 3] * Math.min(brightness / 56, 1));
		} else if (pixels[i + 3] <= 1) {
			pixels.fill(0, i, i + 4);
		}
	}
	return pixels;
}

function decodeTga(bytes: Uint8Array): NativeImage | undefined {
	if (bytes.length < 18) return;
	const type = bytes[2], descriptor = bytes[17];
	const alphaBits = descriptor & 0x0f;
	// Reject right-to-left and interleaved images. Bit 5 marks the vertical origin.
	if (bytes[1] !== 0 || (type !== 2 && type !== 10) || bytes[16] !== 32 || (descriptor & 0xd0)) return;
	if (alphaBits !== 0 && alphaBits !== 8) return;
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	const width = view.getUint16(12, true), height = view.getUint16(14, true);
	if (!imageDimensions(width, height)) return;
	const total = width * height;
	let source = 18 + bytes[0];
	const pixels = new Uint8Array(total * 4);
	for (let pixel = 0; pixel < total;) {
		if (source >= bytes.length) return;
		const packet = type === 10 ? bytes[source++] : 0;
		const repeat = (packet & 0x80) !== 0;
		const count = type === 2 ? total : (packet & 0x7f) + 1;
		const end = source + 4 * (repeat ? 1 : count);
		if (pixel + count > total || end > bytes.length) return;
		for (let i = 0; i < count; i++, pixel++) {
			const x = pixel % width, y = Math.floor(pixel / width);
			const dest = ((descriptor & 0x20 ? y : height - 1 - y) * width + x) * 4;
			const p = source + (repeat ? 0 : i * 4);
			pixels[dest] = bytes[p + 2];
			pixels[dest + 1] = bytes[p + 1];
			pixels[dest + 2] = bytes[p];
			pixels[dest + 3] = alphaBits === 8 ? bytes[p + 3] : 255;
		}
		source = end;
	}
	return { width, height, pixels };
}

function sampleTile(image: NativeImage, x0: number, y0: number, width: number, height: number): Uint8Array {
	const tile = new Uint8Array(TEX_SIZE ** 2 * 4);
	for (let y = 0; y < TEX_SIZE; y++) {
		const offset = (y0 + Math.floor((y + 0.5) * height / TEX_SIZE)) * image.width + x0;
		for (let x = 0; x < TEX_SIZE; x++) {
			const p = (offset + Math.floor((x + 0.5) * width / TEX_SIZE)) * 4;
			tile.set(image.pixels.subarray(p, p + 4), (y * TEX_SIZE + x) * 4);
		}
	}
	return tile;
}

// The 16×32×6 mattress in Bedrock Samples' geometry.bed uses box UV [0, 0].
const bedTexturePath = "textures/entity/bed/white";
// Legacy textures/blocks/bed_*.png include transparent gaps around the legs,
// which render black on our solid bed mesh.
const bedFaces = [
	["bed_head_top", 6, 6, "top"],
	["bed_feet_top", 6, 22, "top"],
	["bed_head_side", 0, 6, "side"],
	["bed_feet_side", 0, 22, "side"],
	["bed_head_end", 6, 0, "end"],
	["bed_feet_end", 22, 0, "end"],
] as const;

function sampleBedFace(image: NativeImage, x0: number, y0: number, face: typeof bedFaces[number][3]): Uint8Array {
	const tile = new Uint8Array(TEX_SIZE ** 2 * 4);
	const height = face === "top" ? 16 : 9;
	const scale = image.width / 64;
	for (let y = 0; y < TEX_SIZE; y++) for (let x = 0; x < TEX_SIZE; x++) {
		// Extend the upper edge into the unused rows so mipmaps keep its color.
		const row = Math.max(0, y - (TEX_SIZE - height)) + 0.5;
		// Rotate the long side and flip the ends to put the wood along the bottom.
		const depth = 6 - row * 6 / height;
		const sx = x0 + (face === "side" ? depth : x + 0.5);
		const sy = y0 + (face === "side" ? x + 0.5 : face === "end" ? depth : row);
		const src = (Math.floor(sy * scale) * image.width + Math.floor(sx * scale)) * 4;
		const dst = (y * TEX_SIZE + x) * 4;
		tile.set(image.pixels.subarray(src, src + 4), dst);
	}
	return tile;
}

const effectSources = {
	fire: "textures/blocks/fire_0",
	explosion: "particles/large_explosion_level.json",
	smoke: "particles/basic_smoke.json",
	waterSplash: "particles/water_splash.json",
	rainSplash: "particles/rain_splash.json",
	flame: "particles/basic_flame.json",
	crit: "particles/critical_hit.json",
	lavaSpark: "particles/lava_particle.json",
	deathPuff: "particles/explosion_death.json",
	bubble: "particles/basic_bubble.json",
	heart: "particles/heart.json",
} as const;
export type EffectName = keyof typeof effectSources;
export const effectNames = Object.keys(effectSources) as EffectName[];
export const MAX_EFFECT_FRAMES = 64;

const entityArtGroups = [
	...entityNames.map(name => name === "sheep" ? [name, "sheep/sheared"] as const
		: name === "player" ? [name, "player/slim"] as const
			: name === "villager" ? [name, ...villagerClothingAssets] as const : [name] as const),
	babyVillagerAssets,
	["sheep/baby"] as const,
];
const alexTexturePath = "textures/entity/alex";
const effectArtGroups = [
	["fire"], ["explosion", "smoke"],
	...effectNames.slice(3).map(name => [name]),
] as const satisfies readonly (readonly EffectName[])[];

function missingEntityArtGroups(pack: TexturePack) {
	return [
		...entityArtGroups.map(keys => ({
			name: keys[0],
			missing: keys.filter(key => !pack.entities.has(key)).map(key => `entity:${key}`),
		})),
		...effectArtGroups.map(keys => ({
			name: keys[0],
			missing: keys.filter(key => !pack.effects.has(key)).map(key => `effect:${key}`),
		})),
	].filter(group => group.missing.length);
}

export function missingEntityArt(pack: TexturePack): string[] {
	return missingEntityArtGroups(pack).map(group => group.name);
}

function particleArt(document: unknown) {
	if (!record(document) || !record(document.particle_effect)) return;
	const { description, components } = document.particle_effect;
	if (!record(description) || !record(description.basic_render_parameters) || !record(components)) return;
	const path = texturePath(description.basic_render_parameters.texture);
	const billboard = components["minecraft:particle_appearance_billboard"];
	if (!path || !record(billboard) || !record(billboard.uv)) return;
	const { texture_width: width, texture_height: height, flipbook, uv, uv_size } = billboard.uv;
	if (typeof width !== "number" || typeof height !== "number" || !imageDimensions(width, height) ||
		(flipbook !== undefined && !record(flipbook))) return;
	// Splash UVs select equally spaced frames from one row. Only accept this expression shape.
	const uvPair = Array.isArray(uv) && uv.length === 2 ? uv : undefined;
	const randomUV = !flipbook && typeof uvPair?.[0] === "string"
		? /^\s*(\d+)\s*\+\s*Math\.Round\(\s*variable\.particle_random_1\s*\*\s*(\d+)(?:\.0+)?\s*\)\s*\*\s*(\d+)\s*$/.exec(uvPair[0])
		: null;
	const base = flipbook ? flipbook.base_UV : randomUV ? [Number(randomUV[1]), uvPair?.[1]] : uv;
	const size = flipbook ? flipbook.size_UV : uv_size;
	const step = flipbook ? flipbook.step_UV : [Number(randomUV?.[3] ?? 0), 0];
	const count = flipbook ? flipbook.max_frame : 1 + Number(randomUV?.[2] ?? 0);
	if (!vector(base, 2) || !vector(size, 2) || !vector(step, 2) ||
		![...base, ...size, ...step].every(Number.isInteger) || size.some(n => n <= 0) ||
		typeof count !== "number" || !Number.isInteger(count) || count < 1 || count > MAX_EFFECT_FRAMES) return;
	const rects = Array.from({ length: count }, (_, i) => [base[0] + step[0] * i, base[1] + step[1] * i] as const);
	if (rects.some(([x, y]) => x < 0 || y < 0 || x + size[0] > width || y + size[1] > height)) return;
	return { path, width, height, rects, size };
}

const unofficialPack = "公式の Bedrock Samples の ZIP ではありません。手順 1 のページから、名前が -full.zip で終わるファイルをダウンロードしてください。";
const bedrockUuid = "66c6e9a8-3093-462a-9c36-dbb052165822";

export function isPackVersion(value: unknown): value is string {
	return typeof value === "string" && /^\d+(?:\.\d+){2,3}(?:-preview)?$/.test(value);
}

export function packLabel(pack: TexturePack): string {
	return `Bedrock Samples v${pack.version}`;
}

export function packMissingNotice(pack: TexturePack, names: readonly string[]): string {
	const missing = [
		...[...new Set(names)].filter(name => !pack.tiles.has(name)).map(name => [`tile:${name}`]),
		...[...packArtDimensions.keys()].filter(path => !pack.art.has(path)).map(path => [`art:${path}`]),
		...missingEntityArtGroups(pack).map(group => group.missing),
		...packSoundEvents.filter(event => !pack.sounds?.get(event)?.length).map(event => [`sound:${event}`]),
	];
	if (!missing.length) return "";
	if (!pack.requested) {
		return `取り込んだあとに増えた素材が ${missing.length} 件あるかもしれません。同じ ZIP を入れ直すと使えます`;
	}
	const requested = new Set(pack.requested);
	const unavailable = missing.filter(keys => keys.some(key => requested.has(key))).length;
	const added = missing.length - unavailable;
	const notices = [];
	if (unavailable) notices.push(`この版のパックに無い素材が ${unavailable} 件あります`);
	if (added) notices.push(`ゲームの更新で新しい素材が ${added} 件増えました。同じ ZIP を入れ直すと使えます`);
	return notices.join("。");
}

export type PackProgress = (done: number, total: number) => void;

export function texturePackRoot(files: ReadonlyMap<string, FileEntry>): string {
	const manifest = "resource_pack/manifest.json";
	const roots = [...files.keys()].filter(path => /^(?:[^/]+\/)?resource_pack\/manifest\.json$/.test(path))
		.map(path => path.slice(0, -manifest.length))
		.filter(root => root !== "__MACOSX/"
			&& ["resource_pack/textures/terrain_texture.json", "resource_pack/textures/item_texture.json"]
				.every(path => files.has(root + path)));
	if (roots.length !== 1) throw new Error(unofficialPack);
	return roots[0];
}

/** Called after each successful ZIP read, before the file is parsed or decoded. */
export type PackEntryRead = (path: string) => void;

export async function importTexturePack(
	file: File, { names, spriteStart }: TextureLayout, onProgress?: PackProgress, decode = decodeTile, decodeNative = decodeArt,
	onEntryRead?: PackEntryRead,
): Promise<TexturePack> {
	if (!/\.zip$/i.test(file.name)) throw new Error(unofficialPack);
	if (file.size > maxArchive) throw new Error("256 MiB 以下の .zip を選んでください");
	const zip = new ZipReader(new BlobReader(file), { strictness: "strict", filenameValidation: "strict" });
	try {
		const files = new Map<string, FileEntry>();
		let count = 0, expanded = 0;
		for await (const entry of zip.getEntriesGenerator()) {
			expanded += entry.uncompressedSize;
			if (++count > maxEntries || expanded > maxExpanded) throw new Error("アーカイブの件数または展開サイズが上限を超えています");
			if (entry.filename.length > 512 || /[\\:\x00-\x1f]/.test(entry.filename)) throw new Error("パック内のパスが不正です");
			if (entry.directory || entry.symlink) continue;
			const parts = entry.filename.split("/");
			if (parts.includes("__MACOSX") || parts.at(-1)!.startsWith("._")) continue;
			if (/^(?:[^/]+\/)?resource_pack\/(?:manifest\.json|entity\/[^/]+\.entity\.json|models\/.+\.json|particles\/[^/]+\.json|textures\/(?:terrain_texture\.json|item_texture\.json|.+\.(?:png|tga))|sounds\/(?:sound_definitions\.json|.+\.fsb))$/.test(entry.filename)) {
				if (files.has(entry.filename)) throw new Error(unofficialPack);
				files.set(entry.filename, entry);
			}
		}
		const root = texturePackRoot(files);
		const resource = root + "resource_pack/";
		const read = async (entry: FileEntry, limit: number) => {
			const bytes = await readEntry(entry, limit);
			onEntryRead?.(entry.filename.slice(root.length));
			return bytes;
		};
		const readJson = (path: string) => read(files.get(path)!, 2 * MiB);
		const manifestBytes = await readJson(resource + "manifest.json");
		const terrainBytes = await readJson(resource + "textures/terrain_texture.json");
		const itemBytes = await readJson(resource + "textures/item_texture.json");
		let version: string, terrain: Record<string, unknown>, items: Record<string, unknown>;
		try {
			const manifest = parseJson(manifestBytes);
			const header = record(manifest) && record(manifest.header) ? manifest.header : undefined;
			const engine = header?.min_engine_version;
			if (header?.uuid !== bedrockUuid || !Array.isArray(engine) || engine.length !== 3 ||
				!engine.every(part => Number.isInteger(part) && part >= 0)) {
				throw new Error(unofficialPack);
			}
			const engineParts = engine.map(part => String(BigInt(part)));
			const named = /^bedrock-samples-v(\d+(?:\.\d+){2,3})(-preview)?-full\.zip$/i.exec(file.name);
			version = named && named[1].split(".").slice(0, 3).every((part, i) => part.replace(/^0+(?=\d)/, "") === engineParts[i])
				? (named[1] + (named[2] ?? "")).toLowerCase() : engineParts.join(".");
			terrain = parseAtlas(terrainBytes);
			items = parseAtlas(itemBytes);
		} catch {
			throw new Error(unofficialPack);
		}
		const wanted = new Set(names);
		const requested = [
			...[...wanted].map(name => `tile:${name}`),
			...[...packArtDimensions.keys()].map(path => `art:${path}`),
			...entityArtGroups.flatMap(keys => keys.map(key => `entity:${key}`)),
			...effectArtGroups.flatMap(keys => keys.map(key => `effect:${key}`)),
			...packSoundEvents.map(event => `sound:${event}`),
		];
		const soundDefinitions = files.get(resource + "sounds/sound_definitions.json");
		let soundDocument: unknown;
		if (soundDefinitions) {
			try {
				soundDocument = parseJson(await read(soundDefinitions, 4 * MiB));
			} catch {
				// An unreadable sound definition leaves all sound events unresolved.
			}
		}
		const soundSelection = soundVariants(soundDocument, name => files.get(resource + name + ".fsb"));
		const sprites = new Set(names.slice(spriteStart));
		if (wanted.has("torch_item")) wanted.add("torch");
		if (wanted.has("grass_block_side")) wanted.add("dirt");
		const images = new Map<FileEntry, string[]>();
		let selected = 0;
		for (const name of wanted) {
			if (bedFaces.some(([faceName]) => faceName === name)) continue;
			const item = sprites.has(name);
			// These carried sprites are catalogued in Bedrock's terrain atlas.
			const carriedBlockSprite = item && (name === "waterlily_carried" || name === "vine_carried");
			const path = name === fishingHookTexture ? "textures/entity/fishing_hook"
				: carriedBlockSprite && Object.hasOwn(terrain, name)
					? imagePath(name, terrain, false)
					: imagePath(name, item ? items : terrain, item);
			const entry = path && (files.get(resource + path + ".png") ?? files.get(resource + path + ".tga"));
			if (!entry) continue;
			const aliases = images.get(entry);
			if (aliases) aliases.push(name);
			else {
				selected += entry.uncompressedSize;
				if (selected > maxSelected) throw new Error("使用する画像の合計が 32 MiB を超えています");
				images.set(entry, [name]);
			}
		}
		const tiles = new Map<string, Uint8Array>();
		const waterFrames = new Map<string, Uint8Array[]>();
		const art = new Map<string, Uint8Array>();
		const artEntries = [...packArtDimensions].flatMap(([path, dimensions]) => {
			const base = resource + "textures/" + path;
			const entry = files.get(base + ".png")
				?? (path.startsWith("models/armor/") ? files.get(base + ".tga") : undefined);
			return entry ? [{ path, dimensions, entry }] : [];
		});
		let done = 0;
		const entityEntries = entityNames.flatMap(name => {
			const definition = name === "villager" || name === "zombie_villager" ? `${name}_v2` : name;
			const entry = files.get(resource + `entity/${definition}.entity.json`);
			return entry ? [{ name, entry }] : [];
		});
		const effectEntries = effectNames.map(name => [name, effectSources[name]] as const).filter(([name, path]) => name === "fire"
			? files.has(resource + path + ".png") || files.has(resource + path + ".tga") : files.has(resource + path));
		const wantedBedFaces = bedFaces.filter(([name]) => wanted.has(name));
		const hasBedSheet = wantedBedFaces.length > 0
			&& (files.has(resource + bedTexturePath + ".png") || files.has(resource + bedTexturePath + ".tga"));
		const hasAlexSkin = files.has(resource + alexTexturePath + ".png");
		const total = images.size + artEntries.length + entityEntries.length + effectEntries.length + Number(hasBedSheet)
			+ Number(hasAlexSkin) + Number(Boolean(soundDefinitions)) + soundSelection.entries.size;
		onProgress?.(done, total);
		if (soundDefinitions) onProgress?.(++done, total);
		for (const [entry, aliases] of images) {
			const bytes = await read(entry, 4 * MiB);
			const animated = aliases.includes("water") || aliases.includes("water_flow");
			const maxFrames = animated ? WATER_FRAME_COUNT : 1;
			let frames: Uint8Array[];
			if (entry.filename.endsWith(".tga")) {
				const image = decodeTga(bytes);
				const size = image ? Math.min(image.width, image.height) : 0;
				frames = image ? Array.from({ length: Math.min(maxFrames, Math.floor(image.height / size)) },
					(_, frame) => sampleTile(image, 0, frame * size, size, size)) : [];
			} else {
				const width = pngTileWidth(bytes);
				frames = [];
				if (width) {
					const height = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(20);
					for (let frame = 0; frame < Math.min(maxFrames, height / width); frame++) {
						frames.push(await decode(bytes, width, frame));
					}
				}
			}
			onProgress?.(++done, total);
			if (!frames.length) continue;
			for (const name of aliases) {
				if (name === "water" || name === "water_flow") {
					const alpha = name === "water" ? 156 : 166;
					const water = frames.map(frame => {
						const pixels = frame.slice();
						for (let i = 3; i < pixels.length; i += 4) pixels[i] = alpha;
						return pixels;
					});
					waterFrames.set(name, water);
					tiles.set(name, water[0]);
				} else {
					tiles.set(name, frames[0]);
				}
			}
		}
		const selectedEntries = new Set(images.keys());
		const readSelected = async (entry: FileEntry, limit: number) => {
			if (!selectedEntries.has(entry)) {
				if (entry.uncompressedSize > limit || selected + entry.uncompressedSize > maxSelected) {
					throw new Error("パックで使用するファイルの展開サイズが上限を超えています");
				}
				selected += entry.uncompressedSize;
				selectedEntries.add(entry);
			}
			return read(entry, limit);
		};
		for (const { path, dimensions: [width, height], entry } of artEntries) {
			try {
				const bytes = await readSelected(entry, 4 * MiB);
				if (entry.filename.endsWith(".tga")) {
					const image = decodeTga(bytes);
					if (image?.width === width && image.height === height) art.set(path, image.pixels);
				} else {
					const [w, h] = pngDimensions(bytes);
					if (w === width && h === height && staticPng(bytes)) {
						const pixels = await decodeNative(bytes, width, height);
						if (pixels.length === width * height * 4) art.set(path, prepareArt(path, pixels));
					}
				}
			} catch {
				// Unreadable optional images are treated as missing.
			}
			onProgress?.(++done, total);
		}
		const readDefinition = async (entry: FileEntry) => parseJson(await readSelected(entry, 2 * MiB));
		const nativeImages = new Map<string, NativeImage>();
		const readNative = async (path: string): Promise<NativeImage | undefined> => {
			const cached = nativeImages.get(path);
			if (cached) return cached;
			const entry = files.get(resource + path + ".png") ?? files.get(resource + path + ".tga");
			if (!entry) return;
			const bytes = await readSelected(entry, 4 * MiB);
			let image: NativeImage | undefined;
			if (entry.filename.endsWith(".tga")) image = decodeTga(bytes);
			else {
				const [width, height] = pngDimensions(bytes);
				if (staticPng(bytes)) {
					const pixels = await decodeNative(bytes, width, height);
					if (pixels.length === width * height * 4) image = { width, height, pixels };
				}
			}
			if (image) nativeImages.set(path, image);
			return image;
		};
		if (hasBedSheet) {
			try {
				const sheet = await readNative(bedTexturePath);
				if (sheet && sheet.width === sheet.height && sheet.width % 64 === 0) {
					for (const [name, x, y, face] of wantedBedFaces) tiles.set(name, sampleBedFace(sheet, x, y, face));
				}
			} catch {
				// Unreadable optional images are treated as missing.
			}
			onProgress?.(++done, total);
		}

		const requests: { name: EntityAssetKey; id: string; texture: NativeImage }[] = [];
		for (const { name, entry } of entityEntries) {
			try {
				const document = await readDefinition(entry);
				const client = record(document) && document["minecraft:client_entity"];
				const description = record(client) && client.description;
				if (record(description) && record(description.textures) && record(description.geometry)) {
					const { geometry, textures } = description;
					const defaultGeometry = geometry.default ?? (fishNames.some(fish => fish === name) ? Object.values(geometry)[0] : undefined);
					const variants: readonly (readonly [EntityAssetKey, unknown, unknown])[] = name === "villager" ? [
						[name, geometry.default, textures.base], ["villager/baby", geometry.baby, textures.baby_base],
					] : name === "sheep" ? [
						[name, geometry.default, textures.default], ["sheep/sheared", geometry.sheared, textures.default],
						["sheep/baby", geometry.baby, textures.baby],
					] : [[name, defaultGeometry, textures.default]];
					for (const [key, id, source] of variants) {
						const path = texturePath(source);
						if (!path || typeof id !== "string") continue;
						try {
							const texture = await readNative(path);
							if (texture) requests.push({ name: key, id, texture });
						} catch {
							// A damaged image leaves other variants available.
						}
					}
				}
			} catch {
				// Entity art is optional, so a broken file only affects this entity.
			}
		}
		if (hasAlexSkin) {
			try {
				const texture = await readNative(alexTexturePath);
				if (texture) requests.push({ name: "player/slim", id: "geometry.humanoid.customSlim", texture });
			} catch {
				// Unreadable optional images are treated as missing.
			}
		}
		const entities = new Map<EntityAssetKey, MobAsset>();
		if (requests.length) {
			const definitions = new Map<string, GeometryDefinition>();
			const modelRoot = resource + "models/";
			for (const [path, entry] of files) {
				if (!path.startsWith(modelRoot)) continue;
				try {
					for (const [id, definition] of geometryDefinitions(await readDefinition(entry))) {
						// The entity directory takes precedence over the older aggregate models.
						if (!definitions.has(id) || path.startsWith(modelRoot + "entity/")) definitions.set(id, definition);
					}
				} catch {
					// Unsupported or unreadable definitions are missing if an entity requires them.
				}
			}
			for (const { name, id, texture } of requests) {
				const asset = resolveGeometry(id, definitions, texture);
				if (asset) entities.set(name, asset);
			}
			const clothing = [
				...villagerClothingAssets.map(key => [key, "villager", key.slice("villager/".length)] as const),
				...babyVillagerBiomeAssets.map(key => [key, "villager/baby", `biomes/${key.slice("villager/baby/".length)}_baby`] as const),
			];
			for (const [key, base, source] of clothing) {
				const villager = entities.get(base);
				if (!villager) continue;
				try {
					const texture = await readNative(`textures/entity/villager2/${source}`);
					if (texture?.width === villager.texture.width && texture.height === villager.texture.height) {
						entities.set(key, { ...villager, texture });
					}
				} catch {
					// A damaged overlay leaves the base and other overlays available.
				}
			}
		}
		const entityCount = entityEntries.length + Number(hasAlexSkin);
		if (entityCount) onProgress?.(done += entityCount, total);

		const effects = new Map<EffectName, Uint8Array[]>();
		for (const [name, path] of effectEntries) {
			try {
				if (name === "fire") {
					const image = await readNative(path);
					if (image && image.height % image.width === 0 && image.height / image.width <= MAX_EFFECT_FRAMES) {
						effects.set(name, Array.from({ length: image.height / image.width }, (_, frame) =>
							sampleTile(image, 0, frame * image.width, image.width, image.width)));
					}
				} else {
					const animation = particleArt(await readDefinition(files.get(resource + path)!));
					const image = animation && await readNative(animation.path);
					if (image && image.width === animation.width && image.height === animation.height) {
						effects.set(name, animation.rects.map(([x, y]) => sampleTile(image, x, y, animation.size[0], animation.size[1])));
					}
				}
			} catch {
				// Unreadable effect art is counted as missing.
			}
			onProgress?.(++done, total);
		}
		const torch = tiles.get("torch");
		if (torch && wanted.has("torch_item") && !tiles.has("torch_item")) tiles.set("torch_item", torch);
		const fringe = tiles.get("grass_block_side"), dirt = tiles.get("dirt");
		if (fringe) {
			const side = (dirt ?? missingTile).slice();
			for (let i = 0; i < side.length; i += 4) {
				if (fringe[i + 3]) side.fill(0, i, i + 3);
				side[i + 3] = fringe[i + 3] ? fringe[i] : 0;
			}
			tiles.set("grass_block_side", side);
		}
		if (!names.includes("torch")) tiles.delete("torch");
		if (!names.includes("dirt")) tiles.delete("dirt");
		if (!tiles.size) {
			throw new Error("ブロックとアイテムの画像が入っていません。手順 1 のページで、名前が -full.zip で終わるファイルをダウンロードして、もう一度開いてください。");
		}
		const soundBytes = new Map<FileEntry, Uint8Array | null>();
		let remainingSoundBytes = MAX_PACK_SOUND_BYTES;
		const readSound = async (entry: FileEntry) => {
			if (soundBytes.has(entry)) return soundBytes.get(entry);
			if (entry.uncompressedSize > remainingSoundBytes) remainingSoundBytes = 0;
			if (remainingSoundBytes === 0) return;
			let result: Uint8Array | null = null;
			try {
				const bytes = await read(entry, MAX_FSB_BYTES);
				decodeFsb(bytes);
				remainingSoundBytes -= bytes.length;
				result = bytes;
			} catch {
				// Other variations and the synthesized effects are still available.
			}
			soundBytes.set(entry, result);
			onProgress?.(++done, total);
			return result;
		};
		const sounds: PackSounds = new Map();
		for (const [event, variants] of soundSelection.events) {
			const available: PackSound[] = [];
			for (const { entry, settings } of variants) {
				const bytes = await readSound(entry);
				if (!bytes) continue;
				available.push({ bytes, ...settings });
				if (available.length === MAX_SOUND_VARIANTS) break;
			}
			if (available.length) sounds.set(event, available);
		}
		if (done < total) onProgress?.(total, total);
		return { version, tiles, waterFrames, art, entities, effects, sounds, requested };
	} finally { await zip.close(); }
}
