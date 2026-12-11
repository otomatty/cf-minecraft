import type { Vec3 } from "./math.ts";
import { EXPLOSION_SMOKE_SHADE, particleVertices, type Particle } from "./particles.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { CARRIED_GRASS_TOP_TINT, CARRIED_GRASS_SIDE_TINT, CARRIED_LEAVES_TINT, CARRIED_SHORT_GRASS_TINT, type BlockItemTint } from "./block-tints.ts";
import { aimedMob, fishingRodTip, fishingSprites, dropBlockFaces, flameVertices, mobInFrustum, mobVertices as renderMobVertices, prepareEntityModels, selectPlayerSkin, interpolateEntity, ITEM_VERTEX_FLOATS, itemVertices, limitRenderItems, MAX_RENDER_ITEMS, mobBeforeBlock, playerBeforeTargets, type RenderMob, type RenderItem, type RenderPlayer, type RenderSprite } from "./entities.ts";
import { MAX_CUSTOM_SKINS, normalizeSkin, PlayerSkinCache } from "./mobs/player-skins.ts";
import { entityPoses, mobNames } from "./mobs/catalog.ts";
import { resolveGeometry } from "./mobs/model.ts";
import { missingTile } from "./textures.ts";
import { decodedFixturePack } from "../../test/texture-pack-fixture.mjs";
import { projectPlayerName } from "./player-names.ts";
import { frustumPlanes, viewProjection } from "./math.ts";
import { ACTIONS, defaultSettings, loadSettings, SETTINGS_KEY } from "./input-settings.ts";

const fixture = await decodedFixturePack();
const models = prepareEntityModels(fixture.entities);
const fixtureMobs = mobNames.map(name => fixture.entities.get(name)!);
const steve = { kind: "steve", model: "classic", hash: null } as const;
const mobVertices = (...args: Parameters<typeof renderMobVertices> extends [unknown, ...infer Rest] ? Rest : never) =>
	renderMobVertices(models, ...args);

test("drop defaults to Q and old preferences migrate without losing assigned Q", () => {
	assert.ok(ACTIONS.includes("drop")); assert.equal(defaultSettings().keys.drop,"KeyQ");
	const old = { ...defaultSettings(), keys: { ...defaultSettings().keys, forward:"KeyQ" } };
	const { drop: _drop, ...keys } = old.keys;
	let saved = JSON.stringify({ ...old, keys });
	const loaded = loadSettings({ getItem: key => key === SETTINGS_KEY ? saved : null, setItem: (_key,value) => { saved=value; },removeItem: () => {} });
	assert.equal(loaded.keys.forward,"KeyQ"); assert.notEqual(loaded.keys.drop,"KeyQ"); assert.deepEqual(JSON.parse(saved),loaded);
});
test("entity interpolation clamps tick boundaries and keeps border precision", () => {
	const a=[29999998,2,-29999998],b=[29999998.25,3,-29999998.5];
	assert.deepEqual(interpolateEntity(a,b,-5),a); assert.deepEqual(interpolateEntity(a,b,100),b);
	assert.deepEqual(interpolateEntity(a,b,25),[29999998.125,2.5,-29999998.25]);
});

test("mob frustum culling keeps partial models at the edge in camera-relative coordinates", () => {
	const eye = [29999980, 70, -29999980] as const;
	const planes = frustumPlanes(viewProjection(0, 0, 90, 1, 0.05, 32));
	const mob: RenderMob = { kind: 0, position: [eye[0], eye[1], eye[2] + 4], yaw: 0, moving: false, hurt: false, light: [15, 0] };
	assert.equal(mobInFrustum(mob, eye, planes), true);
	assert.equal(mobInFrustum({ ...mob, position: [eye[0] + 4.2, eye[1], eye[2] + 4] }, eye, planes), true);
	assert.equal(mobInFrustum({ ...mob, position: [eye[0] + 7, eye[1], eye[2] + 4] }, eye, planes), false);
	assert.equal(mobInFrustum({ ...mob, position: [eye[0], eye[1], eye[2] - 2] }, eye, planes), false);
});

test("player skin keeps native dimensions and paints every fixture humanoid face", () => {
	const player = fixture.entities.get("player")!;
	const { texture } = player;
	assert.equal(texture.width, 64);
	assert.equal(texture.height, 64);
	assert.equal(models.skins[models.player.layer], texture);
	const { pixels } = texture;
	for (const bone of player.bones) {
		for (const { uv, size: [w, h, d] } of bone.cubes ?? []) {
			assert.ok(Array.isArray(uv));
			const [u, v] = uv;
			const overlay = ["hat", "jacket", "leftSleeve", "rightSleeve", "leftPants", "rightPants"].includes(bone.name);
			for (const [x, y, width, height] of [[u + d, v, w, d], [u + d + w, v, w, d],
				...[[0, d], [d, w], [d + w, d], [2 * d + w, w]].map(([dx, width]) => [u + dx, v + d, width, h])]) {
				for (let row = y; row < y + height; row++) {
					for (let col = x; col < x + width; col++) {
					assert.equal(pixels[(row * texture.width + col) * 4 + 3], overlay ? (row === y && col === x ? 128 : 0) : 255,
						`${bone.name} at ${col},${row}`);
					}
				}
			}
		}
	}
	const pixel = (x: number, y: number) => [...pixels.subarray((y * texture.width + x) * 4, (y * texture.width + x) * 4 + 3)];
	const [red, green, blue] = pixel(22, 23);
	assert.ok(green > blue && blue > red, "green jacket");
	assert.notDeepEqual(pixel(9, 12), pixel(11, 12), "visible eyes");
});

test("player head pitches independently and arms swing opposite their legs", () => {
	const pose: RenderPlayer = { id: 1, name: "Test", position: [0, 0, 0], yaw: 0, pitch: 0, moving: false, light: [15, 4], skin: steve };
	const strideTime = 50 * Math.PI;
	const rest = mobVertices([pose], [0, 0, 0], strideTime);
	const pitched = mobVertices([{ ...pose, pitch: 35 }], [0, 0, 0], strideTime);
	const walking = mobVertices([{ ...pose, moving: true }], [0, 0, 0], strideTime);
	const cube = 36 * 9;
	assert.equal(rest.length, 12 * cube);
	assert.equal(rest[6], models.player.layer);
	assert.equal(Math.max(...component(rest, 1)), Math.fround(1.8));
	assert.equal(rest[7], 4.5 / 16);
	assert.equal(rest[8], 15.5 / 16);
	assert.deepEqual(rest.slice(0, cube), pitched.slice(0, cube));
	assert.deepEqual(rest.slice(2 * cube, 6 * cube), pitched.slice(2 * cube, 6 * cube));
	assert.notDeepEqual(rest.slice(6 * cube, 7 * cube), pitched.slice(6 * cube, 7 * cube), "hat follows the head");
	assert.deepEqual(rest.slice(7 * cube), pitched.slice(7 * cube));
	const mean = (vertices: Float32Array, start: number, count: number, axis: number) => {
		let sum = 0;
		for (let i = start; i < start + count; i++) sum += vertices[i * 9 + axis];
		return sum / count;
	};
	assert.ok(mean(pitched, 42, 6, 1) < mean(rest, 42, 6, 1), "front of the head tilts down");
	assert.deepEqual(rest.slice(0, 2 * cube), walking.slice(0, 2 * cube));
	const swing = (bone: number) => mean(walking, bone * 36, 36, 2) - mean(rest, bone * 36, 36, 2);
	assert.ok(swing(2) * swing(4) < 0 && swing(3) * swing(5) < 0 && swing(2) * swing(3) < 0);
	assert.ok(swing(2) * swing(8) > 0 && swing(3) * swing(9) > 0 &&
		swing(4) * swing(10) > 0 && swing(5) * swing(11) > 0, "sleeves and pants follow their limbs");
});

test("legacy skin flips each right limb face onto the corresponding left limb", () => {
	const source = new Uint8Array(64 * 32 * 4);
	for (let y = 0; y < 32; y++) for (let x = 0; x < 64; x++) {
		source.set([x, y, x ^ y, 255], (y * 64 + x) * 4);
	}
	const skin = normalizeSkin(source, 32);
	const pixel = (x: number, y: number) => [...skin.subarray((y * 64 + x) * 4, (y * 64 + x) * 4 + 4)];
	assert.equal(skin.length, 64 * 64 * 4);
	assert.deepEqual(skin.slice(0, source.length), source);
	for (const [right, left] of [[0, 16], [40, 32]]) {
		for (const [dx, dy, sx, sy, height] of [[0, 4, 8, 4, 12], [4, 4, 4, 4, 12], [8, 4, 0, 4, 12],
			[12, 4, 12, 4, 12], [4, 0, 4, 0, 4], [8, 0, 8, 0, 4]]) {
			for (let row = 0; row < height; row++) for (let col = 0; col < 4; col++) {
				const x = right + sx + 3 - col, y = 16 + sy + row;
				assert.deepEqual(pixel(left + dx + col, 48 + dy + row), [x, y, x ^ y, 255]);
			}
		}
	}
	for (let y = 32; y < 64; y++) for (let x = 0; x < 64; x++) {
		const onLeftLimb = (y >= 52 && x >= 16 && x < 48) || (y >= 48 && y < 52 &&
			((x >= 20 && x < 28) || (x >= 36 && x < 44)));
		if (!onLeftLimb) assert.deepEqual(pixel(x, y), [0, 0, 0, 0]);
	}
});

test("skin normalization forces alpha on base faces while preserving overlay and unused pixels", () => {
	const source = new Uint8Array(64 * 64 * 4);
	const alphas = [0, 127, 128, 255];
	for (let i = 0; i < source.length; i += 4) source.set([3, 17, 59, alphas[i / 4 % alphas.length]], i);
	const skin = normalizeSkin(source, 64);
	const base = [[8, 0, 24, 8], [0, 8, 32, 16], [4, 16, 12, 20], [20, 16, 36, 20], [44, 16, 52, 20],
		[0, 20, 16, 32], [16, 20, 40, 32], [40, 20, 56, 32],
		[20, 48, 28, 52], [36, 48, 44, 52], [16, 52, 48, 64]];
	for (let y = 0; y < 64; y++) for (let x = 0; x < 64; x++) {
		const i = (y * 64 + x) * 4;
		const opaque = base.some(([x0, y0, x1, y1]) => x >= x0 && x < x1 && y >= y0 && y < y1);
		assert.deepEqual([...skin.subarray(i, i + 4)], [3, 17, 59, opaque ? 255 : source[i + 3]], `${x},${y}`);
		assert.equal(source[i + 3], alphas[x % alphas.length]);
	}
});

