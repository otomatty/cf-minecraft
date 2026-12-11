import { loadOfficialPack, readOfficialPackSounds } from "../apps/web/test/official-pack.mjs";
import { decodeFsb } from "../apps/web/src/client/audio/fsb.ts";
import { packSoundEvents } from "../apps/web/src/client/audio/pack-events.ts";
import { packSoundEvent } from "../apps/web/src/client/audio/pack-events.ts";
import { effectNames, missingEntityArt, packArtDimensions } from "../apps/web/src/client/texture-pack.ts";
import { babyVillagerAssets, entityNames } from "../apps/web/src/client/mobs/catalog.ts";
import { fishNames, mobNames, variantMobBases } from "../apps/web/src/client/mobs/catalog.ts";
import { crc32 } from "../apps/web/src/shared/world-archive.ts";

const referenceCrcs = new Map([
	["random/pop.fsb", "4ca76864"],
	["dig/stone1.fsb", "ceef7492"],
	["mob/cow/say1.fsb", "97c05c43"],
	["mob/guardian/curse.fsb", "7966498f"],
	["random/click.fsb", "28df80d6"],
]);

function pcmCrc({ channels, sampleCount }) {
	const pcm = Buffer.alloc(sampleCount * channels.length * 2);
	let offset = 0;
	for (let i = 0; i < sampleCount; i++) {
		for (const channel of channels) offset = pcm.writeInt16LE(channel[i], offset);
	}
	return crc32(pcm).toString(16).padStart(8, "0");
}

async function checkSounds(file) {
	const modes = new Map([[2, 0], [16, 0]]);
	const modeNames = new Map([[2, "2 (PCM16)"], [16, "16 (FADPCM)"]]);
	const remaining = new Map(referenceCrcs);
	let decoded = 0;
	let failed = 0;
	let matched = 0;
	for await (const [name, read] of readOfficialPackSounds(file)) {
		let mode = "unknown";
		const expected = remaining.get(name);
		remaining.delete(name);
		try {
			const bytes = await read();
			if (bytes.length >= 28) mode = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(24, true);
			const sound = decodeFsb(bytes);
			decoded++;
			if (expected !== undefined) {
				const actual = pcmCrc(sound);
				if (actual === expected) matched++;
				else console.error(`FSB5 CRC-32 mismatch: ${name} (expected ${expected}, got ${actual})`);
			}
		} catch (error) {
			failed++;
			console.error(`FSB5 decode failed: ${name}: ${error.message}`);
		}
		modes.set(mode, (modes.get(mode) ?? 0) + 1);
	}
	for (const name of remaining.keys()) console.error(`FSB5 CRC-32 reference missing: ${name}`);
	const counts = [...modes].map(([mode, count]) => `${modeNames.get(mode) ?? mode}: ${count}`);
	console.log(`FSB5 decoded: ${decoded}, failed: ${failed}`);
	console.log(`FSB5 modes: ${counts.join(", ")}. CRC-32: ${matched}/${referenceCrcs.size}`);
	if (failed || matched !== referenceCrcs.size) process.exitCode = 1;
}

function report(version, names, missing) {
	console.log(`Bedrock Samples v${version}`);
	console.log(`Resolved: ${names.length - missing.length}/${names.length}`);
	console.log(`Unresolved: ${missing.join(", ") || "none"}`);
	if (missing.length) process.exitCode = 1;
}

