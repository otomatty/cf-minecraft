// Original, deterministic tile patterns for host and browser tests.
import { readFile } from "node:fs/promises";
import { ClientCore, gameTextureLayout } from "../src/client/client-core.ts";
import { villagerBiomeAssets, villagerProfessionAssets } from "../src/client/mobs/catalog.ts";
import { fishNames, variantMobBases } from "../src/client/mobs/catalog.ts";
import { packSoundAliases, packSoundEvents } from "../src/client/audio/pack-events.ts";
import { deflateSync, inflateSync } from "node:zlib";
import { Uint8ArrayReader, Uint8ArrayWriter, ZipWriter } from "@zip.js/zip.js/lib/zip-core-custom.js";
import { crc32 } from "../src/shared/world-archive.ts";
import { leafTextures, tintedLeafTextures } from "../src/client/block-tints.ts";
import { flowerNames, isSapling } from "../src/client/placement.ts";
import { importTexturePack, packArtDimensions } from "../src/client/texture-pack.ts";
import { fadpcmFsb, pcm16Fsb } from "./fsb-fixture.mjs";

function chunk(type, data) {
	const out = Buffer.alloc(12 + data.length);
	out.writeUInt32BE(data.length);
	out.write(type, 4);
	data.copy(out, 8);
	out.writeUInt32BE(crc32(out.subarray(4, -4)), out.length - 4);
	return out;
}
export function solidPng(rgb, { width = 1, height = 1, description = "" } = {}) {
	const header = Buffer.alloc(13);
	header.writeUInt32BE(width, 0);
	header.writeUInt32BE(height, 4);
	header[8] = 8;
	header[9] = 2;
	const stride = 1 + width * 3;
	const rows = Buffer.alloc(height * stride);
	for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) rows.set(rgb, y * stride + 1 + x * 3);
	const chunks = [Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", header)];
	if (description) chunks.push(chunk("tEXt", Buffer.from("Description\0" + description)));
	return Buffer.concat([...chunks, chunk("IDAT", deflateSync(rows)), chunk("IEND", Buffer.alloc(0))]);
}
export const stoneRGB = [222, 17, 145], appleRGB = [37, 212, 129];
export const fixtureFilename = "bedrock-samples-v1.26.60.5-full.zip";
export const fixtureGrassBrightness = 144;
export function packEntries({ prefix = "", engine = [1, 26, 60], uuid = "66c6e9a8-3093-462a-9c36-dbb052165822", terrain = {}, items = {} } = {}) {
	return [
		[prefix + "resource_pack/manifest.json", JSON.stringify({ header: { uuid, min_engine_version: engine } })],
		[prefix + "resource_pack/textures/terrain_texture.json", JSON.stringify({ texture_data: terrain })],
		[prefix + "resource_pack/textures/item_texture.json", JSON.stringify({ texture_data: items })],
	];
}

const sample = "sample/resource_pack/textures/";
export const testEntries = [
	...packEntries({ prefix: "sample/" }).filter(([path]) => !path.endsWith("terrain_texture.json")),
	[sample + "terrain_texture.json", '// local test\n{"texture_data":{"stone":{"textures":[{"path":"textures/blocks/sample"}]},"grass_side":{"textures":"textures/blocks/sample"}}}'],
	[sample + "blocks/sample.png", solidPng(stoneRGB)],
	[sample + "items/apple.png", solidPng(appleRGB)],
];

const featuredColors = {
	grass_block_top: [185, 185, 185],
	white_wool: [233, 233, 233], gray_wool: [110, 110, 110], brown_wool: [123, 76, 60], black_wool: [40, 40, 40],
	farmland_dry: [130, 105, 83], farmland_moist: [74, 54, 40], wheat_ripe: [220, 177, 60],
	oak_planks: [182, 119, 64], cobblestone: [112, 112, 112],
	stone_bricks: [122, 122, 122], mossy_stone_bricks: [102, 119, 83],
	cracked_stone_bricks: [95, 95, 95], chiseled_stone_bricks: [132, 132, 132],
	smooth_stone: [158, 158, 158], cobblestone_mossy: [94, 113, 77],
	andesite: [130, 131, 129], polished_andesite: [144, 145, 143],
	diorite: [181, 180, 177], polished_diorite: [196, 195, 192],
	granite: [151, 105, 90], polished_granite: [169, 118, 102],
	coal_block: [40, 39, 39], copper_block: [189, 108, 77], iron_block: [206, 206, 206],
	gold_block: [237, 194, 56], diamond_block: [71, 209, 198],
	polished_deepslate: [76, 76, 81], deepslate_bricks: [68, 68, 73], deepslate_tiles: [57, 57, 62],
	cracked_deepslate_bricks: [63, 63, 68], cracked_deepslate_tiles: [51, 51, 56], chiseled_deepslate: [71, 71, 75],
	polished_tuff: [117, 122, 109], tuff_bricks: [110, 116, 102],
	chiseled_tuff: [106, 112, 98], chiseled_tuff_top: [122, 127, 114],
	chiseled_tuff_bricks: [111, 117, 105], chiseled_tuff_bricks_top: [127, 131, 120],
	packed_mud: [117, 87, 66], mud_bricks: [151, 113, 85],
	cut_sandstone: [221, 207, 158], chiseled_sandstone: [212, 197, 148],
	cut_red_sandstone: [192, 96, 45], chiseled_red_sandstone: [183, 87, 39],
	quartz_block_side: [234, 229, 222], quartz_block_top: [242, 237, 231], quartz_block_bottom: [225, 218, 209],
	quartz_bricks: [228, 221, 214], quartz_pillar_side: [230, 223, 216], quartz_pillar_top: [239, 233, 226],
	chiseled_quartz_block_side: [225, 217, 209], chiseled_quartz_block_top: [236, 228, 219],
	smooth_quartz: [243, 238, 233],
	prismarine: [99, 164, 153], prismarine_bricks: [92, 151, 139], dark_prismarine: [48, 83, 75],
	glowstone: [209, 160, 84], sea_lantern: [178, 221, 211],
	cut_copper: [185, 103, 72], chiseled_copper: [171, 90, 60], emerald_block: [52, 194, 105],
	bone_block_side: [222, 214, 183], bone_block_top: [234, 229, 206],
	hayblock_side: [184, 154, 50], hayblock_top: [207, 173, 55],
	white_glazed_terracotta: [224, 220, 213], orange_glazed_terracotta: [211, 119, 49],
	magenta_glazed_terracotta: [176, 73, 169], light_blue_glazed_terracotta: [95, 166, 207],
	yellow_glazed_terracotta: [220, 183, 54], lime_glazed_terracotta: [136, 173, 60],
	pink_glazed_terracotta: [223, 146, 166], gray_glazed_terracotta: [69, 74, 76],
	silver_glazed_terracotta: [153, 151, 143], cyan_glazed_terracotta: [61, 134, 141],
	purple_glazed_terracotta: [130, 83, 163], blue_glazed_terracotta: [62, 87, 162],
	brown_glazed_terracotta: [124, 90, 67], green_glazed_terracotta: [93, 121, 56],
	red_glazed_terracotta: [165, 63, 58], black_glazed_terracotta: [49, 43, 47],
	stripped_oak_log_side: [177, 140, 85], stripped_oak_log_top: [201, 163, 111],
	stripped_spruce_log_side: [118, 89, 52], stripped_spruce_log_top: [154, 116, 73],
	stripped_birch_log_side: [211, 193, 133], stripped_birch_log_top: [227, 210, 156],
	stripped_jungle_log_side: [169, 128, 87], stripped_jungle_log_top: [192, 147, 104],
	stripped_acacia_log_side: [177, 92, 51], stripped_acacia_log_top: [204, 111, 64],
	stripped_dark_oak_log_side: [89, 67, 41], stripped_dark_oak_log_top: [121, 90, 54],
	stripped_cherry_log_side: [202, 151, 156], stripped_cherry_log_top: [224, 176, 176],
	stripped_mangrove_log_side: [116, 61, 57], stripped_mangrove_log_top: [156, 83, 71],
	stripped_pale_oak_log_side: [202, 191, 175], stripped_pale_oak_log_top: [225, 218, 204],
	chest_top: [183, 123, 64], chest_side: [159, 101, 48], chest_front: [159, 101, 48],
	glass: [192, 233, 250], water: [170, 170, 170], water_flow: [178, 178, 178],
	red_flower: [242, 29, 36], yellow_flower: [238, 206, 35], short_grass: [168, 184, 84],
	dirt_podzol_top: [104, 71, 39], dirt_podzol_side: [115, 80, 49], red_sand: [194, 102, 46],
	redsandstone_top: [184, 93, 42], redsandstone_side: [175, 85, 38], redsandstone_bottom: [164, 80, 36],
	mud: [67, 61, 65], clay: [158, 165, 179], ice_packed: [144, 179, 239],
	moss_block: [89, 115, 46], calcite: [223, 222, 212], tuff: [109, 112, 100],
	fern: [171, 171, 171], deadbush: [126, 88, 41], short_dry_grass: [176, 143, 75],
	mushroom_brown: [143, 105, 77], mushroom_red: [202, 46, 42],
	blue_ice: [116, 168, 253], emerald_ore: [23, 221, 98],
	sunflower_bottom: [87, 128, 53], sunflower_top: [105, 147, 62],
	sunflower_front: [233, 182, 38], sunflower_back: [105, 147, 62],
	tall_grass_bottom: [142, 142, 142], tall_grass_top: [184, 184, 184],
	large_fern_bottom: [128, 128, 128], large_fern_top: [168, 168, 168],
	rose_bush_bottom: [77, 113, 51], rose_bush_top: [192, 42, 61],
	mycelium_top: [108, 91, 110], mycelium_side: [120, 94, 76],
	mushroom_block_skin_red: [188, 47, 45], mushroom_block_skin_brown: [152, 116, 83],
	mushroom_block_skin_stem: [193, 180, 161],
	grass_path_top: [156, 122, 72], grass_path_side: [132, 99, 61], bookshelf: [153, 103, 62],
	torch: [245, 171, 65],
	string: [233, 226, 213],
	ink_sac: [43, 37, 56],
	lava: [242, 95, 22],
	spawn_egg_cow: [116, 68, 35],
	spawn_egg_pig: [242, 145, 161],
	spawn_egg_chicken: [234, 232, 222],
	spawn_egg_sheep: [212, 204, 181],
	spawn_egg_zombie: [65, 126, 61],
	spawn_egg_skeleton: [160, 166, 173],
	spawn_egg_creeper: [39, 176, 63],
	spawn_egg_spider: [106, 53, 52],
	spawn_egg_squid: [49, 76, 114],
	spawn_egg_bat: [75, 62, 55],
	spawn_egg_villager: [179, 122, 78],
	spawn_egg_husk: [193, 151, 72],
	spawn_egg_stray: [100, 141, 168],
	spawn_egg_drowned: [29, 132, 123],
	spawn_egg_cave_spider: [39, 76, 113],
	spawn_egg_mooshroom: [184, 52, 49],
	spawn_egg_glow_squid: [46, 202, 178],
	spawn_egg_zombie_villager: [104, 133, 71],
	spawn_egg_cod: [84, 160, 185], spawn_egg_salmon: [151, 79, 100], spawn_egg_pufferfish: [204, 157, 64],
};
const chestFaces = ["chest_top", "chest_side", "chest_front"];
const coralColors = ["blue", "pink", "purple", "red", "yellow"];
const coralTypes = ["tube", "brain", "bubble", "fire", "horn"];
const kelpTiles = ["kelp_top", "kelp_a"];
const mushroomBlockVariants = ["skin_brown", "skin_red", "inside", "skin_stem"].map(part => "mushroom_block_" + part);
const toolMaterials = ["wood", "stone", "iron", "gold", "diamond", "netherite", "copper"];
const cropItemPaths = {
	baked_potato: "potato_baked", beetroot_seeds: "seeds_beetroot",
	melon_slice: "melon", melon_seeds: "seeds_melon", pumpkin_seeds: "seeds_pumpkin",
};