test("player skin selection uses the pack arm model and falls back until the custom layer is ready", () => {
	const alex = { kind: "alex", model: "slim", hash: null } as const;
	const layer = { layer: 0, legacy: false };
	assert.deepEqual(selectPlayerSkin(models, steve, layer), { model: models.player, layer: models.player.layer, custom: false });
	assert.deepEqual(selectPlayerSkin(models, alex, layer), { model: models.slimPlayer, layer: models.slimPlayer.layer, custom: false });
	for (const [model, fallback, customModel] of [["classic", models.player, models.customClassic],
		["slim", models.slimPlayer, models.customSlim]] as const) {
		const skin = { kind: "custom", model, hash: "a".repeat(64) } as const;
		assert.deepEqual(selectPlayerSkin(models, skin), { model: fallback, layer: fallback.layer, custom: false });
		const selected = selectPlayerSkin(models, skin, layer);
		assert.deepEqual(selected, { model: customModel, layer: 0, custom: true });
		const pose: RenderPlayer = { id: 1, name: "Test", position: [0, 0, 0], yaw: 0, pitch: 0, moving: false, light: [15, 0], skin };
		const data = mobVertices([pose], [0, 0, 0], 0, undefined, new Map([[pose.id, selected]]));
		assert.equal(data.length, 12 * 36 * 9);
		assert.ok(component(data, 6).every(layer => layer === 0));
		assert.equal(Math.max(...component(data, 4)), 1, "custom UVs use the 64-pixel image height");
	}
	const incomplete = new Map(fixture.entities);
	incomplete.delete("player/slim");
	assert.equal(selectPlayerSkin(prepareEntityModels(incomplete), alex).model.layer, models.player.layer);
});

test("a slim player using a legacy skin samples the classic UV widths on the slim arm geometry", () => {
	const skin = { kind: "custom", model: "slim", hash: "a".repeat(64) } as const;
	const modern = selectPlayerSkin(models, skin, { layer: 0, legacy: false });
	const legacy = selectPlayerSkin(models, skin, { layer: 0, legacy: true });
	for (const name of ["rightArm", "leftArm"]) {
		const arm = (draw: typeof modern) => draw.model.bones.find(({ bone }) => bone.name === name)!.cubes[0];
		assert.deepEqual(arm(legacy).points, arm(modern).points);
		const frontWidth = (draw: typeof modern) => {
			const u = arm(draw).vertices.slice(6, 12).map(vertex => vertex.u);
			return (Math.max(...u) - Math.min(...u)) * 64;
		};
		assert.equal(frontWidth(legacy), 4);
		assert.equal(frontWidth(modern), 3);
	}
});

test("classic player draws the inherited hat once and uses the dedicated left limb UVs", () => {
	const asset = fixture.entities.get("player")!;
	const bones = asset.bones.map(bone => {
		if (bone.name === "hat") return { ...bone, neverRender: true, cubes: [bone.cubes![0], bone.cubes![0]] };
		if (bone.name !== "leftArm" && bone.name !== "leftLeg") return bone;
		const [cube] = bone.cubes!;
		const uv = bone.name === "leftArm" ? [40, 16] as const : [0, 16] as const;
		return { ...bone, mirror: true, cubes: [{ ...cube, uv }, cube] };
	});
	const assets = new Map(fixture.entities);
	assets.set("player", { ...asset, bones });
	const prepared = prepareEntityModels(assets);
	assert.deepEqual(prepared.player.bones.map(bone => bone.cubes), models.player.bones.map(bone => bone.cubes));
});

const skinHash = (index: number) => index.toString(16).padStart(64, "0");
const skinRequestsSettled = () => new Promise<void>(resolve => setImmediate(resolve));

test("skin cache shares pending and ready hashes, caps uploads, and reuses the least recently used unpinned layer", async () => {
	const requests: string[] = [];
	const uploads: number[] = [];
	const cache = new PlayerSkinCache(layer => uploads.push(layer), async url => {
		requests.push(String(url));
		return new Response();
	}, async () => ({ pixels: new Uint8Array(64 * 64 * 4), legacy: false }));
	const hashes = Array.from({ length: MAX_CUSTOM_SKINS + 1 }, (_, i) => skinHash(i));
	const visible = new Set(hashes);
	assert.equal(cache.layersFor(visible).size, 0);
	assert.equal(cache.layersFor(visible).size, 0);
	await skinRequestsSettled();
	assert.deepEqual(requests, hashes.slice(0, MAX_CUSTOM_SKINS).map(hash => `/api/skins/${hash}.png`));
	assert.equal(new Set(uploads).size, MAX_CUSTOM_SKINS);
	const ready = cache.layersFor(visible);
	assert.equal(ready.size, MAX_CUSTOM_SKINS);
	assert.equal(requests.length, MAX_CUSTOM_SKINS);
	const oldest = ready.get(hashes[1])?.layer;
	assert.ok(cache.layersFor(new Set([hashes[0]])).has(hashes[0]));
	const last = hashes.at(-1)!;
	assert.equal(cache.layersFor(new Set([last, hashes[0]])).size, 1);
	await skinRequestsSettled();
	assert.equal(cache.layersFor(new Set([last])).get(last)?.layer, oldest);
	assert.equal(requests.at(-1), `/api/skins/${last}.png`);
	assert.equal(requests.length, MAX_CUSTOM_SKINS + 1);
	cache.dispose();
});

test("failed skin requests use the pack fallback and retry after 60 seconds", async () => {
	const hash = skinHash(1), hashes = new Set([hash]);
	const skin = { kind: "custom", model: "slim", hash } as const;
	let now = 0, requests = 0;
	const cache = new PlayerSkinCache(() => {}, async () =>
		++requests === 1 ? new Response(null, { status: 404 }) : new Response(),
	async () => ({ pixels: new Uint8Array(64 * 64 * 4), legacy: false }), () => now);
	const selected = () => selectPlayerSkin(models, skin, cache.layersFor(hashes).get(hash));
	assert.equal(selected().model, models.slimPlayer);
	await skinRequestsSettled();
	now = 59_999;
	assert.equal(selected().model, models.slimPlayer);
	assert.equal(requests, 1);
	now = 60_000;
	assert.equal(selected().model, models.slimPlayer);
	assert.equal(requests, 2);
	await skinRequestsSettled();
	assert.equal(selected().model, models.customSlim);
	cache.dispose();
});

test("player name projects above the feet and clips to the visible 32-block range", () => {
	const eye = [29999980, 70, -29999980] as const;
	const matrix = viewProjection(0, 0, 70, 16 / 9, 0.05, 512);
	const point = (x: number, y: number, z: number) =>
		projectPlayerName([eye[0] + x, eye[1] + y, eye[2] + z], eye, matrix);
	assert.deepEqual(point(0, -2.1, 4)?.map(value => Math.round(value * 1000)), [500, 500]);
	const upperLeft = point(1, -1.62, 4);
	assert.ok(upperLeft && upperLeft[0] < 0.5 && upperLeft[1] < 0.5);
	assert.ok(point(0, -2.1, 32));
	assert.equal(point(0, -2.1, 33), null);
	assert.equal(point(0, -2.1, -4), null);
	assert.equal(point(0, -2.1, 0.01), null);
	assert.equal(point(10, -2.1, 4), null);
	assert.equal(point(0, 8, 4), null);
});

test("cow targeting uses the nearest forward hitbox within reach", () => {
	const origin = [0, 1.62, 0];
	const dir = [0, 0, 1];
	const near = { id: 1, kind: 0, position: [0, 0.5, 2] } as const;
	const far = { id: 2, kind: 0, position: [0, 0.5, 4] } as const;
	assert.deepEqual(aimedMob(origin, dir, [near], 5), { id: 1, distance: 1.55 });
	assert.equal(aimedMob(origin, dir, [far, near], 5)?.id, near.id);
	assert.equal(aimedMob(origin, dir, [
		{ id: 3, kind: 0, position: [0, 0.5, -2] },
		{ id: 4, kind: 0, position: [0, 0.5, 5.5] },
		{ id: 5, kind: 0, position: [0.5, 0.5, 2] },
		{ id: 6, kind: 0, position: [0, 0, 2] },
	], 5), null);
});

test("cow targeting gives the block priority at or before its hitbox", () => {
	const cow = { id: 1, kind: 0, position: [0.5, 0, 3.5] } as const;
	const origin = [0.5, 1, 6], dir = [0, 0, -1];
	const block = { x: 0, y: 0, z: 4, face: 3, hitY: 1, min: [0, 0, 0], max: [1, 1, 1] } as const;
	assert.equal(mobBeforeBlock(origin, dir, [cow], 5, block), null);
	assert.equal(mobBeforeBlock(origin, dir, [cow], 5, { ...block, z: 2 }), cow.id);
	const tiedCow = { id: 2, kind: 0, position: [0.5, 0, 1.55] } as const;
	assert.equal(mobBeforeBlock(origin, dir, [tiedCow], 5, { ...block, z: 1 }), null);
});
test("left-click targeting requires the player to be in reach and before both a mob and a block", () => {
	const origin = [0.5, 1.6, 0], dir = [0, 0, 1];
	const player = { id: 4, position: [0.5, 0, 3.5] } as const;
	const zombie = { id: 4, kind: 4, position: [0.5, 0, 4.5] } as const;
	const block = { x: 0, y: 1, z: 4, face: 2, hitY: 0.6, min: [0, 0, 0], max: [1, 1, 1] } as const;
	assert.equal(playerBeforeTargets(origin, dir, [player], [zombie], 5, block), player.id);
	assert.equal(playerBeforeTargets(origin, dir, [player], [zombie], 5, { ...block, z: 3 }), null);
	assert.equal(playerBeforeTargets(origin, dir, [player], [{ ...zombie, position: [0.5, 0, 2.5] }], 5, block), null);
	assert.equal(playerBeforeTargets(origin, dir, [player], [], 3, null), null);
	assert.equal(playerBeforeTargets([0.81, 1.6, 0], dir, [player], [], 5, null), null);
	assert.equal(playerBeforeTargets([0.5, 1.81, 0], dir, [player], [], 5, null), null);
});

test("a ray above the pig's hitbox can still hit a cow", () => {
	const pig = { id: 1, kind: 1, position: [0, 0, 2] } as const;
	const cow = { id: 2, kind: 0, position: [0, 0, 3] } as const;
	const dir = [0, 0, 1];
	assert.equal(mobBeforeBlock([0.44, 1, 0], dir, [pig, cow], 5, null), cow.id);
	assert.deepEqual(aimedMob([0.44, 0.9, 0], dir, [pig, cow], 5), { id: pig.id, distance: 1.55 });
	assert.equal(aimedMob([0.46, 0.9, 0], dir, [pig, cow], 5), null);
});

test("sheep targeting uses a 0.9 by 1.3 foot-centered hitbox", () => {
	const sheep = { id: 1, kind: 3, position: [0, 0, 2] } as const;
	const pig = { id: 2, kind: 1, position: [0, 0, 2] } as const;
	const dir = [0, 0, 1];
	assert.deepEqual(aimedMob([0, 1.2, 0], dir, [sheep], 5), { id: sheep.id, distance: 1.55 });
	assert.equal(aimedMob([0, 1.2, 0], dir, [pig], 5), null);
	assert.deepEqual(aimedMob([0.45, 0.5, 0], dir, [sheep], 5), { id: sheep.id, distance: 1.55 });
	assert.equal(aimedMob([0.451, 0.5, 0], dir, [sheep], 5), null);
	assert.equal(aimedMob([-0.451, 0.5, 0], dir, [sheep], 5), null);
	assert.deepEqual(aimedMob([0, 1.3, 0], dir, [sheep], 5), { id: sheep.id, distance: 1.55 });
	assert.equal(aimedMob([0, 1.301, 0], dir, [sheep], 5), null);
	assert.equal(aimedMob([0, -0.001, 0], dir, [sheep], 5), null);
	assert.equal(aimedMob([0, 0.5, 0], dir, [sheep], 1.54), null);
});

