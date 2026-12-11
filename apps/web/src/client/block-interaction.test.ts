import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { ClientCore, FACE_NORMALS, gameTextureLayout, type RayHit } from "./client-core.ts";
import { Generator, ServerCore } from "../shared/server-core.ts";
import { BOW_MAX_DRAW, castRodTexture, fishingHookTexture, fishingItemTextures, bowPullingTextures, bowTexture, missingTile } from "./textures.ts";
import { blockIconPixels, ICON_SIZE } from "./block-icon.ts";
import { blockItemTint, CARRIED_LEAVES_TINT, fixedBlockTint, vineTint } from "./block-tints.ts";
import { blockInteraction, bucketTarget, canFertilize, canStrip, canTill, flowerNames, isSapling, placementState, useEntityTarget, usesFluidSourceRay } from "./placement.ts";
import { hotbarStates, pickBlockItem } from "./hotbar.ts";
import { planTextureArrays, preparePackTextures, terrainShader, textureArrayLayerCount, usesCutoutMips } from "./renderer.ts";
import { packMissingNotice, type TexturePack } from "./texture-pack.ts";
import { decodedFixturePack } from "../../test/texture-pack-fixture.mjs";

const fixture = await decodedFixturePack();
const packTile = (name: string): Uint8Array => {
	const tile = fixture.tiles.get(name);
	assert.ok(tile, name);
	return tile;
};

const core = new ClientCore(new WebAssembly.Instance(new WebAssembly.Module(readFileSync(new URL("../wasm/client.wasm", import.meta.url))), {}));
const registry = core.blockRegistry();
const id = (name: string) => registry.findIndex(b => b.stateName === name || b.name === name);
const slab = id("oak_slab");
const air = id("air");

test("pick block finds the same item for both leaves and places persistent leaves", () => {
	const items = core.itemRegistry();
	const natural = registry[id("oak_leaves")];
	const placed = registry[id("placed_oak_leaves")];
	const leaves = items.find(item => item.name === "oak_leaves");
	assert.ok(leaves);
	assert.equal(pickBlockItem(natural, items), leaves);
	assert.equal(pickBlockItem(placed, items), leaves);
	assert.equal(hotbarStates([{ item: leaves.id }], items)[0], placed.first);
	assert.equal(pickBlockItem(registry[id("stone")], items)?.name, "stone");
	assert.equal(pickBlockItem(registry[slab + 1], items)?.name, "oak_slab");
	assert.equal(pickBlockItem(registry[air], items), undefined);
});

test("white wool is an opaque hand-mined block with a white pack texture", () => {
	const block = registry.find(entry => entry.name === "white_wool");
	assert.ok(block);
	assert.equal(block.texture, "white_wool");
	assert.equal(block.occludes, true);
	assert.equal(block.model, "cube");
	assert.equal(block.digTicks, 16);
	assert.deepEqual(block.faces, Array(6).fill("white_wool"));
	const item = core.itemRegistry().find(entry => entry.name === "white_wool");
	assert.equal(item?.block, block.first);
	assert.equal(item?.texture, null);
	const pixels = packTile("white_wool");
	assert.notDeepEqual(pixels, missingTile);
	assert.equal(pixels.length, 16 * 16 * 4);
	let white = 0;
	for (let i = 0; i < pixels.length; i += 4) {
		assert.equal(pixels[i + 3], 255);
		const r = pixels[i], g = pixels[i + 1], b = pixels[i + 2];
		if (r > 200 && g > 195 && b > 185 && r - b < 40) white++;
	}
	assert.ok(white > 200);
	for (const name of ["raw_mutton", "cooked_mutton"]) {
		const food = core.itemRegistry().find(entry => entry.name === name);
		assert.equal(food?.texture, name);
		assert.equal(food?.block, null);
		const icon = packTile(name);
		assert.ok(icon.some((value, i) => i % 4 === 3 && value === 0), name);
		assert.ok(icon.some((value, i) => i % 4 === 3 && value === 255), name);
	}
});

test("inventory icons use registered faces and distinguish blocks built from the same material", () => {
	const atlas = fixture.tiles;
	const missing = missingTile;
	for (const [name, pixels] of atlas) assert.notDeepEqual(pixels, missing, name);
	const icon = name => blockIconPixels(registry[id(name)], atlas);
	const coverage = name => icon(name).filter((value, i) => i % 4 === 3 && value !== 0).length;
	assert.deepEqual(registry[id("sandstone")].faces, ["sandstone_bottom", "sandstone_top", ...Array(4).fill("sandstone")]);
	assert.deepEqual(registry[id("oak_log")].faces, ["oak_log_top", "oak_log_top", ...Array(4).fill("oak_log")]);
	assert.deepEqual(registry[id("water")].faces, ["water", "water", ...Array(4).fill("water_flow")]);
	assert.ok(coverage("oak_fence") < coverage("oak_slab"));
	assert.ok(coverage("oak_slab") < coverage("oak_stairs"));
	assert.ok(coverage("oak_stairs") < coverage("oak_planks"));
	for (const block of registry.filter(b => b.name !== "air")) {
		const pixels = blockIconPixels(block, atlas);
		assert.equal(pixels.length, ICON_SIZE * ICON_SIZE * 4);
		assert.ok(pixels.some((value, i) => i % 4 === 3 && value > 0), block.stateName);
	}
});
const stone = id("stone");
const hit = (face: number, hitY = 0.25): RayHit => ({ x: 0, y: -2, z: 0, face, hitY, min: [0, 0, 0], max: [1, 1, 1] });
const world = (target = stone, adjacent = air, support = stone) => (x: number, y: number, z: number) => {
	if (x === 0 && y === -2 && z === 0) return target;
	if (y === -3) return support;
	return adjacent;
};

test("decorations select their support face or yaw axis", () => {
	const place = (name: string, face: number, yaw = 0, supported = true) => placementState(
		registry, id(name), hit(face), yaw, world(stone, air, air), undefined,
		(x, y, z, face) => supported && (x === 0 && y === -2 && z === 0 || y === -3 && face === 1),
	);
	assert.deepEqual(place("lantern", 0), { x: 0, y: -3, z: 0, state: 507 });
	assert.deepEqual(place("lantern", 1), { x: 0, y: -1, z: 0, state: 506 });
	assert.deepEqual(place("lantern", 5), { x: 1, y: -2, z: 0, state: 506 });
	assert.equal(place("lantern", 0, 0, false), null);
	assert.equal(place("ladder", 1), null);
	assert.equal(place("ladder", 2, 0, false), null);
	for (const [face, state] of [[2, 512], [3, 513], [4, 514], [5, 515]]) {
		assert.equal(place("ladder", face)?.state, state);
	}
	assert.equal(place("anvil", 1, 90)?.state, 508);
	assert.equal(place("anvil", 1, 0)?.state, 509);
	assert.equal(place("bell", 1, 270)?.state, 510);
	assert.equal(place("bell", 1, 180)?.state, 511);
});

test("workstations face the player and barrels follow the clicked face normal", () => {
	for (const [yaw, facing] of [[0, "north"], [90, "east"], [180, "south"], [270, "west"]] as const) {
		for (const name of ["blast_furnace", "smoker", "grindstone", "stonecutter", "loom", "lectern"]) {
			const lit = name === "blast_furnace" || name === "smoker";
			const suffix = lit ? ",lit=false" : "";
			const placed = placementState(registry, id(name) + Number(lit), hit(5), yaw - 360, world());
			assert.equal(placed?.state, id(`${name}[facing=${facing}${suffix}]`));
		}
	}
	for (const [face, facing] of ["down", "up", "north", "south", "west", "east"].entries()) {
		const placed = placementState(registry, id("barrel") + 1, hit(face), 90, world(stone, air, air));
		assert.equal(placed?.state, id(`barrel[facing=${facing},open=false]`));
	}
	for (const name of ["cauldron", "composter"]) {
		assert.equal(placementState(registry, id(`${name}[level=2]`), hit(1), 0, world())?.state, id(name));
	}
	assert.equal(placementState(registry, id("brewing_stand"), hit(5), 0, world(stone, air, air))?.state, id("brewing_stand"));
});

