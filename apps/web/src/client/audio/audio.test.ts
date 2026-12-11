import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { setImmediate } from "node:timers/promises";
import { caveSound, fireSounds, fluidSounds, initialCaveAudio, initialFireAudio, initialFluidAudio } from "./ambient-audio.ts";
import { arrowHitPosition, arrowStopped, blockSound, creeperIgnited, distanceGain, effectKindGain, inventoryScreenSounds,
	materialFor, MAX_VOICES, mobRemovalSound, playerSounds, shouldPlayBubblePop, soundGain, spatialSound, voicesToStop,
	type Sound, type SynthesizedSound } from "./events.ts";
import { GameAudio } from "./engine.ts";
import { playEffect } from "./effects.ts";
import { decodeFsb } from "./fsb.ts";
import { musicPlan } from "./music.ts";
import { packSoundEvent, packSoundEvents, rainPackEvent } from "./pack-events.ts";
import { chooseSound, playbackPcm, type PackSounds } from "./pack-sounds.ts";
import { pcm16Fsb } from "../../../test/fsb-fixture.mjs";
import { WorldAudio } from "./world-audio.ts";
import { ClientCore, S2C, type ArrowEntity } from "../client-core.ts";
import type { Vec3 } from "../math.ts";
import { ChunkGenCore } from "../../shared/server-core.ts";

test("pack events use the material and mob, and unmapped sounds have no pack event", () => {
	assert.equal(packSoundEvent({ kind: "break", material: "glass" }), "random.glass");
	assert.equal(packSoundEvent({ kind: "step", material: "water" }), "random.swim");
	assert.equal(packSoundEvent({ kind: "mobDeath", mob: 0 }), "mob.cow.hurt");
	assert.equal(packSoundEvent({ kind: "eggThrow" }), null);
	assert.equal(packSoundEvent({ kind: "swordSwing" }), "game.player.attack.strong");
	assert.equal(packSoundEvent({ kind: "dye" }), "sign.dye.use");
	assert.ok(packSoundEvents.includes("sign.dye.use"));
	assert.ok(packSoundEvents.includes("game.player.attack.strong"));
	assert.equal(packSoundEvent({ kind: "dig", material: "glass" }), null);
	assert.ok(packSoundEvents.includes(rainPackEvent));
});

test("gravel and snow have distinct pack events and movement has a stone fallback", () => {
	for (const material of ["gravel", "snow"] as const) {
		for (const [kind, prefix] of [["break", "dig"], ["place", "place"], ["dig", "hit"],
			["step", "step"], ["jump", "jump"], ["land", "land"]] as const) {
			const event = `${prefix}.${material}`;
			assert.equal(packSoundEvent({ kind, material }), event);
			assert.ok(packSoundEvents.includes(event));
		}
	}
	for (const kind of ["jump", "land"] as const) {
		assert.equal(packSoundEvent({ kind, material: "glass" }), `${kind}.stone`);
		assert.equal(packSoundEvent({ kind, material: "earth" }), `${kind}.grass`);
		assert.equal(packSoundEvent({ kind, material: "wool" }), `${kind}.cloth`);
		assert.equal(packSoundEvent({ kind, material: "water" }), null);
		assert.equal(packSoundEvent({ kind, material: "lava" }), null);
	}
	assert.equal(packSoundEvent({ kind: "fallSmall" }), "damage.fallsmall");
	assert.equal(packSoundEvent({ kind: "fallBig" }), "damage.fallbig");
	assert.equal(packSoundEvent({ kind: "chestOpen" }), "random.chestopen");
	assert.equal(packSoundEvent({ kind: "chestClose" }), "random.chestclosed");
});

test("HUD and screen sounds are mapped to events included in pack import", () => {
	for (const [kind, event] of [
		["bubblePop", "hud.bubble.pop"],
		["screenOpen", "ui.drawer_open"],
		["screenClose", "ui.drawer_close"],
		["pageTurn", "item.book.page_turn"],
	] as const) {
		assert.equal(packSoundEvent({ kind }), event);
		assert.ok(packSoundEvents.includes(event));
	}
});

test("bubble pop plays on decreases while alive", () => {
	assert.equal(shouldPlayBubblePop(10, 9, false), true);
	assert.equal(shouldPlayBubblePop(3, 0, false), true);
	assert.equal(shouldPlayBubblePop(5, 5, false), false);
	assert.equal(shouldPlayBubblePop(5, 6, false), false);
	assert.equal(shouldPlayBubblePop(5, 10, false), false);
	assert.equal(shouldPlayBubblePop(null, 5, false), false);
	assert.equal(shouldPlayBubblePop(5, 4, true), false);
});

test("inventory screens and chests play sounds when their group opens or closes", () => {
	for (const kind of [0, 1, 2] as const) {
		assert.deepEqual(inventoryScreenSounds(null, kind), [{ kind: "screenOpen" }]);
		assert.deepEqual(inventoryScreenSounds(kind, null), [{ kind: "screenClose" }]);
		assert.deepEqual(inventoryScreenSounds(kind, kind), []);
		assert.deepEqual(inventoryScreenSounds(kind, 3), [{ kind: "screenClose" }, { kind: "chestOpen" }]);
		assert.deepEqual(inventoryScreenSounds(3, kind), [{ kind: "chestClose" }, { kind: "screenOpen" }]);
	}
	assert.deepEqual(inventoryScreenSounds(0, 1), []);
	assert.deepEqual(inventoryScreenSounds(1, 2), []);
	assert.deepEqual(inventoryScreenSounds(null, 3), [{ kind: "chestOpen" }]);
	assert.deepEqual(inventoryScreenSounds(3, null), [{ kind: "chestClose" }]);
	assert.deepEqual(inventoryScreenSounds(3, 3), []);
	assert.deepEqual(inventoryScreenSounds(null, null), []);
});

test("pack variants are selected in proportion to their weights", () => {
	const variants = [{ weight: 1 }, { weight: 3 }];
	assert.equal(chooseSound([], 0), undefined);
	assert.equal(chooseSound(variants, 0), variants[0]);
	assert.equal(chooseSound(variants, 0.249), variants[0]);
	assert.equal(chooseSound(variants, 0.25), variants[1]);
	assert.equal(chooseSound(variants, 0.999), variants[1]);
});