test("chicken targeting uses a 0.4 by 0.7 foot-centered hitbox", () => {
	const chicken = { id: 1, kind: 2, position: [0, 0, 2] } as const;
	const pig = { id: 2, kind: 1, position: [0, 0, 3] } as const;
	const dir = [0, 0, 1];
	assert.deepEqual(aimedMob([0.2, 0.7, 0], dir, [chicken], 5), { id: chicken.id, distance: 1.8 });
	assert.equal(mobBeforeBlock([0.201, 0.7, 0], dir, [chicken, pig], 5, null), pig.id);
	assert.equal(aimedMob([0, 0.701, 0], dir, [chicken], 5), null);
	assert.equal(aimedMob([0, -0.001, 0], dir, [chicken], 5), null);
	assert.equal(aimedMob([0, 0.5, 0], dir, [chicken], 1.79), null);
});

test("cube vertices remain camera relative, bounded, and use lightmap coordinates", () => {
	const vertices=itemVertices([{position:[29999998,1,-29999998],texture:7,light:[15,3]}],[29999998,1,-29999998],0);
	assert.equal(vertices.length,36*ITEM_VERTEX_FLOATS);
	for(let i=0;i<vertices.length;i+=ITEM_VERTEX_FLOATS) {
		assert.ok(Math.abs(vertices[i])<=0.125); assert.ok(Math.abs(vertices[i+2])<=0.125);
		assert.equal(vertices[i+6],7); assert.equal(vertices[i+7],3.5/16); assert.equal(vertices[i+8],15.5/16);
	}
});

test("only biome-tinted block faces carry a tint on drop vertices", async () => {
	const { readFileSync } = await import("node:fs");
	const { ClientCore } = await import("./client-core.ts");
	const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const registry = core.blockRegistry();
	const textures = core.textureNames();
	const items = core.itemRegistry();
	const cell: BlockItemTint = { grass: [72, 170, 74], leaves: [53, 145, 71] };
	for (const [name, faceColors] of [
		["grass_block", [undefined, cell.grass, cell.grass, cell.grass, cell.grass, cell.grass]],
		["oak_leaves", Array(6).fill(cell.leaves)],
		["short_grass", Array(6).fill(cell.grass)],
		["stone", Array(6).fill(undefined)],
		["water_bucket", Array(2).fill(undefined)],
	] as const) {
		const item = items.find(item => item.name === name)!;
		const blockFaces = dropBlockFaces(item, registry, textures);
		const layer = textures.indexOf(item.texture ?? registry[item.block!].texture);
		const vertices = itemVertices([{
			position: [0, 0, 0], texture: layer, light: [15, 0], flat: item.texture !== null, blockFaces, cellTint: cell,
		}], [0, 0, 0], 0);
		assert.equal(vertices.length, faceColors.length * 6 * ITEM_VERTEX_FLOATS, name);
		for (let i = 0; i < vertices.length; i += ITEM_VERTEX_FLOATS) {
			const face = Math.floor(i / (6 * ITEM_VERTEX_FLOATS));
			const rgb = faceColors[face];
			const tint = vertices[i + 9];
			assert.equal(vertices[i + 6], name === "grass_block" ? textures.indexOf(registry[item.block!].faces[face]) : layer);
			if (rgb) assert.deepEqual([0, 8, 16].map(shift => ((tint - 1) >>> shift) & 255), rgb);
			else assert.equal(tint, 0);
		}
		if (!blockFaces) continue;
		const fallback = itemVertices([{ position: [0, 0, 0], texture: layer, light: [15, 0], blockFaces }], [0, 0, 0], 0);
		const colors = name === "grass_block" ? [undefined, CARRIED_GRASS_TOP_TINT, ...Array(4).fill(CARRIED_GRASS_SIDE_TINT)]
			: Array(6).fill(name === "oak_leaves" ? CARRIED_LEAVES_TINT : CARRIED_SHORT_GRASS_TINT);
		for (const [face, rgb] of colors.entries()) {
			const tint = fallback[face * 6 * ITEM_VERTEX_FLOATS + 9];
			if (rgb) assert.deepEqual([0, 8, 16].map(shift => ((tint - 1) >>> shift) & 255), [...rgb]);
			else assert.equal(tint, 0);
		}
	}
});

test("WASM entity records expose unsigned IDs, current/previous positions and count changes", async () => {
	const { readFileSync } = await import("node:fs");
	const { ClientCore, S2C } = await import("./client-core.ts");
	const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const id = 0x80000001;
	const spawn = new Uint8Array(35), view = new DataView(spawn.buffer);
	spawn[0] = S2C.EntitySpawn;
	view.setUint32(1, id); spawn[5] = 0; view.setUint16(6, 1); spawn[8] = 3;
	view.setFloat64(11, 29999998.25); view.setFloat64(19, 2.5); view.setFloat64(27, -3.25);
	assert.equal(core.packet(spawn), S2C.EntitySpawn);
	assert.deepEqual(core.entities, [{ id, item: 1, count: 3, damage: 0, position: [29999998.25, 2.5, -3.25], previous: [29999998.25, 2.5, -3.25] }]);
	const move = new Uint8Array(29), moved = new DataView(move.buffer);
	move[0] = S2C.EntityMove; moved.setUint32(1, id);
	moved.setFloat64(5, 29999998.5); moved.setFloat64(13, 2); moved.setFloat64(21, -4);
	core.packet(move);
	const count = new Uint8Array(6); count[0] = S2C.EntityCount; new DataView(count.buffer).setUint32(1, id); count[5] = 2;
	core.packet(count);
	assert.deepEqual(core.entities[0], { id, item: 1, count: 2, damage: 0, position: [29999998.5, 2, -4], previous: [29999998.25, 2.5, -3.25] });
	const drop = core.encodeDropItem([0.25, -0.5, 1]);
	assert.equal(drop[0], 6); assert.equal(drop.length, 13); assert.equal(new DataView(drop.buffer).getFloat32(5), -0.5);
	const remove = new Uint8Array(5); remove[0] = S2C.EntityRemove; new DataView(remove.buffer).setUint32(1, id);
	core.packet(remove); assert.deepEqual(core.entities, []);
});


test("render items are capped before vertex generation and preserve input order", () => {
	const items: RenderItem[] = Array.from({ length: 1100 }, (_, i) => ({ position: [i, 1, 0], texture: 0, light: [15, 0] }));
	const limited = limitRenderItems(items);
	assert.equal(limited.length, MAX_RENDER_ITEMS);
	assert.equal(limited[0], items[0]);
	assert.equal(limited[MAX_RENDER_ITEMS - 1], items[MAX_RENDER_ITEMS - 1]);
	assert.equal(items.length, 1100);
	assert.equal(itemVertices(limited, [0, 0, 0], 0).byteLength, MAX_RENDER_ITEMS * 36 * ITEM_VERTEX_FLOATS * 4);
	assert.deepEqual(limitRenderItems([]), []);
	assert.deepEqual(limitRenderItems(items.slice(0, 3)), items.slice(0, 3));
	assert.equal(limitRenderItems(items.slice(0, MAX_RENDER_ITEMS)).length, MAX_RENDER_ITEMS);
});


test("fishing sprites reserve space ahead of drops and held items", () => {
	const eye: Vec3 = [0, 0, 0];
	const fishingArt = fishingSprites({
		position: [0, 0, 5], tip: [1, -0.5, 1], texture: 7, biting: false, light: [15, 0],
	}, eye, [1, 0, 0], [0, 1, 0]);
	assert.equal(fishingArt.length, 2);
	const heldItems = [{ ...fishingArt[0], texture: 8 }];
	const drop: RenderItem = { position: [0, 0, 0], texture: 0, light: [15, 0], flat: true };
	for (const dropCount of [MAX_RENDER_ITEMS, MAX_RENDER_ITEMS + 1, MAX_RENDER_ITEMS - 3]) {
		const items = Array<RenderItem>(dropCount).fill(drop);
		const limited = limitRenderItems(items, fishingArt.length);
		const vertices = itemVertices(limited, eye, 0, [...fishingArt, ...heldItems]);
		const shades = component(vertices, 5, ITEM_VERTEX_FLOATS);
		const textures = component(vertices, 6, ITEM_VERTEX_FLOATS);
		assert.equal(limited.length, Math.min(dropCount, MAX_RENDER_ITEMS - 2));
		assert.equal(textures.length, MAX_RENDER_ITEMS * 12);
		assert.equal(textures.filter((texture, i) => texture === 7 && shades[i] === 1).length, 12);
		assert.equal(textures.filter((texture, i) => texture === 7 && shades[i] === -1).length, 12);
		assert.equal(textures.filter(texture => texture === 8).length, dropCount === MAX_RENDER_ITEMS - 3 ? 12 : 0);
	}
	assert.equal(limitRenderItems([drop], MAX_RENDER_ITEMS + 1).length, 0);
});

test("non-block drops are rotating double-sided planes with full sprite UVs", () => {
	const item: RenderItem = { position: [3, 4, 5], texture: 28, light: [15, 0], flat: true };
	const vertices = itemVertices([item], [0, 0, 0], 0);
	assert.equal(vertices.length, 12 * ITEM_VERTEX_FLOATS);
	for (let i = 0; i < vertices.length; i += ITEM_VERTEX_FLOATS) {
		assert.equal(vertices[i + 2], 5);
		assert.equal(vertices[i + 6], 28);
	}
	for (let side = 0; side < 2; side++) {
		const start = side * 6 * ITEM_VERTEX_FLOATS;
		assert.deepEqual(new Set(Array.from({ length: 6 }, (_, i) => `${vertices[start + i * ITEM_VERTEX_FLOATS + 3]}:${vertices[start + i * ITEM_VERTEX_FLOATS + 4]}`)), new Set(["0:0", "0:1", "1:0", "1:1"]));
		const a = start, b = start + ITEM_VERTEX_FLOATS, c = start + 2 * ITEM_VERTEX_FLOATS;
		const normalZ = (vertices[b] - vertices[a]) * (vertices[c+1] - vertices[a+1]) - (vertices[b+1] - vertices[a+1]) * (vertices[c] - vertices[a]);
		assert.ok(side === 0 ? normalZ > 0 : normalZ < 0);
	}
	const rotated = itemVertices([item], [0, 0, 0], Math.PI * 1000);
	assert.notEqual(rotated[2], vertices[2]);
});

const boxFloats = 36 * 9;
const quarterStride = Math.PI * 50;
const modelScale = 1 / 16;

function component(vertices: Float32Array, index: number, stride = 9) {
	return vertices.filter((_, i) => i % stride === index);
}

test("mob frustum culling keeps the extended leg of a walking cow", () => {
	const cow: RenderMob = { kind: 0, position: [0, 0, 0], yaw: 0, moving: true, hurt: false, light: [15, 0] };
	const tip = Math.min(...component(mobVertices([cow], cow.position, quarterStride), 2));
	const planes = new Float32Array(24);
	planes.set([0, 0, -1, tip + 0.01]);
	assert.equal(mobInFrustum(cow, cow.position, planes), true);
});

