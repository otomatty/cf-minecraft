import assert from "node:assert/strict";
import { test } from "node:test";
import { babyVillagerBiomeAssets, entityAssetKeys, entityNames, entityPoses, fishNames, fleeceColors, playerArmorCubes, sheepPixels, skeletonBow, variantMobBases, villagerClothingAssets } from "./catalog.ts";
import { prepareEntityModels } from "../entities.ts";
import { cubeFaces, geometryDefinitions, resolveGeometry, type MobCube } from "./model.ts";
import { decodedFixturePack } from "../../../test/texture-pack-fixture.mjs";

const fixture = await decodedFixturePack();

test("player armor expands body cubes and uses the armor sheet UVs", () => {
	const { player, customSlim } = prepareEntityModels(fixture.entities, fixture.art);
	const expected = [
		["head", 0, [10, 10, 10], [0, 0], false],
		["body", 1, [10.02, 14.02, 6.02], [16, 16], false],
		["body", 2, [9, 13, 5], [16, 16], false],
		["rightArm", 1, [6, 14, 6], [40, 16], false],
		["leftArm", 1, [6, 14, 6], [40, 16], true],
		["rightLeg", 2, [4.98, 12.98, 4.98], [0, 16], false],
		["rightLeg", 3, [6, 14, 6], [0, 16], false],
		["leftLeg", 2, [4.98, 12.98, 4.98], [0, 16], true],
		["leftLeg", 3, [6, 14, 6], [0, 16], true],
	] as const;
	assert.equal(player.bones.flatMap(bone => bone.armor).length, expected.length);
	for (const [name, slot, size, uv, mirror] of expected) {
		const { bone, armor } = player.bones.find(({ bone }) => bone.name === name)!;
		const { cube } = armor.find(overlay => overlay.slot === slot)!;
		const actual = size.map((_, axis) => {
			const coords = cube.points.map(point => point[axis]);
			return Math.round((Math.max(...coords) - Math.min(...coords)) * 100) / 100;
		});
		assert.deepEqual(actual, [...size], name);
		const source = playerArmorCubes(bone).find(overlay => overlay.slot === slot)!.cube;
		assert.deepEqual(source.uv, uv, name);
		assert.equal(source.mirror, mirror, name);
	}
	const arm = customSlim!.bones.find(({ bone }) => bone.name === "leftArm")!.armor[0].cube;
	assert.equal(Math.max(...arm.points.map(([x]) => x)) - Math.min(...arm.points.map(([x]) => x)), 5);
	assert.deepEqual(arm.vertices.slice(6, 12).map(({ u }) => u * 64), [48, 48, 44, 48, 44, 44]);
});

test("game entity keys resolve assets through fixture client descriptions", () => {
	for (const name of entityAssetKeys) assert.ok(fixture.entities.get(name), name);
	assert.equal(fixture.entities.size, entityAssetKeys.length);
	assert.equal(fixture.entities.has("unknown" as never), false);
	assert.deepEqual([...fixture.entities.values()].map(({ texture }) => texture.pixels.length),
		[64 * 64, 64 * 64, 64 * 32, 64 * 80, 64 * 80, 32 * 32, 64 * 32, 64 * 32, 64 * 32, 64 * 32, 64 * 32, 32 * 32,
			64 * 64, 32 * 32, 64 * 32, 64 * 32, 64 * 32, 64 * 32, 64 * 64, 64 * 32, 64 * 32,
			32 * 32, 32 * 32, 32 * 32, 64 * 64, 24 * 8, 64 * 64, ...villagerClothingAssets.map(() => 64 * 64),
			...babyVillagerBiomeAssets.map(() => 32 * 32)].map(area => area * 4));
});