test("pack PCM is normalized and interpolated by an integer factor below 8 kHz", () => {
	const channels = [Int16Array.of(-32768, 0), Int16Array.of(32767, -32768)];
	assert.deepEqual(playbackPcm({ channels, sampleRate: 48000, sampleCount: 2 }), {
		sampleRate: 48000, length: 2,
		channels: [Float32Array.of(-1, 0), Float32Array.of(32767 / 32768, -1)],
	});
	assert.deepEqual(playbackPcm(decodeFsb(pcm16Fsb(channels, { rateCode: 0 }))), {
		sampleRate: 8000, length: 4,
		channels: [Float32Array.of(-1, -0.5, 0, 0), Float32Array.of(32767 / 32768, -1 / 65536, -1, -1)],
	});
	assert.equal(playbackPcm(decodeFsb(pcm16Fsb(channels, { rateCode: 10 }))).sampleRate, 96000);
	assert.equal(playbackPcm({ channels, sampleRate: 3703, sampleCount: 2 }).sampleRate, 11109);
	assert.throws(() => playbackPcm({ channels, sampleRate: 1, sampleCount: 4000 }), /playback length/);
});

test("effect gain depends on the sound kind", () => {
	assert.equal(effectKindGain("dig"), 0.44);
	assert.equal(effectKindGain("step"), 0.55);
	assert.equal(effectKindGain("mobAmbient"), 0.55);
	assert.equal(effectKindGain("place"), 0.82);
	assert.equal(effectKindGain("break"), 1);
	assert.equal(effectKindGain("explosion"), 1);
	assert.equal(effectKindGain("jump"), 0.5);
	assert.equal(effectKindGain("land"), 0.7);
	assert.equal(effectKindGain("lavaPop"), 0.6);
	assert.equal(effectKindGain("lavaAmbient"), 0.5);
	assert.equal(effectKindGain("waterAmbient"), 0.35);
	assert.equal(effectKindGain("fire"), 0.5);
	assert.equal(effectKindGain("cave"), 0.5);
});

test("material follows the block name, including the current registry variants", () => {
	for (const [material, names] of Object.entries({
		stone: ["stone", "cobblestone_stairs", "sandstone", "iron_ore", "obsidian"],
		wood: ["oak_planks", "oak_log", "oak_slab", "oak_fence", "crafting_table", "melon", "pumpkin"],
		earth: ["grass_block", "dirt", "coarse_dirt", "farmland"],
		sand: ["sand"],
		gravel: ["gravel"],
		snow: ["snow_block"],
		glass: ["glass", "ice"],
		wool: ["white_wool"],
		plant: ["oak_leaves", "placed_oak_leaves", "red_flower", "short_grass", "wheat", "carrots", "potatoes", "beetroots", "melon_vine", "pumpkin_vine"],
		water: ["water", "flowing_water"],
		lava: ["lava", "flowing_lava"],
	})) {
		for (const name of names) assert.equal(materialFor(name), material, name);
	}
});

test("block sounds use the removed or placed material and ignore unloaded and flowing states", () => {
	assert.deepEqual(blockSound("oak_leaves", "air"), { kind: "break", material: "plant" });
	assert.deepEqual(blockSound("air", "oak_log"), { kind: "place", material: "wood" });
	assert.deepEqual(blockSound("oak_log", "stripped_oak_log"), { kind: "place", material: "wood" });
	assert.deepEqual(blockSound("water", "glass"), { kind: "place", material: "glass" });
	assert.deepEqual(blockSound("air", "lava"), { kind: "place", material: "lava" });
	assert.equal(blockSound("stone", "stone"), null);
	assert.equal(blockSound(undefined, "stone"), null);
	assert.equal(blockSound("air", "flowing_water"), null);
	assert.equal(blockSound("flowing_lava", "air"), null);
});

test("distance and both volume controls multiply and sources beyond 32 blocks are silent", () => {
	const volumes = { master: 80, effects: 50, music: 60 };
	assert.equal(soundGain(volumes, "effects", 0), 0.4);
	assert.equal(soundGain(volumes, "effects", 16), 0.2);
	assert.equal(soundGain(volumes, "music"), 0.48);
	assert.equal(soundGain({ ...volumes, music: 0 }, "music"), 0);
	assert.equal(soundGain({ ...volumes, master: 0 }, "effects"), 0);
	assert.ok(distanceGain(31.99) > 0);
	assert.equal(distanceGain(32), 0);
	assert.equal(soundGain(volumes, "effects", 40), 0);
	const camera = { x: 0, y: 0, z: 0, yaw: 0 };
	assert.deepEqual(spatialSound(camera, [-16, 0, 0]), { pan: 1, distance: 16 });
	assert.deepEqual(spatialSound(camera, [0, 32, 0]), { pan: 0, distance: 32 });
	assert.equal(spatialSound({ ...camera, yaw: 180 }, [-16, 0, 0]).pan, -1);
});

test("the oldest voice must be discarded before starting the 25th effect", () => {
	let active: number[] = [];
	for (let i = 0; i < 100; i++) {
		active = active.slice(voicesToStop(active.length));
		active.push(i);
		assert.ok(active.length <= 24);
	}
	assert.equal(MAX_VOICES, 24);
	assert.deepEqual(active, Array.from({ length: 24 }, (_, i) => i + 76));
	assert.equal(voicesToStop(23), 0);
	assert.equal(voicesToStop(24), 1);
});

test("fixed random inputs give reproducible music plans and the required sound and silence ranges", () => {
	for (const sample of [0, 0.33, 0.99999]) {
		const day = musicPlan(false, () => sample);
		const night = musicPlan(true, () => sample);
		assert.deepEqual(day, musicPlan(false, () => sample));
		assert.ok(night.beat > day.beat);
		for (const [plan, root, scale] of [[day, 55, [0, 2, 4, 7, 9]], [night, 48, [0, 3, 5, 7, 10]]] as const) {
			assert.ok(plan.duration >= 60 && plan.duration <= 180);
			assert.ok(plan.silence >= 120 && plan.silence <= 300);
			assert.ok(plan.notes.length > 0);
			assert.equal(plan.notes[0].at, 0);
			assert.ok(plan.notes.every((note, i) => note.at >= (plan.notes[i - 1]?.at ?? 0)
				&& note.at + note.duration < plan.duration
				&& scale.includes((note.midi - root + 12) % 12)));
		}
	}
});

test("vitals compare only the previous living state and emit the appropriate transitions", () => {
	const alive = { health: 14, food: 13, dead: false };
	const dead = { health: 0, food: 13, dead: true };
	assert.deepEqual(playerSounds(alive, { ...alive, food: 19 }), [{ kind: "eat" }]);
	assert.deepEqual(playerSounds(alive, dead), [{ kind: "playerHurt" }, { kind: "death" }]);
	assert.deepEqual(playerSounds(dead, { health: 20, food: 20, dead: false }), []);
});

function clientForAudioTest(): ClientCore {
	const wasm = new WebAssembly.Module(readFileSync(new URL("../../wasm/client.wasm", import.meta.url)));
	return new ClientCore(new WebAssembly.Instance(wasm, {}));
}