test("fish swing only their tail when swimming, with a half-second period", () => {
	for (const kind of [18, 19, 20] as const) {
		const fish: RenderMob = { kind, position: [0, 0, 0], yaw: 0, moving: true, swimming: true, hurt: false, light: [15, 0] };
		const still = mobVertices([{ ...fish, swimming: false }], fish.position, 125);
		const left = mobVertices([fish], fish.position, 125);
		const right = mobVertices([fish], fish.position, 375);
		assert.deepEqual(left, mobVertices([fish], fish.position, 625));
		assert.deepEqual(still.slice(0, boxFloats), left.slice(0, boxFloats));
		assert.notDeepEqual(left.slice(boxFloats), still.slice(boxFloats));
		assert.notDeepEqual(left.slice(boxFloats), right.slice(boxFloats));
		assert.notDeepEqual(left, mobVertices([{ ...fish, yaw: 90 }], fish.position, 125));
	}
});

test("mobs stand on the ground at model scale and use the skin for their protocol kind", () => {
	assert.deepEqual(mobNames, ["cow", "pig", "chicken", "sheep", "zombie", "skeleton", "creeper", "spider", "squid", "bat", "villager",
		"husk", "stray", "drowned", "cave_spider", "mooshroom", "glow_squid", "zombie_villager", "cod", "salmon", "pufferfish"]);
	for (const kind of [0, 1, 2, 3, 4, 5, 6, 7] as const) {
		const mob: RenderMob = { kind, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 3] };
		const asset = fixtureMobs[kind];
		const still = mobVertices([mob], [0, 0, 0], 0);
		const hurt = mobVertices([{ ...mob, hurt: true }], [0, 0, 0], 0);
		const cubes = asset.bones.flatMap(bone => bone.cubes ?? []);
		assert.equal(still.length, cubes.length * boxFloats);
		assert.equal(Math.min(...component(still, 1)), 0);
		const height = Math.max(...component(still, 1));
		if (kind === 7) assert.ok(height > 0.8 && height <= 0.9);
		else {
			const top = Math.max(...cubes.map(cube => cube.origin[1] + cube.size[1]));
			const bottom = Math.min(...cubes.map(cube => cube.origin[1]));
			assert.equal(height, Math.fround((top - bottom) * modelScale));
		}
		for (let i = 0; i < still.length; i += 9) {
			assert.equal(still[i + 6], models.mobs[kind].layer);
			assert.equal(still[i + 7], 3.5 / 16);
			assert.equal(still[i + 8], 15.5 / 16);
			assert.equal(still[i + 5], -hurt[i + 5]);
			assert.ok(still[i + 3] >= 0 && still[i + 3] <= asset.texture.width / models.width);
			assert.ok(still[i + 4] >= 0 && still[i + 4] <= Math.fround(asset.texture.height / models.height));
		}
	}
});

test("a chicken keeps its model scale above the hitbox", () => {
	const chicken: RenderMob = { kind: 2, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 0] };
	const vertices = mobVertices([chicken], [0, 0, 0], 0);
	const height = Math.max(...component(vertices, 1));
	assert.equal(height, 15 / 16);
	assert.ok(height > 0.7);
});

test("classic, slim and custom player models still fit the hitbox height at rest", () => {
	const alex = { kind: "alex", model: "slim", hash: null } as const;
	const customSkin = { kind: "custom", hash: "a".repeat(64) } as const;
	for (const [skin, customLayer] of [
		[steve, undefined],
		[alex, undefined],
		[{ ...customSkin, model: "classic" }, { layer: 0, legacy: false }],
		[{ ...customSkin, model: "slim" }, { layer: 0, legacy: false }],
		[{ ...customSkin, model: "slim" }, { layer: 0, legacy: true }],
	] as const) {
		const pose: RenderPlayer = { id: 1, name: "Test", position: [0, 0, 0], yaw: 0, pitch: 0, moving: false, light: [15, 0], skin };
		const selected = selectPlayerSkin(models, skin, customLayer);
		assert.equal(selected.custom, Boolean(customLayer));
		const playerSkins = customLayer ? new Map([[pose.id, selected]]) : undefined;
		const y = component(mobVertices([pose], [0, 0, 0], 0, undefined, playerSkins), 1);
		assert.equal(Math.min(...y), 0);
		assert.equal(Math.max(...y), Math.fround(1.8));
	}
});

test("the spider faces its yaw, sweeps eight legs in alternating directions, and draws its red eyes", () => {
	const spider: RenderMob = { kind: 7, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 3] };
	const still = mobVertices([spider], [0, 0, 0], 0);
	const turned = mobVertices([{ ...spider, yaw: 180 }], [0, 0, 0], 0);
	const head = (vertices: Float32Array) => vertices.subarray(boxFloats, 2 * boxFloats);
	assert.ok(component(head(still), 2).every(z => z > 0));
	assert.ok(component(head(turned), 2).every(z => z < 0));
	const walking = { ...spider, moving: true };
	const stride = mobVertices([walking], [0, 0, 0], quarterStride);
	const reverse = mobVertices([walking], [0, 0, 0], -quarterStride);
	assert.deepEqual(stride.subarray(0, 3 * boxFloats), still.subarray(0, 3 * boxFloats));
	const sweep = (vertices: Float32Array, leg: number) =>
		component(vertices.subarray((3 + leg) * boxFloats, (4 + leg) * boxFloats), 2).reduce((sum, z) => sum + z, 0);
	const directions = Array.from({ length: 8 }, (_, leg) => Math.sign(sweep(stride, leg) - sweep(reverse, leg)));
	assert.ok(directions[0] !== 0);
	assert.deepEqual(directions, [1, -1, -1, 1, 1, -1, -1, 1].map(sign => sign * directions[0]));
	const skin = fixtureMobs[7].texture;
	const eye = 4 * (14 * skin.width + 40);
	const drawn = models.skins[models.mobs[7].layer].pixels;
	assert.deepEqual([...skin.pixels.subarray(eye, eye + 4)], [240, 22, 31, 3]);
	assert.deepEqual([...drawn.subarray(eye, eye + 4)], [240, 22, 31, 255]);
	assert.equal(drawn[drawn.length - 1], 0);
});

test("the squid uses its kind 8 skin and opens all eight tentacles with its yaw", () => {
	const squid: RenderMob = { kind: 8, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 3] };
	const closed = mobVertices([squid], squid.position, 0);
	const opened = mobVertices([{ ...squid, moving: true }], squid.position, 2 * quarterStride);
	const turned = mobVertices([{ ...squid, moving: true, yaw: 90 }], squid.position, 2 * quarterStride);
	const { layer } = models.mobs[8];
	assert.ok(layer > 0);
	assert.equal(models.skins[layer], fixtureMobs[8].texture);
	assert.ok(component(closed, 6).every(value => value === layer));
	assert.equal(closed.length, 9 * boxFloats);
	const body = opened.subarray(0, boxFloats);
	assert.deepEqual(body, closed.subarray(0, boxFloats));
	const bodyY = component(body, 1);
	assert.ok(Math.abs((Math.min(...bodyY) + Math.max(...bodyY)) / 2 - 0.4) < 1e-6);
	const reach = (vertices: Float32Array, tentacle: number) => {
		const start = tentacle * boxFloats;
		const xs = component(vertices.subarray(start, start + boxFloats), 0);
		const zs = component(vertices.subarray(start, start + boxFloats), 2);
		return Math.max(...xs.map((x, i) => Math.hypot(x, zs[i])));
	};
	for (let tentacle = 1; tentacle <= 8; tentacle++) {
		assert.ok(reach(opened, tentacle) > reach(closed, tentacle) + 0.4);
	}
	for (let i = 0; i < opened.length; i += 9) {
		assert.ok(Math.abs(turned[i] + opened[i + 2]) < 1e-6);
		assert.equal(turned[i + 1], opened[i + 1]);
		assert.ok(Math.abs(turned[i + 2] - opened[i]) < 1e-6);
	}
	const tip = Math.min(...component(closed, 1));
	assert.ok(tip < -1);
	const planes = new Float32Array(24);
	planes.set([0, -1, 0, tip + 0.01]);
	assert.equal(mobInFrustum(squid, squid.position, planes), true);
});

test("the bat flaps while idle and turns with its yaw using the kind 9 skin", () => {
	const bat = { id: 9, kind: 9, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [0, 0] } satisfies RenderMob & { id: number };
	const still = mobVertices([bat], bat.position, 0);
	const flap = mobVertices([bat], bat.position, 62.5);
	const turned = mobVertices([{ ...bat, yaw: 90 }], bat.position, 62.5);
	const { layer } = models.mobs[9];
	assert.ok(layer > 0);
	assert.equal(models.skins[layer], fixtureMobs[9].texture);
	assert.ok(component(flap, 6).every(value => value === layer));
	assert.deepEqual(flap, mobVertices([{ ...bat, moving: true }], bat.position, 62.5));

	// The head, ears, body and feet have a static pose.
	assert.deepEqual(flap.subarray(0, 5 * boxFloats), still.subarray(0, 5 * boxFloats));
	for (let wing = 5; wing < 9; wing++) {
		const start = wing * boxFloats, end = start + boxFloats;
		assert.notDeepEqual(flap.subarray(start, end), still.subarray(start, end));
	}
	for (const time of [0, 31.25, 62.5, 93.75, 125, 156.25, 187.5, 218.75]) {
		const ys = component(mobVertices([bat], bat.position, time), 1);
		assert.ok(Math.min(...ys) >= 0 && Math.max(...ys) <= 0.9 + 1e-6);
	}
	for (let i = 0; i < flap.length; i += 9) {
		assert.ok(Math.abs(turned[i] + flap[i + 2]) < 1e-6);
		assert.equal(turned[i + 1], flap[i + 1]);
		assert.ok(Math.abs(turned[i + 2] - flap[i]) < 1e-6);
	}
	assert.deepEqual(aimedMob([0.24, 0.89, -2], [0, 0, 1], [bat], 4), { id: bat.id, distance: 1.75 });
	assert.equal(aimedMob([0.26, 0.89, -2], [0, 0, 1], [bat], 4), null);
	assert.equal(aimedMob([0, 0.91, -2], [0, 0, 1], [bat], 4), null);
});

test("each variant uses its own skin and falls back to the base skin in an older pack", () => {
	const kinds = [11, 12, 13, 14, 15, 16, 17] as const;
	const old = prepareEntityModels(new Map([...fixture.entities].filter(([name]) => !kinds.some(kind => name === mobNames[kind]))));
	const sprites = { output: [] as RenderSprite[], textures: new Map([["bow", 100]]) };
	for (const [index, kind] of kinds.entries()) {
		const base = [4, 5, 4, 7, 0, 8, 4][index];
		const mob: RenderMob = { kind, position: [0, 0, 0], yaw: 0, moving: true, hurt: false, light: [0, 0] };
		const own = mobVertices([mob], mob.position, quarterStride, sprites);
		const fallback = renderMobVertices(old, [mob], mob.position, quarterStride, sprites);
		assert.notEqual(models.mobs[kind].layer, models.mobs[base].layer);
		assert.ok(component(own, 6).every(layer => layer === models.mobs[kind].layer));
		assert.equal(old.mobs[kind].layer, old.mobs[base].layer);
		assert.deepEqual(component(fallback, 1), component(own, 1));
	}
	assert.equal(sprites.output.length, 2);
	assert.ok(sprites.output.every(sprite => sprite.texture === 100));
});