for (const name of entityNames) {
	test(`${name} has visible pixels in its face rectangles and bones for its walk channels`, () => {
		const { bones, uvWidth, uvHeight, texture } = fixture.entities.get(name)!;
		assert.deepEqual([uvWidth, uvHeight], [texture.width, texture.height]);
		const names = new Set<string>();
		for (const bone of bones) {
			assert.ok(!names.has(bone.name), `duplicate ${bone.name}`);
			if (bone.parent) assert.ok(names.has(bone.parent), `missing parent for ${bone.name}`);
			names.add(bone.name);
			assert.ok([...bone.pivot, ...(bone.rotation ?? [])].every(Number.isFinite));
			for (const cube of bone.cubes ?? []) {
				assert.ok(cube.origin.every(Number.isFinite));
				assert.ok(cube.size.every(n => Number.isFinite(n) && n >= 0)
					&& cube.size.filter(n => n > 0).length >= (name === "bat" ? 2 : 3));
				for (const [face, rect] of cubeFaces(cube, bone.mirror).entries()) {
					assert.ok(rect);
					const [x, y, w, h] = rect;
					const left = Math.min(x, x + w), right = Math.max(x, x + w);
					const top = Math.min(y, y + h), bottom = Math.max(y, y + h);
					assert.ok(left >= 0 && right <= uvWidth && top >= 0 && bottom <= uvHeight);
					let visible = false;
					for (let row = top; row < bottom; row++) for (let col = left; col < right; col++) {
						visible ||= texture.pixels[(row * texture.width + col) * 4 + 3] !== 0;
					}
					const openRibcage = (name === "skeleton" || name === "stray") && bone.name === "body" && face === 4;
					assert.equal(visible, !openRibcage && w !== 0 && h !== 0, `${bone.name} face at ${x},${y}`);
				}
			}
		}
		const { walkPitch, walkYaw = {} } = entityPoses[name];
		const channels = [...Object.entries(walkPitch), ...Object.entries(walkYaw)];
		const peaks = channels.map(([, degrees]) => degrees);
		if (name === "squid" || name === "glow_squid") assert.deepEqual(peaks, Array(8).fill(30));
		else if (name === "fishing_hook") assert.deepEqual(peaks, []);
		else if (fishNames.some(fish => fish === name)) assert.ok(bones.some(bone => /tail/i.test(bone.name)));
		else assert.ok(peaks.some(p => (p ?? 0) > 0) && peaks.some(p => (p ?? 0) < 0));
		for (const [bone, degrees] of channels) {
			assert.ok(names.has(bone) && Number.isFinite(degrees), `invalid walk channel for ${bone}`);
		}
	});
}

test("bat wings and their tips pivot in opposite directions, with the tips attached to the wings", () => {
	const { bones } = fixture.entities.get("bat")!;
	const { walkYaw, restRotation } = entityPoses.bat;
	for (const [side, sign] of [["right", 1], ["left", -1]] as const) {
		const wing = side + "Wing", tip = wing + "Tip";
		assert.equal(bones.find(bone => bone.name === wing)?.parent, "body");
		assert.equal(bones.find(bone => bone.name === tip)?.parent, wing);
		assert.equal(walkYaw?.[wing], sign * 40);
		assert.equal(walkYaw?.[tip], sign * 30);
	}
	assert.equal(restRotation?.body?.[0], 40);
});

test("variant poses share their base mob's animation", () => {
	for (const [name, base] of Object.entries(variantMobBases)) {
		assert.equal(entityPoses[name as keyof typeof variantMobBases], entityPoses[base]);
	}
});

test("fixture undead eyes are visibly darker than the brow and cheeks", () => {
	for (const name of ["zombie", "skeleton"] as const) {
		const { texture } = fixture.entities.get(name)!;
		const green = (x: number, y: number) => texture.pixels[(y * texture.width + x) * 4 + 1];
		for (const x of [9, 10, 13, 14]) {
			assert.ok(green(x, 12) + 55 < green(x, 11), name);
			assert.ok(green(x, 12) + 55 < green(x, 13), name);
		}
	}
});

test("adult zombie extends both arms and the idle skeleton grips a pack bow in its right hand", () => {
	for (const name of ["rightArm", "leftArm"]) {
		assert.equal(entityPoses.zombie.restRotation?.[name]?.[0], -90);
	}
	const skeleton = fixture.entities.get("skeleton")!;
	const socket = skeleton.bones.find(b => b.name === skeletonBow.bone);
	assert.equal(socket?.parent, "rightArm");
	assert.equal(entityPoses.skeleton.restRotation?.rightArm?.[0], -18);
	const pixels = fixture.tiles.get(skeletonBow.texture)!;
	const [u, v] = skeletonBow.grip.map(Math.floor);
	assert.equal(pixels[4 * (v * 16 + u) + 3], 255, "the grip must lie on the bow");
});