test("jump and land use their respective floors and skip short drops, flight and water", t => {
	const core = clientForAudioTest();
	const registry = core.blockRegistry();
	const id = (name: string) => registry.findIndex(block => block.name === name);
	t.mock.method(core, "getBlock", (x: number, y: number) =>
		id(x === 2 ? "water" : y === 0 ? (x === 0 ? "gravel" : "snow_block") : "air"));
	const played: Sound[] = [];
	const audio = new WorldAudio(core, registry, { hasPackSound: () => false, play: sound => played.push(sound) });
	let before: Vec3 = [0.5, 1, 0.5];
	let now = 0;
	const move = (x: number, y: number, onGround: boolean, jump = false, flying = false) => {
		const position: Vec3 = [x, y, 0.5];
		audio.move(before, { position, velocity: [0, y - before[1], 0], onGround, flying }, jump, now += 50);
		before = position;
	};
	move(0.5, 1, true);
	move(0.5, 1.4, false, true);
	move(0.5, 2, false, true);
	move(1.5, 1.5, false);
	move(1.5, 1, true);
	assert.deepEqual(played.splice(0), [{ kind: "jump", material: "gravel" }, { kind: "land", material: "snow" }]);

	move(1.5, 1.99, false);
	move(1.5, 1, true);
	move(1.5, 1.4, false, true, true);
	move(1.5, 5, false, false, true);
	move(1.5, 1, true);
	move(2.5, 1, true);
	move(2.5, 1.4, false, true);
	move(2.5, 3, false, true);
	move(2.5, 1, true);
	assert.deepEqual(played, []);

	move(1.5, 4, false);
	audio.resetMovement();
	move(1.5, 1, true);
	assert.deepEqual(played, []);
});

test("water entry splashes only on a descent with time spent in the air", t => {
	const core = clientForAudioTest();
	const registry = core.blockRegistry();
	const water = registry.findIndex(block => block.name === "flowing_water");
	t.mock.method(core, "getBlock", (x: number, y: number) => x === 1 && y === 1 ? water : 0);
	const played: Sound[] = [];
	const audio = new WorldAudio(core, registry, { hasPackSound: () => false, play: sound => played.push(sound) });
	const dry: Vec3 = [0.5, 1.1, 0.5], wet: Vec3 = [1.5, 1, 0.5], above: Vec3 = [1.5, 2, 0.5];
	const move = (before: Vec3, position: Vec3, onGround: boolean, flying = false) => {
		audio.move(before, { position, velocity: [0, position[1] - before[1], 0], onGround, flying }, false, 0);
	};
	move(dry, dry, true);
	move(dry, wet, true); // Walking down a shallow ledge with contact.
	move([0.5, 0.5, 0.5], wet, false); // Entering while rising.
	move(above, wet, false, true);
	assert.deepEqual(played, []);

	move(above, above, false);
	move(above, wet, true); // Falling into water can also reach the bed that tick.
	move(wet, [1.5, 0.8, 0.5], false);
	assert.deepEqual(played, [{ kind: "splash" }]);
});

test("damage within 400 ms of a hard landing distinguishes both fall sounds", t => {
	const core = clientForAudioTest();
	const registry = core.blockRegistry();
	const stone = registry.findIndex(block => block.name === "stone");
	t.mock.method(core, "getBlock", (_x: number, y: number) => y === 0 ? stone : 0);
	const played: Sound[] = [];
	const audio = new WorldAudio(core, registry, { hasPackSound: () => false, play: sound => played.push(sound) });
	const feet: Vec3 = [0.5, 1, 0.5];
	const hurt = (health: number, now: number) => {
		const packet = Uint8Array.of(S2C.PlayerStatus, health, 1, 44, 0, 0, 20);
		assert.equal(audio.packet(packet, feet, new Map(), now), S2C.PlayerStatus);
	};
	const land = (at: number, height: number) => {
		const ledge: Vec3 = [0.5, height + 1, 0.5], airborne: Vec3 = [0.5, height, 0.5];
		audio.move(ledge, { position: airborne, velocity: [0, -1, 0], onGround: false, flying: false }, false, at - 50);
		audio.move(airborne, { position: feet, velocity: [0, 0, 0], onGround: true, flying: false }, false, at);
	};
	land(100, 3);
	hurt(17, 500);
	hurt(16, 501);
	land(1000, 4);
	hurt(12, 1000);
	land(2000, 4);
	hurt(11, 2401);
	land(2500, 4);
	audio.resetMovement();
	hurt(10, 2501);
	assert.deepEqual(played.filter(sound => sound.kind !== "land").map(sound => sound.kind),
		["fallSmall", "playerHurt", "fallBig", "playerHurt", "playerHurt"]);

	land(3000, 2.99);
	hurt(9, 3000);
	assert.equal(played.at(-1)?.kind, "playerHurt");
});

test("fluid scans sample 24 nearby cells and require exposed lava and flowing water", () => {
	const feet: Vec3 = [0.5, 0.5, 0.5];
	const reads: Vec3[] = [];
	const blocks = new Map([["0,0,0", "lava"], ["0,1,0", "stone"], ["2,0,0", "water"]]);
	const blockAt = (x: number, y: number, z: number) => {
		reads.push([x, y, z]);
		return blocks.get([x, y, z].join(",")) ?? "air";
	};
	const scan = (previous: typeof initialFluidAudio, now: number, available = true) => {
		let draw = 0;
		const random = () => draw++ % 6 === 3 ? 0.6 : 0.5;
		return fluidSounds(previous, now, feet, blockAt, random, () => available);
	};
	const first = scan(initialFluidAudio, 0);
	assert.deepEqual(first.sounds, []);
	assert.equal(reads.filter(([, y]) => y === 0).length, 24);
	reads.length = 0;
	assert.deepEqual(scan(first.state, 999).sounds, []);
	assert.deepEqual(reads, []);
	blocks.set("0,0,0", "flowing_lava");
	blocks.delete("0,1,0");
	blocks.set("2,0,0", "flowing_water");
	assert.deepEqual(scan(first.state, 1000, false).sounds, []);
	const exposed = scan(first.state, 1000);
	assert.deepEqual(exposed.sounds, [
		{ sound: { kind: "lavaPop" }, position: [0.5, 0.5, 0.5] },
		{ sound: { kind: "lavaAmbient" }, position: [0.5, 0.5, 0.5] },
		{ sound: { kind: "waterAmbient" }, position: [2.5, 0.5, 0.5] },
	]);
	reads.length = 0;
	assert.deepEqual(scan(exposed.state, 2000).sounds, []);
	assert.equal(reads.length, 24);
	const pop = scan(exposed.state, 2500);
	assert.deepEqual(pop.sounds.map(({ sound }) => sound.kind), ["lavaPop"]);
	assert.equal(exposed.state.waterAmbient, 9000);
	assert.equal(exposed.state.lavaAmbient, 12000);
	assert.deepEqual(scan(pop.state, 8999).sounds.map(({ sound }) => sound.kind), ["lavaPop"]);
	assert.deepEqual(scan(pop.state, 9000).sounds.map(({ sound }) => sound.kind), ["lavaPop", "waterAmbient"]);
	assert.deepEqual(scan(pop.state, 12000).sounds.map(({ sound }) => sound.kind), ["lavaPop", "lavaAmbient", "waterAmbient"]);

	let seed = 12345, samples = 0;
	fluidSounds(initialFluidAudio, 0, [-15.8, 64.3, 0.9], (x, y, z) => {
		assert.ok(Math.hypot(x + 0.5 + 15.8, y + 0.5 - 64.3, z + 0.5 - 0.9) <= 8);
		samples++;
		return "air";
	}, () => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 2 ** 32), () => true);
	assert.equal(samples, 24);
});