test("cave spiders draw at half scale and use the narrower, shorter hitbox", () => {
	const spider: RenderMob = { kind: 7, position: [0, 0, 0], yaw: 0, moving: true, hurt: false, light: [0, 0] };
	const cave = { ...spider, id: 14, kind: 14 } as const;
	const adult = mobVertices([spider], spider.position, quarterStride);
	const small = mobVertices([cave], cave.position, quarterStride);
	for (const axis of [0, 1, 2]) assert.deepEqual(component(small, axis), component(adult, axis).map(value => value / 2));
	const { texture } = fixtureMobs[14];
	const eye = (14 * texture.width + 40) * 4;
	assert.equal(texture.pixels[eye + 3], 3);
	assert.equal(models.skins[models.mobs[14].layer].pixels[eye + 3], 255);
	assert.deepEqual(aimedMob([0.34, 0.49, -2], [0, 0, 1], [cave], 4), { id: 14, distance: 1.65 });
	assert.equal(aimedMob([0.36, 0.49, -2], [0, 0, 1], [cave], 4), null);
	assert.equal(aimedMob([0.34, 0.51, -2], [0, 0, 1], [cave], 4), null);
});

test("glow squids retain the swim pose and hurt shading with full light in darkness", () => {
	const squid: RenderMob = { kind: 8, position: [0, 0, 0], yaw: 90, moving: true, hurt: true, light: [0, 0] };
	const glow = { ...squid, kind: 16 } as const;
	const normal = mobVertices([squid], squid.position, 2 * quarterStride);
	const bright = mobVertices([glow], glow.position, 2 * quarterStride);
	for (const axis of [0, 1, 2, 5]) assert.deepEqual(component(bright, axis), component(normal, axis));
	assert.ok(component(normal, 7).every(light => light === 0.5 / 16));
	assert.ok(component(bright, 7).every(light => light === 1));
	assert.ok(component(bright, 5).every(shade => shade < 0));
	const planes = new Float32Array(24);
	planes.set([0, -1, 0, -1]);
	assert.equal(mobInFrustum(glow, glow.position, planes), true);
});

test("burning mobs draw two hitbox-sized planes with independently staggered cutout frames", () => {
	const camera = [29999998, 1, -29999998];
	const zombie: RenderMob = { kind: 4, position: [29999998.5, 2, -29999997.5], yaw: 0, moving: false, hurt: false, light: [0, 0] };
	const frames = fixture.effects.get("fire")!;
	assert.equal(flameVertices([zombie], camera, 0, 100, frames.length).length, 0);
	const burning = [{ ...zombie, burning: true }];
	const vertices = flameVertices(burning, camera, 0, 100, frames.length);
	assert.equal(vertices.length, 24 * 9);
	assert.equal(vertices[1], 1);
	assert.equal(vertices[2 * 9 + 1], Math.fround(1 + 1.95));
	assert.ok(vertices[2] > 0.5 && vertices[12 * 9 + 2] < 0.5);
	const spider = flameVertices([{ ...burning[0], kind: 7 }], camera, 0, 100, frames.length);
	assert.equal(spider.length, vertices.length);
	assert.equal(Math.max(...component(spider, 1)), Math.fround(1 + 0.9));
	const layers = [0, 90, 180, 270].map(now => {
		const data = flameVertices(burning, camera, now, 100, frames.length);
		return [data[6], data[12 * 9 + 6]];
	});
	assert.deepEqual(layers, [[100, 101], [101, 102], [102, 100], [100, 101]]);
	const fallback = flameVertices([zombie, ...burning], camera, 90, 1, 0);
	assert.deepEqual(fallback, vertices.map((value, index) => index % 9 === 6 ? 1 : value));
	assert.equal(new Set(frames.map(frame => frame.join(","))).size, 3);
	for (const frame of frames) {
		assert.equal(frame.length, 16 * 16 * 4);
		const alpha = frame.filter((_, i) => i % 4 === 3);
		assert.ok(alpha.includes(0) && alpha.includes(255));
	}
});

test("aiming across a rendered mob's head hits within the hitbox and misses above it", () => {
	for (const [kind, headBox, halfWidth, hitboxHeight] of [
		[0, 0, 0.45, 1.3], [1, 0, 0.45, 0.9], [2, 1, 0.2, 0.7], [4, 1, 0.3, 1.95], [5, 1, 0.3, 1.99],
	] as const) {
		for (const yaw of [0, 45, 90]) {
			const mob: RenderMob & { id: number } = { id: 12, kind, position: [0, 0, 0], yaw, moving: false, hurt: false, light: [15, 0] };
			const vertices = mobVertices([mob], [0, 0, 0], 0);
			const head = vertices.subarray(headBox * boxFloats, (headBox + 1) * boxFloats);
			const x = component(head, 0), y = component(head, 1), z = component(head, 2);
			const [aimX, aimZ] = [x, z].map(axis => {
				const min = Math.max(Math.min(...axis), -halfWidth);
				const max = Math.min(Math.max(...axis), halfWidth);
				assert.ok(min < max);
				return (min + max) / 2;
			});
			const top = Math.max(...y);
			assert.ok(top > hitboxHeight);
			const brow = hitboxHeight - 0.01;
			assert.ok(brow > Math.min(...y));
			assert.equal(aimedMob([aimX, brow, 3], [0, 0, -1], [mob], 5)?.id, mob.id);
			assert.equal(aimedMob([3, brow, aimZ], [-1, 0, 0], [mob], 5)?.id, mob.id);
			const aboveHitbox = (top + hitboxHeight) / 2;
			assert.equal(aimedMob([aimX, aboveHitbox, 3], [0, 0, -1], [mob], 5), null);
			assert.equal(aimedMob([3, aboveHitbox, aimZ], [-1, 0, 0], [mob], 5), null);
		}
	}
});

test("pig faces south at yaw zero: snout points outwards and box UVs stay upright", () => {
	const pig: RenderMob = { kind: 1, position: [29999998.25, 1, -29999998], yaw: 0, moving: false, hurt: false, light: [15, 3] };
	const camera = [29999998, 1, -29999998];
	const still = mobVertices([pig], camera, 0);
	const turned = mobVertices([{ ...pig, yaw: 90 }], camera, 0);
	for (let i = 0; i < still.length; i += 9) {
		assert.ok(Math.abs(turned[i] - (0.25 - still[i + 2])) < 1e-6);
		assert.ok(Math.abs(turned[i + 2] - (still[i] - 0.25)) < 1e-6);
	}
	const faceFloats = 6 * 9;
	const snoutFront = still.subarray(boxFloats + faceFloats, boxFloats + 2 * faceFloats);
	assert.deepEqual([...new Set(component(snoutFront, 2))], [Math.fround(12 * modelScale)]);
	// In the catalog, the snout's front stretches from u=33..37 and v=1..4.
	for (let i = 0; i < snoutFront.length; i += 9) {
		assert.equal(snoutFront[i + 3] * models.width, snoutFront[i] < 0.25 ? 33 : 37);
		assert.equal(Math.round(snoutFront[i + 4] * models.height), snoutFront[i + 1] === Math.fround(12 * modelScale) ? 1 : 4);
	}

	// Reflection reverses the winding, so swap the triangle vertices to keep the normals pointing outward.
	const centre = [0.25, 12 * modelScale, 7 * modelScale];
	for (let i = 0; i < boxFloats; i += faceFloats) {
		const [ax, ay, az] = still.subarray(i, i + 3);
		const [bx, by, bz] = still.subarray(i + 9, i + 12);
		const [cx, cy, cz] = still.subarray(i + 18, i + 21);
		const nx = (by - ay) * (cz - az) - (bz - az) * (cy - ay);
		const ny = (bz - az) * (cx - ax) - (bx - ax) * (cz - az);
		const nz = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
		assert.ok(nx * (ax - centre[0]) + ny * (ay - centre[1]) + nz * (az - centre[2]) > 0);
	}
	// Opposite legs mirror their side rectangles as well as the horizontal UV.
	assert.equal(still[3 * boxFloats + 3] * models.width, 44);
	assert.equal(still[4 * boxFloats + 3] * models.width, 56);
});

test("walking swings the catalog leg bones around their pivots while the body and wings keep their pose", () => {
	for (const kind of [0, 1, 2, 3] as const) {
		const mob: RenderMob = { kind, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 3] };
		const still = mobVertices([mob], [0, 0, 0], quarterStride);
		const moving = mobVertices([{ ...mob, moving: true }], [0, 0, 0], quarterStride);
		assert.deepEqual(mobVertices([{ ...mob, moving: true }], [0, 0, 0], 0), still);
		const asset = fixtureMobs[kind];
		let offset = 0;
		for (const bone of asset.bones) {
			const end = offset + (bone.cubes?.length ?? 0) * boxFloats;
			const atRest = still.subarray(offset, end), posed = moving.subarray(offset, end);
			const pitch = entityPoses[mobNames[kind]].walkPitch[bone.name];
			if (pitch) {
				const first = bone.cubes![0];
				const centreY = first.origin[1] + first.size[1] / 2;
				const centreZ = first.origin[2] + first.size[2] / 2;
				const angle = -pitch * Math.PI / 180;
				const expectedDelta = -((centreY - bone.pivot[1]) * Math.sin(angle)
					+ (centreZ - bone.pivot[2]) * (Math.cos(angle) - 1)) * modelScale;
				const restZ = component(atRest.subarray(0, boxFloats), 2);
				const z = component(posed.subarray(0, boxFloats), 2);
				const delta = (Math.max(...z) + Math.min(...z) - Math.max(...restZ) - Math.min(...restZ)) / 2;
				assert.ok(Math.abs(delta - expectedDelta) < 1e-6);
			} else {
				assert.deepEqual(posed, atRest);
			}
			offset = end;
		}
	}
});

test("inherited sheep mesh keeps the fleece, forward face and four hooves at the world border", () => {
	const sheep: RenderMob = { kind: 3, position: [29999998.25, 1, -29999998.5], yaw: 0, moving: false, hurt: false, light: [15, 3] };
	const still = mobVertices([sheep], sheep.position, 0);
	assert.equal(still.length, 8 * boxFloats);
	for (const [axis, min, max] of [[0, -0.42, 0.42], [1, 0, 1.2], [2, -0.4, 0.45]]) {
		const coordinates = still.filter((_, i) => i % 9 === axis);
		assert.equal(Math.min(...coordinates), Math.fround(min));
		assert.equal(Math.max(...coordinates), Math.fround(max));
	}
	const frontFace = (box: number) => still.subarray(box * boxFloats + 6 * 9, box * boxFloats + 12 * 9);
	for (const [box, left, top, width, height] of [
		[0, 6, 70, 8, 8], [1, 16, 16, 16, 16], [3, 8, 40, 16, 16], [4, 52, 36, 4, 16],
	]) {
		const face = frontFace(box);
		const u = component(face, 3), v = component(face, 4);
		assert.equal(Math.min(...u) * models.width, left);
		assert.equal(Math.max(...u) * models.width, left + width);
		assert.equal(Math.round(Math.min(...v) * models.height), top);
		assert.equal(Math.round(Math.max(...v) * models.height), top + height);
	}
	assert.ok(component(frontFace(3), 2).every(z => z === Math.fround(0.45)));
	const moving = mobVertices([{ ...sheep, moving: true }], sheep.position, quarterStride);
	for (const [leg, direction] of [[4, -1], [5, 1], [6, 1], [7, -1]]) {
		const foot = leg * boxFloats + 9; // second vertex is at floor height
		assert.equal(Math.sign(moving[foot + 2] - still[foot + 2]), direction);
	}
});