function rgbaPng(width, height, pixel) {
	const header = Buffer.alloc(13);
	header.writeUInt32BE(width, 0);
	header.writeUInt32BE(height, 4);
	header[8] = 8;
	header[9] = 6;
	const stride = width * 4 + 1;
	const rows = Buffer.alloc(height * stride);
	for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
		rows.set(pixel(x, y), y * stride + 1 + x * 4);
	}
	return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", header),
		chunk("IDAT", deflateSync(rows)), chunk("IEND", Buffer.alloc(0))]);
}

export const fixtureBedEntries = [
	["resource_pack/textures/entity/bed/white.png", rgbaPng(64, 64, (x, y) => [x * 4, y * 4, 192, 255])],
];

function leafShade(x, y) {
	return 145 + (x * 13 + y * 7) % 31;
}

function leafOpaque(x, y) {
	return (x + 2 * y) % 7 !== 0;
}

function fixturePng(name, item, color) {
	const water = name === "water" || name === "water_flow";
	const size = name === "water_flow" ? 32 : 16;
	const stage = ["wheat_sprout", "wheat_shoot", "wheat_green", "wheat_ripe"].indexOf(name);
	const cropAge = /^(carrots|potatoes|beetroots|sweet_berry_bush)_([0-3])$/.exec(name)?.[2];
	const stem = name.endsWith("_stem_disconnected");
	const flower = flowerNames.has(name) || ["rose_bush_top", "cactus_flower", "lilac_top", "peony_top"].includes(name);
	const sunflowerHead = name === "sunflower_front" || name === "sunflower_back";
	const tallPlant = /^(sunflower|tall_grass|large_fern|rose_bush|lilac|peony)_(bottom|top)$/.test(name);
	const naturalCutout = ["cactus_side", "pink_petals", "wildflowers", "leaf_litter", "bush", "firefly_bush",
		"small_amethyst_bud", "medium_amethyst_bud", "large_amethyst_bud", "amethyst_cluster"].includes(name)
		|| name.endsWith("_coral_fan");
	const leaves = leafTextures.includes(name);
	const denseLeaf = leaves && name.endsWith("_dense");
	const frameShades = water ? [0, 36, -20] : [0];
	const ore = name.endsWith("_ore");
	const tool = /_(pickaxe|axe|shovel|hoe)$/.exec(name)?.[1];
	const pattern = name.endsWith("_wool") ? "white_wool" : ore ? "stone" : name;
	const hash = crc32(Buffer.from(pattern));
	const colorHash = ore ? crc32(Buffer.from(name)) : hash;
	const rgb = color ?? featuredColors[name] ?? (stem ? [192, 192, 192] : [0, 8, 16].map(shift => 55 + ((hash >>> shift) % 157)));
	return rgbaPng(size, size * frameShades.length, (x, row) => {
		const y = row % size;
		let opaque = true;
		if (item) {
			opaque = Math.abs(x - 7) + Math.abs(y - 7) <= 8;
			if (tool && y === 12 && x === (tool === "hoe" ? 8 : 2)) opaque = true;
		}
		else if (name === "glass" || name.endsWith("_stained_glass")) {
			opaque = x === 0 || x === 15 || y === 0 || y === 15 || Math.abs(x - y) <= 1;
		}
		else if (flower || isSapling(name)) opaque = (y < 8 && Math.abs(x - 7) + Math.abs(y - 4) < 6) || (y >= 7 && x >= 7 && x <= 8);
		else if (sunflowerHead) opaque = (x - 7.5) ** 2 + (y - 7.5) ** 2 < 49;
		else if (name === "waterlily") opaque = (x - 7.5) ** 2 + (y - 7.5) ** 2 < 49 && (x < 9 || y > 5);
		else if (name === "vine" || name.startsWith("cave_vines_") || name.startsWith("pointed_dripstone_")) opaque = (x + (y >> 2)) % 4 < 2;
		else if (tallPlant) opaque = (x + (y >> 2)) % 4 < 2;
		else if (leaves && !denseLeaf) opaque = leafOpaque(x, y);
		else if (naturalCutout) opaque = leafOpaque(x, y);
		else if ((["short_grass", "fern", "deadbush", "short_dry_grass", "seagrass_short"].includes(name) || name.endsWith("_coral"))) opaque = y > 3 && (x + (y >> 2)) % 4 < 2;
		else if (name === "mushroom_brown" || name === "mushroom_red") opaque = (y >= 7 && y <= 10 && x >= 3 && x <= 12) || (y > 10 && x >= 7 && x <= 8);
		else if (stage >= 0) opaque = y > 11 - stage * 3 && x % 4 < 2;
		else if (cropAge !== undefined) opaque = y > 11 - Number(cropAge) * 3 && x % 4 < 2;
		else if (stem) opaque = y > 3 && (x === 7 || x === 8);
		else if (name === "ladder") opaque = x === 2 || x === 3 || x === 12 || x === 13
			|| (x > 0 && x < 15 && (y % 4 === 1 || y % 4 === 2));
		else if (name === "brewing_stand") opaque = x === 7 || x === 8 || (y >= 5 && y <= 10 && x >= 3 && x <= 12);
		else if (name === "stonecutter2_side") opaque = y >= 7;
		else if (name === "stonecutter2_saw") opaque = y >= 9 && Math.abs(x - 7.5) < y - 7;
		else if (name === "cauldron_top" || name === "composter_top") {
			const rim = name === "cauldron_top" ? 3 : 2;
			opaque = Math.min(x, y, 15 - x, 15 - y) < rim;
		} else if (name === "compost" || name === "compost_ready") opaque = Math.min(x, y, 15 - x, 15 - y) >= 2;
		if (!opaque) return [0, 0, 0, 0];
		const shade = frameShades[Math.floor(row / size)] + (color ? 0 : ((x * 13 + y * 7 + hash) % 31) - 15);
		if (leaves && tintedLeafTextures.includes(name) && !color) {
			const level = leafOpaque(x, y) ? leafShade(x, y) : 100;
			return [level, level, level, 255];
		}
		if (name === "furnace_front" && y >= 6 && y < 13 && x >= 4 && x <= 11 && !color) {
			return y === 12 ? [200, 130, 35, 255] : [25, 25, 25, 255];
		}
		let base = rgb;
		if (chestFaces.includes(name) && !color) {
			if (x === 0 || x === 15 || y === 0 || y === 15 || (name !== "chest_top" && y === 5)) base = [89, 52, 25];
			if (name === "chest_front" && x >= 7 && x <= 8 && y >= 4 && y <= 7) base = [215, 184, 105];
		}
		if ((flower || isSapling(name)) && y >= 8) base = [57, 151, 54];
		if (name.startsWith("crafting_table_") && y < 2 && !color) base = [120, 120, 120];
		if (ore && (x + 2 * y) % 11 === 0 && !color) {
			base = [0, 8, 16].map(shift => 55 + ((colorHash >>> shift) % 157));
		}
		const alpha = name === "water" || name === "ice" ? 240 : 255;
		return [...base.map(value => Math.min(255, Math.max(0, value + shade))), alpha];
	});
}