test("lava cooling selects fizz only for a confirmed update without a local placement prediction", () => {
	const core = clientForAudioTest();
	const module = new WebAssembly.Module(readFileSync(new URL("../../wasm/server.wasm", import.meta.url)));
	const bytes = ChunkGenCore.fromModule(module).generate(0n, 0, 0, 0);
	const chunk = new Uint8Array(9 + bytes.length);
	chunk[0] = S2C.ChunkData;
	chunk.set(bytes, 9);
	assert.equal(core.packet(chunk), S2C.ChunkData);
	const registry = core.blockRegistry();
	const state = (name: string) => registry.findIndex(block => block.name === name);
	const played: Sound[] = [];
	let hasFizz = true;
	const audio = new WorldAudio(core, registry, { hasPackSound: () => hasFizz, play: sound => played.push(sound) });
	const feet: Vec3 = [0.5, 80, 0.5], ids = new Map();
	const update = (name: string) => {
		const data = new Uint8Array(14);
		data[0] = S2C.BlockUpdate;
		new DataView(data.buffer).setInt32(5, 80);
		data[13] = state(name);
		assert.equal(audio.packet(data, feet, ids, 100), S2C.BlockUpdate);
		assert.equal(core.getBlock(0, 80, 0), state(name));
	};
	for (const [before, after] of [["lava", "obsidian"], ["flowing_lava", "cobblestone"], ["flowing_lava", "stone"]]) {
		update(before);
		update(after);
		assert.deepEqual(played.at(-1), { kind: "fizz" });
	}
	update("lava");
	assert.equal(audio.predictBlock(0, 80, 0, state("stone"), 50), true);
	update("stone");
	assert.deepEqual(played.at(-1), { kind: "place", material: "stone" });
	update("lava");
	hasFizz = false;
	update("obsidian");
	assert.deepEqual(played.at(-1), { kind: "place", material: "stone" });
	assert.equal(packSoundEvent({ kind: "fizz" }), "random.fizz");
});

test("burning mobs have individual cooldowns and share a rolling one-second limit", () => {
	const mobs = [1, 2, 3, 4, 17].map(x => ({ id: x, position: [x, 0, 0] as Vec3, burning: x !== 4 }));
	let state = initialFireAudio;
	const fire = (now: number) => {
		const result = fireSounds(state, now, [0, 0, 0], mobs, () => 0.5);
		state = result.state;
		return result.sounds.map(({ position }) => position[0]);
	};
	assert.deepEqual(fire(0), [1, 2]);
	assert.deepEqual(fire(999), []);
	assert.deepEqual(fire(1000), [3]);
	assert.deepEqual(fire(1599), []);
	assert.deepEqual(fire(1600), [1]);
	assert.deepEqual(fire(1999), []);
	assert.deepEqual(fire(2000), [2]);
	assert.deepEqual(fire(2600), [3]);
});

test("cave audio samples both light levels once a second, restarts on exit and observes its cooldown", () => {
	let state = initialCaveAudio;
	let light: [number, number] = [2, 7], reads = 0;
	const sample = (now: number, active = true) => {
		const result = caveSound(state, now, active ? () => { reads++; return light; } : null, () => 0.5);
		state = result.state;
		return result.play;
	};
	assert.equal(sample(0), false);
	assert.equal(sample(999), false);
	assert.equal(reads, 1);
	for (let now = 1000; now < 20000; now += 1000) assert.equal(sample(now), false);
	light = [3, 7];
	assert.equal(sample(20000), false);
	light = [2, 7];
	assert.equal(sample(21000), false);
	light = [2, 8];
	assert.equal(sample(22000), false);
	light = [2, 7];
	for (let now = 23000; now < 43000; now += 1000) assert.equal(sample(now), false);
	assert.equal(sample(43000), true);
	for (let now = 44000; now < 208000; now += 1000) assert.equal(sample(now), false);
	assert.equal(sample(208000), true);
	assert.equal(sample(372000, false), false);
	for (let now = 373000; now < 393000; now += 1000) assert.equal(sample(now), false);
	assert.equal(sample(393000), true);
});

test("creeper ignition and explosion are distinct from other mob removals", () => {
	assert.equal(creeperIgnited(0, 1), true);
	assert.equal(creeperIgnited(0, 18), false);
	assert.equal(creeperIgnited(1, 2), false);
	assert.deepEqual(mobRemovalSound({ kind: 6, fuse: 30 }, 30), { kind: "explosion" });
	assert.deepEqual(mobRemovalSound({ kind: 2, fuse: 0 }, 500), { kind: "mobDeath", mob: 2 });
	assert.equal(mobRemovalSound({ kind: 6, fuse: 10 }, Infinity), null);
});

test("arrow impacts infer embedding from the preserved vector and hits from the flight segment", () => {
	const arrow: ArrowEntity = { id: 1, position: [0, 0, 0], previous: [-2, 0, 0], velocity: [2, 0, 0], fresh: false };
	assert.equal(arrowStopped(arrow, { ...arrow, position: [1.5, 0, 0] }), true);
	assert.equal(arrowStopped(arrow, { ...arrow, velocity: [0, 0, 0] }), true);
	assert.equal(arrowStopped(arrow, { ...arrow, velocity: [1.98, -0.05, 0] }), false);
	assert.deepEqual(arrowHitPosition(arrow, [[1, 0.3, 0], [2, 2, 0]]), [1, 0, 0]);
	assert.equal(arrowHitPosition(arrow, [[5, 0, 0]]), null);
});