test("colored fleece uses the TGA dye mask and a sheared sheep keeps only the base torso", () => {
	const sheep: RenderMob = { kind: 3, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 3] };
	const white = mobVertices([sheep], sheep.position, 0);
	const base = models.skins[white[6]].pixels;
	const at = (x: number, y: number) => (y * 64 + x) * 4;
	const face = at(14, 42), fleece = at(21, 24);
	const raw = fixture.entities.get("sheep")!.texture.pixels;
	assert.equal(raw[face + 3], 3);
	assert.equal(raw[fleece + 3], 255);
	assert.equal(base[face + 3], 255);
	const layers = new Set([white[6]]);
	for (const woolColor of [1, 2, 3] as const) {
		const colored = mobVertices([{ ...sheep, woolColor }], sheep.position, 0);
		assert.equal(colored.length, white.length);
		layers.add(colored[6]);
		const pixels = models.skins[colored[6]].pixels;
		assert.notDeepEqual(pixels.subarray(fleece, fleece + 3), base.subarray(fleece, fleece + 3));
		assert.ok([0, 1, 2].every(channel => Math.abs(pixels[face + channel] - base[face + channel]) <= 2));
		assert.equal(pixels[face + 3], 255);
		assert.equal(pixels[at(63, 79) + 3], 0);
	}
	const sheared = mobVertices([{ ...sheep, woolColor: 2, sheared: true }], sheep.position, 0);
	const box = 36 * 9;
	assert.equal(sheared.length, white.length - 2 * box);
	layers.add(sheared[6]);
	assert.equal(layers.size, 5);
	const skin = models.skins[sheared[6]].pixels;
	assert.deepEqual(skin.subarray(face, face + 4), base.subarray(face, face + 4));
	assert.deepEqual(mobVertices([{ ...sheep, woolColor: 0, sheared: true }], sheep.position, 0), sheared);
	// The head and leg geometry stays in place when the fleece is removed.
	for (let i = box; i < sheared.length; i += 9) {
		assert.deepEqual(sheared.subarray(i, i + 3), white.subarray(i + 2 * box, i + 2 * box + 3));
	}
});

test("WASM mob records track hurt, yaw and previous position and clear on removal and reset", async () => {
	const { readFileSync } = await import("node:fs");
	const { ClientCore, S2C } = await import("./client-core.ts");
	const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const id = 0x80000002;
	const packet = (tag: number, position: number[], yaw: number, kind?: number) => {
		const offset = kind === undefined ? 5 : 6;
		const bytes = new Uint8Array(offset + 28), view = new DataView(bytes.buffer);
		bytes[0] = tag;
		view.setUint32(1, id);
		if (kind !== undefined) view.setUint8(5, kind);
		position.forEach((v, axis) => view.setFloat64(offset + axis * 8, v));
		view.setFloat32(offset + 24, yaw);
		return bytes;
	};
	const position = [29999998.25, 1, -3.5], moved = [29999998.5, 1, -3.5];
	const spawn = packet(S2C.MobSpawn, position, 0, 0);
	assert.equal(core.packet(spawn), S2C.MobSpawn);
	assert.deepEqual(core.mobs, [{ id, kind: 0, position, previous: position, yaw: 0, hurt: 0, fuse: 0, burning: false, woolColor: 0, sheared: false, profession: 0, villagerBiome: 0, baby: false }]);
	const entityPacket = new Uint8Array(5);
	new DataView(entityPacket.buffer).setUint32(1, id);
	entityPacket[0] = S2C.MobHurt;
	assert.equal(core.packet(entityPacket), S2C.MobHurt);
	assert.equal(core.packet(packet(S2C.MobMove, moved, 270)), S2C.MobMove);
	assert.deepEqual(core.mobs, [{ id, kind: 0, position: moved, previous: position, yaw: 270, hurt: 1, fuse: 0, burning: false, woolColor: 0, sheared: false, profession: 0, villagerBiome: 0, baby: false }]);
	assert.deepEqual([...core.encodeAttack(id)], [0x10, 0x80, 0, 0, 2]);
	entityPacket[0] = S2C.EntityRemove;
	core.packet(entityPacket);
	assert.deepEqual(core.mobs, []);
	assert.equal(core.packet(packet(S2C.MobSpawn, position, 90, 1)), S2C.MobSpawn);
	assert.deepEqual(core.mobs, [{ id, kind: 1, position, previous: position, yaw: 90, hurt: 0, fuse: 0, burning: false, woolColor: 0, sheared: false, profession: 0, villagerBiome: 0, baby: false }]);
	core.resetWorld();
	assert.deepEqual(core.mobs, []);

	assert.equal(core.packet(packet(S2C.MobSpawn, position, 90, 6)), S2C.MobSpawn);
	const fusePacket = Uint8Array.of(S2C.MobFuse, ...entityPacket.subarray(1), 12);
	assert.equal(core.packet(fusePacket), S2C.MobFuse);
	assert.deepEqual(core.mobs, [{ id, kind: 6, position, previous: position, yaw: 90, hurt: 0, fuse: 12, burning: false, woolColor: 0, sheared: false, profession: 0, villagerBiome: 0, baby: false }]);
	fusePacket[5] = 0;
	assert.equal(core.packet(fusePacket), S2C.MobFuse);
	assert.equal(core.mobs[0].fuse, 0);
	const burning = Uint8Array.of(S2C.MobBurning, ...entityPacket.subarray(1), 1);
	assert.equal(core.packet(burning), S2C.MobBurning);
	assert.equal(core.mobs[0].burning, true);
	burning[5] = 0;
	assert.equal(core.packet(burning), S2C.MobBurning);
	assert.equal(core.mobs[0].burning, false);
	burning[5] = 2;
	assert.equal(core.packet(burning), -1);

	assert.equal(core.packet(packet(S2C.MobSpawn, position, 90, 3)), S2C.MobSpawn);
	const appearance = Uint8Array.of(S2C.SheepAppearance, ...entityPacket.subarray(1), 2, 1, 0);
	assert.equal(core.packet(appearance), S2C.SheepAppearance);
	assert.equal(core.mobs[0].woolColor, 2);
	assert.equal(core.mobs[0].sheared, true);
	appearance[6] = 0;
	assert.equal(core.packet(appearance), S2C.SheepAppearance);
	assert.equal(core.mobs[0].sheared, false);
	assert.equal(core.mobs[0].baby, false);
	appearance[5] = 15;
	appearance[7] = 1;
	assert.equal(core.packet(appearance), S2C.SheepAppearance);
	assert.equal(core.mobs[0].woolColor, 15);
	assert.equal(core.mobs[0].baby, true);
	assert.equal(core.packet(packet(S2C.MobSpawn, position, 90, 10)), S2C.MobSpawn);
	const clothing = Uint8Array.of(S2C.VillagerAppearance, ...entityPacket.subarray(1), 1, 6, 0);
	assert.equal(core.packet(clothing), S2C.VillagerAppearance);
	assert.equal(core.mobs[0].profession, 1);
	assert.equal(core.mobs[0].villagerBiome, 6);
	clothing[5] = 0;
	clothing[7] = 1;
	assert.equal(core.packet(clothing), S2C.VillagerAppearance);
	assert.equal(core.mobs[0].profession, 0);
	assert.equal(core.mobs[0].baby, true);
	clothing[7] = 0;
	assert.equal(core.packet(clothing), S2C.VillagerAppearance);
	assert.equal(core.mobs[0].baby, false);
	clothing[6] = 7;
	assert.equal(core.packet(clothing), -1);
	assert.deepEqual([...core.encodeUseEntity(id)], [0x13, 0x80, 0, 0, 2]);
});

test("villager fits its height, walks with crossed arms, and draws cutout job and biome clothes", () => {
	const mob: RenderMob = { kind: 10, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 0] };
	const biome = 3;
	const unemployed = mobVertices([{ ...mob, villagerBiome: biome, profession: 0 }], mob.position, 0);
	const bodyLength = models.mobs[10].floats;
	const body = unemployed.subarray(0, bodyLength);
	const walking = mobVertices([{ ...mob, moving: true }], mob.position, quarterStride).subarray(0, bodyLength);
	const legs = body.length - 2 * boxFloats;
	assert.deepEqual(walking.subarray(0, legs), body.subarray(0, legs));
	assert.notDeepEqual(walking.subarray(legs), body.subarray(legs));
	const y = body.filter((_, index) => index % 9 === 1);
	assert.equal(Math.min(...y), 0);
	assert.ok(Math.abs(Math.max(...y) - 1.95) < 1e-6);

	const clothed = mobVertices([{ ...mob, profession: 1, villagerBiome: biome }], mob.position, 0);
	assert.equal(clothed.length, body.length * 3);
	assert.equal(unemployed.length, body.length * 2);
	assert.deepEqual(clothed.subarray(0, unemployed.length), unemployed);
	for (const [pass, key] of ["villager/biomes/biome_savanna", "villager/professions/armorer"].entries()) {
		const overlay = clothed.subarray((pass + 1) * body.length, (pass + 2) * body.length);
		const texture = fixture.entities.get(key)!.texture;
		assert.ok(overlay.every((value, index) => index % 9 !== 6 || models.skins[value] === texture));
		assert.ok(texture.pixels.some((value, index) => index % 4 === 3 && value === 255));
		assert.ok(texture.pixels.some((value, index) => index % 4 === 3 && value === 0));
		assert.deepEqual(overlay.filter((_, index) => index % 9 === 3 || index % 9 === 4),
			body.filter((_, index) => index % 9 === 3 || index % 9 === 4));
		assert.notDeepEqual(overlay.filter((_, index) => index % 9 < 3), body.filter((_, index) => index % 9 < 3));
	}
});

test("baby villagers use their own model, walk, and draw only their birth biome clothing", () => {
	const mob: RenderMob = { kind: 10, baby: true, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 0], villagerBiome: 3 };
	const still = mobVertices([mob], mob.position, 0);
	const walking = mobVertices([{ ...mob, moving: true }], mob.position, quarterStride);
	assert.equal(still.length, 8 * boxFloats);
	assert.deepEqual(walking.subarray(0, 2 * boxFloats), still.subarray(0, 2 * boxFloats));
	assert.notDeepEqual(walking.subarray(2 * boxFloats, 4 * boxFloats), still.subarray(2 * boxFloats, 4 * boxFloats));
	assert.deepEqual(mobVertices([{ ...mob, profession: 1 }], mob.position, 0), still);
	for (const [pass, key] of ["villager/baby", "villager/baby/biome_savanna"].entries()) {
		const vertices = still.subarray(pass * 4 * boxFloats, (pass + 1) * 4 * boxFloats);
		assert.ok(vertices.every((value, index) => index % 9 !== 6 || models.skins[value] === fixture.entities.get(key)!.texture));
	}
});

test("a legacy pack halves the adult model and enlarges the head and nose around the head pivot", () => {
	const asset = fixture.entities.get("villager")!;
	const legacy = prepareEntityModels(new Map([["villager", asset]]));
	const mob: RenderMob = { kind: 10, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 0] };
	const adult = renderMobVertices(legacy, [mob], mob.position, 0);
	const child = renderMobVertices(legacy, [{ ...mob, baby: true }], mob.position, 0);
	assert.equal(child.length, adult.length);
	const { scale, floor, centerZ } = legacy.mobs[10];
	const pivot = [0, (24 - floor) * scale, centerZ * scale];
	let offset = 0;
	for (const bone of asset.bones) {
		const head = bone.name === "head" || bone.parent === "head";
		for (let cube = 0; cube < (bone.cubes?.length ?? 0); cube++) {
			for (let i = 0; i < boxFloats; i += 9) for (let axis = 0; axis < 3; axis++) {
				const at = offset + i + axis;
				const expected = head ? pivot[axis] * 0.5 + (adult[at] - pivot[axis]) * 0.7 : adult[at] * 0.5;
				assert.ok(Math.abs(child[at] - expected) < 1e-6, bone.name);
			}
			offset += boxFloats;
		}
	}
	assert.equal(offset, child.length);
});