async function checkPack(path) {
	const { file, layout, pack } = await loadOfficialPack(path);
	const colors = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
		"light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"];
	const names = [...new Set([
		...layout.names, "bone_meal",
		"stone_bricks", "mossy_stone_bricks", "cracked_stone_bricks", "chiseled_stone_bricks",
		"smooth_stone", "andesite", "polished_andesite", "diorite", "polished_diorite",
		"granite", "polished_granite", "cobblestone_mossy",
		"coal_block", "copper_block", "iron_block", "gold_block", "diamond_block",
		"raw_iron_block", "raw_copper_block", "raw_gold_block", "raw_iron", "raw_copper", "raw_gold",
		"iron_nugget", "copper_nugget", "gold_nugget", "charcoal", "flint", "clay_ball", "brick", "paper",
		"bowl", "cookie", "mushroom_stew", "beetroot_soup",
		// These resolve item_texture.json's book_normal, apple_golden, carrot_golden and bow_pulling.
		"book", "golden_apple", "golden_carrot", "bow_pulling_0", "bow_pulling_1", "bow_pulling_2",
		"fishing_rod", "fishing_rod_cast", "cod", "cooked_cod", "salmon", "cooked_salmon",
		"tropical_fish", "pufferfish", "fishing_hook",
		"polished_deepslate", "deepslate_bricks", "deepslate_tiles", "cracked_deepslate_bricks",
		"cracked_deepslate_tiles", "chiseled_deepslate",
		"polished_tuff", "tuff_bricks", "chiseled_tuff", "chiseled_tuff_top",
		"chiseled_tuff_bricks", "chiseled_tuff_bricks_top", "packed_mud", "mud_bricks",
		"cut_sandstone", "chiseled_sandstone", "cut_red_sandstone", "chiseled_red_sandstone",
		"quartz_block_side", "quartz_block_top", "quartz_block_bottom", "quartz_bricks",
		"quartz_pillar_side", "quartz_pillar_top", "chiseled_quartz_block_side",
		"chiseled_quartz_block_top", "smooth_quartz",
		"prismarine", "prismarine_bricks", "dark_prismarine", "glowstone", "sea_lantern",
		"cut_copper", "chiseled_copper", "emerald_block", "bone_block_side", "bone_block_top",
		"hayblock_side", "hayblock_top",
		"hardened_clay",
		"dirt_podzol_top", "dirt_podzol_side", "red_sand",
		"redsandstone_top", "redsandstone_side", "redsandstone_bottom",
		"mud", "clay", "ice_packed", "moss_block", "calcite", "tuff",
		"fern", "deadbush", "short_dry_grass", "mushroom_brown", "mushroom_red",
		"blue_ice", "emerald_ore",
		"sunflower_bottom", "sunflower_top", "sunflower_front", "sunflower_back", "tall_grass_bottom", "tall_grass_top",
		"large_fern_bottom", "large_fern_top", "rose_bush_bottom", "rose_bush_top",
		"mycelium_top", "mycelium_side", "mushroom_block_skin_red", "mushroom_block_skin_brown",
		"mushroom_block_skin_stem", "seagrass_short", "kelp_top", "kelp_a",
		"waterlily", "vine", "waterlily_carried", "vine_carried",
		"tube_coral_block", "brain_coral_block", "bubble_coral_block", "fire_coral_block", "horn_coral_block",
		"tube_coral", "brain_coral", "bubble_coral", "fire_coral", "horn_coral",
		...colors.flatMap(color => ["dye", "stained_glass", "terracotta", "concrete", "concrete_powder"]
			.map(material => `${color}_${material}`)),
		...colors.map(color => (color === "light_gray" ? "silver" : color) + "_glazed_terracotta"),
		...colors.filter(color => !["white", "gray", "brown", "black"].includes(color))
			.map(color => "wool_colored_" + (color === "light_gray" ? "silver" : color)),
		...["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "cherry", "mangrove", "pale_oak"]
			.flatMap(wood => [`stripped_${wood}_log_side`, `stripped_${wood}_log_top`]),
		"spawn_egg_cow", "spawn_egg_pig", "spawn_egg_chicken",
		"spawn_egg_sheep", "spawn_egg_zombie", "spawn_egg_skeleton",
		"spawn_egg_creeper", "spawn_egg_spider", "spawn_egg_squid",
		"spawn_egg_bat", "spawn_egg_villager", "spawn_egg_husk",
		"spawn_egg_stray", "spawn_egg_drowned", "spawn_egg_cave_spider",
		"spawn_egg_mooshroom", "spawn_egg_glow_squid", "spawn_egg_zombie_villager",
		"spawn_egg_cod", "spawn_egg_salmon", "spawn_egg_pufferfish",
	])];
	const art = [...packArtDimensions.keys()];
	const visuals = [...entityNames, ...babyVillagerAssets, "sheep/baby", ...effectNames];
	const required = [...names, ...art, ...visuals];
	const missingEffects = effectNames.filter(name => !pack.effects.get(name)?.length);
	const missingVisuals = [...missingEntityArt(pack).filter(name => !effectNames.includes(name) && !["villager/baby", "sheep/baby"].includes(name)),
		...[...babyVillagerAssets, "sheep/baby"].filter(name => !pack.entities.has(name)), ...missingEffects];
	report(pack.version, required, [...names.filter(name => !pack.tiles.has(name)),
		...art.filter(path => !pack.art.has(path)).map(path => path + ".png"), ...missingVisuals]);
	console.log(`Cracks, sky and HUD: ${pack.art.size}/${art.length}`);
	for (const name of visuals) {
		console.log(`${name}: ${missingVisuals.includes(name) ? "missing" : "resolved"}`);
	}
	for (const name of [...Object.keys(variantMobBases), ...fishNames]) {
		const mob = mobNames.indexOf(name);
		const events = new Set(["mobAmbient", "mobHurt", "mobDeath"].map(kind => packSoundEvent({ kind, mob })));
		for (const event of events) console.log(`${name} / ${event}: ${pack.sounds?.has(event) ? "resolved" : "missing"}`);
	}
	await checkSounds(file);
	const missingSounds = packSoundEvents.filter(event => !pack.sounds?.has(event));
	console.log(`Sound events resolved: ${packSoundEvents.length - missingSounds.length}/${packSoundEvents.length}. Unresolved: ${missingSounds.join(", ") || "none"}`);
	if (missingSounds.length) process.exitCode = 1;
}

const [path] = process.argv.slice(2);
if (process.argv.length !== 3) {
	console.error("Usage: node tools/check-official-pack.mjs <zip>");
	process.exitCode = 1;
} else {
	try {
		await checkPack(path);
	} catch (error) {
		console.error(error.message);
		process.exitCode = 1;
	}
}