test("only nearby partial pickups count toward inventory gains and play pickup sounds", () => {
	const wasm = new WebAssembly.Module(readFileSync(new URL("../../wasm/client.wasm", import.meta.url)));
	const core = new ClientCore(new WebAssembly.Instance(wasm, {}));
	const played: Array<{ kind: Sound["kind"]; position?: Vec3 }> = [];
	const audio = new WorldAudio(core, [], { hasPackSound: () => false, play: (sound, position) => played.push({ kind: sound.kind, position }) });
	const packet = (data: Uint8Array) => assert.equal(audio.packet(data, [0, 0, 0], new Map()), data[0]);

	const drop = (id: number, position: Vec3) => {
		const spawn = new Uint8Array(35);
		const view = new DataView(spawn.buffer);
		spawn[0] = S2C.EntitySpawn;
		view.setUint32(1, id);
		view.setUint16(6, 1);
		spawn[8] = 4;
		position.forEach((value, axis) => view.setFloat64(11 + axis * 8, value));
		packet(spawn);
		packet(Uint8Array.of(S2C.EntityCount, 0, 0, 0, id, 3));
		assert.equal(core.entities.find(entity => entity.id === id)?.count, 3);
	};
	const far: Vec3 = [4, 0.9, 0];
	const near: Vec3 = [1, 0.9, 0];
	const otherNear: Vec3 = [0, 0.9, 1];
	drop(1, far);
	drop(2, near);
	drop(3, otherNear);
	assert.deepEqual(played, []);
	const inventory = new Uint8Array(3 + 42 * 5 + 1 + 12 * 5 + 6 + (27 + 4) * 5);
	inventory.set([S2C.Inventory, 0, 36, 0, 1, 2]);
	packet(inventory);
	assert.deepEqual(played, [
		{ kind: "pickup", position: near },
		{ kind: "pickup", position: otherNear },
	]);
});

const eggSound = (broken: boolean): number[] => {
	const bytes = new Uint8Array(26), view = new DataView(bytes.buffer);
	bytes[0] = S2C.EggSound;
	view.setFloat64(1, 2.5);
	view.setFloat64(9, 4);
	view.setFloat64(17, -6);
	bytes[25] = Number(broken);
	return [...bytes];
};

function synthesize(sound: SynthesizedSound, expectedSources = ["tone", "noise"]) {
	const starts: string[] = [];
	const stops: number[] = [];
	const node = { connect: () => node, disconnect() {} };
	let pitch = 0;
	const param = { setValueAtTime() {}, linearRampToValueAtTime() {}, exponentialRampToValueAtTime() {} };
	const source = (kind: string) => ({
		...node,
		start: () => starts.push(kind),
		stop: (time: number) => stops.push(time),
		onended: null as (() => void) | null,
	});
	const oscillator = { ...source("tone"), frequency: { ...param, setValueAtTime(value: number) { pitch = value; } }, type: "" };
	const noise = { ...source("noise"), buffer: null };
	const filter = { ...node, type: "", frequency: { value: 0 } };
	const context = {
		currentTime: 1,
		createGain: () => ({ ...node, gain: { ...param, value: 0 } }),
		createOscillator: () => oscillator,
		createBufferSource: () => noise,
		createBiquadFilter: () => filter,
	};
	let ended = false;
	playEffect(context as unknown as AudioContext, node as unknown as AudioNode,
		{ duration: 2 } as AudioBuffer, sound, 0.8, 0, () => { ended = true; });
	assert.deepEqual(starts, expectedSources);
	assert.equal(stops.length, expectedSources.length);
	assert.ok(stops.every(time => time === stops[0]));
	assert.ok(stops[0] > 1);
	oscillator.onended?.();
	assert.ok(ended);
	return { wave: oscillator.type, pitch, filter: filter.type, duration: stops[0] - 1 };
}

for (const [packet, kind, filterType, title, position] of [
	[[S2C.ToolBreak], "toolBreak", "highpass", "an accepted ToolBreak packet plays the synthesized snap", undefined],
	[[S2C.Shear], "shear", "bandpass", "an accepted Shear packet plays the synthesized cut", undefined],
	[[S2C.Dye], "dye", "bandpass", "an accepted Dye packet plays the synthesized rubbing sound", undefined],
	[eggSound(false), "eggThrow", "bandpass", "a confirmed egg throw synthesizes a sound at the launch position", [2.5, 4, -6]],
	[eggSound(true), "eggBreak", "highpass", "a confirmed egg break synthesizes a sound at the impact position", [2.5, 4, -6]],
] as const) {
	test(title, async () => {
		const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../../wasm/client.wasm", import.meta.url)), {});
		const core = new ClientCore(instance);
		const played: { sound: Sound; position: Vec3 | undefined }[] = [];
		const audio = new WorldAudio(core, [], { hasPackSound: () => false, play: (sound, position) => played.push({ sound, position }) });
		const feet: Vec3 = [0, 0, 0];
		const ids = new Map();
		assert.equal(audio.packet(Uint8Array.of(...packet, 0), feet, ids), -1);
		assert.equal(audio.packet(Uint8Array.of(...packet), feet, ids), packet[0]);
		assert.deepEqual(played, [{ sound: { kind }, position }]);

		const effect = synthesize({ kind });
		assert.equal(effect.wave, "triangle");
		assert.equal(effect.filter, filterType);
	});
}

test("fishing events reuse the positional bow, splash, and pickup sounds", async () => {
	const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const played: { sound: Sound; position: Vec3 | undefined }[] = [];
	const audio = new WorldAudio(core, [], { hasPackSound: () => false, play: (sound, position) => played.push({ sound, position }) });
	const packet = Uint8Array.from(eggSound(false));
	packet[0] = S2C.FishingSound;
	for (const [code, kind] of ["arrowShoot", "splash", "pickup"].entries()) {
		packet[25] = code;
		assert.equal(audio.packet(packet, [0, 0, 0], new Map()), S2C.FishingSound);
		assert.deepEqual(played.pop(), { sound: { kind }, position: [2.5, 4, -6] });
	}
	packet[25] = 3;
	assert.equal(audio.packet(packet, [0, 0, 0], new Map()), -1);
	assert.deepEqual(played, []);
});

test("armor events are requested from the pack and synthesize when absent", () => {
	for (const material of ["leather", "copper", "iron", "gold", "diamond", "generic"] as const) {
		const sound = { kind: "armorEquip", material } as const;
		const event = `armor.equip_${material}`;
		assert.equal(packSoundEvent(sound), event);
		assert.ok(packSoundEvents.includes(event));
		assert.equal(synthesize(sound).filter, "bandpass");
	}
});