test("box UV mirror swaps sides and reverses U, with cube mirror taking precedence", () => {
	const cube: MobCube = { origin: [0, 0, 0], size: [2, 3, 4], uv: [1, 2] };
	assert.deepEqual(cubeFaces(cube), [[1, 6, 4, 3], [5, 6, 2, 3], [7, 6, 4, 3],
		[11, 6, 2, 3], [5, 2, 2, 4], [7, 2, 2, 4]]);
	assert.deepEqual(cubeFaces(cube, true), [[11, 6, -4, 3], [7, 6, -2, 3], [5, 6, -4, 3],
		[13, 6, -2, 3], [7, 2, -2, 4], [9, 2, -2, 4]]);
	assert.deepEqual(cubeFaces({ ...cube, mirror: false }, true), cubeFaces(cube));
});

test("explicit zero UV rotation is equivalent to omission and other rotations stay unsupported", () => {
	const { texture } = fixture.entities.get("cow")!;
	const resolve = (uv_rotation?: number) => resolveGeometry("geometry.test", new Map([["geometry.test", {
		width: 16, height: 16,
		bones: [{ name: "body", cubes: [{ origin: [0, 0, 0], size: [2, 2, 2], uv: { north: { uv: [0, 0], uv_rotation } } }] }],
	}]]), texture);
	const omitted = resolve(), zero = resolve(0);
	assert.ok(omitted && zero);
	assert.deepEqual(cubeFaces(zero.bones[0].cubes![0]), cubeFaces(omitted.bones[0].cubes![0]));
	for (const rotation of [90, 180, 270, 360]) assert.equal(resolve(rotation), undefined);
});

test("geometry requires a defined face with positive area after inflation", () => {
	const { texture } = fixture.entities.get("cow")!;
	const resolve = (size: MobCube["size"], face: string, inflate = 0) =>
		resolveGeometry("geometry.test", new Map([["geometry.test", {
			width: 16, height: 16,
			bones: [{ name: "body", rotation: [90, 0, 0], inflate,
				cubes: [{ origin: [0, 0, 0], size, uv: { [face]: { uv: [0, 0], uv_size: [2, 2] } } }] }],
		}]]), texture);
	assert.equal(resolve([0, 2, 2], "north"), undefined);
	assert.equal(resolve([2, 2, 4], "north", -1), undefined);
	assert.ok(resolve([0, 2, 2], "north", 1));
	assert.ok(resolve([2, 2, 0], "north"));
	assert.ok(resolve([0, 2, 2], "west"));
	assert.ok(resolve([2, 0, 2], "up"));
});

test("legacy inheritance retains base and added cubes and rejects a missing or cyclic base", () => {
	const { bones: baseBones, texture } = fixture.entities.get("sheep/sheared")!;
	const { bones } = fixture.entities.get("sheep")!;
	assert.ok(bones.some(b => b.name === "head" && b.cubes?.length === 1));
	assert.equal(bones.find(b => b.name === "body")?.cubes?.length, 3);
	assert.deepEqual(bones.find(b => b.name === "body")?.cubes?.[0], baseBones.find(b => b.name === "body")?.cubes?.[0]);
	assert.equal(bones.find(b => b.name === "leg2")?.parent, "root");
	for (const model of [
		{ "geometry.child:geometry.base": { bones } },
		{ "geometry.child:geometry.base": { bones }, "geometry.base:geometry.child": { bones } },
	]) assert.equal(resolveGeometry("geometry.child", geometryDefinitions(model), texture), undefined);
});

test("sixteen fleece colors follow the wool color numbering and dye the mask", () => {
	assert.equal(fleeceColors.length, 16);
	assert.deepEqual(fleeceColors[0], [255, 255, 255]);
	assert.deepEqual(fleeceColors[15], [176, 42, 37]);
	const source = Uint8Array.of(200, 100, 50, 255, 200, 100, 50, 1, 9, 9, 9, 0);
	const red = sheepPixels(source, 15);
	assert.deepEqual([...red.subarray(0, 4)], [Math.round(200 * 176 / 255), Math.round(100 * 42 / 255), Math.round(50 * 37 / 255), 255]);
	assert.ok(Math.abs(red[4] - 200) <= 1 && red[7] === 255);
	assert.deepEqual([...red.subarray(8)], [9, 9, 9, 0]);
	assert.deepEqual([...sheepPixels(source, 99).subarray(0, 4)], [200, 100, 50, 255]);
});