export function fixtureArtRGB(path, variant, index = 0) {
	return [variant ? 88 : 208, 32 + index * 13, 76 + crc32(Buffer.from(path)) % 150];
}

export const fixtureArmorColor = [241, 12, 205];

export function fixtureArtEntries(variant = false) {
	return [...packArtDimensions].map(([path, [width, height]]) => {
		const file = "resource_pack/textures/" + path;
		if (path.startsWith("models/armor/leather_")) {
			const pixels = new Uint8Array(width * height * 4);
			for (let i = 4; i < pixels.length; i += 4) pixels.set([204, 204, 204, 255], i);
			return [file + ".tga", rleSkin(width, height, pixels)];
		}
		const pixel = (x, y) => {
			const rgb = index => fixtureArtRGB(path, variant, index);
			if (path.startsWith("models/armor/")) return [...fixtureArmorColor, x || y ? 255 : 0];
			if (path.startsWith("environment/destroy_stage_")) {
				const stage = Number(path.at(-1));
				return y >= 3 && y <= 3 + stage && x >= 4 && x <= 11 ? [...rgb(stage), 255] : [255, 255, 255, 1];
			}
			if (path === "environment/sun") {
				return x >= 11 && x <= 20 && y >= 11 && y <= 20 ? [...rgb(0), 255] : [0, 0, 0, 255];
			}
			if (path === "environment/moon_phases") {
				const cell = Math.floor(y / 32) * 4 + Math.floor(x / 32);
				const u = x % 32, v = y % 32;
				const lit = cell === 0 || (cell < 4 ? u < 16 : cell > 4 && u >= 16);
				return lit && u >= 11 && u <= 20 && v >= 11 && v <= 20 ? [...rgb(cell), 255] : [0, 0, 0, 255];
			}
			if (path === "environment/clouds") return [...rgb(0), (x + 2 * y) % 31 < 9 ? 255 : 0];
			return [...rgb(0), y >= 2 && y <= 6 && (path.endsWith("_half") ? x <= 3 : x >= 2 && x <= 6) ? 255 : 0];
		};
		return [file + ".png", rgbaPng(width, height, pixel)];
	});
}

function fixtureTga(name, color) {
	const size = 16;
	const bytes = Buffer.alloc(18 + size ** 2 * 4);
	bytes[2] = 2;
	bytes.writeUInt16LE(size, 12);
	bytes.writeUInt16LE(size, 14);
	bytes[16] = 32;
	bytes[17] = 8; // Bottom-left origin, eight alpha bits.
	for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
		if (kelpTiles.includes(name)) {
			const [r, g, b] = color ?? [52, 111, 42];
			const alpha = x >= 5 && x <= 10 ? 255 : 0;
			bytes.set([b, g, r, alpha], 18 + ((size - 1 - y) * size + x) * 4);
			continue;
		}
		const grass = name === "grass_block_side";
		const level = color?.[0] ?? (grass ? fixtureGrassBrightness : leafShade(x, y));
		const opaque = grass ? y < 4 : leafOpaque(x, y);
		bytes.set([level, level, level, opaque ? 255 : 0], 18 + ((size - 1 - y) * size + x) * 4);
	}
	if (name !== "grass_block_side") return bytes;
	// Bottom-up: 192 transparent pixels, then 64 opaque pixels.
	const header = bytes.subarray(0, 18);
	header[2] = 10;
	return Buffer.concat([header, ...[[0, 128], [128, 64], [192, 64]].map(([pixel, count]) => {
		const offset = 18 + pixel * 4;
		return Buffer.of(0x80 | (count - 1), ...bytes.subarray(offset, offset + 4));
	})]);
}

