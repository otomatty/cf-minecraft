import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, open, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { deflateSync } from "node:zlib";
import { appleRGB, decodeFixtureArt, fixtureArtEntries, fixtureArtRGB, fixtureBedEntries, fixtureEffects, fixtureEntityEntries, fixtureMobColors, fixturePack, packEntries, solidPng, testEntries, zipBytes } from "../../test/texture-pack-fixture.mjs";
import { pcm16Fsb } from "../../test/fsb-fixture.mjs";
import { MAX_FSB_BYTES } from "./audio/fsb.ts";
import { packSoundEvents } from "./audio/pack-events.ts";
import { crackPaths, importTexturePack, isPackVersion, missingEntityArt, moonSheetOrder, packArtDimensions, packMissingNotice, pngTileWidth } from "./texture-pack.ts";
import { installedPack } from "./texture-pack-settings.ts";
import { ClientCore, gameTextureLayout } from "./client-core.ts";
import { mobVertices, prepareEntityModels, type RenderPlayer } from "./entities.ts";
import { armorSkins, babyVillagerAssets, babyVillagerBiomeAssets, entityAssetKeys, fishNames, variantMobBases } from "./mobs/catalog.ts";
import { missingTile, textureIconPixels } from "./textures.ts";
import { preparePackTextures } from "./renderer.ts";
import { crc32 } from "../shared/world-archive.ts";
import { blockIconPixels, ICON_SIZE } from "./block-icon.ts";

const file = async (entries = testEntries, name = "local.zip") => new File([await zipBytes(entries)], name);
const versioned = (entries, prefix = "") => [
	...packEntries({ prefix }).filter(([path]) => !entries.some(([entry]) => path === prefix + "resource_pack/" + entry)),
	...entries.map(([path, data]) => [prefix + "resource_pack/" + path, data]),
];
const blocksOnly = (names: string[]) => ({ names, spriteStart: names.length });
const tile = new Uint8Array(1024);
const load = (pack: File, names?: string[], spriteStart?: number) => importTexturePack(pack,
	names ? { names, spriteStart: spriteStart ?? names.length } : { names: ["stone", "dirt", "apple"], spriteStart: 2 },
	undefined, async (_, width) => {
		assert.equal(width, 1);
		return tile;
	});
const runNode = promisify(execFile);