test("Inventory plays armor changes after the first snapshot and ToolBreak suppresses removal once", () => {
	const wasm = new WebAssembly.Module(readFileSync(new URL("../../wasm/client.wasm", import.meta.url)));
	const core = new ClientCore(new WebAssembly.Instance(wasm, {}));
	const played: Sound[] = [];
	const audio = new WorldAudio(core, [], { hasPackSound: () => false, play: sound => played.push(sound) });
	const packet = (data: Uint8Array) => assert.equal(audio.packet(data, [0, 0, 0], new Map()), data[0]);
	const inventory = (helmet: number, chestplate: number, damage = 0) => {
		const data = new Uint8Array(435);
		data.set([S2C.Inventory, 0, 36]);
		const view = new DataView(data.buffer);
		for (const [slot, item] of [helmet, chestplate].entries()) {
			if (!item) continue;
			const offset = data.length - 20 + slot * 5;
			view.setUint16(offset, item);
			view.setUint8(offset + 2, 1);
			view.setUint16(offset + 3, damage);
		}
		packet(data);
	};

	inventory(210, 0);
	inventory(210, 0, 1);
	assert.deepEqual(played, []);
	inventory(222, 211);
	packet(Uint8Array.of(S2C.ToolBreak));
	inventory(0, 211);
	inventory(0, 0);
	assert.deepEqual(played.splice(0), [
		{ kind: "armorEquip", material: "gold" },
		{ kind: "armorEquip", material: "leather" },
		{ kind: "toolBreak" },
		{ kind: "armorEquip", material: "generic" },
	]);
	audio.reset();
	inventory(210, 0);
	assert.deepEqual(played, []);
});

test("moving spiders hiss on a cooldown and use the shared hurt and death effects", () => {
	const wasm = new WebAssembly.Module(readFileSync(new URL("../../wasm/client.wasm", import.meta.url)));
	const core = new ClientCore(new WebAssembly.Instance(wasm, {}));
	const played: { sound: Sound; position?: Vec3 }[] = [];
	const audio = new WorldAudio(core, [], { hasPackSound: () => false, play: (sound, position) => played.push({ sound, position }) });
	const hurtAt = new Map<number, number>();
	const packet = (data: Uint8Array) => assert.equal(audio.packet(data, [0, 0, 0], hurtAt), data[0]);
	const spawn = (id: number, kind: number) => {
		const data = new Uint8Array(34);
		data.set([S2C.MobSpawn, 0, 0, 0, id, kind]);
		packet(data);
	};
	const move = (id: number, x: number) => {
		const data = new Uint8Array(33);
		data.set([S2C.MobMove, 0, 0, 0, id]);
		new DataView(data.buffer).setFloat64(5, x);
		packet(data);
	};

	spawn(1, 7);
	spawn(2, 4);
	move(2, 1);
	move(1, 0);
	assert.deepEqual(played, []);
	move(1, 1);
	move(1, 2);
	packet(Uint8Array.of(S2C.MobHurt, 0, 0, 0, 1));
	hurtAt.set(1, performance.now());
	packet(Uint8Array.of(S2C.EntityRemove, 0, 0, 0, 1));
	assert.deepEqual(played, [
		{ sound: { kind: "mobAmbient", mob: 7 }, position: [1, 0, 0] },
		{ sound: { kind: "mobHurt", mob: 7 }, position: [2, 0, 0] },
		{ sound: { kind: "mobDeath", mob: 7 }, position: [2, 0, 0] },
	]);
	const [ambient, hurt, death] = (["mobAmbient", "mobHurt", "mobDeath"] as const).map(kind => synthesize({ kind, mob: 7 }));
	const zombie = synthesize({ kind: "mobHurt", mob: 4 });
	for (const spider of [ambient, hurt, death]) {
		assert.equal(spider.filter, "highpass");
		assert.ok(spider.pitch > zombie.pitch * 10);
		assert.ok(spider.duration < zombie.duration);
	}
	assert.ok(death.duration > hurt.duration && death.pitch < hurt.pitch);
});

for (const { mob, name, idle, cooldown, death = "death" } of [
	{ mob: 8, name: "squid", idle: "ambient", cooldown: 5000 },
	{ mob: 9, name: "bat", idle: "idle", cooldown: 4000 },
	{ mob: 16, name: "glow_squid", idle: "ambient", cooldown: 5000 },
	{ mob: 18, name: "fish", idle: "flop", cooldown: 5000, death: "hurt" },
	{ mob: 19, name: "fish", idle: "flop", cooldown: 5000, death: "hurt" },
	{ mob: 20, name: "pufferfish", idle: "flop", cooldown: 5000 },
] as const) test(`${name} (${mob}) voices use a per-mob movement cooldown with separate hurt and death events`, () => {
	const wasm = new WebAssembly.Module(readFileSync(new URL("../../wasm/client.wasm", import.meta.url)));
	const core = new ClientCore(new WebAssembly.Instance(wasm, {}));
	const played: { sound: Sound; position?: Vec3 }[] = [];
	const audio = new WorldAudio(core, [], { hasPackSound: () => false, play: (sound, position) => played.push({ sound, position }) });
	const hurtAt = new Map<number, number>();
	const packet = (data: Uint8Array, now: number) => assert.equal(audio.packet(data, [0, 0, 0], hurtAt, now), data[0]);
	for (const id of [1, 2]) {
		const data = new Uint8Array(34);
		data.set([S2C.MobSpawn, 0, 0, 0, id, mob]);
		packet(data, 0);
	}
	const move = (id: number, y: number, now: number) => {
		const data = new Uint8Array(33);
		data.set([S2C.MobMove, 0, 0, 0, id]);
		new DataView(data.buffer).setFloat64(13, y);
		packet(data, now);
	};
	move(1, 0, 50);
	assert.deepEqual(played, []);
	move(1, 1, 100);
	move(2, 4, 150);
	move(1, 2, 100 + cooldown - 1);
	assert.equal(played.length, 2);
	move(1, 3, 100 + cooldown);
	packet(Uint8Array.of(S2C.MobHurt, 0, 0, 0, 1), 150 + cooldown);
	hurtAt.set(1, 150 + cooldown);
	packet(Uint8Array.of(S2C.EntityRemove, 0, 0, 0, 1), 200 + cooldown);
	assert.deepEqual(played, [
		{ sound: { kind: "mobAmbient", mob }, position: [0, 1, 0] },
		{ sound: { kind: "mobAmbient", mob }, position: [0, 4, 0] },
		{ sound: { kind: "mobAmbient", mob }, position: [0, 3, 0] },
		{ sound: { kind: "mobHurt", mob }, position: [0, 3, 0] },
		{ sound: { kind: "mobDeath", mob }, position: [0, 3, 0] },
	]);
	for (const [kind, suffix] of [["mobAmbient", idle], ["mobHurt", "hurt"], ["mobDeath", "death"]] as const) {
		const sound = { kind, mob } as const;
		const event = `mob.${kind === "mobAmbient" && mob === 20 ? "fish" : name}.${kind === "mobDeath" ? death : suffix}`;
		assert.equal(packSoundEvent(sound), event);
		assert.ok(packSoundEvents.includes(event));
		const voice = synthesize(sound, ["tone"]);
		assert.equal(voice.wave, "sine");
		if (mob !== 9) assert.ok(voice.pitch < 125 && voice.duration < 0.32);
		else assert.ok(voice.pitch > 1400 && voice.duration < 0.2);
	}
});