test("the fixture supplies workstation details, contents and item sprites", () => {
	for (const name of ["stonecutter2_saw", "brewing_stand", "cauldron_inner", "cauldron_water",
		"compost", "compost_ready", "barrel_top_open", "cauldron_item", "brewing_stand_item", "emerald", "honey_bottle"]) {
		assert.equal(packTile(name).length, 16 * 16 * 4, name);
	}
});

test("WASM registry exposes contiguous state ranges, names, defaults and occlusion", () => {
	assert.equal(registry.length, 704);
	assert.equal(id("stone_bricks"), 177);
	assert.equal(id("diamond_block"), 193);
	assert.equal(id("orange_wool"), 194);
	assert.equal(id("white_stained_glass"), 206);
	assert.equal(id("terracotta"), 222);
	assert.equal(id("white_terracotta"), 223);
	assert.equal(id("white_concrete"), 239);
	assert.equal(id("white_concrete_powder"), 255);
	assert.equal(id("black_concrete_powder"), 270);
	assert.equal(core.itemRegistry().find(item => item.name === "black_concrete_powder")?.id, 476);
	assert.equal(id("polished_deepslate"), 612);
	assert.equal(id("black_glazed_terracotta"), 658);
	assert.equal(id("raw_iron_block"), 668);
	assert.equal(id("raw_copper_block"), 669);
	assert.equal(id("raw_gold_block"), 670);
	assert.equal(core.itemRegistry().find(item => item.name === "polished_deepslate")?.id, 631);
	assert.equal(core.itemRegistry().find(item => item.name === "black_glazed_terracotta")?.id, 677);
	assert.equal(id("chest"), 85);
	assert.equal(id("bed"), 86);
	assert.equal(id("diamond_ore"), 94);
	assert.equal(registry[id("bed")].count, 8);
	assert.equal(registry[id("bed")].model, "boxes");
	assert.equal(registry[id("bed")].occludes, false);
	assert.deepEqual(registry[id("bed")].boxes, [[[0, 0, 0], [16, 9, 16]]]);
	assert.equal(id("water"), 13);
	for (const [i, level] of [1, 2, 3, 4, 5, 6, 7, "falling"].entries()) {
		const state = id(`flowing_water[level=${level}]`);
		assert.equal(state, 62 + i);
		assert.equal(registry[state].first, 62);
		assert.equal(registry[state].count, 8);
		assert.equal(registry[state].occludes, false);
	}
	assert.equal(id("crafting_table"), 49);
	assert.equal(id("furnace"), 50);
	assert.equal(slab, 14);
	assert.equal(registry[slab + 1].stateName, "oak_slab[type=top]");
	assert.equal(registry[slab + 2].occludes, true);
	assert.equal(registry[slab].occludes, false);
	assert.equal(registry[id("short_grass")].model, "cross");
	for (const [name, first] of [["oak_stairs", 23], ["cobblestone_stairs", 31]] as const) {
		assert.equal(id(name), first);
		for (const [f, facing] of ["north", "south", "west", "east"].entries()) {
			for (const [h, half] of ["bottom", "top"].entries()) {
				const info = registry[first + f * 2 + h];
				assert.equal(info.stateName, `${name}[facing=${facing},half=${half}]`);
				assert.equal(info.first, first);
				assert.equal(info.count, 8);
				assert.equal(info.model, "stairs");
				assert.equal(info.occludes, false);
			}
		}
	}
	assert.equal(id("oak_fence"), 39);
	assert.equal(registry[39].count, 1);
	assert.equal(registry[39].model, "fence");
	assert.equal(registry[39].occludes, false);
	for (const [state, info] of registry.entries()) {
		assert.ok(state >= info.first && state < info.first + info.count);
		assert.equal(registry[info.first].name, info.name);
		assert.ok(core.textureNames().includes(info.texture));
	}
});

test("slab orientation uses the face and exact local hit Y, including negative world Y", () => {
	for (const base of [slab, id("cobblestone_slab")]) {
		for (const [face, y, offset] of [[1, 1, 0], [0, 0, 1], [2, 0.499999, 0], [2, 0.5, 1], [3, 0.8, 1], [4, 0.2, 0], [5, 1, 1]]) {
			assert.equal(placementState(registry, base, hit(face, y), 0, world(stone, air, air))?.state, base + offset);
		}
	}
});

test("stair facing follows yaw through all quadrant boundaries and wraps", () => {
	for (const base of [id("oak_stairs"), id("cobblestone_stairs")]) {
		const cases: [number, string][] = [
			[0, "south"], [90, "west"], [180, "north"], [270, "east"],
			[45 - 0.000001, "south"], [45, "west"], [45 + 0.000001, "west"],
			[135 - 0.000001, "west"], [135, "north"], [135 + 0.000001, "north"],
			[225 - 0.000001, "north"], [225, "east"], [225 + 0.000001, "east"],
			[315 - 0.000001, "east"], [315, "south"], [315 + 0.000001, "south"],
		];
		for (const [yaw, facing] of cases) for (const turns of [-2, -1, 0, 1, 2]) {
			const edit = placementState(registry, base, hit(1, 1), yaw + turns * 360, world());
			assert.equal(edit?.state, id(`${registry[base].name}[facing=${facing},half=bottom]`), `yaw=${yaw + turns * 360}`);
		}
		for (const yaw of [NaN, Infinity, -Infinity]) {
			assert.equal(placementState(registry, base, hit(1), yaw, world()), null);
		}
	}
});

test("stair half uses the hit face and local Y, independently of facing", () => {
	const cases: [number, number, "top" | "bottom"][] = [
		[0, 0, "top"], [0, 1, "top"], [1, 0, "bottom"], [1, 1, "bottom"],
	];
	for (const face of [2, 3, 4, 5]) {
		cases.push([face, 0, "bottom"], [face, 0.499999, "bottom"], [face, 0.5, "top"], [face, 1, "top"]);
	}
	for (const name of ["oak_stairs", "cobblestone_stairs"]) {
		for (const [yaw, facing] of [[0, "south"], [90, "west"], [180, "north"], [270, "east"]] as const) {
			for (const [face, y, half] of cases) {
				// A selected non-default state must still use this placement's yaw/half.
				const edit = placementState(registry, id(name) + 7, hit(face, y), yaw, world(stone, air, air));
				assert.equal(edit?.state, id(`${name}[facing=${facing},half=${half}]`));
			}
		}
	}
});

test("stairs and fences replace only air or water and never merge", () => {
	for (const name of ["oak_stairs", "cobblestone_stairs", "oak_fence"]) {
		const selected = id(name);
		for (const current of [air, id("water")]) {
			assert.deepEqual(placementState(registry, selected, hit(1), 180, world(stone, current, air)),
				{ x: 0, y: -1, z: 0, state: selected });
		}
		for (const current of [stone, slab, selected, selected + (name === "oak_fence" ? 0 : 1), id("red_flower"), -1]) {
			assert.equal(placementState(registry, selected, hit(1), 180, world(stone, current)), null);
		}
	}
	for (const face of [0, 1, 2, 3, 4, 5]) {
		assert.equal(placementState(registry, id("oak_fence"), hit(face, 0.75), 270, world(stone, air, air))?.state, id("oak_fence"));
	}
});

test("only the open horizontal slab face merges the hit block", () => {
	for (const [target, face] of [[slab, 1], [slab + 1, 0]]) {
		assert.deepEqual(placementState(registry, slab, hit(face), 0, world(target)), { x: 0, y: -2, z: 0, state: slab + 2 });
	}
	const side = placementState(registry, slab, hit(5), 0, world(slab));
	assert.deepEqual(side, { x: 1, y: -2, z: 0, state: slab });
	assert.equal(placementState(registry, id("cobblestone_slab"), hit(1), 0, world(slab))?.state, id("cobblestone_slab"));
	assert.equal(placementState(registry, slab, hit(1), 0, world(slab + 2))?.y, -1);
});