// Original test models, stored under fixture-only identifiers and filenames.
const fixtureModels = {
	cow: [64, 64, [
		{name: "root", pivot: [0, 0, -1]},
		{name: "head", parent: "root", pivot: [0, 20, -9], cubes: [
			{origin: [-4, 16, -15], size: [8, 8, 6], uv: [0, 0]},
			{origin: [-3, 16, -16], size: [6, 3, 1], uv: [34, 6]},
			{origin: [-5, 22, -14], size: [1, 3, 1], uv: [30, 0]},
			{origin: [4, 22, -14], size: [1, 3, 1], uv: [30, 0]},
		] },
		{name: "body", parent: "root", pivot: [0, 19, 1], cubes: [
			{origin: [-6, 12, -9], size: [12, 10, 18], uv: [0, 24]},
			{origin: [-2, 11, 3], size: [4, 1, 6], uv: [20, 16]},
		] },
		{name: "leg0", parent: "root", pivot: [-4, 12, 6], cubes: [{origin: [-6, 0, 4], size: [4, 12, 4], uv: [48, 0], mirror: false}]},
		{name: "leg1", parent: "root", pivot: [4, 12, 6], cubes: [{origin: [2, 0, 4], size: [4, 12, 4], uv: [48, 0], mirror: true}]},
		{name: "leg2", parent: "root", pivot: [-4, 12, -7], cubes: [{origin: [-6, 0, -8], size: [4, 12, 4], uv: [48, 0], mirror: false}]},
		{name: "leg3", parent: "root", pivot: [4, 12, -7], cubes: [{origin: [2, 0, -8], size: [4, 12, 4], uv: [48, 0], mirror: true}]},
	]],
	pig: [64, 64, [
		{name: "root", pivot: [0, 0, 0]},
		{name: "head", parent: "root", pivot: [0, 12, -7], cubes: [
			{origin: [-4, 8, -15], size: [8, 8, 8], uv: [0, 0]},
			{origin: [-2, 9, -16], size: [4, 3, 1], uv: [32, 0]},
		] },
		{name: "body", parent: "root", pivot: [0, 10, -1], cubes: [{origin: [-5, 6, -9], size: [10, 8, 16], uv: [0, 18]}]},
		{name: "leg0", parent: "root", pivot: [-3, 6, 6], cubes: [{origin: [-5, 0, 4], size: [4, 6, 4], uv: [44, 0], mirror: false}]},
		{name: "leg1", parent: "root", pivot: [3, 6, 6], cubes: [{origin: [1, 0, 4], size: [4, 6, 4], uv: [44, 0], mirror: true}]},
		{name: "leg2", parent: "root", pivot: [-3, 6, -6], cubes: [{origin: [-5, 0, -8], size: [4, 6, 4], uv: [44, 0], mirror: false}]},
		{name: "leg3", parent: "root", pivot: [3, 6, -6], cubes: [{origin: [1, 0, -8], size: [4, 6, 4], uv: [44, 0], mirror: true}]},
	]],
	chicken: [64, 32, [
		{name: "body", pivot: [0, 8, 0], cubes: [{origin: [-3, 5, -4], size: [6, 6, 8], uv: [0, 12]}]},
		{name: "head", pivot: [0, 9, -4], cubes: [{origin: [-2, 9, -6], size: [4, 6, 3], uv: [0, 0]}]},
		{name: "comb", parent: "head", pivot: [0, 9, -4], cubes: [{origin: [-1, 9, -7], size: [2, 2, 2], uv: [46, 0]}]},
		{name: "beak", parent: "head", pivot: [0, 9, -4], cubes: [{origin: [-2, 11, -8], size: [4, 2, 2], uv: [32, 0]}]},
		{name: "leg0", pivot: [-2, 5, 1], cubes: [
			{origin: [-2, 1, 0], size: [1, 4, 1], uv: [32, 8]},
			{origin: [-3, 0, -1], size: [3, 1, 2], uv: [40, 8]},
			{origin: [-3, 0, -2], size: [1, 1, 1], uv: [52, 8]},
			{origin: [-1, 0, -2], size: [1, 1, 1], uv: [52, 8]},
		] },
		{name: "leg1", pivot: [1, 5, 1], cubes: [
			{origin: [1, 1, 0], size: [1, 4, 1], uv: [32, 8]},
			{origin: [0, 0, -1], size: [3, 1, 2], uv: [40, 8]},
			{origin: [0, 0, -2], size: [1, 1, 1], uv: [52, 8]},
			{origin: [2, 0, -2], size: [1, 1, 1], uv: [52, 8]},
		] },
		{name: "wing0", pivot: [-3, 11, 0], cubes: [{origin: [-4, 7, -3], size: [1, 4, 6], uv: [16, 0], mirror: false}]},
		{name: "wing1", pivot: [3, 11, 0], cubes: [{origin: [3, 7, -3], size: [1, 4, 6], uv: [16, 0], mirror: true}]},
	]],
	sheep: [64, 80, [
		{name: "body", parent: "root", pivot: [0, 12, 0], cubes: [
			{origin: [-5.76, 6.4, -4.48], size: [11.52, 10.4, 10.88], uv: [0, 0], uvSize: [16, 16, 16]},
			{origin: [-6.72, 8.32, -2.88], size: [13.44, 9.92, 8], uv: [0, 0], uvSize: [16, 16, 16]},
		] },
	]],
	sheared: [64, 80, [
		{name: "root", pivot: [0, 0, 0]},
		{name: "body", parent: "root", pivot: [0, 12, 0], cubes: [{origin: [-4.5, 7.2, -4], size: [9, 7, 10.4], uv: [0, 64], uvSize: [8, 8, 6]}]},
		{name: "head", parent: "root", pivot: [0, 14, -3.2], cubes: [{origin: [-2.56, 12.48, -7.2], size: [5.12, 6.72, 4], uv: [0, 32], uvSize: [16, 16, 8]}]},
		{name: "leg0", parent: "root", pivot: [-3.84, 7.68, 3.52], cubes: [{origin: [-5.12, 0, 2.24], size: [2.56, 7.68, 2.56], uv: [48, 32], uvSize: [4, 16, 4]}]},
		{name: "leg1", parent: "root", pivot: [3.84, 7.68, 3.52], cubes: [{origin: [2.5599999999999996, 0, 2.24], size: [2.56, 7.68, 2.56], uv: [48, 32], uvSize: [4, 16, 4]}]},
		{name: "leg2", parent: "root", pivot: [-3.84, 7.68, -2.24], cubes: [{origin: [-5.12, 0, -3.5200000000000005], size: [2.56, 7.68, 2.56], uv: [48, 32], uvSize: [4, 16, 4]}]},
		{name: "leg3", parent: "root", pivot: [3.84, 7.68, -2.24], cubes: [{origin: [2.5599999999999996, 0, -3.5200000000000005], size: [2.56, 7.68, 2.56], uv: [48, 32], uvSize: [4, 16, 4]}]},
	]],
	zombie: [64, 32, [
		{name: "waist", pivot: [0, 12, 0]},
		{name: "body", parent: "waist", pivot: [0, 24, 0], cubes: [{origin: [-4, 12, -2], size: [8, 12, 4], uv: [16, 16]}]},
		{name: "head", parent: "body", pivot: [0, 24, 0], cubes: [{origin: [-4, 24, -4], size: [8, 8, 8], uv: [0, 0]}]},
		{name: "rightArm", parent: "body", pivot: [-5, 22, 0], cubes: [{origin: [-8, 12, -2], size: [4, 12, 4], uv: [40, 16]}]},
		{name: "leftArm", parent: "body", pivot: [5, 22, 0], cubes: [{origin: [4, 12, -2], size: [4, 12, 4], uv: [40, 16], mirror: true}]},
		{name: "rightLeg", parent: "body", pivot: [-1.9, 12, 0], cubes: [{origin: [-3.9, 0, -2], size: [4, 12, 4], uv: [0, 16]}]},
		{name: "leftLeg", parent: "body", pivot: [1.9, 12, 0], cubes: [{origin: [-0.10000000000000009, 0, -2], size: [4, 12, 4], uv: [0, 16], mirror: true}]},
	]],
	skeleton: [64, 32, [
		{name: "waist", pivot: [0, 12, 0]},
		{name: "body", parent: "waist", pivot: [0, 24, 0], cubes: [{origin: [-4, 12, -2], size: [8, 12, 4], uv: [16, 16]}]},
		{name: "head", parent: "body", pivot: [0, 24, 0], cubes: [{origin: [-4, 24, -4], size: [8, 8, 8], uv: [0, 0]}]},
		{name: "rightArm", parent: "body", pivot: [-5, 22, 0], cubes: [{origin: [-6, 12, -1], size: [2, 12, 2], uv: [40, 16]}]},
		{name: "leftArm", parent: "body", pivot: [5, 22, 0], cubes: [{origin: [4, 12, -1], size: [2, 12, 2], uv: [40, 16], mirror: true}]},
		{name: "rightLeg", parent: "body", pivot: [-2, 12, 0], cubes: [{origin: [-3, 0, -1], size: [2, 12, 2], uv: [0, 16]}]},
		{name: "leftLeg", parent: "body", pivot: [2, 12, 0], cubes: [{origin: [1, 0, -1], size: [2, 12, 2], uv: [0, 16], mirror: true}]},
		{name: "rightItem", parent: "rightArm", pivot: [-6, 15, 1]},
	]],
	creeper: [64, 32, [
		{name: "body", pivot: [0, 6, 0], cubes: [{origin: [-4, 6, -2], size: [8, 12, 4], uv: [16, 16]}]},
		{name: "head", parent: "body", pivot: [0, 18, 0], cubes: [{origin: [-4, 18, -4], size: [8, 8, 8], uv: [0, 0]}]},
		{name: "leg0", parent: "body", pivot: [-2, 6, 4], cubes: [{origin: [-4, 0, 2], size: [4, 6, 4], uv: [0, 16]}]},
		{name: "leg1", parent: "body", pivot: [2, 6, 4], cubes: [{origin: [0, 0, 2], size: [4, 6, 4], uv: [0, 16]}]},
		{name: "leg2", parent: "body", pivot: [-2, 6, -4], cubes: [{origin: [-4, 0, -6], size: [4, 6, 4], uv: [0, 16]}]},
		{name: "leg3", parent: "body", pivot: [2, 6, -4], cubes: [{origin: [0, 0, -6], size: [4, 6, 4], uv: [0, 16]}]},
	]],
	spider: [64, 32, [
		{name: "body0", pivot: [0, 9, 0], cubes: [{origin: [-3, 6, -3], size: [6, 6, 6], uv: [0, 0]}]},
		{name: "head", parent: "body0", pivot: [0, 9, -3], cubes: [{origin: [-4, 6, -10], size: [8, 8, 7], uv: [32, 4]}]},
		{name: "body1", parent: "body0", pivot: [0, 9, 8], cubes: [{origin: [-5, 5, 3], size: [10, 8, 10], uv: [0, 13]}]},
		...Array.from({ length: 8 }, (_, leg) => {
			const right = leg % 2 === 1;
			const z = 3 - 2 * Math.floor(leg / 2);
			return {name: "leg" + leg, parent: "body0", pivot: [right ? 3 : -3, 9, z],
				cubes: [{origin: [right ? 3 : -17, 8, z - 1], size: [14, 2, 2], uv: [18, 0], mirror: right}]};
		}),
	]],
	squid: [64, 32, [
		{name: "body", pivot: [0, 0, 0], cubes: [{origin: [-6, -8, -6], size: [12, 16, 12], uv: [0, 0]}]},
		...Array.from({ length: 8 }, (_, i) => {
			const angle = i * Math.PI / 4;
			const x = Math.round(4 * Math.cos(angle)), z = Math.round(4 * Math.sin(angle));
			return {name: "tentacle" + (i + 1), parent: "body", pivot: [x, -7, z], rotation: [0, 90 - i * 45, 0],
				cubes: [{origin: [x - 1, -24, z - 1], size: [2, 17, 2], uv: [48, 0]}]};
		}),
	]],
	bat: [32, 32, [
		{name: "Head", pivot: [0, 7, 0], cubes: [{origin: [-2, 7, -2], size: [4, 4, 3], uv: [0, 0]}]},
		{name: "rightEar", parent: "Head", pivot: [-1, 10, 0], cubes: [{origin: [-2, 10, 0], size: [1, 3, 0], uv: [0, 8]}]},
		{name: "leftEar", parent: "Head", pivot: [1, 10, 0], cubes: [{origin: [1, 10, 0], size: [1, 3, 0], uv: [3, 8]}]},
		{name: "body", pivot: [0, 7, 0], cubes: [{origin: [-2, 2, -1], size: [4, 5, 2], uv: [0, 12]}]},
		{name: "feet", parent: "body", pivot: [0, 2, 0], cubes: [{origin: [-2, 0, 0], size: [4, 2, 0], uv: [0, 20]}]},
		...[-1, 1].flatMap(side => {
			const name = side < 0 ? "rightWing" : "leftWing";
			return [
				{name, parent: "body", pivot: [2 * side, 7, 0],
					cubes: [{origin: [side < 0 ? -5 : 2, 3, 0], size: [3, 5, 0], uv: [16, 0]}]},
				{name: name + "Tip", parent: name, pivot: [5 * side, 7, 0],
					cubes: [{origin: [side < 0 ? -9 : 5, 2, 0], size: [4, 5, 0], uv: [16, 8]}]},
			];
		}),
	]],
	villager: [64, 64, [
		{name: "body", pivot: [0, 12, 0], cubes: [
			{origin: [-4, 12, -3], size: [8, 12, 6], uv: [16, 20]},
			{origin: [-4, 6, -3], size: [8, 18, 6], uv: [0, 38], inflate: 0.5},
		]},
		{name: "head", parent: "body", pivot: [0, 24, 0], cubes: [{origin: [-4, 24, -4], size: [8, 10, 8], uv: [0, 0]}]},
		{name: "nose", parent: "head", pivot: [0, 26, 0], cubes: [{origin: [-1, 23, -6], size: [2, 4, 2], uv: [24, 0]}]},
		{name: "arms", parent: "body", pivot: [0, 22, 0], cubes: [
			{origin: [-4, 16, -2], size: [8, 4, 4], uv: [40, 38]},
			{origin: [-8, 16, -2], size: [4, 8, 4], uv: [44, 22]},
			{origin: [4, 16, -2], size: [4, 8, 4], uv: [44, 22], mirror: true},
		]},
		...[-2, 2].map((x, i) => ({name: "leg" + i, parent: "body", pivot: [x, 12, 0],
			cubes: [{origin: [x - 2, 0, -2], size: [4, 12, 4], uv: [0, 22], mirror: i === 1}]})),
	]],
	player: [64, 64, [
		{name: "waist", pivot: [0, 12, 0]},
		{name: "body", parent: "waist", pivot: [0, 24, 0], cubes: [{origin: [-4, 12, -2], size: [8, 12, 4], uv: [16, 16]}]},
		{name: "head", parent: "body", pivot: [0, 24, 0], cubes: [{origin: [-4, 24, -4], size: [8, 8, 8], uv: [0, 0]}]},
		{name: "rightArm", parent: "body", pivot: [-5, 22, 0], cubes: [{origin: [-8, 12, -2], size: [4, 12, 4], uv: [40, 16]}]},
		{name: "leftArm", parent: "body", pivot: [5, 22, 0], cubes: [{origin: [4, 12, -2], size: [4, 12, 4], uv: [32, 48]}]},
		{name: "rightLeg", parent: "body", pivot: [-2, 12, 0], cubes: [{origin: [-4, 0, -2], size: [4, 12, 4], uv: [0, 16]}]},
		{name: "leftLeg", parent: "body", pivot: [2, 12, 0], cubes: [{origin: [0, 0, -2], size: [4, 12, 4], uv: [16, 48]}]},
	]],
};