test("variants select their pack events and synthesize the base mob's voice", t => {
	t.mock.method(Math, "random", () => 0.5);
	const variants = [
		[11, 4, "husk", "ambient", "hurt", "death"], [12, 5, "stray", "ambient", "hurt", "death"],
		[13, 4, "drowned", "say", "hurt", "death"], [14, 7, "spider", "say", "say", "death"],
		[15, 0, "cow", "say", "hurt", "hurt"], [16, 8, "glow_squid", "ambient", "hurt", "death"],
		[17, 4, "zombie_villager", "say", "hurt", "death"],
	] as const;
	for (const [mob, base, name, ...suffixes] of variants) {
		for (const [index, kind] of (["mobAmbient", "mobHurt", "mobDeath"] as const).entries()) {
			const event = `mob.${name}.${suffixes[index]}`;
			const sources = base === 8 ? ["tone"] : ["tone", "noise"];
			assert.equal(packSoundEvent({ kind, mob }), event);
			assert.ok(packSoundEvents.includes(event));
			assert.deepEqual(synthesize({ kind, mob }, sources), synthesize({ kind, mob: base }, sources));
		}
	}
});

test("cave spider voices use horizontal motion and the spider cooldown", () => {
	const wasm = new WebAssembly.Module(readFileSync(new URL("../../wasm/client.wasm", import.meta.url)));
	const core = new ClientCore(new WebAssembly.Instance(wasm, {}));
	const played: Sound[] = [];
	const audio = new WorldAudio(core, [], { hasPackSound: () => false, play: sound => played.push(sound) });
	const spawn = new Uint8Array(34);
	spawn.set([S2C.MobSpawn, 0, 0, 0, 1, 14]);
	audio.packet(spawn, [0, 0, 0], new Map(), 0);
	const move = (x: number, y: number, now: number) => {
		const data = new Uint8Array(33);
		data.set([S2C.MobMove, 0, 0, 0, 1]);
		const view = new DataView(data.buffer);
		view.setFloat64(5, x);
		view.setFloat64(13, y);
		audio.packet(data, [0, 0, 0], new Map(), now);
	};
	move(0, 1, 50);
	assert.deepEqual(played, []);
	move(1, 1, 100);
	move(2, 1, 3099);
	assert.deepEqual(played, [{ kind: "mobAmbient", mob: 14 }]);
	move(3, 1, 3100);
	assert.deepEqual(played, [{ kind: "mobAmbient", mob: 14 }, { kind: "mobAmbient", mob: 14 }]);
});

test("rain reports its target while sound is unavailable, muted or suspended", async t => {
	const original = Object.getOwnPropertyDescriptor(globalThis, "AudioContext");
	t.after(() => {
		if (original) Object.defineProperty(globalThis, "AudioContext", original);
		else Reflect.deleteProperty(globalThis, "AudioContext");
	});
	Object.defineProperty(globalThis, "AudioContext", { configurable: true, value: undefined });
	const camera = { x: 0, y: 0, z: 0, yaw: 0 };
	const unavailable = new GameAudio(camera);
	unavailable.updateRain(0.35);
	assert.equal(unavailable.stats().state, "unavailable");
	assert.equal(unavailable.stats().rain, 0.35);

	const target = t.mock.fn();
	const start = t.mock.fn();
	const connect = () => {};
	const filter = { connect, frequency: { value: 0 }, type: "" };
	const source = { connect, start, loop: false };
	const context = {
		state: "running",
		destination: {},
		sampleRate: 1,
		currentTime: 2,
		createGain: () => ({ gain: { value: 0, setTargetAtTime: target }, connect }),
		createBuffer: () => ({ getChannelData: () => new Float32Array(2) }),
		createBufferSource: () => source,
		createBiquadFilter: () => filter,
		async suspend() { this.state = "suspended"; },
		async resume() { this.state = "running"; },
	};
	Object.defineProperty(globalThis, "AudioContext", { value: function () { return context; } });
	const audio = new GameAudio(camera);
	audio.updateVolumes({ master: 80, effects: 0, music: 60 });
	audio.activate(false);
	audio.updateRain(1);
	assert.equal(audio.stats().rain, 1);
	assert.equal(start.mock.callCount(), 0);
	audio.updateVolumes({ master: 80, effects: 100, music: 60 });
	assert.equal(start.mock.callCount(), 1);
	assert.equal(source.loop, true);
	assert.equal(filter.type, "bandpass");
	assert.equal(filter.frequency.value, 2400);
	assert.deepEqual(target.mock.calls[0].arguments, [0.22, 2, 0.12]);
	audio.setVisible(false);
	audio.updateRain(0.35);
	assert.equal(audio.stats().rain, 0.35);
	assert.equal(target.mock.callCount(), 1);
	audio.setVisible(true);
	await setImmediate();
	assert.deepEqual(target.mock.calls[1].arguments, [0.22 * 0.35, 2, 0.12]);
	assert.equal(start.mock.callCount(), 1);
	audio.updateRain(0);
	assert.equal(audio.stats().rain, 0);
	assert.deepEqual(target.mock.calls[2].arguments, [0, 2, 0.12]);
});