test("official pack checker validates PNG chunk types and full tile payloads", async (t) => {
	const dir = await mkdtemp(join(tmpdir(), "cf-check-pack-"));
	t.after(() => rm(dir, { recursive: true, force: true }));
	const checker = fileURLToPath(new URL("../../../../tools/check-official-pack.mjs", import.meta.url));
	const path = join(dir, "bedrock-samples-v1.26.60.5-full.zip");
	const logPath = join(dir, "checker.log");
	const check = async (entries: typeof testEntries) => {
		await writeFile(path, await zipBytes(entries));
		const log = await open(logPath, "w");
		try {
			const child = spawn(process.execPath, [checker, path], { stdio: ["ignore", log.fd, log.fd] });
			const [code] = await once(child, "close");
			return { code, output: await readFile(logPath, "utf8") };
		} finally { await log.close(); }
	};
	const chunk = (type: string, data: Buffer = Buffer.alloc(0)) => {
		const result = Buffer.alloc(12 + data.length);
		result.writeUInt32BE(data.length);
		result.write(type, 4);
		data.copy(result, 8);
		result.writeUInt32BE(crc32(result.subarray(4, -4)), result.length - 4);
		return result;
	};
	const imagePath = "sample/resource_pack/textures/";
	const png = solidPng([1, 2, 3]);
	const withChunk = (kind: string) => Buffer.concat([png.subarray(0, 33), chunk(kind), png.subarray(33)]);
	const ancillary = await check([...testEntries, [imagePath + "blocks/dirt.png", withChunk("vpAg")]]);
	assert.equal(ancillary.code, 1); // The fixture is a partial pack.
	assert.match(ancillary.output, /^Resolved: 4\//m);
	assert.deepEqual(await check([...testEntries, [imagePath + "blocks/dirt.png", withChunk("VpAg")]]), {
		code: 1, output: "Unknown critical PNG chunk: VpAg\n",
	});
	const stripPath = imagePath + "blocks/water_still_grey.png";
	const strip = solidPng([4, 5, 6], { width: 16, height: 48 });
	const validStrip = await check([...testEntries, [stripPath, strip]]);
	assert.equal(validStrip.code, 1);
	assert.match(validStrip.output, /^Resolved: 4\//m);
	assert.doesNotMatch(validStrip.output, /^Unresolved:.*\bwater\b/m);
	const tileWithData = (source: Buffer, data: Buffer) => Buffer.concat([
		source.subarray(0, 33), chunk("IDAT", data), source.subarray(-12),
	]);
	const invalidApple = testEntries.map(([name, data]) => [name, name.endsWith("items/apple.png") ? tileWithData(png, Buffer.of(0)) : data]);
	const badItem = await check(invalidApple);
	assert.equal(badItem.code, 1);
	assert.match(badItem.output, /^unexpected end of file\n$/);
	const shortStrip = tileWithData(strip, deflateSync(Buffer.alloc(16 * (1 + 16 * 3))));
	assert.deepEqual(await check([...testEntries, [stripPath, shortStrip]]), { code: 1, output: "Invalid PNG pixel data\n" });
});

test("texture-pack E2E fixture write failures are handled before the temporary directory is removed", async (t) => {
	const dir = await mkdtemp(join(tmpdir(), "cf-pack-write-test-"));
	t.after(() => rm(dir, { recursive: true, force: true }));
	const e2e = new URL("../../../../tools/e2e-texture-packs.mjs", import.meta.url);
	await runNode(process.execPath, ["--unhandled-rejections=strict", "--input-type=module", "--eval", `
		import assert from "node:assert/strict";
		import { testTexturePacks } from ${JSON.stringify(e2e.href)};
		await assert.rejects(testTexturePacks(null, "", "", undefined), { code: "ERR_INVALID_ARG_TYPE" });
	`], { env: { ...process.env, TMPDIR: dir } });
	assert.deepEqual(await readdir(dir), []);
});

test("wrapped pack, JSON comments, path objects and partial fallback", async () => {
	const pack = await load(await file([...testEntries, ["sample/scripts/init.js", "throw 1"]]));
	assert.deepEqual([...pack.tiles.keys()], ["stone", "apple"]);
	assert.equal(pack.tiles.get("apple"), tile);
	assert.equal(pack.version, "1.26.60");
});

test("import reports every read relative to the pack root", async () => {
	const wrap = (entries: typeof testEntries) => entries.map(([path, data]) => ["sample/" + path, data]);
	const cow = fixtureEntityEntries().filter(([path]) => /fixture_cow|entity\/cow\.entity/.test(path));
	const particlePath = "resource_pack/particles/basic_smoke.json";
	const unread = ["sample/resource_pack/entity/unselected.entity.json", "{}"];
	const entries = [...testEntries, ...wrap(cow), ...wrap(fixtureArtEntries()), ...wrap([[particlePath, "{}"]]), unread];
	const source = await file(entries);
	const layout = { names: ["stone", "grass_block_side", "apple"], spriteStart: 2 };
	const read: string[] = [];
	const pack = await importTexturePack(source, layout, undefined, async () => tile, decodeFixtureArt, path => read.push(path));
	assert.deepEqual(pack, await importTexturePack(source, layout, undefined, async () => tile, decodeFixtureArt));
	assert.deepEqual(read.sort(), entries.slice(0, -1).map(([path]) => path.slice("sample/".length)).sort());
});

test("item variants, including material-specific indices and safe local references", async () => {
	const json = { texture_data: { pickaxe: { textures: ["textures/items/wood", "textures/items/stone", "textures/items/test"] },
		apple: { textures: "https://example.invalid/image" }, stick: { textures: "textures/items/../payload" } } };
	const pack = await load(await file(versioned([["textures/item_texture.json", JSON.stringify(json)],
		["textures/items/test.png", solidPng([5, 10, 15])], ["textures/items/apple.png", solidPng([0, 1, 2])]])),
		["stone_pickaxe", "iron_pickaxe", "apple", "stick"], 0);
	assert.deepEqual([...pack.tiles.keys()], ["iron_pickaxe"]);
});

test("swords use their material indices in the item atlas", async () => {
	const materials = ["wooden", "stone", "iron", "golden", "diamond", null, "copper"];
	const textures = materials.map((_, index) => `textures/items/sword_variant_${index}`);
	const names = materials.flatMap(material => material ? [`${material}_sword`] : []);
	const json = { texture_data: { sword: { textures } } };
	const images = textures.map((path, index) => {
		const size = index + 1;
		return [`${path}.png`, solidPng([0, 0, 0], { width: size, height: size })];
	});
	const pack = await importTexturePack(await file(versioned([
		["textures/item_texture.json", JSON.stringify(json)], ...images,
	])), { names, spriteStart: 0 }, undefined,
		async (_, width) => new Uint8Array(tile.length).fill(width));
	for (const [index, material] of materials.entries()) {
		if (material) {
			const name = `${material}_sword`;
			assert.equal(pack.tiles.get(name)?.[0], index + 1, name);
		}
	}
});

test("armor icons use the armor atlas variants and gold filename fallback", async () => {
	const names = ["leather_helmet", "iron_chestplate", "golden_leggings", "diamond_boots", "copper_helmet"];
	const items = {
		helmet: { textures: ["textures/items/first", "", "", "", "", "", "textures/items/last"] },
		chestplate: { textures: ["", "", "textures/items/iron"] },
		boots: { textures: ["", "", "", "", "textures/items/diamond"] },
	};
	const images = ["first", "iron", "gold_leggings", "diamond", "last"].map((name, index) =>
		[`textures/items/${name}.png`, solidPng([0, 0, 0], { width: index + 1, height: index + 1 })]);
	const pack = await importTexturePack(await file(versioned([
		["textures/item_texture.json", JSON.stringify({ texture_data: items })], ...images,
	])), { names, spriteStart: 0 }, undefined, async (_, width) => new Uint8Array(tile.length).fill(width));
	for (const [index, name] of names.entries()) assert.equal(pack.tiles.get(name)?.[0], index + 1, name);
});

test("chest block faces use chest_inventory variants and conventional filenames", async () => {
	const names = ["chest_top", "chest_side", "chest_front"];
	const paths = names.map(name => `textures/blocks/${name}`);
	const images = paths.map((path, index) => [`resource_pack/${path}.png`, solidPng([0, 0, 0], { width: index + 1, height: index + 1 })]);
	for (const terrain of [{ chest_inventory: { textures: paths } }, {}]) {
		const pack = await importTexturePack(await file([...packEntries({ terrain }), ...images]), blocksOnly(names), undefined,
			async (_, width) => new Uint8Array(1024).fill(width));
		assert.deepEqual(names.map(name => pack.tiles.get(name)?.[0]), [1, 2, 3]);
	}
});

test("bed faces use the white entity sheet and the block icon draws both halves", async (t) => {
	const names = ["bed_head_top", "bed_feet_top", "bed_head_side", "bed_feet_side", "bed_head_end", "bed_feet_end"];
	const legacyPng = solidPng([255, 0, 0], { width: 16, height: 16 });
	const legacyEntries = names.map(name => [`resource_pack/textures/blocks/${name}.png`, legacyPng]);
	for (const [label, extraEntries] of [["sheet only", []], ["with legacy block images", legacyEntries]] as const) {
		await t.test(label, async () => {
			const progress: [number, number][] = [];
			const pack = await importTexturePack(await file([...packEntries(), ...fixtureBedEntries, ...extraEntries]),
				blocksOnly(names), (done, total) => progress.push([done, total]),
				() => { throw new Error("Bed uses the native sheet decoder"); }, decodeFixtureArt);
			assert.deepEqual(progress, [[0, 1], [1, 1]]);
			const pixel = (name: string, x: number, y: number) => {
				const offset = (y * 16 + x) * 4;
				return [...pack.tiles.get(name)!.subarray(offset, offset + 4)];
			};
			assert.deepEqual(names.map((name, i) => pixel(name, 0, i < 2 ? 0 : 7)), [
				[24, 24, 192, 255], [24, 88, 192, 255], [20, 24, 192, 255], [20, 88, 192, 255],
				[24, 20, 192, 255], [88, 20, 192, 255],
			]);
			assert.deepEqual(pixel("bed_head_side", 15, 15), [0, 84, 192, 255]);
			assert.deepEqual(pixel("bed_feet_end", 15, 15), [148, 0, 192, 255]);
			assert.deepEqual(pixel("bed_feet_side", 0, 0), pixel("bed_feet_side", 0, 7));
			const wasm = await readFile(new URL("../wasm/client.wasm", import.meta.url));
			const { instance } = await WebAssembly.instantiate(wasm, {});
			const registry = new ClientCore(instance).blockRegistry();
			const foot = registry.find(state => state.stateName === "bed[facing=north,part=foot]")!;
			const head = registry.find(state => state.stateName === "bed[facing=north,part=head]")!;
			const icon = blockIconPixels(foot, pack.tiles, undefined, head);
			const occupiedColumns = Array.from({ length: ICON_SIZE }, (_, x) =>
				Array.from({ length: ICON_SIZE }, (_, y) => icon[(y * ICON_SIZE + x) * 4 + 3]).some(alpha => alpha > 0));
			assert.equal(occupiedColumns.filter(Boolean).length, 38);
		});
	}
});
test("invalid JSON, PNG, ambiguous roots and unsupported packs fail atomically", async () => {
	for (const entries of [
		testEntries.map(([path, data]) => [path, path.endsWith("item_texture.json") ? "{" : data]),
		[...testEntries, ["sample/resource_pack/textures/blocks/dirt.png", "not PNG"]],
		[...testEntries, ...packEntries({ prefix: "other/" })],
		[["textures/entity/mob.png", solidPng([0, 0, 0])]],
	]) await assert.rejects(load(await file(entries)));
});
test("rejects traversal, excessive inflated entry sizes and image dimensions before decoding", async () => {
	const bytes = Buffer.from(await zipBytes([["aa/textures/items/apple.png", solidPng([0, 0, 0])], ...testEntries]));
	const unsafe = Buffer.from(bytes.toString("latin1").replaceAll("aa/textures", "../textures"), "latin1");
	await assert.rejects(load(new File([unsafe], "bad.zip")));
	const oversized = bytes.indexOf(Buffer.from([0x50, 0x4b, 1, 2]));
	bytes.writeUInt32LE(513 * 1024 ** 2, oversized + 24);
	await assert.rejects(load(new File([bytes], "huge.zip")), /展開サイズが上限/);
	const png = solidPng([0, 0, 0]);
	png.writeUInt32BE(65536, 16);
	assert.throws(() => pngTileWidth(png), /寸法/);
});

test("file limit precedes archive reads, and encrypted or oversized images never decode", async () => {
	const large = new File([], "large.zip");
	Object.defineProperty(large, "size", { value: 256 * 1024 ** 2 + 1 });
	await assert.rejects(load(large), /256 MiB/);
	const bytes = Buffer.from(await zipBytes([["resource_pack/textures/items/apple.png", solidPng([1, 2, 3])], ...packEntries()]));
	const central = bytes.indexOf(Buffer.from([0x50, 0x4b, 1, 2]));
	for (const encrypted of [false, true]) {
		const bad = Buffer.from(bytes);
		if (encrypted) {
			bad.writeUInt16LE(bad.readUInt16LE(central + 8) | 1, central + 8);
		} else {
			bad.writeUInt32LE(5 * 1024 ** 2, central + 24);
		}
		let decoded = false;
		await assert.rejects(importTexturePack(new File([bad], "invalid.zip"), { names: ["apple"], spriteStart: 0 }, undefined, async () => {
			decoded = true;
			return tile;
		}));
		assert.equal(decoded, false);
	}
});

test("current Bedrock face keys take priority over legacy keys and filenames", async () => {
	const faces = {
		stone: "flattened_stone", dirt: "flattened_dirt", sand: "flattened_sand",
		sandstone: "flattened_sandstone", sandstone_top: "flattened_sandstone_top",
		sandstone_bottom: "flattened_sandstone_bottom", white_wool: "wool_colored_white", furnace_front: "furnace_front_off",
	};
	const texture_data = Object.fromEntries(Object.values(faces).map(key => [key, { textures: "textures/blocks/renamed" }]));
	texture_data.stone = { textures: "textures/blocks/legacy" };
	const pack = await load(await file(versioned([["textures/terrain_texture.json", JSON.stringify({ texture_data })],
		["textures/blocks/renamed.png", solidPng([1, 2, 3])]])), Object.keys(faces));
	assert.deepEqual([...pack.tiles.keys()], Object.keys(faces));
});

test("Finder metadata is ignored while a referenced dotted path stays inside the pack", async () => {
	const atlas = { texture_data: { stone: { textures: "textures/blocks/pack.v2/stone.v2.png" },
		dirt: { textures: "textures/blocks/../blocks/pack.v2/stone.v2" } } };
	const pack = await load(await file(versioned([
		["textures/terrain_texture.json", JSON.stringify(atlas)],
		["textures/blocks/pack.v2/stone.v2.png", solidPng([1, 2, 3])],
	], "pack/").concat([["__MACOSX/pack/resource_pack/textures/blocks/._stone.v2.png", "metadata"]])));
	assert.deepEqual([...pack.tiles.keys()], ["stone"]);
});

test("torch inventory and drop sprite shares the block tile unless the pack supplies an item sprite", async () => {
	const entries = [["textures/blocks/torch_on.png", solidPng([1, 2, 3])]];
	const names = ["torch", "torch_item"];
	const decode = async () => new Uint8Array(1024);
	const block = await importTexturePack(await file(versioned(entries)), { names, spriteStart: 1 }, undefined, decode);
	assert.ok(block.tiles.has("torch"));
	assert.equal(block.tiles.get("torch_item"), block.tiles.get("torch"));
	assert.deepEqual([...(await load(await file(versioned(entries)), ["torch_item"], 0)).tiles.keys()], ["torch_item"]);
	const both = await importTexturePack(await file(versioned([...entries, ["textures/items/torch.png", solidPng([6, 7, 8])]])), { names, spriteStart: 1 }, undefined, decode);
	assert.ok(both.tiles.has("torch_item"));
	assert.notEqual(both.tiles.get("torch_item"), both.tiles.get("torch"));
});

test("many references to one unsupported image consume its extraction budget only once", async () => {
	// A non-square image that is not a vertical strip is skipped before decoding.
	const wide = solidPng([1, 2, 3], { width: 2, description: "x".repeat(3_800_000) });
	const names = ["stone", "dirt", "sand", "gravel", "obsidian", "ice", "bedrock", "glass", "coal_ore"];
	const texture_data = Object.fromEntries(names.map(name => [name, { textures: "textures/blocks/wide" }]));
	const pack = await load(await file(versioned([["textures/terrain_texture.json", JSON.stringify({ texture_data })],
		["textures/blocks/wide.png", wide], ["textures/items/apple.png", solidPng([4, 5, 6])]])), [...names, "apple"], names.length);
	assert.deepEqual([...pack.tiles.keys()], ["apple"]);
});

test("official manifest, engine version, extension and common prefix are required", async () => {
	for (const entries of [
		packEntries({ uuid: "other" }),
		...[null, "1.2.3", [1, 2], [1, 2, 3, 4], [-1, 2, 3], [1, 2.5, 3], [1, 2, "3"]].map(engine => packEntries({ engine })),
		packEntries().map(([path, data]) => [path, path.endsWith("manifest.json")
			? JSON.stringify({ header: { uuid: JSON.parse(data).header.uuid } }) : data]),
		...packEntries().map(([missing]) => packEntries().filter(([path]) => path !== missing)),
		packEntries({ prefix: "first/second/" }),
		packEntries().map(([path, data]) => [path.endsWith("manifest.json") ? "different/" + path : path, data]),
	]) await assert.rejects(load(await file(entries)), /公式の Bedrock Samples の ZIP ではありません/);
	await assert.rejects(load(await file(testEntries, "local.mcpack")), /公式の Bedrock Samples/);
});

test("a matching release filename supplies the version and preserves preview", async () => {
	for (const [filename, expected] of [
		["bedrock-samples-v1.26.60.5-full.zip", "1.26.60.5"],
		["BEDROCK-SAMPLES-V1.26.60.26-PREVIEW-FULL.ZIP", "1.26.60.26-preview"],
		["bedrock-samples-v1.26.60-preview-full.zip", "1.26.60-preview"],
		["bedrock-samples-v1.26.70.26-preview-full.zip", "1.26.60"],
		["bedrock-samples-v1.26.60.5-extra-full.zip", "1.26.60"],
		["renamed.zip", "1.26.60"],
	]) {
		assert.equal((await load(await file(testEntries, filename))).version, expected);
		assert.ok(isPackVersion(expected));
	}
});

test("manifest and both atlases use the same bounded read", async () => {
	for (const name of ["manifest.json", "terrain_texture.json", "item_texture.json"]) {
		const entries = testEntries.map(([path, data]) =>
			[path, path.endsWith(name) ? data + " ".repeat(2 * 1024 ** 2) : data]);
		await assert.rejects(load(await file(entries)), /サイズまたは圧縮形式/);
	}
});

test("wool bindings use the current Bedrock filenames", async () => {
	const colors = ["gray", "brown", "black"];
	const entries = colors.map(color => ["textures/blocks/wool_colored_" + color + ".png", solidPng([1, 2, 3])]);
	const names = colors.map(color => color + "_wool");
	assert.deepEqual([...(await load(await file(versioned(entries)), names)).tiles.keys()], names);
});

test("progress counts unique selected PNG files", async () => {
	const progress: number[][] = [];
	await importTexturePack(await file(), { names: ["stone", "grass_block_side", "apple"], spriteStart: 2 }, (done, total) => progress.push([done, total]), async () => tile);
	assert.deepEqual(progress, [[0, 2], [1, 2], [2, 2]]);
});

test("pack sounds preserve definition order and metadata, skip bad entries and count unique reads", async () => {
	const bytes = pcm16Fsb([Int16Array.of(100, -100)]);
	const soundPaths = Array.from({ length: 9 }, (_, i) => `sounds/fixture-${i}`);
	const definitionPath = "sounds/sound_definitions.json";
	const seen: string[] = [];
	const progress: number[][] = [];
	const document = `{"sound_definitions":{
		"dig.stone":{"sounds":["sounds/bad","sounds/missing","sounds/too-big","sounds/../sounds/skipped","textures/skip",
			{"name":"${soundPaths[0]}","volume":10,"pitch":0,"weight":1e999},
			${soundPaths.slice(1).map(name => JSON.stringify(name)).join(",")}]},
		"place.stone":{"sounds":[{"name":"${soundPaths[0]}","volume":0.5,"pitch":1.25,"weight":3}]},
		"unmapped":{"sounds":["sounds/unmapped"]}}}`;
	const entries = [...testEntries, ...[
		[definitionPath, document],
		["sounds/bad.fsb", Uint8Array.of(1)],
		["sounds/skipped.fsb", bytes],
		["sounds/unmapped.fsb", bytes],
		["sounds/too-big.fsb", new Uint8Array(MAX_FSB_BYTES + 1)],
		...soundPaths.map(path => [path + ".fsb", bytes]),
	].map(([path, data]) => ["sample/resource_pack/" + path, data])];
	const pack = await importTexturePack(await file(entries), blocksOnly(["stone"]),
		(done, total) => progress.push([done, total]), async () => tile, undefined,
		path => { if (path.startsWith("resource_pack/sounds/")) seen.push(path.slice("resource_pack/".length)); });
	assert.deepEqual(seen, [definitionPath, "sounds/bad.fsb", ...soundPaths.slice(0, 8).map(path => path + ".fsb")]);
	assert.deepEqual(progress[0], [0, 12]);
	assert.deepEqual(progress.at(-1), [12, 12]);
	const variants = pack.sounds!.get("dig.stone")!;
	assert.equal(variants.length, 8);
	assert.deepEqual(variants[0], { bytes, volume: 4, pitch: 0.25, weight: 1 });
	assert.deepEqual(variants[1], { bytes, volume: 1, pitch: 1, weight: 1 });
	const shared = pack.sounds!.get("place.stone")![0];
	assert.deepEqual(shared, { bytes, volume: 0.5, pitch: 1.25, weight: 3 });
	assert.equal(shared.bytes, variants[0].bytes);
	assert.ok(pack.requested?.includes("sound:dig.stone"));
});

test("the sound byte budget keeps accepted files and continues importing the pack", async () => {
	const bytes = new Uint8Array(MAX_FSB_BYTES);
	bytes.set(pcm16Fsb([Int16Array.of(100)]));
	const sounds = Array.from({ length: 7 }, (_, i) => `sounds/large-${i}`);
	const entries = [...testEntries, ...[
		["sounds/sound_definitions.json", JSON.stringify({ sound_definitions: {
			"dig.stone": { sounds }, "place.stone": { sounds: [sounds[0]] },
		} })],
		...sounds.map(name => [name + ".fsb", bytes]),
	].map(([path, data]) => ["sample/resource_pack/" + path, data])];
	const pack = await load(await file(entries), ["stone"]);
	assert.ok(pack.tiles.has("stone"));
	assert.equal(pack.sounds?.get("dig.stone")?.length, 6);
	assert.equal(pack.sounds?.get("place.stone")?.[0].bytes, pack.sounds?.get("dig.stone")?.[0].bytes);
});

function tga(width: number, height: number, top: boolean, body: number[], type = 2): Buffer {
	const header = Buffer.alloc(18);
	header[2] = type;
	header.writeUInt16LE(width, 12);
	header.writeUInt16LE(height, 14);
	header[16] = 32;
	header[17] = top ? 0x28 : 0x08;
	return Buffer.concat([header, Buffer.from(body)]);
}

const pixel = (tile: Uint8Array, x: number, y: number) => Array.from(tile.subarray((y * 16 + x) * 4, (y * 16 + x) * 4 + 4));

test("TGA pixels decode in atlas order with both vertical origins and RLE packet types", async () => {
	const top = [3, 2, 1, 255, 3, 2, 1, 255], bottom = [9, 8, 7, 0, 6, 5, 4, 255];
	for (const image of [
		tga(2, 2, false, [...bottom, ...top]),
		tga(2, 2, true, [...top, ...bottom]),
		tga(2, 2, true, [0x81, ...top.slice(0, 4), 1, ...bottom], 10),
		tga(2, 2, false, [1, ...bottom, 0x81, ...top.slice(0, 4)], 10),
	]) {
		const { tiles } = await load(await file(versioned([["textures/blocks/leaves_oak.tga", image]])), ["oak_leaves"]);
		const leaves = tiles.get("oak_leaves")!;
		assert.deepEqual(pixel(leaves, 15, 0), [1, 2, 3, 255]);
		assert.deepEqual(pixel(leaves, 7, 8), [7, 8, 9, 0]);
		assert.deepEqual(pixel(leaves, 8, 15), [4, 5, 6, 255]);
	}
	const strip = tga(1, 2, true, [3, 2, 1, 255, 6, 5, 4, 255]);
	const { tiles } = await load(await file(versioned([["textures/items/apple.tga", strip]])), ["apple"], 0);
	assert.deepEqual(pixel(tiles.get("apple")!, 15, 15), [1, 2, 3, 255]);
});

test("unsupported or malformed TGAs are skipped and a matching PNG takes priority", async () => {
	const image = tga(1, 1, true, [1, 2, 3, 255]);
	for (const [offset, value] of [[1, 1], [2, 3], [16, 24], [17, 0x38], [17, 0x21], [17, 0x29], [13, 3], [2, 10]]) {
		const bad = Buffer.from(image);
		bad[offset] = value;
		const pack = await load(await file(versioned([
			["textures/blocks/leaves_oak.tga", bad], ["textures/items/apple.png", solidPng(appleRGB)],
		])), ["oak_leaves", "apple"], 1);
		assert.deepEqual([...pack.tiles.keys()], ["apple"]);
	}
	const terrain = { texture_data: { oak_leaves: { textures: "textures/blocks/leaves_oak.tga" } } };
	const pack = await load(await file(versioned([
		["textures/terrain_texture.json", JSON.stringify(terrain)],
		["textures/blocks/leaves_oak.tga", image], ["textures/blocks/leaves_oak.png", solidPng([4, 5, 6])],
	])), ["oak_leaves"]);
	assert.equal(pack.tiles.get("oak_leaves"), tile);
});

test("32-bit TGA pixels without alpha attributes are opaque", async () => {
	for (const image of [tga(1, 1, true, [3, 2, 1, 0]), tga(1, 1, true, [0x80, 3, 2, 1, 0], 10)]) {
		image[17] = 0x20;
		const { tiles } = await load(await file(versioned([["textures/blocks/leaves_oak.tga", image]])), ["oak_leaves"]);
		assert.deepEqual(pixel(tiles.get("oak_leaves")!, 0, 0), [1, 2, 3, 255]);
	}
});

test("grass side keeps its tint mask with either pack soil or missing soil", async () => {
	const entries = [
		["textures/blocks/grass_side.tga", tga(2, 2, true, [200, 200, 200, 255, 20, 20, 20, 0, 200, 200, 200, 255, 20, 20, 20, 0])],
		["textures/blocks/dirt.png", solidPng([1, 2, 3])],
		["textures/items/apple.png", solidPng(appleRGB)],
	];
	const soil = new Uint8Array(1024);
	for (let i = 0; i < soil.length; i += 4) soil.set([1, 2, 3, 255], i);
	const pack = await importTexturePack(await file(versioned(entries)), blocksOnly(["grass_block_side"]), undefined, async () => soil);
	assert.deepEqual([...pack.tiles.keys()], ["grass_block_side"]);
	const side = pack.tiles.get("grass_block_side")!;
	assert.deepEqual(pixel(side, 0, 0), [0, 0, 0, 200]);
	assert.deepEqual(pixel(side, 15, 0), [1, 2, 3, 0]);
	const icon = textureIconPixels("grass_block_side", side, { grass: [64, 128, 192], leaves: [0, 0, 0] });
	assert.deepEqual(Array.from(icon.subarray(0, 4)), [50, 100, 151, 255]);
	assert.deepEqual(Array.from(icon.subarray(60, 64)), [1, 2, 3, 255]);
	assert.deepEqual(pixel(soil, 0, 0), [1, 2, 3, 255]);
	const withoutGrass = await load(await file(versioned(entries.slice(1))), ["grass_block_side", "apple"], 1);
	assert.deepEqual([...withoutGrass.tiles.keys()], ["apple"]);
	const names = ["grass_block_side", "dirt", "apple"];
	const withoutDirt = await load(await file(versioned([entries[0], entries[2]])), names, 2);
	const fallback = withoutDirt.tiles.get("grass_block_side")!;
	assert.deepEqual(pixel(fallback, 0, 0), [0, 0, 0, 200]);
	assert.deepEqual(pixel(fallback, 8, 0), [248, 0, 248, 0]);
	assert.deepEqual(pixel(fallback, 8, 8), [0, 0, 0, 0]);
	assert.equal(withoutDirt.tiles.has("dirt"), false);
	assert.equal(packMissingNotice(withoutDirt, names), packMissingNotice(withoutDirt, ["dirt", "apple"]));
	assert.notEqual(packMissingNotice(withoutDirt, names), packMissingNotice(withoutDirt, ["grass_block_side", "apple"]));
});

test("water decodes each square frame up to 32 and uses fixed alpha", async () => {
	const names = ["water", "water_flow", "stone"];
	const reads: number[][] = [];
	const pack = await importTexturePack(await file(versioned([
		["textures/blocks/water_still_grey.png", solidPng([1, 2, 3], { width: 16, height: 48 })],
		["textures/blocks/water_flow_grey.png", solidPng([1, 2, 3], { width: 32, height: 32 * 33 })],
		["textures/blocks/stone.png", solidPng([1, 2, 3], { width: 2, height: 4 })],
	])), blocksOnly(names), undefined, async (_, width, frame) => {
		reads.push([width, frame]);
		return Uint8Array.from({ length: 1024 }, (_, i) => i % 4 === 3 ? 240 : 100 + frame);
	});
	assert.deepEqual(reads, [[16, 0], [16, 1], [16, 2], ...Array.from({ length: 32 }, (_, i) => [32, i]), [2, 0]]);
	for (const [name, alpha, count] of [["water", 156, 3], ["water_flow", 166, 32]] as const) {
		const frames = pack.waterFrames.get(name)!;
		assert.equal(frames.length, count);
		assert.equal(frames[0], pack.tiles.get(name));
		for (const [i, frame] of frames.entries()) {
			assert.deepEqual(pixel(frame, 15, 15), [100 + i, 100 + i, 100 + i, alpha]);
			assert.ok(frame.every((value, at) => at % 4 !== 3 || value === alpha));
		}
	}
	assert.equal(pack.tiles.get("stone")![3], 240);
});

test("stored selection requires a valid version, registry pixels, water frames and validated installed art maps", () => {
	const tiles = new Map([["stone", tile], ["water", tile]]);
	const waterFrames = new Map([["water", [tile, tile.slice()]]]);
	const art = new Map([["environment/sun", new Uint8Array(32 ** 2 * 4)], ["ui/heart_half", new Uint8Array(9 ** 2 * 4)]]);
	const pack = { version: "1.2.3.4-preview", tiles, waterFrames, art, entities: new Map(), effects: new Map() };
	const names = ["stone", "water", "water_flow"];
	assert.equal(installedPack({ pack: { name: "old.zip", tiles }, active: true }, names), undefined);
	for (const bad of [
		undefined, { ...pack, version: "bad" }, { ...pack, version: "1.2.3-preview.4" },
		{ version: "1.2.3", tiles }, { ...pack, tiles: new Map(), waterFrames: new Map() },
		{ version: pack.version, tiles, waterFrames }, { ...pack, art: {} },
		{ version: pack.version, tiles, waterFrames, art },
		{ ...pack, entities: new Map([["unknown", {}]]) },
		{ ...pack, effects: new Map([["fire", []]]) },
		{ ...pack, effects: new Map([["smoke", [new Uint8Array(1)]]]) },
		...[null, "tile:stone", [42], ["tile:"], ["stone"], ["tile:stone", "tile:stone"], Array(1)]
			.map(requested => ({ ...pack, requested })),
		{ ...pack, art: new Map([["ui/unknown", new Uint8Array(9 ** 2 * 4)]]) },
		{ ...pack, art: new Map([["environment/sun", tile]]) },
		{ ...pack, art: new Map([["ui/heart_half", new Uint16Array(9 ** 2 * 4)]]) },
		{ ...pack, tiles: new Map([["stone", new Uint8Array(1)]]) },
		...[
			new Map(), new Map([["water", []]]), new Map([["water", [tile.slice()]]]),
			new Map([["water", [tile, new Uint8Array(1)]]]), new Map([["water", Array(33).fill(tile)]]),
			new Map([["water_flow", [tile]]]), new Map([["stone", [tile]]]),
		].map(waterFrames => ({ ...pack, waterFrames })),
	]) assert.equal(installedPack({ pack: bad }, names), undefined);
	assert.equal(installedPack({ pack }, ["apple"]), undefined);
	assert.ok(installedPack({ pack: { ...pack, art: new Map() } }, names));
	assert.deepEqual(installedPack(structuredClone({ pack }), names), pack);
	const withHistory = { ...pack, requested: ["tile:stone", "tile:water", "tile:previous_name"] };
	assert.deepEqual(installedPack(structuredClone({ pack: withHistory }), names), withHistory);
});

test("native-size environment and HUD art, black celestial backgrounds and crack alpha", async () => {
	const entries = [...testEntries, ...fixtureArtEntries().map(([path, png]) => ["sample/" + path, png])];
	const { art } = await importTexturePack(await file(entries), blocksOnly(["stone"]), undefined, async () => tile, decodeFixtureArt);
	assert.deepEqual([...art.keys()], [...packArtDimensions.keys()]);
	const rgba = (path: string, x: number, y: number) => {
		const offset = (y * packArtDimensions.get(path)![0] + x) * 4;
		return Array.from(art.get(path)!.subarray(offset, offset + 4));
	};
	const sun = "environment/sun", moon = "environment/moon_phases";
	assert.deepEqual(rgba(sun, 0, 0), [0, 0, 0, 0]);
	assert.deepEqual(rgba(sun, 11, 11), [...fixtureArtRGB(sun, false), 255]);
	for (const [phase, cell] of moonSheetOrder.entries()) {
		const x = cell % 4 * 32, y = Math.floor(cell / 4) * 32;
		assert.deepEqual(rgba(moon, x, y), [0, 0, 0, 0]);
		const lit = [...fixtureArtRGB(moon, false, [0, 7, 6, 5, 4, 3, 2, 1][phase]), 255];
		assert.deepEqual(rgba(moon, x + 12, y + 16), phase === 0 || phase > 4 ? lit : [0, 0, 0, 0]);
		assert.deepEqual(rgba(moon, x + 19, y + 16), phase < 4 ? lit : [0, 0, 0, 0]);
	}
	for (const [stage, path] of crackPaths.entries()) {
		assert.deepEqual(rgba(path, 0, 0), [0, 0, 0, 0]);
		assert.equal(art.get(path)!.filter((value, i) => i % 4 === 3 && value === 255).length,
			8 * (1 + stage));
	}
});

test("armor uses native PNG and TGA skin layers, and missing sheets emit no armor vertices", async () => {
	const sheets = fixtureArtEntries().filter(([path]) => path.includes("/models/armor/"));
	const entity = fixtureEntityEntries().filter(([path]) => /fixture_player|entity\/player\.entity/.test(path));
	const loadPack = async (images: typeof testEntries) => {
		const progress: [number, number][] = [];
		const entries = [...testEntries, ...[...entity, ...images].map(([path, data]) => ["sample/" + path, data])];
		const pack = await importTexturePack(await file(entries), blocksOnly(["stone"]),
			(done, total) => progress.push([done, total]), async () => tile, decodeFixtureArt);
		assert.deepEqual(progress.at(-1), [progress[0][1], progress[0][1]]);
		return { pack, total: progress[0][1] };
	};
	const { pack, total } = await loadPack(sheets);
	const { pack: partial, total: partialTotal } = await loadPack(sheets.filter(([path]) => !path.endsWith("leather_1.tga")));
	assert.equal(total - partialTotal, 1);
	assert.deepEqual([...pack.art.keys()], armorSkins);
	assert.deepEqual([...pack.tiles.keys()], ["stone"]);
	const skin = "models/armor/leather_1";
	const model = prepareEntityModels(pack.entities, pack.art);
	const layer = model.armorLayers.get(skin)!;
	assert.deepEqual([model.skins[layer].width, model.skins[layer].height], [64, 32]);
	assert.deepEqual([...pack.art.get(skin)!.subarray(0, 8)], [0, 0, 0, 0, 204, 204, 204, 255]);
	assert.deepEqual([...model.skins[layer].pixels.subarray(0, 8)], [0, 0, 0, 0, 111, 72, 34, 255]);
	const player: RenderPlayer = {
		id: 1, name: "Player", position: [0, 0, 0], moving: false, yaw: 0, pitch: 0,
		light: [15, 0], skin: { kind: "steve", model: "classic" }, armor: [skin],
	};
	const drawArmor = (models: typeof model) => {
		const armor: number[] = [];
		mobVertices(models, [player], [0, 0, 0], 0, undefined, undefined, armor);
		return armor;
	};
	const vertices = drawArmor(model);
	assert.equal(vertices.length, 36 * 9);
	assert.ok(vertices.filter((_, i) => i % 9 === 6).every(value => value === layer));
	assert.deepEqual(drawArmor(prepareEntityModels(partial.entities, partial.art)), []);
	assert.deepEqual(drawArmor(prepareEntityModels()), []);
});

test("missing, malformed, wrong-size and undecodable art fall back independently", async () => {
	const artEntries = fixtureArtEntries().map(([path, png]) => ["sample/" + path, png]);
	const moon = "environment/moon_phases", sun = "environment/sun";
	const entries = [...testEntries, ...artEntries.filter(([path]) => !path.endsWith(moon + ".png")).map(([path, png]) => [
		path, path.endsWith(sun + ".png") ? "bad PNG" : path.endsWith("ui/heart.png") ? solidPng([0, 0, 0]) : png,
	])];
	const { art, tiles } = await importTexturePack(await file(entries), { names: ["stone", "apple"], spriteStart: 1 }, undefined, async () => tile,
		async (bytes, width, height) => {
			if (width === 256) throw new Error("image decoder rejected this file");
			return decodeFixtureArt(bytes, width, height);
		});
	assert.deepEqual([...tiles.keys()], ["stone", "apple"]);
	assert.deepEqual([...art.keys()], [...packArtDimensions.keys()].filter(path =>
		![sun, moon, "ui/heart", "environment/clouds", "gui/icons"].includes(path)));
});

test("generated browser fixture covers every registry name through the importer", async () => {
	const { instance } = await WebAssembly.instantiate(await readFile(new URL("../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const layout = gameTextureLayout(core);
	const chest = core.itemRegistry().find(item => item.name === "chest");
	assert.ok(chest);
	assert.ok(chest.block !== null);
	assert.equal(core.blockRegistry()[chest.block].name, "chest");
	assert.equal(chest.texture, null);
	for (const name of ["chest_top", "chest_side", "chest_front"]) assert.ok(layout.names.slice(0, layout.spriteStart).includes(name));
	assert.ok(layout.names.slice(layout.spriteStart).includes("string"));
	assert.ok(layout.names.slice(layout.spriteStart).includes("ink_sac"));
	const names = new Set(layout.names);
	const mineralNames = ["diamond_ore", "gold_ingot", "diamond",
		...["pickaxe", "axe", "shovel", "hoe"].flatMap(tool => [`golden_${tool}`, `diamond_${tool}`])];
	assert.ok(layout.names.slice(0, layout.spriteStart).includes("diamond_ore"));
	for (const name of mineralNames.slice(1)) assert.ok(layout.names.slice(layout.spriteStart).includes(name), name);
	const colors = { ...Object.fromEntries(mineralNames.map((name, index) => [name, [20 + index * 10, 80, 120]])),
		ink_sac: [43, 37, 56] };
	const zip = new File([await fixturePack({ colors })], "fixture.zip");
	const decode = async (_: Uint8Array, width: number) => {
		assert.ok(width === 16 || width === 32);
		return tile;
	};
	const pack = await importTexturePack(zip, layout, undefined, decode, decodeFixtureArt);
	assert.deepEqual(new Set(pack.tiles.keys()), names);
	assert.deepEqual([...pack.sounds!.keys()], packSoundEvents);
	for (const event of ["ambient", "hurt", "death"]) assert.ok(pack.sounds?.has(`mob.squid.${event}`));
	const minerals = await importTexturePack(zip, { names: mineralNames, spriteStart: 1 }, undefined,
		(bytes, width) => decodeFixtureArt(bytes, width, width), decodeFixtureArt);
	for (const name of mineralNames) {
		const center = (7 * 16 + 7) * 4;
		assert.deepEqual(minerals.tiles.get(name)?.slice(center, center + 4), Uint8Array.of(...colors[name], 255), name);
	}
	const ink = await importTexturePack(zip, { names: ["ink_sac"], spriteStart: 0 }, undefined,
		(bytes, width) => decodeFixtureArt(bytes, width, width), decodeFixtureArt);
	const inkCenter = (7 * 16 + 7) * 4;
	assert.deepEqual(ink.tiles.get("ink_sac")?.slice(inkCenter, inkCenter + 4), Uint8Array.of(43, 37, 56, 255));
	assert.equal(pack.waterFrames.get("water")?.length, 3);
	assert.equal(pack.waterFrames.get("water_flow")?.length, 3);
	assert.equal(pack.art.size, packArtDimensions.size);
	assert.equal(pack.entities.size, entityAssetKeys.length);
	assert.ok(pack.sounds?.has("mob.villager.yes"));
	assert.ok(pack.entities.has("spider"));
	const squid = pack.entities.get("squid")!;
	assert.deepEqual([squid.texture.width, squid.texture.height, squid.uvWidth, squid.uvHeight], [64, 32, 64, 32]);
	assert.equal(squid.bones.filter(bone => bone.parent === "body").length, 8);
	assert.ok(pack.requested?.includes("entity:squid"));
	const bat = pack.entities.get("bat")!;
	assert.deepEqual([bat.texture.width, bat.texture.height, bat.uvWidth, bat.uvHeight], [32, 32, 32, 32]);
	const plates = bat.bones.filter(bone => bone.cubes?.some(cube => cube.size[2] === 0));
	assert.deepEqual(plates.map(bone => bone.name), ["rightEar", "leftEar", "feet", "rightWing", "rightWingTip", "leftWing", "leftWingTip"]);
	assert.ok(pack.requested?.includes("entity:bat"));
	for (const event of ["idle", "hurt", "death"]) assert.ok(pack.sounds?.has(`mob.bat.${event}`));
	const slim = pack.entities.get("player/slim")!;
	assert.deepEqual([slim.texture.width, slim.texture.height, slim.uvWidth, slim.uvHeight], [64, 64, 64, 64]);
	assert.deepEqual(slim.bones.find(bone => bone.name === "rightArm")?.cubes?.[0].size, [3, 12, 4]);
	const alexChest = (23 * 64 + 22) * 4;
	assert.deepEqual(slim.texture.pixels.slice(alexChest, alexChest + 4), Uint8Array.of(237, 127, 44, 255));
	assert.ok(pack.requested?.includes("entity:player/slim"));
	assert.deepEqual([...pack.effects].map(([name, frames]) => [name, frames.length]), [
		["fire", 3], ["explosion", 3], ["smoke", 3], ["waterSplash", 4], ["rainSplash", 4],
		["flame", 1], ["crit", 3], ["lavaSpark", 1], ["deathPuff", 3], ["bubble", 1], ["heart", 1],
	]);
	assert.deepEqual(missingEntityArt(pack), []);
	assert.equal(packMissingNotice(pack, layout.names), "");
	assert.deepEqual(installedPack(structuredClone({ pack }), layout.names), pack);

	const previousLayout = { ...layout, names: layout.names.filter(name => name !== "string") };
	const previousPack = await importTexturePack(zip, previousLayout, undefined, decode, decodeFixtureArt);
	assert.equal(packMissingNotice(previousPack, previousLayout.names), "");
	const installed = installedPack(structuredClone({ pack: previousPack }), layout.names)!;
	assert.equal(packMissingNotice(installed, layout.names), "ゲームの更新で新しい素材が 1 件増えました。同じ ZIP を入れ直すと使えます");
	const { requested, ...legacyPack } = previousPack;
	assert.equal(packMissingNotice(installedPack({ pack: legacyPack }, layout.names)!, layout.names),
		"取り込んだあとに増えた素材が 1 件あるかもしれません。同じ ZIP を入れ直すと使えます");
	assert.equal(packMissingNotice(legacyPack, previousLayout.names), "");

	const { sounds: _sounds, ...visualPack } = legacyPack;
	const beforeAudio = { ...visualPack, requested: requested!.filter(key => !key.startsWith("sound:")) };
	const old = installedPack(structuredClone({ pack: beforeAudio }), previousLayout.names);
	assert.deepEqual(old, beforeAudio);
	assert.equal(old?.sounds, undefined);
	assert.equal(packMissingNotice(old!, previousLayout.names),
		`ゲームの更新で新しい素材が ${packSoundEvents.length} 件増えました。同じ ZIP を入れ直すと使えます`);
});

test("the layout sends new sprite names and block faces to their respective atlases", async () => {
	const terrain = { future_face: { textures: "textures/blocks/face" }, future_sprite: { textures: "textures/blocks/wrong" } };
	const items = { future_face: { textures: "textures/items/wrong" }, future_sprite: { textures: "textures/items/sprite" } };
	const fileEntries = [...packEntries({ terrain, items }),
		["resource_pack/textures/blocks/face.png", solidPng([0, 0, 0], { width: 2, height: 2 })],
		["resource_pack/textures/items/sprite.png", solidPng([0, 0, 0], { width: 3, height: 3 })],
	];
	const layout = { names: ["future_face", "future_sprite"], spriteStart: 1 };
	const pack = await importTexturePack(await file(fileEntries), layout, undefined, async (_, width) =>
		new Uint8Array(1024).fill(width));
	assert.deepEqual([...pack.tiles.keys()], layout.names);
	assert.equal(pack.tiles.get("future_face")?.[0], 2);
	assert.equal(pack.tiles.get("future_sprite")?.[0], 3);
});

test("an archive needs at least one resolved block or item image", async () => {
	const layout = { names: ["stone", "grass_block_side", "apple"], spriteStart: 2 };
	const message = "ブロックとアイテムの画像が入っていません。手順 1 のページで、名前が -full.zip で終わるファイルをダウンロードして、もう一度開いてください。";
	const renamed = packEntries({
		terrain: { stone: { textures: "textures/blocks/renamed_stone" } },
		items: { apple: { textures: "textures/items/renamed_apple" } },
	});
	await assert.rejects(importTexturePack(await file(packEntries(), "sample-min.zip"), layout), { message });
	const artOnly = await file([...renamed, fixtureArtEntries()[0]], "bedrock-samples-v1.26.60.5-full.zip");
	await assert.rejects(importTexturePack(artOnly, layout, undefined, async () => tile, decodeFixtureArt), { message });
});

test("renderer prepares shared markers and skips unavailable art, including with no installed pack", async () => {
	const names = ["stone", "grass_block_side", "water", "apple"];
	const { tiles, water, cracks, sun, moon, clouds } = preparePackTextures(names);
	assert.equal(tiles.length, names.length);
	assert.ok(tiles.every(pixels => pixels === missingTile));
	assert.ok(water.length === 64 && water.every(pixels => pixels === missingTile));
	assert.deepEqual(pixel(missingTile, 0, 0), [0, 0, 0, 255]);
	assert.deepEqual(pixel(missingTile, 8, 0), [248, 0, 248, 255]);
	assert.deepEqual(pixel(missingTile, 0, 8), [248, 0, 248, 255]);
	assert.deepEqual(pixel(missingTile, 8, 8), [0, 0, 0, 255]);
	for (const name of names) assert.deepEqual([...textureIconPixels(name, missingTile)], [...missingTile]);
	assert.deepEqual(cracks, Array(10).fill(undefined));
	assert.deepEqual([sun, moon, clouds], [undefined, undefined, undefined]);

	const stage = crackPaths[4], sunPath = "environment/sun";
	const entries = [...testEntries, ...fixtureArtEntries().filter(([path]) => [stage, sunPath].some(name => path.endsWith(name + ".png")))
		.map(([path, png]) => ["sample/" + path, png])].filter(([path]) => !path.endsWith("items/apple.png"));
	const pack = await importTexturePack(await file(entries), { names, spriteStart: 3 }, undefined, async () => tile, decodeFixtureArt);
	const partial = preparePackTextures(names, pack);
	assert.deepEqual(partial.tiles, [tile, pack.tiles.get("grass_block_side"), missingTile, missingTile]);
	assert.deepEqual(pixel(partial.tiles[1], 8, 0), [248, 0, 248, 0]);
	assert.equal(partial.cracks[4], pack.art.get(stage));
	assert.equal(partial.cracks.filter(Boolean).length, 1);
	assert.equal(partial.sun, pack.art.get(sunPath));
	assert.deepEqual([partial.moon, partial.clouds], [undefined, undefined]);
	const missingArt = packArtDimensions.size - pack.art.size;
	const missing = `この版のパックに無い素材が ${37 + missingArt + packSoundEvents.length} 件あります`;
	assert.equal(packMissingNotice(pack, names), missing);
	assert.equal(packMissingNotice(pack, [...names, "string", "bed_head_top", "string"]),
		`${missing}。ゲームの更新で新しい素材が 2 件増えました。同じ ZIP を入れ直すと使えます`);
});

test("missing or unsupported entity definitions and particle UVs are counted once per target", async () => {
	const { instance } = await WebAssembly.instantiate(await readFile(new URL("../wasm/client.wasm", import.meta.url)), {});
	const layout = gameTextureLayout(new ClientCore(instance));
	const pack = await importTexturePack(new File([await fixturePack({ omit: [
		"resource_pack/textures/entity/fixture_cow.png",
		"resource_pack/models/entity/fixture_sheep.geo.json",
		"resource_pack/entity/spider.entity.json",
		"resource_pack/entity/squid.entity.json",
		"resource_pack/entity/bat.entity.json",
		"resource_pack/textures/entity/alex.png",
		"resource_pack/particles/basic_smoke.json",
		"resource_pack/textures/blocks/fire_0.png",
	] })], "fixture.zip"), layout, undefined, async () => tile, decodeFixtureArt);
	assert.ok(!pack.entities.has("cow") && !pack.entities.has("sheep"));
	assert.ok(pack.entities.has("sheep/sheared") && pack.entities.has("player"));
	assert.ok(pack.effects.has("explosion"));
	assert.deepEqual(missingEntityArt(pack), ["cow", "sheep", "spider", "squid", "bat", "player", "fire", "explosion"]);
	assert.equal(packMissingNotice(pack, layout.names), "この版のパックに無い素材が 8 件あります");
	const previousKeys = pack.requested!.filter(key => !["entity:spider", "entity:squid", "entity:bat", "entity:player/slim", "effect:smoke"].includes(key));
	const previous = installedPack(structuredClone({ pack: { ...pack, requested: previousKeys } }), layout.names)!;
	assert.ok(missingEntityArt(previous).includes("squid"));
	assert.ok(missingEntityArt(previous).includes("bat"));
	assert.equal(packMissingNotice(previous, layout.names),
		"この版のパックに無い素材が 3 件あります。ゲームの更新で新しい素材が 5 件増えました。同じ ZIP を入れ直すと使えます");

	const entries = fixtureEntityEntries().filter(([path]) => /fixture_cow|entity\/cow\.entity/.test(path));
	const changed = entries.map(([path, data]) => path.endsWith(".geo.json")
		? [path, String(data).replace('"uv":[0,0]', '"uv":"unsupported"')] : [path, data]);
	const corrupt = await importTexturePack(await file([...testEntries, ...changed.map(([path, data]) =>
		["sample/" + path, data])]), blocksOnly(["stone"]), undefined, async () => tile, decodeFixtureArt);
	assert.equal(corrupt.entities.size, 0);
	assert.ok(corrupt.tiles.has("stone"));
	for (const [size, missing] of [[[0, 2, 2], true], [[2, 2, 0], false]] as const) {
		const geometry = entries.map(([path, data]) => {
			if (!path.endsWith(".geo.json")) return ["sample/" + path, data];
			const model = JSON.parse(String(data));
			model["minecraft:geometry"][0].bones = [{ name: "body", cubes: [{ origin: [0, 0, 0], size,
				uv: { north: { uv: [0, 0], uv_size: [2, 2] } } }] }];
			return ["sample/" + path, JSON.stringify(model)];
		});
		const partial = await importTexturePack(await file([...testEntries, ...geometry]), blocksOnly(["stone"]), undefined, async () => tile, decodeFixtureArt);
		assert.equal(missingEntityArt(partial).includes("cow"), missing);
	}

	const stored = structuredClone(pack);
	stored.entities.get("pig")!.bones[1].parent = "absent";
	assert.equal(installedPack({ pack: stored }, layout.names), undefined);
});

test("particle frames use their declared texture, UV origin, dimensions and negative step", async () => {
	const { instance } = await WebAssembly.instantiate(await readFile(new URL("../wasm/client.wasm", import.meta.url)), {});
	const layout = gameTextureLayout(new ClientCore(instance));
	const pack = await importTexturePack(new File([await fixturePack()], "fixture.zip"), layout,
		undefined, async () => tile, decodeFixtureArt);
	const flashes = pack.effects.get("explosion")!, smoke = pack.effects.get("smoke")!;
	const readPixel = (frame: Uint8Array, x: number, y: number) => Array.from(frame.slice((y * 16 + x) * 4, (y * 16 + x) * 4 + 4));
	assert.deepEqual(readPixel(flashes[2], 4, 2), [251, 212, 96, 255]);
	assert.deepEqual(readPixel(smoke[0], 4, 2), [125, 125, 125, 255]);
	assert.deepEqual(readPixel(smoke[1], 4, 2), [208, 208, 208, 255]);
	assert.deepEqual(readPixel(smoke[2], 4, 2), [167, 167, 167, 255]);
	assert.equal(readPixel(smoke[0], 0, 0)[3], 0);
	assert.deepEqual(readPixel(pack.effects.get("heart")![0], 4, 2), [218, 46, 86, 255]);
});

test("splash UV expressions select four distinct cells and reject unsupported expressions", async () => {
	const entries = fixtureEffects().map(([path, data]) => [
		"sample/" + path,
		path.endsWith("rain_splash.json") ? String(data).replace("Math.Round", "Math.Floor") : data,
	]);
	const pack = await importTexturePack(await file([...testEntries, ...entries]), blocksOnly(["stone"]), undefined,
		async () => tile, decodeFixtureArt);
	const frames = pack.effects.get("waterSplash")!;
	assert.equal(frames.length, 4);
	assert.deepEqual(frames.map(frame => frame[(4 * 16 + 4) * 4]), [85, 120, 155, 190]);
	assert.ok(!pack.effects.has("rainSplash"));
	assert.ok(missingEntityArt(pack).includes("rainSplash"));
});

test("baby villager art uses the baby geometry and matching clothing dimensions", async () => {
	const entries = fixtureEntityEntries().filter(([path]) => path.includes("villager")).map(([path, data]) => [
		"sample/" + path,
		path.endsWith("biome_snow_baby.png") ? solidPng([42, 53, 64], { width: 64, height: 64 }) : data,
	]);
	const pack = await importTexturePack(await file([...testEntries, ...entries]), blocksOnly(["stone"]), undefined,
		async () => tile, decodeFixtureArt);
	const baby = pack.entities.get("villager/baby")!;
	assert.deepEqual([baby.texture.width, baby.texture.height, baby.uvWidth, baby.uvHeight], [32, 32, 32, 32]);
	assert.deepEqual(baby.bones.find(bone => bone.name === "head")?.cubes?.[0].size, [6, 6, 6]);
	for (const key of babyVillagerBiomeAssets) {
		const clothing = pack.entities.get(key);
		if (key === "villager/baby/biome_snow") {
			assert.equal(clothing, undefined);
		} else {
			assert.equal(clothing?.bones, baby.bones, key);
			assert.deepEqual([clothing.texture.width, clothing.texture.height], [32, 32], key);
		}
	}
	assert.ok(missingEntityArt(pack).includes("villager/baby"));
});

test("lamb art reads the sheep baby geometry and texture, and its absence is reported", async () => {
	const entries = fixtureEntityEntries().filter(([path]) => path.includes("sheep") || path.includes("sheared"))
		.map(([path, data]) => ["sample/" + path, data] as const);
	const pack = await importTexturePack(await file([...testEntries, ...entries]), blocksOnly(["stone"]), undefined,
		async () => tile, decodeFixtureArt);
	const lamb = pack.entities.get("sheep/baby")!;
	assert.deepEqual([lamb.texture.width, lamb.texture.height, lamb.uvWidth, lamb.uvHeight], [32, 32, 32, 32]);
	assert.deepEqual(lamb.bones.find(bone => bone.name === "head")?.cubes?.[0].size, [5, 5, 5]);
	assert.ok(!missingEntityArt(pack).includes("sheep") && !missingEntityArt(pack).includes("sheep/baby"));
	const old = await importTexturePack(await file([...testEntries, ...entries.filter(([path]) => !path.includes("baby"))]),
		blocksOnly(["stone"]), undefined, async () => tile, decodeFixtureArt);
	assert.ok(old.entities.has("sheep") && !old.entities.has("sheep/baby"));
	assert.ok(missingEntityArt(old).includes("sheep/baby"));
});

test("installed packs from before the new effects and baby villagers report the additional assets", async () => {
	const { instance } = await WebAssembly.instantiate(await readFile(new URL("../wasm/client.wasm", import.meta.url)), {});
	const layout = gameTextureLayout(new ClientCore(instance));
	const pack = await importTexturePack(new File([await fixturePack()], "fixture.zip"), layout,
		undefined, async () => tile, decodeFixtureArt);
	const legacyEffects = new Set(["fire", "explosion", "smoke"]);
	const babyKeys = new Set<string>(babyVillagerAssets);
	const old = {
		...pack,
		entities: new Map([...pack.entities].filter(([name]) => !babyKeys.has(name))),
		effects: new Map([...pack.effects].filter(([name]) => legacyEffects.has(name))),
		requested: pack.requested!.filter(key => (!key.startsWith("effect:") || legacyEffects.has(key.slice(7)))
			&& (!key.startsWith("entity:") || !babyKeys.has(key.slice(7))) && key !== "sound:mob.villager.yes"),
		sounds: new Map([...pack.sounds!].filter(([event]) => event !== "mob.villager.yes")),
	};
	const installed = installedPack(structuredClone({ pack: old }), layout.names)!;
	assert.deepEqual(installed, old);
	assert.deepEqual(missingEntityArt(installed), ["villager/baby", "waterSplash", "rainSplash", "flame", "crit", "lavaSpark", "deathPuff", "bubble", "heart"]);
	assert.equal(packMissingNotice(installed, layout.names), "ゲームの更新で新しい素材が 10 件増えました。同じ ZIP を入れ直すと使えます");
});

test("reselecting a pack adds variant and fish assets from their definitions", async () => {
	const { instance } = await WebAssembly.instantiate(await readFile(new URL("../wasm/client.wasm", import.meta.url)), {});
	const layout = gameTextureLayout(new ClientCore(instance));
	const names = [...Object.keys(variantMobBases) as (keyof typeof variantMobBases)[], ...fishNames];
	const zip = new File([await fixturePack()], "fixture.zip");
	const fresh = await importTexturePack(zip, layout, undefined, async () => tile, decodeFixtureArt);
	const old = installedPack(structuredClone({ pack: {
		...fresh,
		entities: new Map([...fresh.entities].filter(([name]) => !names.some(variant => variant === name))),
		requested: fresh.requested!.filter(key => !names.some(name => key === `entity:${name}`)),
	} }), layout.names)!;
	assert.deepEqual(missingEntityArt(old), names);
	assert.equal(packMissingNotice(old, layout.names), "ゲームの更新で新しい素材が 10 件増えました。同じ ZIP を入れ直すと使えます");
	for (const name of names) {
		const asset = fresh.entities.get(name)!;
		assert.ok(asset.bones.some(bone => bone.cubes?.length), name);
		assert.ok(fresh.requested?.includes(`entity:${name}`), name);
		const expected = [...fixtureMobColors[name], 255];
		assert.ok(asset.texture.pixels.some((_, offset, pixels) => offset % 4 === 0 &&
			expected.every((value, channel) => pixels[offset + channel] === value)), name);
	}
	assert.deepEqual(fresh.entities.get("salmon")?.bones[0].cubes?.[0].size, [6, 5, 9]);
	assert.deepEqual(fresh.entities.get("pufferfish")?.bones[0].cubes?.[0].size, [8, 8, 8]);
	for (const event of ["mob.fish.flop", "mob.fish.hurt", "mob.pufferfish.hurt", "mob.pufferfish.death"]) {
		assert.equal(fresh.sounds?.get(event)?.length, 2, event);
	}
	assert.deepEqual(missingEntityArt(fresh), []);
});

test("the fishing rod resolves the uncast atlas variant and the bobber resolves its model and skin", async () => {
	const { instance } = await WebAssembly.instantiate(await readFile(new URL("../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const rod = core.itemRegistry().find(item => item.name === "fishing_rod");
	assert.equal(rod?.id, 714);
	assert.equal(rod?.texture, "fishing_rod");
	assert.ok(gameTextureLayout(core).names.includes("fishing_rod"));
	const zip = new File([await fixturePack({ colors: { fishing_rod: [122, 79, 54] } })], "fixture.zip");
	const pack = await importTexturePack(zip, { names: ["fishing_rod"], spriteStart: 0 }, undefined,
		(bytes, width) => decodeFixtureArt(bytes, width, width), decodeFixtureArt);
	assert.deepEqual(pixel(pack.tiles.get("fishing_rod")!, 7, 7), [122, 79, 54, 255]);
	const asset = pack.entities.get("fishing_hook")!;
	assert.deepEqual([asset.texture.width, asset.texture.height], [24, 8]);
	assert.deepEqual(asset.bones[0].cubes?.[0].size, [4, 4, 4]);
	const models = prepareEntityModels(pack.entities);
	assert.equal(models.skins[models.bobber.layer], asset.texture);
	assert.ok(pack.requested?.includes("entity:fishing_hook"));
});