const playerOverlays = [
	["hat", "head", [32, 0], 0.5],
	["jacket", "body", [16, 32], 0.25],
	["rightSleeve", "rightArm", [40, 32], 0.25],
	["leftSleeve", "leftArm", [48, 48], 0.25],
	["rightPants", "rightLeg", [0, 32], 0.25],
	["leftPants", "leftLeg", [0, 48], 0.25],
];
const withPlayerOverlays = bones => [...bones, ...playerOverlays.map(([name, parent, uv, inflate]) => {
	const bone = bones.find(bone => bone.name === parent);
	return { name, parent, pivot: bone.pivot, cubes: [{ ...bone.cubes[0], uv, inflate }] };
})];
const classicBones = fixtureModels.player[2];
fixtureModels.player[2] = withPlayerOverlays(classicBones);
for (const [name, width, height, length] of [["cod", 5, 4, 8], ["salmon", 6, 5, 9], ["pufferfish", 8, 8, 8]]) {
	fixtureModels[name] = [32, 32, [
		{ name: "body", pivot: [0, 0, 0], cubes: [{ origin: [-width / 2, 0, -length / 2], size: [width, height, length], uv: [0, 0] }] },
		{ name: "rearTail", parent: "body", pivot: [0, 2, length / 2], cubes: [{ origin: [-1, 1, length / 2], size: [2, 3, 3], uv: [0, 16] }] },
	]];
}

fixtureModels.alex = [64, 64, withPlayerOverlays(classicBones.map(bone => {
	if (!bone.name.endsWith("Arm")) return bone;
	const [cube] = bone.cubes;
	return { ...bone, pivot: [bone.pivot[0], 21.5, 0], cubes: [{
		...cube, origin: [bone.name === "rightArm" ? -7 : 4, 11.5, -2], size: [3, 12, 4],
	}] };
}))];

const faces = ["west", "north", "east", "south", "up", "down"];
function faceRects({ uv: [u, v], size, uvSize }) {
	const [w, h, d] = uvSize ?? size;
	return [[u, v + d, d, h], [u + d, v + d, w, h], [u + d + w, v + d, d, h],
		[u + 2 * d + w, v + d, w, h], [u + d, v, w, d], [u + d + w, v, w, d]];
}

export const fixtureMobColors = {
	cow: [172, 152, 132], pig: [213, 120, 141], chicken: [245, 170, 59],
	zombie: [87, 132, 72], skeleton: [192, 189, 185], creeper: [78, 150, 66], player: [50, 143, 100],
	spider: [216, 54, 145], squid: [246, 78, 35], bat: [75, 240, 253], villager: [183, 130, 97], alex: [237, 127, 44],
	husk: [221, 177, 73], stray: [151, 203, 248], drowned: [208, 72, 246], cave_spider: [72, 125, 235],
	mooshroom: [242, 52, 68], glow_squid: [64, 250, 169], zombie_villager: [165, 242, 73],
	cod: [243, 81, 174], salmon: [234, 108, 79], pufferfish: [239, 218, 78],
};
const fixtureVariantTextures = {
	husk: "zombie/husk", stray: "skeleton/stray", drowned: "zombie/drowned", cave_spider: "spider/cave_spider",
	mooshroom: "cow/mooshroom_v2", glow_squid: "glow_squid/glow_squid", zombie_villager: "zombie_villager2/zombie-villager",
};
export const fixtureSmokeShades = [125, 167, 208];