test("adjacent slabs merge only when the same kind has the requested empty half", () => {
	assert.equal(placementState(registry, slab, hit(5, 0.75), 0, world(stone, slab))?.state, slab + 2);
	assert.equal(placementState(registry, slab, hit(5, 0.25), 0, world(stone, slab + 1))?.state, slab + 2);
	for (const [current, y] of [[slab, 0.25], [slab + 1, 0.75], [slab + 2, 0.25], [id("cobblestone_slab"), 0.75], [stone, 0.25]]) {
		assert.equal(placementState(registry, slab, hit(5, y), 0, world(stone, current)), null);
	}
});

test("ordinary placement replaces air or water, and rejects occupied or unloaded cells", () => {
	for (const current of [air, id("water")]) assert.equal(placementState(registry, stone, hit(5), 0, world(stone, current))?.state, stone);
	for (const current of [stone, slab, id("red_flower"), -1]) assert.equal(placementState(registry, stone, hit(5), 0, world(stone, current)), null);
	assert.equal(placementState(registry, -1, hit(5), 0, world()), null);
	assert.equal(placementState(registry, stone, hit(-1), 0, world()), null);
});

test("plants require an occluding block directly beneath the destination", () => {
	for (const name of ["red_flower", "yellow_flower", "short_grass", "fern", "short_dry_grass", "brown_mushroom", "red_mushroom"]) {
		for (const support of [stone, slab + 2]) assert.equal(placementState(registry, id(name), hit(5), 0, world(stone, air, support))?.state, id(name));
		for (const support of [air, slab, slab + 1, id("glass"), id("water"), -1]) assert.equal(placementState(registry, id(name), hit(5), 0, world(stone, air, support)), null);
	}
});

test("dead bushes require dry ground, and short dry grass can grow on it", () => {
	for (const name of ["dead_bush", "short_dry_grass"]) {
		for (const support of ["sand", "red_sand", "coarse_dirt", "terracotta", "orange_terracotta"]) {
			assert.equal(placementState(registry, id(name), hit(5), 0, world(stone, air, id(support)))?.state, id(name));
		}
	}
	for (const support of [air, stone, id("dirt")]) {
		assert.equal(placementState(registry, id("dead_bush"), hit(5), 0, world(stone, air, support)), null);
	}
});

test("hotbar mirrors authoritative items including default slab block states", () => {
	const items = [{ id: 101, block: stone }, { id: 102, block: slab }];
	const slots = Array.from({ length: 36 }, () => null as { item: number; count: number } | null);
	slots[0] = { item: 101, count: 64 };
	slots[3] = { item: 102, count: 2 };
	slots[9] = { item: 101, count: 1 };
	assert.deepEqual(hotbarStates(slots, items), [stone, 0, 0, slab, 0, 0, 0, 0, 0]);
	assert.equal(slots[0]?.count, 64);
});

test("empty, unknown and non-block items have empty hotbar icons", () => {
	const items = [{ id: 8, block: null }, { id: 9, block: stone }];
	const slots = [{ item: 8 }, { item: 65535 }, null, { item: 9 }, ...Array(32).fill(null)];
	const states = hotbarStates(slots, items);
	assert.deepEqual(states, [0, 0, 0, stone, 0, 0, 0, 0, 0]);
	states[3] = air;
	assert.equal(hotbarStates(slots, items)[3], stone);
});


test("biome blocks expose picker entries and pack textures, with translucent ice", () => {
	for (const [index, name] of ["snow_block", "sandstone", "gravel", "ice", "coarse_dirt"].entries()) {
		const state = id(name);
		assert.equal(state, 40 + index);
		assert.equal(registry[state].model, "cube");
		assert.equal(registry[state].first, state);
		const expectedFaces = name === "sandstone" ? ["sandstone_bottom", "sandstone_top", ...Array(4).fill(name)] : Array(6).fill(name);
		assert.equal(registry[state].faces.length, expectedFaces.length);
		for (const [face, texture] of registry[state].faces.entries()) {
			const pixels = packTile(texture);
			assert.deepEqual(pixels, packTile(expectedFaces[face]), `${name} face ${face}`);
			assert.equal(pixels.length, 16 * 16 * 4);
			for (let i = 0; i < pixels.length; i += 4) {
				assert.ok(pixels[i + 1] > 0, "no missing-texture magenta/black");
				assert.ok(name === "ice" ? pixels[i + 3] > 0 && pixels[i + 3] < 255 : pixels[i + 3] === 255);
			}
		}
	}
});


test("WASM mining rules use the selected tool, tier gates and integer rounding", () => {
	const item = (name: string) => core.itemRegistry().find(item => item.name === name)!.id;
	for (const [block, held, ticks, drops] of [
		["stone", 0, 140, false],
		["stone", item("wooden_pickaxe"), 35, true],
		["stone", item("iron_axe"), 140, false],
		["gold_ore", item("stone_pickaxe"), 46, false],
		["gold_ore", item("copper_pickaxe"), 18, true],
		["grass_block", item("iron_shovel"), 3, true],
		["red_flower", item("iron_shovel"), 0, true],
		["bedrock", 0, null, false],
	] as const) {
		assert.equal(core.miningTicks(id(block), held), ticks);
		assert.equal(core.miningDrops(id(block), held), drops);
	}
	assert.equal(core.miningTicks(65535, 0), null);
});


test("right-click opens a crafting table unless Shift requests placement", () => {
    assert.equal(blockInteraction("crafting_table", false), "open");
    assert.equal(blockInteraction("crafting_table", true), "place");
    for (const name of ["stone", "oak_log", "air", undefined]) {
        assert.equal(blockInteraction(name, false), "place");
        assert.equal(blockInteraction(name, true), "place");
    }
});

test("right-click opens a furnace unless Shift requests placement", () => {
    assert.equal(blockInteraction("furnace", false), "open");
    assert.equal(blockInteraction("furnace", true), "place");
});

test("right-click opens a chest unless Shift requests placement", () => {
    assert.equal(blockInteraction("chest", false), "open");
    assert.equal(blockInteraction("chest", true), "place");
});

test("right-click uses a bed unless Shift requests placement", () => {
    assert.equal(blockInteraction("bed", false), "open");
    assert.equal(blockInteraction("bed", true), "place");
});

test("tall plant placement predicts both halves and checks both cells and support", () => {
	const shortGrass = id("short_grass");
	for (const [i, name] of ["sunflower", "tall_grass", "large_fern", "rose_bush"].entries()) {
		const lower = id(name + "[half=lower]");
		const upper = id(name + "[half=upper]");
		assert.equal(lower, 287 + i * 2);
		assert.equal(upper, lower + 1);
		assert.equal(registry[lower].model, "cross");
		assert.equal(registry[upper].model, name === "sunflower" ? "sunflower_top" : "cross");
		assert.deepEqual(registry[upper].boxes, registry[lower].boxes);
		assert.deepEqual(pickBlockItem(registry[upper], core.itemRegistry()), core.itemRegistry().find(item => item.id === 517 + i));
		const expected = { x: 0, y: -1, z: 0, state: lower, upper: { x: 0, y: 0, z: 0, state: upper } };
		assert.deepEqual(placementState(registry, lower, hit(1), 0, world()), expected);
		assert.deepEqual(placementState(registry, upper, hit(1), 0, world(stone, shortGrass)), expected);
		const grassHit = { ...hit(5), y: -1 };
		assert.deepEqual(placementState(registry, lower, grassHit, 0, (_x, y) => y === -1 ? shortGrass : y === -2 ? stone : air), expected);
		for (const occupied of [stone, id("water"), id("red_flower"), -1]) {
			assert.equal(placementState(registry, lower, hit(1), 0, (_x, y) => y === -2 ? stone : y === 0 ? occupied : air), null);
			assert.equal(placementState(registry, lower, hit(1), 0, (_x, y) => y === -2 ? stone : y === -1 ? occupied : air), null);
		}
		assert.equal(placementState(registry, lower, hit(1), 0, world(id("glass"))), null);
		assert.equal(placementState(registry, lower, { ...hit(1), y: 318 }, 0, (_x, y) => y === 318 ? stone : air), null);
	}
});