test("pack samples share buffers, fall back after createBuffer fails and switch with the pack", t => {
	const saved = Object.getOwnPropertyDescriptor(globalThis, "AudioContext");
	t.after(() => {
		if (saved) Object.defineProperty(globalThis, "AudioContext", saved);
		else Reflect.deleteProperty(globalThis, "AudioContext");
	});
	const node = { connect: () => node, disconnect() {} };
	const param = { value: 0, setValueAtTime() {}, linearRampToValueAtTime() {}, exponentialRampToValueAtTime() {},
		setTargetAtTime: t.mock.fn() };
	const buffers: number[] = [];
	const gains: (typeof param)[] = [];
	const makeSource = () => ({ ...node, start() {}, stop: t.mock.fn(), buffer: null, loop: false,
		playbackRate: { value: 1 }, onended: null });
	const sources: ReturnType<typeof makeSource>[] = [];
	const context = {
		state: "running", currentTime: 1, sampleRate: 48000, destination: node,
		createGain() {
			const gain = { ...param };
			gains.push(gain);
			return { ...node, gain };
		},
		createBiquadFilter: () => ({ ...node, frequency: { value: 0 }, type: "" }),
		createOscillator: () => ({ ...makeSource(), frequency: param, type: "" }),
		createBufferSource() {
			const source = makeSource();
			sources.push(source);
			return source;
		},
		createBuffer(_channels: number, length: number, rate: number) {
			buffers.push(rate);
			if (rate === 49000) throw new Error("unsupported sample rate");
			return { duration: length / rate, copyToChannel() {}, getChannelData: () => new Float32Array(length) };
		},
		async suspend() { this.state = "suspended"; },
	};
	Object.defineProperty(globalThis, "AudioContext", { configurable: true, value: function () { return context; } });
	const sample = (sampleRate: number) => ({
		bytes: pcm16Fsb([Int16Array.of(0, 1000)], { sampleRate }),
		volume: 0.02, pitch: 1.5, weight: 1,
	});
	const old = sample(4000);
	const pack: PackSounds = new Map([["random.click", [old]], [rainPackEvent, [old]], ["hit.stone", [old]],
		["random.pop", [sample(49000)]], ["jump.stone", [old]], ["liquid.lavapop", [old]], ["place.stone", [old]],
		["random.fizz", [sample(49000)]], ["game.player.attack.strong", [old]], ["mob.villager.yes", [old]]]);
	const audio = new GameAudio({ x: 0, y: 0, z: 0, yaw: 0 }, pack);
	audio.activate(true);
	audio.updateRain(0.35);
	assert.equal(sources[1].loop, true);
	assert.equal(sources[0].buffer, sources[1].buffer);
	assert.equal(sources[0].playbackRate.value, 1.5);
	assert.deepEqual(param.setTargetAtTime.mock.calls[0].arguments, [0.22 * 0.35, 1, 0.12]);
	audio.play({ kind: "dig", material: "stone" }, [0, 0, 16]);
	assert.equal(gains.at(-1)?.value, 0.5 * 0.44 * old.volume);
	audio.play({ kind: "pickup" });
	audio.play({ kind: "pickup" });
	assert.deepEqual(buffers, [48000, 8000, 49000]);
	assert.equal(audio.stats().packPlayed, 3);
	assert.equal(audio.stats().synthesizedPlayed, 2);
	assert.deepEqual(audio.stats().counts, { click: 1, dig: 1, pickup: 2 });
	assert.equal(audio.stats().state, "running");

	audio.play({ kind: "jump", material: "stone" });
	audio.play({ kind: "lavaPop" });
	audio.play({ kind: "cave" });
	audio.play({ kind: "fallBig" });
	audio.play({ kind: "chestClose" });
	assert.equal(audio.hasPackSound({ kind: "fizz" }), true);
	audio.play({ kind: "fizz" });
	assert.equal(audio.hasPackSound({ kind: "fizz" }), false);
	assert.equal(audio.stats().packPlayed, 6);
	assert.equal(audio.stats().synthesizedPlayed, 4);
	assert.deepEqual(audio.stats().counts, { click: 1, dig: 1, pickup: 2, jump: 1, lavaPop: 1, fallBig: 1, chestClose: 1, place: 1 });

	audio.play({ kind: "swordSwing" });
	assert.equal(audio.stats().packPlayed, 7);
	audio.play({ kind: "villagerYes" }, [0, 0, 16]);
	assert.equal(gains.at(-1)?.value, 0.5 * old.volume);
	assert.equal(audio.stats().packPlayed, 8);
	assert.equal(audio.stats().counts.villagerYes, 1);
	audio.setPackSounds(new Map([[rainPackEvent, [sample(16000)]]]));
	assert.equal(sources[1].stop.mock.callCount(), 1);
	assert.equal(buffers.at(-1), 16000);
	assert.equal(audio.stats().packPlayed, 9);
	audio.play({ kind: "villagerYes" });
	assert.equal(audio.stats().counts.villagerYes, 1);
	assert.equal(audio.stats().synthesizedPlayed, 4);
	audio.play({ kind: "swordSwing" });
	assert.equal(audio.stats().synthesizedPlayed, 5);
	assert.equal(audio.stats().counts.swordSwing, 2);
	audio.setVisible(false);
	assert.equal(sources[0].stop.mock.callCount(), 1);
	assert.equal(audio.stats().state, "suspended");
});

test("a user gesture retries a pending resume and only the latest request can complete it", async t => {
	const requests: Array<ReturnType<typeof Promise.withResolvers<void>>> = [];
	const context = {
		state: "suspended",
		destination: {},
		sampleRate: 1,
		createGain: () => ({ gain: { value: 0 }, connect() {}, disconnect() {} }),
		createBuffer: () => ({ getChannelData: () => new Float32Array(2) }),
		resume() {
			const request = Promise.withResolvers<void>();
			requests.push(request);
			return request.promise;
		},
		async suspend() { this.state = "suspended"; },
		async close() { this.state = "closed"; },
	};
	const saved = Object.getOwnPropertyDescriptor(globalThis, "AudioContext");
	Object.defineProperty(globalThis, "AudioContext", { configurable: true, value: function () { return context; } });
	t.after(() => {
		if (saved) Object.defineProperty(globalThis, "AudioContext", saved);
		else Reflect.deleteProperty(globalThis, "AudioContext");
	});
	const warn = t.mock.method(console, "warn", () => {});
	const audio = new GameAudio({ x: 0, y: 0, z: 0, yaw: 0 });
	const play = t.mock.method(audio, "play", () => {});
	audio.activate(false);
	assert.equal(audio.state(), "suspended");
	requests.shift()!.reject(new DOMException("Audio requires a user gesture", "NotAllowedError"));
	await setImmediate();
	assert.equal(audio.state(), "suspended");
	assert.equal(warn.mock.callCount(), 0);

	audio.activate(false);
	context.state = "running";
	requests[0].resolve();
	await setImmediate();
	assert.equal(audio.state(), "running");

	audio.setVisible(false);
	audio.setVisible(true); // This attempt is outside a user gesture.
	audio.activate(true);
	audio.activate(true);
	assert.equal(requests.length, 4);
	requests[1].reject(new Error("superseded resume"));
	await setImmediate();
	assert.equal(audio.stats().state, "suspended");
	assert.equal(warn.mock.callCount(), 0);

	context.state = "running";
	requests[2].resolve();
	requests[3].resolve();
	await setImmediate();
	assert.equal(play.mock.callCount(), 1);
	assert.deepEqual(play.mock.calls[0].arguments, [{ kind: "click" }]);
	assert.equal(audio.stats().state, "running");

	audio.setVisible(false);
	audio.setVisible(true);
	audio.activate(true);
	const reason = new Error("latest resume failed");
	requests[5].reject(reason);
	await setImmediate();
	requests[4].reject(new Error("superseded after disable"));
	await setImmediate();
	assert.equal(audio.stats().state, "unavailable");
	assert.equal(play.mock.callCount(), 1);
	assert.deepEqual(warn.mock.calls.map(call => call.arguments), [["audio disabled", reason]]);
});