function fixtureSkin(name, width, height, bones) {
	const pixels = new Uint8Array(width * height * 4);
	const paint = ([u, v, w, h], rgb, alpha = 255) => {
		for (let y = v; y < v + h; y++) for (let x = u; x < u + w; x++) {
			pixels.set([...rgb, alpha], (y * width + x) * 4);
		}
	};
	for (const bone of bones) for (const [index, cube] of (bone.cubes ?? []).entries()) {
		const color = {
			cow: bone.name === "head" && index === 1 ? fixtureMobColors.cow : [62, 49, 41],
			pig: bone.name === "head" && index === 1 ? fixtureMobColors.pig : [230, 155, 151],
			chicken: bone.name === "beak" ? fixtureMobColors.chicken : bone.name === "comb" ? [174, 61, 53] : [240, 234, 221],
			sheep: bone.name === "body" && cube.uv[1] === 0 ? [248, 248, 248] : [176, 153, 130],
			zombie: bone.name === "head" || bone.name.endsWith("Arm") ? fixtureMobColors.zombie : [21, 130, 146],
			skeleton: fixtureMobColors.skeleton,
			creeper: fixtureMobColors.creeper,
			spider: fixtureMobColors.spider,
			squid: fixtureMobColors.squid,
			bat: fixtureMobColors.bat,
			villager: bone.name === "head" || bone.name === "nose" ? fixtureMobColors.villager : [97, 73, 56],
			player: bone.name === "head" ? [219, 172, 126] : bone.name.endsWith("Leg") ? [55, 60, 83] : fixtureMobColors.player,
			alex: bone.name === "head" ? [244, 182, 122] : bone.name.endsWith("Leg") ? [71, 82, 126] : fixtureMobColors.alex,
			husk: fixtureMobColors.husk, stray: fixtureMobColors.stray, drowned: fixtureMobColors.drowned,
			cave_spider: fixtureMobColors.cave_spider, mooshroom: fixtureMobColors.mooshroom,
			glow_squid: fixtureMobColors.glow_squid, zombie_villager: fixtureMobColors.zombie_villager,
			cod: fixtureMobColors.cod, salmon: fixtureMobColors.salmon, pufferfish: fixtureMobColors.pufferfish,
		}[name];
		for (const [face, rect] of faceRects(cube).entries()) {
			if (name === "skeleton" && bone.name === "body" && face === 4) continue; // Open rib cage.
			if (name === "stray" && bone.name === "body" && face === 4) continue;
			if (playerOverlays.some(([name, parent]) => name === bone.name && parent === bone.parent)) {
				paint([rect[0], rect[1], 1, 1], color, 128);
				continue;
			}
			const alpha = name === "sheep" && color[0] === 176 ? 3 : 255;
			paint(rect, color, alpha);
		}
	}
	if (["zombie", "skeleton", "player", "alex", "creeper"].includes(name)) {
		for (const x of [9, 13]) paint([x, 12, 2, 1], [25, 24, 29]);
	}
	if (name === "spider") {
		for (const x of [40, 44]) paint([x, 14, 2, 1], [240, 22, 31], 3);
	}
	if (name === "cave_spider") {
		for (const x of [40, 44]) paint([x, 14, 2, 1], [240, 22, 31], 3);
	}
	return pixels;
}

function rleSkin(width, height, pixels) {
	const header = Buffer.alloc(18);
	header[2] = 10;
	header.writeUInt16LE(width, 12);
	header.writeUInt16LE(height, 14);
	header[16] = 32;
	header[17] = 0x28; // Top-left origin, 8 alpha bits.
	const packets = [];
	for (let pos = 0; pos < pixels.length;) {
		const [r, g, b, a] = pixels.subarray(pos, pos + 4);
		let count = 1;
		while (count < 128 && pos + count * 4 < pixels.length &&
			pixels.subarray(pos + count * 4, pos + count * 4 + 4).every((value, i) => value === pixels[pos + i])) count++;
		packets.push(Buffer.of(0x80 | (count - 1), b, g, r, a));
		pos += count * 4;
	}
	return Buffer.concat([header, ...packets]);
}

export function fixtureEntityEntries() {
	const entries = [];
	for (const [name, [width, height, originalBones]] of Object.entries(fixtureModels)) {
		const id = { alex: "geometry.humanoid.customSlim", squid: "geometry.squid", bat: "geometry.bat_v2", villager: "geometry.villager_v2" }[name] ?? "geometry.fixture." + name;
		const texture = "textures/entity/" + ({ alex: "alex", squid: "squid", bat: "bat_v2", villager: "villager2/villager" }[name] ?? (fishNames.includes(name) ? "fish/" + name : "fixture_" + name));
		const bones = originalBones.map(bone => bone.cubes ? { ...bone, cubes: bone.cubes.map(cube => {
			const { uvSize, ...rest } = cube;
			if (!uvSize) return rest;
			return { ...rest, uv: Object.fromEntries(faceRects(cube).map(([u, v, w, h], i) =>
				[faces[i], { uv: [u, v], uv_size: [w, h] }])) };
		}) } : bone);
		const legacy = ["sheep", "sheared", "zombie", "skeleton", "creeper", "spider"].includes(name);
		const base = name === "sheep" ? "geometry.fixture.sheared" : undefined;
		const document = legacy
			? { format_version: "1.8.0", [base ? id + ":" + base : id]: { texturewidth: width, textureheight: height, bones } }
			: { format_version: name === "bat" ? "1.12.0" : "1.21.0", "minecraft:geometry": [{
				description: { identifier: id, texture_width: width, texture_height: height }, bones,
			}] };
		entries.push(["resource_pack/models/entity/" + (name === "bat" ? "bat_v2" : "fixture_" + name) + ".geo.json", JSON.stringify(document)]);
		if (name === "sheared") continue;
		const geometry = base ? { default: id, sheared: base }
			: name === "salmon" ? { adult: id, alternative: "geometry.fixture.cod" }
			: name === "pufferfish" ? { large: "geometry.fixture.cod", default: id }
			: { default: id };
		const textures = { [name === "villager" ? "base" : "default"]: texture };
		if (name === "villager") {
			geometry.baby = "geometry.villager.baby";
			textures.baby_base = "textures/entity/villager2/villager_baby";
			const babyBones = [
				{ name: "body", pivot: [0, 5, 0], cubes: [{ origin: [-2, 5, -1], size: [4, 4, 2], uv: [0, 0] }] },
				{ name: "head", parent: "body", pivot: [0, 9, 0], cubes: [{ origin: [-3, 9, -3], size: [6, 6, 6], uv: [0, 8] }] },
				...[-1, 1].map((x, i) => ({ name: `leg${i}`, parent: "body", pivot: [x, 5, 0],
					cubes: [{ origin: [x - 1, 0, -1], size: [2, 5, 2], uv: [0, 22] }] })),
			];
			entries.push(["resource_pack/models/entity/fixture_villager_baby.geo.json", JSON.stringify({
				"minecraft:geometry": [{
					description: { identifier: geometry.baby, texture_width: 32, texture_height: 32 }, bones: babyBones,
				}],
			})]);
			entries.push(["resource_pack/" + textures.baby_base + ".png", rgbaPng(32, 32, () => [147, 110, 80, 255])]);
		}
		if (name === "sheep") {
			geometry.baby = "geometry.fixture.sheep.baby";
			textures.baby = "textures/entity/fixture_sheep_baby";
			// Mirrors geometry.sheep.baby: head, body and four legs on a 32x32 sheet.
			const babyBones = [
				{ name: "body", pivot: [0, 5, 0], cubes: [{ origin: [-3, 5, -4], size: [6, 4, 9], uv: [0, 10] }] },
				{ name: "head", parent: "body", pivot: [0, 8.5, -2.5], cubes: [{ origin: [-2.5, 8, -6], size: [5, 5, 5], uv: [0, 0] }] },
				...[[-2, -3], [2, -3], [-2, 3], [2, 3]].map(([x, z], i) => ({ name: `leg${i}`, parent: "body", pivot: [x, 5, z],
					cubes: [{ origin: [x - 1, 0, z - 1], size: [2, 5, 2], uv: [i * 8, 24] }] })),
			];
			entries.push(["resource_pack/models/entity/fixture_sheep_baby.geo.json", JSON.stringify({
				"minecraft:geometry": [{
					description: { identifier: geometry.baby, texture_width: 32, texture_height: 32 }, bones: babyBones,
				}],
			})]);
			// Dye mask in the alpha channel: 255 takes color, 1 is the undyed face and hooves.
			const lambPixels = new Uint8Array(32 * 32 * 4);
			for (const bone of babyBones) for (const cube of bone.cubes) {
				const face = bone.name === "head" || bone.name.startsWith("leg");
				for (const [u, v, w, h] of faceRects(cube)) for (let y = v; y < v + h; y++) for (let x = u; x < u + w; x++) {
					lambPixels.set(face ? [176, 153, 130, 1] : [248, 248, 248, 255], (y * 32 + x) * 4);
				}
			}
			entries.push(["resource_pack/" + textures.baby + ".tga", rleSkin(32, 32, lambPixels)]);
		}
		if (name !== "alex") entries.push(["resource_pack/entity/" + (name === "villager" ? "villager_v2" : name) + ".entity.json", "// Original test entity\n" + JSON.stringify({
			"minecraft:client_entity": { description: { textures, geometry } },
		})]);
		const skinBones = base ? [...fixtureModels.sheared[2], ...originalBones] : originalBones;
		const pixels = fixtureSkin(name, width, height, skinBones);
		entries.push(name === "sheep" || name === "spider" ? ["resource_pack/" + texture + ".tga", rleSkin(width, height, pixels)]
			: ["resource_pack/" + texture + ".png", rgbaPng(width, height, (x, y) =>
				pixels.subarray((y * width + x) * 4, (y * width + x + 1) * 4))]);
	}
	for (const [name, base] of Object.entries(variantMobBases)) {
		const [width, height, bones] = fixtureModels[base];
		const baseId = base === "squid" ? "geometry.squid" : `geometry.fixture.${base}`;
		const sharesModel = name === "cave_spider" || name === "glow_squid";
		const id = sharesModel ? baseId : `geometry.fixture.${name}`;
		if (!sharesModel) entries.push([`resource_pack/models/entity/fixture_${name}.geo.json`, JSON.stringify({
			format_version: "1.8.0", [`${id}:${baseId}`]: {},
		})]);
		const texture = `textures/entity/${fixtureVariantTextures[name]}`;
		const definition = name === "zombie_villager" ? "zombie_villager_v2" : name;
		entries.push([`resource_pack/entity/${definition}.entity.json`, JSON.stringify({
			"minecraft:client_entity": { description: { textures: { default: texture }, geometry: { default: id } } },
		})]);
		const pixels = fixtureSkin(name, width, height, bones);
		entries.push(name === "cave_spider" ? [`resource_pack/${texture}.tga`, rleSkin(width, height, pixels)]
			: [`resource_pack/${texture}.png`, rgbaPng(width, height, (x, y) =>
				pixels.subarray((y * width + x) * 4, (y * width + x + 1) * 4))]);
	}
	for (const [index, key] of villagerBiomeAssets.entries()) {
		const path = "resource_pack/textures/entity/" + key.replace("villager/", "villager2/");
		entries.push([path + ".png", rgbaPng(64, 64, (x, y) =>
			x < 28 && y >= 38 && y < 62 ? [37, 89 + 15 * index, 134, 255] : [0, 0, 0, 0])]);
		entries.push([path + "_baby.png", rgbaPng(32, 32, (x, y) =>
			x < 12 && y < 6 ? [37, 89 + 15 * index, 134, 255] : [0, 0, 0, 0])]);
	}
	for (const [index, key] of villagerProfessionAssets.entries()) {
		const path = "resource_pack/textures/entity/" + key.replace("villager/", "villager2/");
		const pixels = Buffer.alloc(64 * 64 * 4);
		for (let y = 44; y < 55; y++) for (let x = 6; x < 14; x++) {
			pixels.set([180, 43 + 13 * index, 69, 255], (y * 64 + x) * 4);
		}
		entries.push([path + ".tga", rleSkin(64, 64, pixels)]);
	}
	return entries;
}