test("baby villager targeting and culling use the child hitbox", () => {
	const adult = { id: 1, kind: 10, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 0] } satisfies RenderMob & { id: number };
	const child = { ...adult, baby: true };
	const dir = [0, 0, 1];
	assert.deepEqual(aimedMob([0.2, 0.95, -2], dir, [child], 4), { id: child.id, distance: 1.8 });
	for (const eye of [[0.201, 0.95, -2], [0.2, 0.951, -2]]) {
		assert.equal(aimedMob(eye, dir, [child], 4), null);
		assert.equal(aimedMob(eye, dir, [adult], 4)?.id, adult.id);
	}
	const planes = new Float32Array(24);
	planes.set([0, 1, 0, -1.5]);
	assert.equal(mobInFrustum(child, [0, 0, 0], planes), false);
	assert.equal(mobInFrustum(adult, [0, 0, 0], planes), true);
});

test("zombie head uses the front of the 64×32 skin and the legs swing in opposite directions", () => {
	const mob: RenderMob = { kind: 4, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [10, 0] };
	const asset = fixtureMobs[4];
	assert.deepEqual([asset.texture.width, asset.texture.height], [64, 32]);
	const still = mobVertices([mob], [0, 0, 0], 0);
	const stride = mobVertices([{ ...mob, moving: true }], [0, 0, 0], quarterStride);
	const legStart = 4 * boxFloats;
	assert.deepEqual(stride.subarray(0, legStart), still.subarray(0, legStart));
	for (const [start, sign] of [[legStart, -1], [legStart + boxFloats, 1]] as const) {
		const lowerFrontVertex = start + 6 * 9 + 9;
		assert.equal(still[lowerFrontVertex + 1], 0);
		assert.ok((stride[lowerFrontVertex + 2] - still[lowerFrontVertex + 2]) * sign > 0);
	}
	const front = still.subarray(boxFloats + 6 * 9, boxFloats + 12 * 9);
	assert.equal(new Set(component(front, 2)).size, 1);
	for (let i = 0; i < front.length; i += 9) {
		assert.equal(front[i + 3] * models.width, front[i] < 0 ? 8 : 16);
		assert.equal(Math.round(front[i + 4] * models.height), front[i + 1] === 2 ? 8 : 16);
	}
});

test("creeper uses the 64×32 skin, swells with its fuse, and flashes white on odd fuse quarters", () => {
	const creeper: RenderMob & { id: number } = {
		id: 9, kind: 6, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, fuse: 0, light: [15, 3],
	};
	const asset = fixtureMobs[6];
	assert.deepEqual([asset.texture.width, asset.texture.height], [64, 32]);
	assert.equal(aimedMob([0, 1.69, 3], [0, 0, -1], [creeper], 5)?.id, 9);
	assert.equal(aimedMob([0, 1.71, 3], [0, 0, -1], [creeper], 5), null);
	const still = mobVertices([creeper], [0, 0, 0], 0);
	const swollen = mobVertices([{ ...creeper, fuse: 30 }], [0, 0, 0], 0);
	assert.equal(Math.max(...component(still, 1)), Math.fround(1.625));
	assert.equal(Math.max(...component(swollen, 1)), Math.fround(1.625 * 1.2));
	const flashing = mobVertices([{ ...creeper, fuse: 4 }], [0, 0, 0], 0);
	const quiet = mobVertices([{ ...creeper, fuse: 3 }], [0, 0, 0], 0);
	for (let i = 5; i < still.length; i += 9) {
		assert.equal(flashing[i], Math.fround(still[i] + 2));
		assert.equal(quiet[i], still[i]);
	}
	const stride = mobVertices([{ ...creeper, moving: true }], [0, 0, 0], quarterStride);
	const legStart = 2 * boxFloats;
	assert.deepEqual(stride.subarray(0, legStart), still.subarray(0, legStart));
	assert.notDeepEqual(stride.subarray(legStart), still.subarray(legStart));
	const front = still.subarray(boxFloats + 6 * 9, boxFloats + 12 * 9);
	assert.equal(new Set(component(front, 2)).size, 1);
	for (let i = 0; i < front.length; i += 9) {
		assert.equal(front[i + 3] * models.width, front[i] < 0 ? 8 : 16);
		assert.equal(Math.round(front[i + 4] * models.height), front[i + 1] === Math.fround(1.625) ? 8 : 16);
	}
});

test("skeleton uses the 64×32 skin, taller hitbox, and a bow parented to its moving arm", () => {
	const skeleton: RenderMob & { id: number } = {
		id: 7, kind: 5, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 3],
	};
	const asset = fixtureMobs[5];
	assert.deepEqual([asset.texture.width, asset.texture.height], [64, 32]);
	assert.equal(aimedMob([0, 1.98, 3], [0, 0, -1], [skeleton], 5)?.id, 7);
	assert.equal(aimedMob([0, 2, 3], [0, 0, -1], [skeleton], 5), null);
	const output: RenderSprite[] = [];
	const textures = new Map([["bow", 123]]);
	mobVertices([skeleton], [0, 0, 0], 0, { output, textures });
	mobVertices([{ ...skeleton, moving: true }], [0, 0, 0], quarterStride, { output, textures });
	assert.equal(output.length, 2);
	assert.ok(output.every(sprite => sprite.texture === 123));
	assert.notDeepEqual(output[0].corners, output[1].corners);
	const vertices = itemVertices([], [0, 0, 0], 0, output);
	assert.equal(vertices.length, 2 * 12 * ITEM_VERTEX_FLOATS);
	assert.ok(component(vertices, 6, ITEM_VERTEX_FLOATS).every(layer => layer === 123));
	assert.ok(component(vertices, 9, ITEM_VERTEX_FLOATS).every(tint => tint === 0));
});

test("arrow sprite aligns its diagonal with velocity and stays camera relative", () => {
	const item: RenderItem = { position: [29999998.25, 1, -29999998], velocity: [0, -1, 0], texture: 7, light: [15, 3] };
	const vertices = itemVertices([item], [29999998, 1, -29999998], 0);
	assert.equal(vertices.length, 12 * ITEM_VERTEX_FLOATS);
	const tail = vertices.subarray(0, 3), tip = vertices.subarray(2 * ITEM_VERTEX_FLOATS, 2 * ITEM_VERTEX_FLOATS + 3);
	assert.equal(tail[0], 0.25);
	assert.equal(tip[0], 0.25);
	assert.equal(tail[2], tip[2]);
	assert.ok(tip[1] < tail[1]);
	assert.ok(component(vertices, 6, ITEM_VERTEX_FLOATS).every(layer => layer === 7));
});

test("WASM arrow records carry freshness and velocity and interpolate from the last received position", async () => {
	const { readFileSync } = await import("node:fs");
	const { ClientCore, S2C } = await import("./client-core.ts");
	const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const id = 0xffff_ffff;
	const arrow = (tag: number, position: number[], velocity: number[], fresh = false) => {
		const spawn = tag === S2C.ArrowSpawn;
		const bytes = new Uint8Array(spawn ? 54 : 53), view = new DataView(bytes.buffer);
		bytes[0] = tag;
		view.setUint32(1, id);
		[...position, ...velocity].forEach((value, i) => view.setFloat64(5 + i * 8, value));
		if (spawn) bytes[53] = Number(fresh);
		return bytes;
	};
	const position = [29999998.25, 1, -3.5], next = [29999998.5, 1, -3.5];
	const velocity = [0.25, 0, 0], nextVelocity = [0.2475, -0.05, 0];
	assert.equal(core.packet(arrow(S2C.ArrowSpawn, position, velocity, true)), S2C.ArrowSpawn);
	assert.deepEqual(core.arrows, [{ id, position, previous: position, velocity, fresh: true }]);
	assert.equal(core.packet(arrow(S2C.ArrowMove, next, nextVelocity)), S2C.ArrowMove);
	assert.deepEqual(core.arrows, [{ id, position: next, previous: position, velocity: nextVelocity, fresh: false }]);
	const remove = new Uint8Array([S2C.EntityRemove, 255, 255, 255, 255]);
	assert.equal(core.packet(remove), S2C.EntityRemove);
	assert.deepEqual(core.arrows, []);
	assert.equal(core.packet(arrow(S2C.ArrowSpawn, position, velocity)), S2C.ArrowSpawn);
	assert.deepEqual(core.arrows, [{ id, position, previous: position, velocity, fresh: false }]);
	core.resetWorld();
	assert.deepEqual(core.arrows, []);
});

test("WASM egg positions interpolate and render as a centered flat item", async () => {
	const { readFileSync } = await import("node:fs");
	const { ClientCore, S2C } = await import("./client-core.ts");
	const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const id = 42;
	const packet = (tag: number, position: number[]) => {
		const view = new DataView(new ArrayBuffer(29));
		view.setUint8(0, tag);
		view.setUint32(1, id);
		position.forEach((value, i) => view.setFloat64(5 + i * 8, value));
		return new Uint8Array(view.buffer);
	};
	const previous = [4.5, 8, 8.5], current = [5.5, 8.25, 8.5];
	assert.equal(core.packet(packet(S2C.EggSpawn, previous)), S2C.EggSpawn);
	assert.deepEqual(core.eggs, [{ id, position: previous, previous }]);
	assert.equal(core.packet(packet(S2C.EntityMove, current)), S2C.EntityMove);
	assert.deepEqual(core.eggs, [{ id, position: current, previous }]);
	const [egg] = core.eggs;
	const vertices = itemVertices([{
		position: interpolateEntity(egg.previous, egg.position, 25),
		texture: 7, flat: true, centered: true, light: [15, 3],
	}], [5, 8.125, 8.5], 0);
	assert.equal(vertices.length, 12 * ITEM_VERTEX_FLOATS);
	assert.deepEqual([...vertices.subarray(0, 3)], [-0.125, -0.125, 0]);
	assert.deepEqual([...vertices.subarray(2 * ITEM_VERTEX_FLOATS, 2 * ITEM_VERTEX_FLOATS + 3)], [0.125, 0.125, 0]);
	assert.ok(component(vertices, 6, ITEM_VERTEX_FLOATS).every(layer => layer === 7));
	assert.equal(core.packet(Uint8Array.of(S2C.EntityRemove, 0, 0, 0, id)), S2C.EntityRemove);
	assert.deepEqual(core.eggs, []);
	assert.equal(core.packet(packet(S2C.EggSpawn, previous)), S2C.EggSpawn);
	core.resetWorld();
	assert.deepEqual(core.eggs, []);
});