test("aquatic plants predict placement only in source water with support", () => {
	const source = id("water");
	const kelp = id("kelp");
	const stem = id("kelp_plant");
	const corals = ["tube", "brain", "bubble", "fire", "horn"];
	for (const name of ["seagrass", "kelp", "kelp_plant", ...corals.flatMap(color => [color + "_coral", color + "_coral_block"])]) {
		const selected = id(name);
		const block = registry[selected];
		const tile = packTile(block.texture);
		const aquatic = !name.endsWith("_block");
		assert.equal(block.waterlogged, aquatic);
		assert.equal(usesCutoutMips(gameTextureLayout(core), core.textureNames().indexOf(block.texture)), aquatic);
		assert.equal(tile.some((value, i) => i % 4 === 3 && value === 0), aquatic);
		if (!aquatic) continue;
		const expected = { x: 0, y: -1, z: 0, state: selected };
		assert.deepEqual(placementState(registry, selected, hit(1), 0, world(stone, source)), selected === stem ? null : expected);
		for (const current of [air, id("flowing_water"), id("seagrass")]) {
			assert.equal(placementState(registry, selected, hit(1), 0, world(stone, current)), null);
		}
		assert.equal(placementState(registry, selected, hit(1), 0, world(id("glass"), source)), null);
	}
	const expected = { x: 0, y: -1, z: 0, state: kelp };
	assert.deepEqual(placementState(registry, kelp, hit(1), 0, world(kelp, source)), {
		...expected, lower: { x: 0, y: -2, z: 0, state: stem },
	});
	assert.deepEqual(placementState(registry, kelp, hit(1), 0, world(stem, source)), expected);
	assert.equal(placementState(registry, id("seagrass"), hit(1), 0, world(kelp, source)), null);
	assert.equal(pickBlockItem(registry[stem], core.itemRegistry())?.block, kelp);
});

test("lily pads predict placement on source water and use the fixed foliage tint", () => {
	const pad = id("lily_pad");
	assert.ok(usesFluidSourceRay("lily_pad"));
	assert.deepEqual(registry[pad].boxes, [[[0, 0, 0], [16, 1, 16]]]);
	assert.deepEqual(placementState(registry, pad, hit(1), 0, world(id("water"))),
		{ x: 0, y: -1, z: 0, state: pad });
	for (const below of [stone, id("ice"), id("flowing_water"), id("seagrass")]) {
		assert.equal(placementState(registry, pad, hit(1), 0, world(below)), null);
	}
	assert.equal(placementState(registry, pad, hit(1), 0, world(id("water"), id("water"))), null);
	assert.deepEqual(blockItemTint("waterlily", { leaves: [0, 0, 0], grass: [0, 0, 0] }), [0x20, 0x80, 0x30]);
	assert.equal(pickBlockItem(registry[pad], core.itemRegistry())?.texture, "waterlily_carried");
	assert.notDeepEqual(packTile("waterlily_carried"), missingTile);
});

test("vines face their clicked support and preserve facing when placed below a vine", () => {
	const vine = id("vine[facing=north]");
	for (const [i, facing] of ["south", "north", "east", "west"].entries()) {
		const face = i + 2;
		const state = id(`vine[facing=${facing}]`);
		for (const support of [stone, id("oak_leaves"), id("jungle_leaves[persistent=true]")]) {
			const [dx, , dz] = FACE_NORMALS[face];
			assert.deepEqual(placementState(registry, vine, hit(face), 0, world(support)),
				{ x: dx, y: -2, z: dz, state });
		}
		assert.equal(placementState(registry, vine, hit(face), 0, world(id("glass"))), null);
		assert.equal(placementState(registry, vine, hit(face), 0, world(stone, id("water"))), null);
		assert.deepEqual(placementState(registry, vine, hit(0), 0, world(state, air, air)),
			{ x: 0, y: -3, z: 0, state });
		assert.equal(pickBlockItem(registry[state], core.itemRegistry())?.texture, "vine_carried");
	}
	assert.equal(placementState(registry, vine, hit(1), 0, world()), null);
	assert.equal(placementState(registry, vine, hit(0), 0, world(stone, air, air)), null);
	assert.notDeepEqual(packTile("vine_carried"), missingTile);
	for (const texture of ["waterlily", "vine"]) {
		assert.ok(usesCutoutMips(gameTextureLayout(core), core.textureNames().indexOf(texture)));
		assert.ok(packTile(texture).some((channel, i) => i % 4 === 3 && channel === 0));
	}
});

test("cave blocks predict dripstone direction, carpet support and vine growth", () => {
	const down = id("pointed_dripstone[direction=down]");
	const up = id("pointed_dripstone[direction=up]");
	const carpet = id("moss_carpet");
	const body = id("cave_vines[part=body]");
	const head = id("cave_vines[part=head]");
	const glass = id("glass");
	assert.deepEqual(placementState(registry, down, hit(0), 0, world(stone, air, air)),
		{ x: 0, y: -3, z: 0, state: down });
	assert.deepEqual(placementState(registry, down, hit(0), 0, world(down, air, air)),
		{ x: 0, y: -3, z: 0, state: down });
	assert.deepEqual(placementState(registry, down, hit(1), 0, world(stone)),
		{ x: 0, y: -1, z: 0, state: up });
	assert.deepEqual(placementState(registry, up, hit(1), 0, world(up)),
		{ x: 0, y: -1, z: 0, state: up });
	assert.equal(placementState(registry, down, hit(2), 0, world(stone)), null);
	assert.equal(placementState(registry, carpet, hit(1), 0, world(glass)), null);
	assert.deepEqual(placementState(registry, carpet, hit(1), 0, world(stone)),
		{ x: 0, y: -1, z: 0, state: carpet });
	assert.deepEqual(registry[carpet].boxes, registry[id("lily_pad")].boxes);
	assert.deepEqual(placementState(registry, head, hit(0), 0, world(stone, air, air)),
		{ x: 0, y: -3, z: 0, state: head });
	assert.deepEqual(placementState(registry, head, hit(0), 0, world(head, air, air)),
		{ x: 0, y: -3, z: 0, state: head, upper: { x: 0, y: -2, z: 0, state: body } });
	assert.deepEqual(placementState(registry, head, hit(0), 0, world(body, air, air)),
		{ x: 0, y: -3, z: 0, state: head });
	assert.equal(placementState(registry, head, hit(1), 0, world(stone)), null);
	assert.equal(placementState(registry, head, hit(0), 0, world(glass, air, air)), null);
	assert.equal(pickBlockItem(registry[down], core.itemRegistry())?.name, "pointed_dripstone");
	assert.equal(pickBlockItem(registry[up], core.itemRegistry())?.name, "pointed_dripstone");
	assert.equal(core.itemRegistry().find(item => item.name === "cave_vines"), undefined);
	assert.equal(pickBlockItem(registry[head], core.itemRegistry()), undefined);
	for (const texture of ["pointed_dripstone_down_tip", "pointed_dripstone_up_tip", "cave_vines_body", "cave_vines_head_berries"]) {
		assert.ok(usesCutoutMips(gameTextureLayout(core), core.textureNames().indexOf(texture)), texture);
	}
});