export function fixtureEffects() {
	const texture = "textures/particle/fixture_effects";
	const sheet = rgbaPng(32, 32, (x, y) => {
		const u = x % 8, v = y % 8;
		if (u === 0 || v === 0 || u === 7 || v === 7 || (u + v) % 7 === 0) return [0, 0, 0, 0];
		if (y < 8) return [251, 212, 96, 255];
		if (y >= 24) return [[252, 126, 45, 255], [255, 231, 123, 255], [220, 94, 31, 255], [194, 229, 250, 255]][Math.floor(x / 8)];
		if (y >= 16) return [85 + Math.floor(x / 8) * 35, 175, 238, 255];
		return Array(3).fill(fixtureSmokeShades[(u + v + Math.floor(x / 8)) % 3]).concat(255);
	});
	const particle = (uv, sheetPath = texture, width = 32, height = 32) => JSON.stringify({
		particle_effect: {
			description: { basic_render_parameters: { texture: sheetPath } },
			components: { "minecraft:particle_appearance_billboard": {
				uv: { texture_width: width, texture_height: height, ...uv },
			} },
		},
	});
	const flipbook = (base_UV, step_UV) => ({ flipbook: {
		base_UV, size_UV: [8, 8], step_UV, max_frame: 3, stretch_to_lifetime: true,
	} });
	const cell = (x, y) => ({ uv: [x, y], uv_size: [8, 8] });
	const splash = cell("0+Math.Round(variable.particle_random_1*3.0)*8", 16);
	return [
		["resource_pack/textures/blocks/fire_0.png", rgbaPng(16, 48, (x, row) => {
			const frame = Math.floor(row / 16), y = row % 16;
			const gap = Math.abs(x - (5 + frame * 2));
			return gap < 2 + y / 3 && y > 3 + gap ? [252, 126 + 9 * ((x + y) % 7), 45, 255] : [0, 0, 0, 0];
		})],
		["resource_pack/" + texture + ".png", sheet],
		["resource_pack/particles/large_explosion_level.json", particle(flipbook([8, 0], [8, 0]))],
		["resource_pack/particles/basic_smoke.json", particle(flipbook([24, 8], [-8, 0]))],
		["resource_pack/particles/water_splash.json", particle(splash)],
		["resource_pack/particles/rain_splash.json", particle(splash)],
		["resource_pack/particles/basic_flame.json", particle(cell(0, 24))],
		["resource_pack/particles/critical_hit.json", particle(flipbook([8, 24], [8, 0]))],
		["resource_pack/particles/lava_particle.json", particle(cell(16, 24))],
		["resource_pack/particles/explosion_death.json", particle(flipbook([0, 8], [8, 0]))],
		["resource_pack/particles/basic_bubble.json", particle(cell(24, 24))],
		["resource_pack/textures/particle/particles.png", rgbaPng(128, 128, (x, y) =>
			x < 8 && y >= 40 && y < 48 ? [218, 46, 86, 255] : [0, 0, 0, 0])],
		["resource_pack/particles/heart.json", particle(cell(0, 40), "textures/particle/particles", 128, 128)],
	];
}

async function fixtureLayout() {
	const wasm = await readFile(new URL("../src/wasm/client.wasm", import.meta.url));
	const { instance } = await WebAssembly.instantiate(wasm, {});
	return gameTextureLayout(new ClientCore(instance));
}

function fixtureSounds() {
	const pcm = "sounds/fixture/pcm";
	const adpcm = "sounds/fixture/adpcm";
	const sound_definitions = Object.fromEntries(packSoundEvents.map(event => [
		packSoundAliases[event] ?? event, { sounds: [pcm, { name: adpcm, volume: 0.75, pitch: 1.1, weight: 2 }] },
	]));
	const tone = (period, level) => Int16Array.from({ length: 512 }, (_, i) =>
		Math.round(Math.sin(i * 2 * Math.PI / period) * level * (1 - i / 512)));
	return [
		["resource_pack/sounds/sound_definitions.json", JSON.stringify({ format_version: "1.14.0", sound_definitions })],
		[`resource_pack/${pcm}.fsb`, pcm16Fsb([tone(20, 6000)], { sampleRate: 4000 })],
		[`resource_pack/${adpcm}.fsb`, fadpcmFsb([tone(11, 5000)], { rateCode: 1 })],
	];
}

export async function fixturePack(options) {
	return fixtureZip(await fixtureLayout(), options);
}

// Index 0 is black, as in the item atlas. The ink sac and the dyes share this one entry.
const dyePowderVariants = [
	"black", "red", "green", "brown", "blue", "purple", "cyan", "silver", "gray", "pink", "lime",
	"yellow", "light_blue", "magenta", "orange", "white", "black_new", "brown_new", "blue_new", "white_new",
];