test("WASM fishing packets track the owner and bite, and the line follows the dipping bobber", async () => {
	const { readFileSync } = await import("node:fs");
	const { ClientCore, S2C } = await import("./client-core.ts");
	const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const id = 42, owner = 7;
	const spawn = new Uint8Array(35), move = new Uint8Array(30);
	const previous = [4, 8, 9], next = [4.5, 8.5, 9];
	for (const [bytes, tag, pos] of [[spawn, S2C.FishingSpawn, previous], [move, S2C.FishingMove, next]] as const) {
		const view = new DataView(bytes.buffer);
		view.setUint8(0, tag);
		view.setUint32(1, id);
		pos.forEach((value, axis) => view.setFloat64(5 + axis * 8, value));
	}
	new DataView(spawn.buffer).setUint32(29, owner);
	spawn[33] = 1;
	move[29] = 1;
	assert.equal(core.packet(spawn), S2C.FishingSpawn);
	assert.deepEqual(core.bobbers, [{ id, owner, own: true, biting: false, previous, position: previous }]);
	assert.equal(core.packet(move), S2C.FishingMove);
	assert.deepEqual(core.bobbers, [{ id, owner, own: true, biting: true, previous, position: next }]);

	const [bobber] = core.bobbers;
	const position = interpolateEntity(bobber.previous, bobber.position, 25);
	const eye: Vec3 = [4, 9, 5];
	const tip = fishingRodTip(eye, 0, 0, true);
	assert.deepEqual(tip, [3.66, 8.76, 5.72]);
	assert.deepEqual(fishingRodTip([0, 0, 0], 0, 0, false), [-0.34, 0.95, 0.16]);
	const render = { ...bobber, position, tip, texture: 7, light: [15, 3] as [number, number] };
	const [hook, line] = fishingSprites(render, eye, [-1, 0, 0], [0, 1, 0]);
	const [still] = fishingSprites({ ...render, biting: false }, eye, [-1, 0, 0], [0, 1, 0]);
	assert.ok(Math.abs(still.corners[0][1] - hook.corners[0][1] - 0.13) < 1e-9);
	assert.equal(line.shade, -1);
	assert.ok(Math.abs((line.corners[1][1] + line.corners[2][1]) / 2 - (position[1] - eye[1] - 0.13)) < 1e-9);
	assert.equal(itemVertices([], eye, 0, [hook, line]).length, 24 * ITEM_VERTEX_FLOATS);

	assert.equal(core.packet(Uint8Array.of(S2C.EntityRemove, 0, 0, 0, id)), S2C.EntityRemove);
	assert.deepEqual(core.bobbers, []);
	spawn[33] = 0;
	assert.equal(core.packet(spawn), S2C.FishingSpawn);
	assert.equal(core.bobbers[0].own, false);
	core.resetWorld();
	assert.deepEqual(core.bobbers, []);
});

test("missing entity variants draw the shared checker at their hitbox dimensions", () => {
	const incomplete = new Map(fixture.entities);
	incomplete.delete("sheep/sheared");
	incomplete.delete("player");
	const prepared = prepareEntityModels(incomplete);
	assert.equal(prepared.skins[0].pixels, missingTile);
	const common = { position: [0, 0, 0] as const, yaw: 45, moving: false, light: [15, 0] as const };
	for (const [entity, width, height] of [
		[{ ...common, kind: 3, sheared: true, woolColor: 2, hurt: false }, 0.9, 1.3],
		[{ ...common, id: 1, name: "Test", pitch: 10, skin: steve }, 0.6, 1.8],
	] as const) {
		const data = renderMobVertices(prepared, [entity], [0, 0, 0], 0);
		assert.equal(data.length, boxFloats);
		assert.ok(component(data, 6).every(layer => layer === 0));
		assert.deepEqual([Math.min(...component(data, 1)), Math.max(...component(data, 1))], [0, Math.fround(height)]);
		for (const axis of [0, 2]) assert.deepEqual([Math.min(...component(data, axis)), Math.max(...component(data, axis))],
			[Math.fround(-width / 2), Math.fround(width / 2)]);
		assert.equal(Math.round(Math.max(...component(data, 3)) * prepared.width), 16);
		assert.equal(Math.round(Math.max(...component(data, 4)) * prepared.height), 16);
	}
});

test("per-face UVs can omit faces and flip a rectangle while cube and bone rotate around their pivots", () => {
	const texture = { width: 16, height: 32, pixels: new Uint8Array(16 * 32 * 4) };
	const asset = resolveGeometry("geometry.test", new Map([["geometry.test", {
		width: 16, height: 16,
		bones: [{
			name: "body", pivot: [4, 8, 0], rotation: [0, 0, 90],
			cubes: [{ origin: [4, 8, 0], size: [2, 4, 6], pivot: [4, 8, 0], rotation: [90, 0, 0],
				inflate: 1, uv: { north: { uv: [12, 2], uv_size: [-6, 8] } } }],
		}],
	}]]), texture)!;
	assert.ok(asset);
	const prepared = prepareEntityModels(new Map([["chicken", asset]]));
	const entity: RenderMob = { kind: 2, position: [0, 0, 0], yaw: 0, moving: true, hurt: false, light: [15, 0] };
	const data = renderMobVertices(prepared, [entity], [0, 0, 0], quarterStride);
	assert.equal(data.length, 6 * 9);
	assert.ok(component(data, 0).every(x => x === 5 / 16));
	assert.deepEqual([Math.min(...component(data, 1)), Math.max(...component(data, 1))], [0, 4 / 16]);
	assert.deepEqual([Math.min(...component(data, 2)), Math.max(...component(data, 2))], [-3 / 16, 3 / 16]);
	assert.deepEqual([...new Set(component(data, 3))], [12 / 16, 6 / 16]);
	assert.deepEqual([...new Set(component(data, 4))], [2 / 16, 10 / 16]);
	assert.deepEqual(data, renderMobVertices(prepared, [{ ...entity, moving: false }], [0, 0, 0], 0));
});

test("explosion particles choose the matching animation or draw an expanding solid quad", () => {
	const particle: Particle = { position: [0, 0, 0], velocity: [0, 0, 0], gravity: 0,
		startedAt: 10, lifetime: 100, size: 2, kind: "explosionFlash", art: { effect: "explosion" }, light: [16, 16] };
	const render = (time: number, flash: readonly [number, number], cloud: readonly [number, number]) =>
		particleVertices([particle, { ...particle, kind: "explosionSmoke", art: { effect: "smoke" } }],
			[0, 0, 0], [1, 0, 0], [0, 1, 0], time, new Map([["explosion", flash], ["smoke", cloud]])).effects;
	assert.deepEqual([...new Set(component(render(60, [1, 3], [4, 3]), 6))], [2, 5]);
	assert.deepEqual([...new Set(component(render(60, [1, 3], [4, 3]), 5))], [1, Math.fround(EXPLOSION_SMOKE_SHADE)]);
	assert.equal(render(9, [1, 3], [4, 3]).length, 0);
	assert.equal(render(110, [1, 3], [4, 3]).length, 0);
	assert.ok(component(render(60, [0, 0], [0, 0]), 6).every(layer => layer === 0));
	assert.ok(Math.max(...component(render(60, [0, 0], [0, 0]), 0)) > Math.max(...component(render(10, [0, 0], [0, 0]), 0)));
});

test("legacy bind rotation lays the torso down while child legs retain their model-space pivots", () => {
	const texture = { width: 32, height: 32, pixels: new Uint8Array(32 * 32 * 4) };
	const asset = resolveGeometry("geometry.test", new Map([["geometry.test", {
		width: 32, height: 32,
		bones: [
			{ name: "leg0", parent: "body", pivot: [0, 4, 0],
				cubes: [{ origin: [0, 0, 0], size: [2, 4, 2], uv: [0, 0] }] },
			{ name: "body", pivot: [0, 4, 0], bind_pose_rotation: [90, 0, 0],
				cubes: [{ origin: [0, 0, 0], size: [4, 8, 2], uv: [0, 10] }] },
		],
	}]]), texture)!;
	assert.ok(asset);
	const prepared = prepareEntityModels(new Map([["sheep", asset]]));
	const entity: RenderMob = { kind: 3, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 0] };
	const data = renderMobVertices(prepared, [entity], [0, 0, 0], 0);
	assert.equal(data.length, 2 * boxFloats);
	const torso = data.subarray(0, boxFloats), leg = data.subarray(boxFloats);
	assert.equal(Math.max(...component(torso, 1)), 6 / 16);
	assert.equal(Math.min(...component(torso, 1)), 4 / 16);
	assert.equal(Math.max(...component(leg, 1)), 4 / 16);
	assert.equal(Math.min(...component(leg, 1)), 0);
});

test("lambs use their own model, hitbox and a dyed layer for each of the 16 colors", () => {
	const lamb: RenderMob = { kind: 3, baby: true, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 3] };
	const adult = mobVertices([{ ...lamb, baby: false }], lamb.position, 0);
	const white = mobVertices([lamb], lamb.position, 0);
	assert.equal(white.length, 6 * boxFloats);
	assert.notEqual(white.length, adult.length);
	const skin = fixture.entities.get("sheep/baby")!.texture;
	const at = (x: number, y: number) => (y * 32 + x) * 4;
	const face = at(6, 6), fleece = at(10, 20);
	assert.equal(skin.pixels[face + 3], 1);
	assert.equal(skin.pixels[fleece + 3], 255);
	const layers = new Set<number>();
	for (let woolColor = 0; woolColor < 16; woolColor++) {
		const colored = mobVertices([{ ...lamb, woolColor: woolColor as RenderMob["woolColor"] }], lamb.position, 0);
		assert.equal(colored.length, white.length);
		layers.add(colored[6]);
		const pixels = models.skins[colored[6]].pixels;
		if (woolColor === 15) {
			assert.deepEqual([...pixels.subarray(fleece, fleece + 3)], [Math.round(248 * 176 / 255), Math.round(248 * 42 / 255), Math.round(248 * 37 / 255)]);
		}
		assert.ok([0, 1, 2].every(channel => Math.abs(pixels[face + channel] - skin.pixels[face + channel]) <= 2));
	}
	assert.equal(layers.size, 16);
	// A lamb cannot be sheared, so the flag changes nothing.
	assert.deepEqual(mobVertices([{ ...lamb, sheared: true }], lamb.position, 0), white);
	assert.deepEqual(aimedMob([0, 0.8, 0], [0, 0, 1], [{ id: 1, kind: 3, baby: true, position: [0, 0, 2] }], 5), { id: 1, distance: 1.775 });
	assert.equal(aimedMob([0, 0.86, 0], [0, 0, 1], [{ id: 1, kind: 3, baby: true, position: [0, 0, 2] }], 5), null);
	assert.equal(aimedMob([0.23, 0.5, 0], [0, 0, 1], [{ id: 1, kind: 3, baby: true, position: [0, 0, 2] }], 5), null);
});

test("a legacy pack halves the adult sheep and enlarges its head for lambs", () => {
	const legacy = prepareEntityModels(new Map([["sheep", fixture.entities.get("sheep")!]]));
	const mob: RenderMob = { kind: 3, position: [0, 0, 0], yaw: 0, moving: false, hurt: false, light: [15, 3], woolColor: 15 };
	const adult = renderMobVertices(legacy, [mob], mob.position, 0);
	const child = renderMobVertices(legacy, [{ ...mob, baby: true }], mob.position, 0);
	assert.equal(child.length, adult.length);
	assert.equal(child[6], adult[6]);
	assert.equal(legacy.lamb.scale, legacy.mobs[3].scale * 0.5);
	assert.equal(legacy.lamb.headScale, 1.4);
});