test("bed facing follows yaw and always returns the foot", () => {
	const bed = id("bed");
	const cases: [number, string][] = [
		[0, "south"], [90, "west"], [180, "north"], [270, "east"],
		[45 - 0.000001, "south"], [45, "west"], [45 + 0.000001, "west"],
		[135 - 0.000001, "west"], [135, "north"], [135 + 0.000001, "north"],
		[225 - 0.000001, "north"], [225, "east"], [225 + 0.000001, "east"],
		[315 - 0.000001, "east"], [315, "south"], [315 + 0.000001, "south"],
	];
	for (const [yaw, facing] of cases) for (const turns of [-2, -1, 0, 1, 2]) {
		for (const face of [1, 2, 3, 4, 5]) {
			const edit = placementState(registry, bed, hit(face, 0.9), yaw + turns * 360, world());
			assert.equal(edit?.state, id(`bed[facing=${facing},part=foot]`), `yaw=${yaw + turns * 360} face=${face}`);
		}
	}
	for (const yaw of [NaN, Infinity, -Infinity]) {
		assert.equal(placementState(registry, bed, hit(1), yaw, world()), null);
	}
});

test("doors face the player, require air above, and use right-click without opening a menu", () => {
	const door = id("oak_door");
	for (const [yaw, facing] of [[0, "north"], [90, "east"], [180, "south"], [270, "west"]] as const) {
		assert.equal(placementState(registry, door, hit(1), yaw, world())?.state,
			id(`oak_door[facing=${facing},half=lower,open=false]`));
	}
	const grass = id("short_grass");
	const grassyDoor = (above: number) => placementState(registry, door, hit(1), 0,
		(x, y, z) => y === -1 ? grass : y === 0 ? above : world()(x, y, z));
	assert.deepEqual(grassyDoor(air), { x: 0, y: -1, z: 0, state: door });
	for (const blocked of [stone, id("water"), grass, -1]) {
		assert.equal(grassyDoor(blocked), null);
	}
	assert.equal(blockInteraction("oak_door", false), "open");
	assert.equal(blockInteraction("oak_door", true), "place");
});

test("both door halves use cutout texture mipmaps", () => {
	const layout = gameTextureLayout(core);
	for (const block of registry.filter(block => block.model === "door")) {
		assert.ok(usesCutoutMips(layout, layout.names.indexOf(block.texture)), block.stateName);
	}
});

test("wheat seeds require air above either farmland state and plant at age zero", () => {
	const seed = core.itemRegistry().find(item => item.name === "wheat_seeds");
	const wheat = id("wheat[age=0]");
	assert.equal(seed?.block, wheat);
	for (const moist of ["false", "true"]) {
		const farmland = id(`farmland[moist=${moist}]`);
		for (const current of [id("water"), id("short_grass"), wheat, -1]) {
			assert.equal(placementState(registry, wheat, hit(1), 0, world(farmland, current)), null);
		}
		assert.deepEqual(placementState(registry, wheat, hit(1), 0, world(farmland)), { x: 0, y: -1, z: 0, state: wheat });
		assert.equal(placementState(registry, wheat + 7, hit(1), 0, world(farmland))?.state, wheat);
	}
	for (const below of [stone, id("grass_block"), id("dirt"), air, -1]) {
		assert.equal(placementState(registry, wheat, hit(1), 0, world(below)), null);
	}
});

test("saplings and flowers predict placement on their respective supports", () => {
	const items = core.itemRegistry();
	const saplings = registry.filter(block => isSapling(block.name) && block.stateName.endsWith("[stage=0]"));
	assert.equal(saplings.length, 9);
	for (const { name, first } of saplings) {
		assert.equal(pickBlockItem(registry[first + 1], items)?.block, first);
		for (const support of ["grass_block", "dirt", "coarse_dirt", "farmland[moist=false]", "farmland[moist=true]"]) {
			assert.equal(placementState(registry, first, hit(1), 0, world(id(support)))?.state, first, name);
			assert.equal(placementState(registry, first + 1, hit(1), 0, world(id(support)))?.state, first, name);
		}
		for (const support of ["stone", "sand", "glass", "air"]) {
			assert.equal(placementState(registry, first, hit(1), 0, world(id(support))), null, name);
		}
	}
	for (const name of flowerNames) {
		const state = id(name);
		assert.equal(pickBlockItem(registry[state], items)?.name, name);
		assert.equal(placementState(registry, state, hit(1), 0, world(id("stone")))?.state, state);
		assert.equal(placementState(registry, state, hit(1), 0, world(id("glass"))), null);
		packTile(name);
	}
});

test("new leaf states pick and place persistent leaves and use the correct tint", () => {
	const items = core.itemRegistry();
	const layout = gameTextureLayout(core);
	const shader = terrainShader(layout);
	const leafTintConditions = shader.match(/if \(([^\n]+)\) \{ tintLayer = 1; \}/)?.[1].split(" || ");
	assert.ok(leafTintConditions);
	for (const wood of ["spruce", "birch", "jungle", "acacia", "dark_oak", "cherry", "mangrove", "pale_oak"]) {
		const name = wood + "_leaves";
		const natural = registry[id(name)];
		assert.equal(natural.stateName, name + "[persistent=false]");
		const persistent = natural.first + 1;
		for (const block of [natural, registry[persistent]]) {
			assert.equal(pickBlockItem(block, items)?.block, persistent);
		}
		assert.equal(placementState(registry, persistent, hit(1), 0, world())?.state, persistent);
		const tint = wood === "cherry" || wood === "pale_oak" ? undefined : CARRIED_LEAVES_TINT;
		for (const texture of [name, name + "_dense"]) {
			const layer = layout.names.indexOf(texture);
			assert.deepEqual(blockItemTint(texture), tint);
			assert.equal(leafTintConditions.includes(`out.layer == ${layer}u`), tint !== undefined);
			assert.ok(usesCutoutMips(layout, layer));
		}
		assert.ok(packTile(name).some((value, i) => i % 4 === 3 && value === 0));
		assert.ok(packTile(name + "_dense").every((value, i) => i % 4 !== 3 || value === 255));
	}
});

test("texture array layer count includes cracks, optional water frames and the missing tile", () => {
	assert.equal(textureArrayLayerCount([]), 11);
	assert.equal(textureArrayLayerCount(["stone", "water_flow"]), 77);
	assert.equal(textureArrayLayerCount(["water", "water_flow"]), 77);
	const { names } = gameTextureLayout(core);
	const maps = new Set(["map_empty", "map_filled"]);
	const count = textureArrayLayerCount(names);
	assert.equal(textureArrayLayerCount(names.filter(name => !maps.has(name))), 748);
	assert.equal(count, 750);
	assert.deepEqual(planTextureArrays(count, 256), { layers: [256, 256, 238], requiredLimit: undefined });
});