async function fixtureZip({ names, spriteStart }, { colors = {}, artVariant = false, omit = [] } = {}) {
	const itemNames = new Set(names.slice(spriteStart));
	const terrain = {}, items = {}, images = [];
	for (const name of names) {
		if (/^bed_(head|feet)_(top|side|end)$/.test(name)) continue; // Supplied by the entity sheet.
		const item = itemNames.has(name);
		const atlas = item ? items : terrain;
		const folder = `textures/${item ? "items" : "blocks"}/`;
		if (name === "fishing_hook") {
			images.push(["resource_pack/textures/entity/fishing_hook.png", fixturePng(name, true, colors[name])]);
			continue;
		}
		if (name === "fishing_rod" || name === "fishing_rod_cast") {
			const paths = ["fishing_rod", "fishing_rod_cast"].map(frame => folder + frame);
			items.fishing_rod ??= { textures: paths };
			const path = paths[Number(name === "fishing_rod_cast")];
			images.push(["resource_pack/" + path + ".png", fixturePng(name, true, colors[name])]);
			continue;
		}
		const itemKey = {
			book: "book_normal", golden_apple: "apple_golden", golden_carrot: "carrot_golden",
			cod: "fish", cooked_cod: "cooked_fish", tropical_fish: "clownfish",
			reeds_item: "reeds",
		}[name];
		if (item && itemKey) {
			const path = folder + itemKey;
			items[itemKey] = { textures: path };
			images.push(["resource_pack/" + path + ".png", fixturePng(name, true, colors[name])]);
			continue;
		}
		if (item && /^bow_pulling_[0-2]$/.test(name)) {
			const paths = ["bow_pulling_0", "bow_pulling_1", "bow_pulling_2"].map(frame => folder + frame);
			items.bow_pulling ??= { textures: paths };
			const path = paths[Number(name.at(-1))];
			images.push(["resource_pack/" + path + ".png", fixturePng(name, true, colors[name])]);
			continue;
		}
		if (item && ["lantern_item", "cauldron_item", "brewing_stand_item"].includes(name)) {
			const key = name.slice(0, -5);
			items[key] = { textures: folder + key };
			images.push(["resource_pack/" + folder + key + ".png", fixturePng(name, true, colors[name])]);
			continue;
		}
		const newTool = /^(golden|diamond)_(pickaxe|axe|shovel|hoe)$/.exec(name);
		const crop = /^(carrots|potatoes|beetroots)_([0-3])$/.exec(name);
		const vine = /^(melon|pumpkin)_vine_([0-3])$/.exec(name);
		if (name === "sunflower_front" || name === "sunflower_back") {
			const paths = ["front", "back"].map(side => folder + `double_plant_sunflower_${side}`);
			terrain.sunflower_additional ??= { textures: paths };
			const path = paths[name === "sunflower_front" ? 0 : 1];
			images.push(["resource_pack/" + path + ".png", fixturePng(name, false, colors[name])]);
			continue;
		}
		if (name === "waterlily" || name === "waterlily_carried" || name === "vine_carried") {
			const path = "textures/blocks/" + (name === "waterlily_carried" ? "carried_waterlily" : name);
			terrain[name] = { textures: name === "waterlily" ? [{ path, tint_color: "#208030" }] : path };
			images.push(["resource_pack/" + path + ".png", fixturePng(name, item, colors[name])]);
			continue;
		}
		if (item && name === "ink_sac") {
			const path = folder + "dye_powder_black";
			items.dye_powder ??= { textures: dyePowderVariants.map(value => folder + "dye_powder_" + value) };
			images.push(["resource_pack/" + path + ".png", fixturePng(name, true, colors[name])]);
			continue;
		}
		if (crop) {
			const [, block, age] = crop;
			const key = block === "beetroots" ? "beetroot" : block;
			const paths = Array.from({ length: 4 }, (_, i) => `${folder}${block}_stage_${i}`);
			terrain[key] = { textures: paths };
			images.push(["resource_pack/" + paths[Number(age)] + ".png", fixturePng(name, false, colors[name])]);
			continue;
		}
		if (vine) {
			const [, fruit, age] = vine;
			const stem = `${fruit}_stem_disconnected`;
			if (age === "0") {
				terrain[`${fruit}_stem`] = { textures: [folder + stem] };
				images.push(["resource_pack/" + folder + stem + ".png", fixturePng(stem, false, colors[name])]);
			}
			continue;
		}
		if (item && Object.hasOwn(cropItemPaths, name)) {
			const key = cropItemPaths[name];
			items[key] = { textures: folder + key };
			images.push(["resource_pack/" + folder + key + ".png", fixturePng(name, true, colors[name])]);
			continue;
		}
		if (item && (name === "bone_meal" || name.endsWith("_dye"))) {
			const color = name.slice(0, -4);
			const variant = name === "bone_meal" ? "white" : color === "light_gray" ? "silver"
				: dyePowderVariants.includes(color + "_new") ? color + "_new" : color;
			const path = folder + "dye_powder_" + variant;
			items.dye_powder ??= { textures: dyePowderVariants.map(value => folder + "dye_powder_" + value) };
			images.push(["resource_pack/" + path + ".png", fixturePng(name, true, colors[name])]);
			continue;
		}
		const coral = /^(tube|brain|bubble|fire|horn)_coral(_block)?$/.exec(name);
		if (coral) {
			const key = coral[2] ? "coral_block" : "coral";
			const paths = coralColors.map(color => folder + (coral[2] ? "coral_" : "coral_plant_") + color);
			terrain[key] ??= { textures: paths };
			const path = paths[coralTypes.indexOf(coral[1])];
			images.push(["resource_pack/" + path + ".png", fixturePng(name, false, colors[name])]);
			continue;
		}
		const path = folder + ({ seagrass_short: "seagrass", grass_block_side: "grass_side", oak_leaves: "leaves_oak", oak_leaves_dense: "leaves_oak_opaque" }[name] ?? name.replace(/^golden_/, "gold_"));
		if (leafTextures.includes(name) && name.endsWith("_dense")) continue; // The opaque tile is the second variant.
		if (leafTextures.includes(name)) {
			const key = name === "dark_oak_leaves" ? "big_oak_leaves" : name;
			const opaquePath = path + "_opaque";
			atlas[key] = { textures: [path, opaquePath] };
			const dense = name + "_dense";
			images.push(["resource_pack/" + opaquePath + ".png", fixturePng(dense, false, colors[dense])]);
		} else if (["pink_petals", "wildflowers", "leaf_litter", "firefly_bush"].includes(name)) {
			atlas[name] = { textures: [path, path + "_other"] };
		} else if (name === "mangrove_propagule") {
			atlas[name] = { textures: [path, path + "_hanging"] };
			images.push(["resource_pack/" + path + "_hanging.png", fixturePng(name, false, [105, 81, 44])]);
		} else if (chestFaces.includes(name)) {
			terrain.chest_inventory ??= { textures: chestFaces.map(face => folder + face) };
		} else if (mushroomBlockVariants.includes(name)) {
			terrain.mushroom_block ??= { textures: mushroomBlockVariants.map(variant => folder + variant) };
		} else if (newTool) {
			const tool = newTool[2];
			items[tool] ??= { textures: toolMaterials.map(material => `${folder}${material}_${tool}`) };
		} else atlas[name === "grass_block_side" ? "grass_side" : name] = { textures: path };
		const tga = name === "grass_block_side" || name === "oak_leaves" || kelpTiles.includes(name);
		images.push(["resource_pack/" + path + (tga ? ".tga" : ".png"),
			tga ? fixtureTga(name, colors[name]) : fixturePng(name, item, colors[name])]);
	}
	const assets = [...images, ...fixtureBedEntries, ...fixtureArtEntries(artVariant), ...fixtureEntityEntries(),
		...fixtureEffects(), ...fixtureSounds()].filter(([path]) => !omit.includes(path));
	return zipBytes([...packEntries({ terrain, items }), ...assets]);
}

// Test PNGs contain one unfiltered RGBA IDAT immediately after the header.
export async function decodeFixtureArt(bytes, width, height) {
	const png = Buffer.from(bytes);
	const stride = width * 4 + 1;
	if (png.toString("ascii", 37, 41) !== "IDAT") throw new Error("Expected fixture PNG");
	const rows = inflateSync(png.subarray(41, 41 + png.readUInt32BE(33)));
	if (rows.length !== stride * height) throw new Error("Unexpected fixture PNG size");
	return Uint8Array.from(rows.filter((_, i) => i % stride !== 0));
}

export async function decodedFixturePack() {
	const layout = await fixtureLayout();
	const file = new File([await fixtureZip(layout)], fixtureFilename);
	return importTexturePack(file, layout, undefined, async (bytes, size, frame) => {
		const height = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(20);
		const image = await decodeFixtureArt(bytes, size, height);
		const tile = new Uint8Array(16 * 16 * 4);
		for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) {
			const source = (size * (frame * size + Math.floor((y + 0.5) * size / 16)) + Math.floor((x + 0.5) * size / 16)) * 4;
			tile.set(image.subarray(source, source + 4), (y * 16 + x) * 4);
		}
		return tile;
	}, decodeFixtureArt);
}

export async function zipBytes(entries = testEntries) {
	const writer = new ZipWriter(new Uint8ArrayWriter(), { useWebWorkers: false });
	for (const [path, data] of entries) {
		await writer.add(path, new Uint8ArrayReader(typeof data === "string" ? new TextEncoder().encode(data) : data));
	}
	return writer.close();
}