test("natural blocks expose their placement rules and reuse block textures for items", () => {
	const cactus = id("cactus");
	assert.deepEqual(registry[cactus].boxes, [[[1, 0, 1], [15, 16, 15]]]);
	assert.equal(placementState(registry, cactus, hit(1), 0, world(id("sand")))?.state, cactus);
	assert.equal(placementState(registry, cactus, hit(1), 0,
		(x, y, z) => y === -2 ? id("sand") : x === 1 && z === 0 ? id("glass") : air), null);
	const cane = id("sugar_cane");
	assert.equal(placementState(registry, cane, hit(1), 0, world(id("mud"))), null);
	assert.equal(placementState(registry, cane, hit(1), 0,
		(x, y, z) => y !== -2 ? air : x === 0 && z === 0 ? id("mud")
			: x === 1 && z === 0 ? id("flowing_water") : air)?.state, cane);
	for (const name of ["pink_petals", "wildflowers", "leaf_litter"]) {
		const cover = id(name);
		assert.deepEqual(registry[cover].boxes, registry[id("lily_pad")].boxes);
		assert.equal(registry[cover].solid, false);
		assert.equal(placementState(registry, cover, hit(1), 0, world(id("mud")))?.state, cover);
		assert.equal(placementState(registry, cover, hit(1), 0, world(id("water"))), null);
	}
	const layout = gameTextureLayout(core);
	const items = core.itemRegistry();
	for (const [name, texture] of [["lilac", "lilac_top"], ["peony", "peony_top"],
		["leaf_litter", "leaf_litter"], ["sugar_cane", "reeds_item"], ["sweet_berries", "sweet_berries"]]) {
		assert.equal(items.find(item => item.name === name)?.texture, texture);
		assert.equal(layout.names.indexOf(texture) >= layout.spriteStart, name === "sugar_cane" || name === "sweet_berries");
	}
	assert.deepEqual(fixedBlockTint("leaf_litter"), [0xA2, 0x6E, 0x3C]);
	assert.deepEqual(blockItemTint("bush", { grass: [12, 34, 56], leaves: [0, 0, 0] }), [12, 34, 56]);
	for (const name of ["azalea_leaves", "azalea_leaves_flowered"]) {
		assert.ok(packTile(name).some((value, i) => i % 4 === 3 && value === 0));
		assert.ok(packTile(name + "_dense").every((value, i) => i % 4 !== 3 || value === 255));
		assert.equal(blockItemTint(name), undefined);
	}
});

test("local bow uses three pulling stages and returns to the standby sprite at zero", () => {
	assert.deepEqual([0, 1, 6, 7, 13, 14, 19, BOW_MAX_DRAW].map(bowTexture),
		["bow", "bow_pulling_0", "bow_pulling_0", "bow_pulling_1",
			"bow_pulling_1", "bow_pulling_2", "bow_pulling_2", "bow_pulling_2"]);
	const layout = gameTextureLayout(core);
	const fishingStart = layout.names.indexOf("fishing_rod");
	assert.deepEqual(layout.names.slice(fishingStart - bowPullingTextures.length, fishingStart), bowPullingTextures);
	assert.deepEqual(layout.names.slice(fishingStart), [
		...fishingItemTextures, castRodTexture, fishingHookTexture,
		"spawn_egg_cod", "spawn_egg_salmon", "spawn_egg_pufferfish",
		"reeds_item", "sugar", "sweet_berries", "amethyst_shard",
	]);
	assert.notDeepEqual(packTile(bowPullingTextures[0]), packTile(bowPullingTextures[1]));
	assert.notDeepEqual(packTile(bowPullingTextures[1]), packTile(bowPullingTextures[2]));
	for (const name of [...bowPullingTextures, "book", "golden_apple", "golden_carrot", "raw_iron_block",
		"raw_copper_block", "raw_gold_block", "charcoal", "mushroom_stew", "beetroot_soup"]) {
		assert.notDeepEqual(packTile(name), missingTile, name);
	}
});

test("the pack resolves both rod variants and the fishing hook entity image", () => {
	const names = [...fishingItemTextures, castRodTexture, fishingHookTexture];
	for (const name of names) assert.notDeepEqual(packTile(name), missingTile, name);
	assert.notDeepEqual(packTile("fishing_rod"), packTile(castRodTexture));
	assert.deepEqual(core.itemRegistry().filter(item => item.id >= 726 && item.id <= 732).map(item => [item.id, item.name]),
		fishingItemTextures.map((name, index) => [726 + index, name]));
});

test("a bowl targets an adult mooshroom for interaction", () => {
	assert.equal(useEntityTarget("bowl", { id: 41, kind: 15, baby: false }), 41);
	assert.equal(useEntityTarget("bowl", { id: 42, kind: 15, baby: true }), null);
	assert.equal(useEntityTarget("bowl", { id: 43, kind: 0 }), null);
	assert.equal(useEntityTarget("shears", { id: 41, kind: 15 }), 41);
});

test("sunflower resolves both cutout textures and uses the front as its item sprite", () => {
	const layout = gameTextureLayout(core);
	const front = packTile("sunflower_front");
	const back = packTile("sunflower_back");
	assert.notDeepEqual(front, back);
	for (const name of ["sunflower_front", "sunflower_back"]) {
		assert.ok(usesCutoutMips(layout, layout.names.indexOf(name)));
	}
	assert.equal(core.itemRegistry().find(item => item.name === "sunflower")?.texture, "sunflower_front");
});

test("new crops plant at age zero on the top face of either farmland state", () => {
	const items = core.itemRegistry();
	for (const [name, crop] of [
		["carrot", "carrots"], ["potato", "potatoes"], ["beetroot_seeds", "beetroots"],
		["melon_seeds", "melon_vine"], ["pumpkin_seeds", "pumpkin_vine"],
	]) {
		const plant = id(`${crop}[age=0]`);
		assert.equal(items.find(item => item.name === name)?.block, plant);
		for (const moist of ["false", "true"]) {
			const farmland = id(`farmland[moist=${moist}]`);
			assert.deepEqual(placementState(registry, plant, hit(1), 0, world(farmland)), { x: 0, y: -1, z: 0, state: plant });
			assert.equal(placementState(registry, plant + 3, hit(1), 0, world(farmland))?.state, plant);
			for (const occupied of [id("water"), id("short_grass"), plant, -1]) {
				assert.equal(placementState(registry, plant, hit(1), 0, world(farmland, occupied)), null);
			}
			assert.equal(placementState(registry, plant, hit(2), 0, world(farmland, air, farmland)), null);
		}
		assert.equal(placementState(registry, plant, hit(1), 0, world(id("dirt"))), null);
	}
});

test("new crops resolve atlas stages, stem tints, fruit faces and item sprites", () => {
	const layout = gameTextureLayout(core);
	const shader = terrainShader(layout);
	for (const crop of ["carrots", "potatoes", "beetroots", "melon_vine", "pumpkin_vine"]) {
		const tiles = Array.from({ length: 4 }, (_, age) => {
			const info = registry[id(`${crop}[age=${age}]`)];
			assert.equal(info.model, "cross");
			assert.equal(info.washesAway, true);
			assert.equal(info.texture, `${crop}_${age}`);
			return packTile(info.texture);
		});
		for (let age = 1; age < 4; age++) {
			if (crop.endsWith("_vine")) {
				assert.deepEqual(tiles[age], tiles[0]);
				assert.notDeepEqual(vineTint(`${crop}_${age}`), vineTint(`${crop}_${age - 1}`));
				const layer = layout.names.indexOf(`${crop}_${age}`);
				assert.ok(shader.includes(`case ${layer}u: { out.tintColor = vec3<f32>(`));
			} else {
				assert.notDeepEqual(tiles[age], tiles[age - 1]);
			}
		}
	}
	for (const fruit of ["melon", "pumpkin"]) {
		const info = registry[id(fruit)];
		assert.deepEqual(info.faces, [`${fruit}_top`, `${fruit}_top`, ...Array(4).fill(`${fruit}_side`)]);
		assert.notDeepEqual(packTile(info.faces[0]), packTile(info.faces[2]));
		assert.equal(core.itemRegistry().find(item => item.name === fruit)?.block, info.first);
	}
	for (const name of ["carrot", "potato", "baked_potato", "beetroot", "beetroot_seeds",
		"melon_slice", "melon_seeds", "pumpkin_seeds", "pumpkin_pie"]) {
		assert.equal(core.itemRegistry().find(item => item.name === name)?.texture, name);
		assert.ok(packTile(name).some((value, i) => i % 4 === 3 && value === 255), name);
	}
});

test("a saved pack without the new crop art uses the missing tile and offers reimport", () => {
	const { names } = gameTextureLayout(core);
	const existing: TexturePack = {
		...fixture,
		tiles: new Map(fixture.tiles),
		requested: fixture.requested!.filter(key => !["tile:carrot", "tile:carrots_0"].includes(key)),
	};
	existing.tiles.delete("carrot");
	existing.tiles.delete("carrots_0");
	const baseNotice = packMissingNotice(fixture, names);
	const added = "ゲームの更新で新しい素材が 2 件増えました。同じ ZIP を入れ直すと使えます";
	assert.equal(packMissingNotice(existing, names), [baseNotice, added].filter(Boolean).join("。"));
	const prepared = preparePackTextures(names, existing);
	assert.equal(prepared.tiles[names.indexOf("carrot")], missingTile);
	assert.equal(prepared.tiles[names.indexOf("carrots_0")], missingTile);
	assert.equal(prepared.tiles[names.indexOf("wheat_ripe")], packTile("wheat_ripe"));
});

test("right-click tills uncovered grass or dirt with any hoe", () => {
	for (const tier of ["wooden", "stone", "copper", "iron", "golden", "diamond"]) {
		for (const ground of ["grass_block", "dirt"]) {
			assert.equal(canTill(`${tier}_hoe`, ground, "air"), true);
			for (const cover of ["stone", "glass", "water", undefined]) {
				assert.equal(canTill(`${tier}_hoe`, ground, cover), false);
			}
		}
	}
	for (const item of [undefined, "wooden_shovel", "wheat_seeds"]) assert.equal(canTill(item, "dirt", "air"), false);
	for (const ground of ["stone", "farmland", "crafting_table", "furnace", undefined]) {
		assert.equal(canTill("iron_hoe", ground, "air"), false);
	}
});

test("right-click strips each original log with any axe", () => {
	for (const wood of ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "cherry", "mangrove", "pale_oak"]) {
		for (const tier of ["wooden", "stone", "copper", "iron", "golden", "diamond"]) {
			assert.equal(canStrip(`${tier}_axe`, `${wood}_log`), true);
			assert.equal(canStrip(`${tier}_axe`, `stripped_${wood}_log`), false);
		}
	}
	for (const item of [undefined, "wooden_pickaxe", "iron_hoe", "stone"]) {
		assert.equal(canStrip(item, "oak_log"), false);
	}
	for (const target of [undefined, "stone", "oak_planks", "oak_leaves", "crafting_table", "unknown_log"]) {
		assert.equal(canStrip("wooden_axe", target), false);
	}
});

test("the texture pack resolves distinct side and end tiles for each stripped log", () => {
	for (const wood of ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "cherry", "mangrove", "pale_oak"]) {
		const name = `stripped_${wood}_log`;
		const side = `${name}_side`, top = `${name}_top`;
		assert.deepEqual(registry[id(name)].faces, [top, top, side, side, side, side]);
		assert.notDeepEqual(packTile(top), packTile(side));
	}
});

test("right-click uses bone meal on either sapling stage or on uncovered grass", () => {
	const item = core.itemRegistry().find(item => item.name === "bone_meal");
	assert.equal(item?.id, 163);
	assert.equal(item?.block, null);
	assert.equal(item?.texture, "bone_meal");
	assert.ok(packTile("bone_meal").some((value, i) => i % 4 === 3 && value > 0));
	for (const block of registry.filter(block => isSapling(block.name))) {
		assert.equal(canFertilize(item?.name, block.name, "stone"), true);
	}
	assert.equal(canFertilize(item?.name, "grass_block", "air"), true);
	for (const cover of ["stone", "short_grass", "water", undefined]) {
		assert.equal(canFertilize(item?.name, "grass_block", cover), false);
	}
	for (const target of ["dirt", "farmland", "wheat", "red_flower", "stone", undefined]) {
		assert.equal(canFertilize(item?.name, target, "air"), false);
	}
	assert.equal(canFertilize("bone", "oak_sapling", "air"), false);
});

test("all spawn eggs have a creative item and a distinct sprite in the texture pack", () => {
	const mobs = ["cow", "pig", "chicken", "sheep", "zombie", "skeleton", "creeper", "spider", "squid", "bat",
		"villager", "husk", "stray", "drowned", "cave_spider", "mooshroom", "glow_squid", "zombie_villager", "cod", "salmon", "pufferfish"];
	const eggs = core.itemRegistry().filter(item => item.spawnMob != null);
	const { names, spriteStart } = gameTextureLayout(core);
	assert.equal(eggs.length, mobs.length);
	const sprites = new Set<string>();
	for (const [kind, mob] of mobs.entries()) {
		const item = eggs[kind];
		const texture = `spawn_egg_${mob}`;
		assert.deepEqual([item.id, item.name, item.spawnMob, item.block, item.maxStack, item.texture],
			[(kind < 18 ? 687 : 715) + kind, `${mob}_spawn_egg`, kind, null, 64, texture]);
		assert.equal(hotbarStates([{ item: item.id }], eggs)[0], 0);
		assert.ok(names.indexOf(texture) >= spriteStart, texture);
		const pixels = packTile(texture);
		assert.notDeepEqual(pixels, missingTile, texture);
		assert.ok(pixels.some((alpha, i) => i % 4 === 3 && alpha > 0), texture);
		sprites.add(pixels.join(","));
	}
	assert.equal(sprites.size, mobs.length);
});

test("a spawn egg request and mob spawn cross both WASM cores", () => {
	const server = ServerCore.fromModule(new WebAssembly.Module(readFileSync(new URL("../wasm/server.wasm", import.meta.url))));
	const client = new ClientCore(new WebAssembly.Instance(new WebAssembly.Module(readFileSync(new URL("../wasm/client.wasm", import.meta.url))), {}));
	server.start(2026n, Generator.Flat);
	server.connect(1);
	const receive = () => {
		server.tick();
		for (const { data } of server.takeOutbox()) assert.notEqual(client.packet(data), -1);
	};
	server.packet(1, client.encodeHello(2));
	receive();
	const [px, py, pz] = client.spawn.map(Math.floor);
	const target = { ...hit(1), x: px + 2, y: py - 1, z: pz };
	const item = client.itemRegistry().find(item => item.name === "husk_spawn_egg")!;
	server.packet(1, client.encodeCreativeSetSlot(0, item.id, 2));
	server.packet(1, client.encodeSpawnEgg(target));
	receive();
	assert.equal(client.mobs.filter(mob => mob.kind === item.spawnMob).length, 1);
	assert.equal(client.getBlock(target.x, py, pz), air);
	assert.deepEqual(client.inventory[0], { item: item.id, count: 2, damage: 0 });
});

test("color textures resolve and stained glass preserves cutout coverage in the mips", () => {
	const layout = gameTextureLayout(core);
	for (const item of core.itemRegistry().filter(item => item.id >= 181 && item.id <= 196)) {
		const pixels = packTile(item.name);
		assert.notDeepEqual(pixels, packTile("bone_meal"), item.name);
		assert.ok(pixels.some((alpha, index) => index % 4 === 3 && alpha > 0), item.name);
	}
	for (const block of registry.slice(194)) {
		const pixels = packTile(block.texture);
		assert.notDeepEqual(pixels, missingTile, block.name);
		if (block.name.endsWith("_stained_glass")) {
			assert.ok(usesCutoutMips(layout, layout.names.indexOf(block.texture)), block.name);
			assert.ok(pixels.some((alpha, index) => index % 4 === 3 && alpha === 0), block.name);
		}
	}
});

test("crop states and farming items use distinct pack textures", () => {
	const crops = registry.filter(block => block.name === "wheat");
	assert.deepEqual(crops.map(block => block.stateName), Array.from({ length: 8 }, (_, age) => `wheat[age=${age}]`));
	assert.deepEqual(crops.map(block => block.texture), [
		"wheat_sprout", "wheat_sprout", "wheat_shoot", "wheat_shoot",
		"wheat_green", "wheat_green", "wheat_green", "wheat_ripe",
	]);
	assert.notDeepEqual(packTile("farmland_dry"), packTile("farmland_moist"));
	for (const name of ["wooden_hoe", "stone_hoe", "copper_hoe", "iron_hoe", "wheat_seeds", "wheat", "bread"]) {
		assert.equal(core.itemRegistry().find(item => item.name === name)?.texture, name);
		const pixels = packTile(name);
		assert.ok(pixels.some((value, i) => i % 4 === 3 && value === 0), name);
		assert.ok(pixels.some((value, i) => i % 4 === 3 && value === 255), name);
	}
});

const blockInfo = (name: string | undefined) => name === undefined ? undefined : registry[id(name)];

test("empty bucket targets only the source hit by the source-inclusive ray", () => {
	const target = hit(1);
	for (const name of ["flowing_water", "flowing_lava", "glass", "air", undefined]) {
		assert.equal(bucketTarget("bucket", target, () => blockInfo(name), false), null);
	}
	assert.equal(bucketTarget("bucket", null, () => blockInfo("water"), false), null);
	assert.deepEqual(bucketTarget("bucket", target, () => blockInfo("water"), false), [0, -2, 0]);
	assert.deepEqual(bucketTarget("bucket", target, () => blockInfo("lava"), false), [0, -2, 0]);
	assert.deepEqual([...core.encodeUseBucket(-1, -2, 3)], [15, 255, 255, 255, 255, 255, 255, 255, 254, 0, 0, 0, 3]);
});

test("filled bucket targets the adjacent air, flow, or short grass and respects block interaction", () => {
	const target = hit(5);
	for (const name of ["air", "flowing_water", "short_grass"]) {
		assert.deepEqual(bucketTarget("water_bucket", target, x => blockInfo(x === 0 ? "stone" : name), false), [1, -2, 0]);
	}
	for (const name of ["water", "glass", undefined]) {
		assert.equal(bucketTarget("water_bucket", target, x => blockInfo(x === 0 ? "stone" : name), false), null);
	}
	for (const name of ["crafting_table", "furnace", "chest"]) {
		const blockName = x => blockInfo(x === 0 ? name : "air");
		assert.equal(bucketTarget("water_bucket", target, blockName, false), null);
		assert.deepEqual(bucketTarget("water_bucket", target, blockName, true), [1, -2, 0]);
	}
	assert.equal(bucketTarget("water_bucket", null, () => blockInfo("air"), false), null);
	const flow = registry[id("flowing_water[level=1]")];
	assert.equal(pickBlockItem(flow, core.itemRegistry()), undefined);
	assert.deepEqual(placementState(registry, id("stone"), target, 0, x => x === 0 ? id("stone") : flow.first),
		{ x: 1, y: -2, z: 0, state: id("stone") });
	assert.notDeepEqual(packTile("bucket"), packTile("water_bucket"));
});

test("bucket ray passes through flow to water and lava sources", () => {
	const clientModule = new WebAssembly.Module(readFileSync(new URL("../wasm/client.wasm", import.meta.url)));
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	const server = ServerCore.fromModule(new WebAssembly.Module(readFileSync(new URL("../wasm/server.wasm", import.meta.url))));
	server.start(2026n, Generator.Flat);
	server.connect(1, false, [4.5, 80, 4.5]);
	server.packet(1, client.encodeHello(2));
	server.tick();
	for (const { data } of server.takeOutbox()) client.packet(data);
	assert.ok(client.predictBlock(5, 80, 4, stone));
	for (const [source, flow] of [["water", "flowing_lava"], ["lava", "flowing_water"]]) {
		assert.ok(client.predictBlock(2, 80, 4, id(`${flow}[level=1]`)));
		assert.ok(client.predictBlock(3, 80, 4, id(source)));
		const cast = heldName => client.raycast([1.5, 80.5, 4.5], [1, 0, 0], 6, usesFluidSourceRay(heldName));
		for (const held of [undefined, "iron_pickaxe", "water_bucket", "lava_bucket"]) {
			assert.equal(cast(held)?.x, 5, held);
		}
		const sourceHit = cast("bucket");
		assert.equal(sourceHit?.x, 3);
		assert.deepEqual(bucketTarget("bucket", sourceHit, (x, y, z) => registry[client.getBlock(x, y, z)], false), [3, 80, 4]);
	}
});

test("lava buckets place into air, flowing lava, or flowers", () => {
	const target = hit(5);
	for (const name of ["air", "flowing_lava", "flowing_water", "lava", "water", "obsidian", "yellow_flower"]) {
		const blockName = x => blockInfo(x === 0 ? "stone" : name);
		const allowed = name === "air" || name === "flowing_lava" || name === "yellow_flower";
		assert.deepEqual(bucketTarget("lava_bucket", target, blockName, false), allowed ? [1, -2, 0] : null);
	}
	assert.equal(bucketTarget("water_bucket", target, x => blockInfo(x === 0 ? "stone" : "flowing_lava"), false), null);
	const pixels = packTile("lava_bucket");
	assert.notDeepEqual(pixels, packTile("water_bucket"));
	assert.notDeepEqual(pixels, missingTile);
});

test("filled buckets can target a washable block directly or next to the hit face", () => {
	const target = hit(5);
	const washed = [...flowerNames, "short_grass", "wheat", "torch", "wall_torch",
		"carrots", "potatoes", "beetroots", "melon_vine", "pumpkin_vine",
		"fern", "dead_bush", "short_dry_grass", "brown_mushroom", "red_mushroom",
		"sunflower", "tall_grass", "large_fern", "rose_bush", "cactus_flower", "sugar_cane",
		"sweet_berry_bush", "lilac", "peony", "pink_petals", "wildflowers", "leaf_litter", "bush", "firefly_bush"];
	for (const block of registry) {
		assert.equal(block.washesAway, washed.includes(block.name) || isSapling(block.name), block.stateName);
		if (!block.washesAway) continue;
		for (const bucket of ["water_bucket", "lava_bucket"]) {
			assert.deepEqual(bucketTarget(bucket, target, () => block, false), [0, -2, 0]);
			assert.deepEqual(bucketTarget(bucket, target, x => x === 0 ? blockInfo("stone") : block, false), [1, -2, 0]);
		}
	}
});

test("right-click targets a sheep with shears and a clear aim", () => {
	const sheep = { id: 7, kind: 3 } as const;
	assert.equal(useEntityTarget("shears", sheep), sheep.id);
	assert.equal(useEntityTarget("shears", undefined), null);
	for (const held of [undefined, "bow", "bread", "oak_planks", "bucket"]) {
		assert.equal(useEntityTarget(held, sheep), null);
	}
});

test("right-click on sheep depends on the held item and age", () => {
	const adult = { id: 7, kind: 3, baby: false } as const;
	const lamb = { ...adult, baby: true };
	const dyes = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
		"light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"].map(color => `${color}_dye`);
	const rows: [string | undefined, boolean, boolean][] = [
		["shears", true, false], ["wheat", true, false], ["bone_meal", false, false], ["bread", false, false],
		["dye", false, false], [undefined, false, false],
		...dyes.map(dye => [dye, true, true] as [string, boolean, boolean]),
	];
	for (const [held, adultUses, lambUses] of rows) {
		assert.equal(useEntityTarget(held, adult), adultUses ? adult.id : null, `adult ${held}`);
		assert.equal(useEntityTarget(held, lamb), lambUses ? lamb.id : null, `lamb ${held}`);
	}
});

test("right-click feeds adult villagers and trades with employed adults", () => {
	const villager = { id: 8, kind: 10, baby: false, profession: 0 } as const;
	const employed = { ...villager, profession: 1 };
	const child = { ...villager, baby: true };
	assert.equal(useEntityTarget("bread", villager), villager.id);
	assert.equal(useEntityTarget("bread", employed), employed.id);
	assert.equal(useEntityTarget("bread", child), null);
	assert.equal(useEntityTarget("bread", undefined), null);
	assert.equal(useEntityTarget("shears", child), null);
	assert.equal(useEntityTarget("baked_potato", villager), null);
	assert.equal(useEntityTarget(undefined, villager), null);
	assert.equal(useEntityTarget(undefined, employed), employed.id);
});
