import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { WorldAudio } from "./audio/world-audio.ts";
import { ClientCore, S2C } from "./client-core.ts";
import { ChunkGenCore } from "../shared/server-core.ts";
import {
	appendParticles, EMISSIVE_LIGHT, MAX_PARTICLES, miningFace, particlePosition, particleVertices,
	rainSplashes, spawnParticles, splashSurface, submerged, torchCells, torchParticles, updateParticles, type ParticleEvent,
} from "./particles.ts";
import type { BlockStateInfo } from "./placement.ts";

const light = [0, 6] as const;
const source = { frameCount: () => 4, fragment: () => ({ texture: 12, tint: [7, 80, 29] }), light: () => light };
const position = [10.5, 20.5, 30.5] as const;
const middle = () => 0.5;

const batches = [
	[{ kind: "fragment", position, state: 1 }, 14, 400, 900],
	[{ kind: "miningFragment", position, normal: [1, 0, 0], state: 1 }, 2, 300, 600],
	[{ kind: "waterSplash", position }, 12, 300, 600],
	[{ kind: "rainSplash", position }, 1, 250, 250],
	[{ kind: "flame", position }, 1, 700, 700],
	[{ kind: "torchSmoke", position }, 1, 900, 900],
	[{ kind: "crit", position }, 6, 300, 500],
	[{ kind: "lavaSpark", position }, 1, 600, 1000],
	[{ kind: "lavaSmoke", position }, 1, 700, 900],
	[{ kind: "deathPuff", position }, 8, 500, 800],
	[{ kind: "bubble", position }, 1, 1500, 1500],
	[{ kind: "heart", position }, 5, 900, 1300],
] as const satisfies ReadonlyArray<readonly [ParticleEvent, number, number, number]>;

test("each particle event uses its count, lifetime range and light at emission", () => {
	for (const [event, count, min, max] of batches) {
		for (const roll of [0, 0.999]) {
			const particles = spawnParticles(event, 150, () => roll, source);
			assert.equal(particles.length, count, event.kind);
			for (const particle of particles) {
				assert.equal(particle.startedAt, 150);
				assert.equal(particle.lifetime, min + roll * (max - min), event.kind);
				assert.deepEqual(particle.light, ["flame", "lavaSpark"].includes(event.kind) ? EMISSIVE_LIGHT : light);
			}
		}
	}
	const explosion = spawnParticles({ kind: "explosion", position }, 150, middle, source);
	assert.equal(explosion.filter(particle => particle.kind === "explosionFlash").length, 5);
	assert.equal(explosion.filter(particle => particle.kind === "explosionSmoke").length, 16);
	assert.deepEqual(explosion.slice(0, 5).map(p => [p.startedAt, p.lifetime, p.light]), Array(5).fill([150, 195, EMISSIVE_LIGHT]));
	assert.deepEqual(explosion.slice(5).map(p => [p.startedAt, p.lifetime, p.light]), Array(16).fill([245, 1200, light]));
});

test("WASM queues each parent's feet position and hearts rise from above it", async () => {
	const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../wasm/client.wasm", import.meta.url)), {});
	const core = new ClientCore(instance);
	const parents = [
		{ id: 0x80000002, position: [29999998.25, 70, -3.5] },
		{ id: 3, position: [29999998.5, 70, -2.75] },
	] as const;
	assert.equal(core.takeVillagerHearts(), null);
	for (const { id, position } of parents) {
		const spawn = new Uint8Array(34);
		const view = new DataView(spawn.buffer);
		spawn[0] = S2C.MobSpawn;
		view.setUint32(1, id);
		spawn[5] = 10;
		position.forEach((value, axis) => view.setFloat64(6 + axis * 8, value));
		assert.equal(core.packet(spawn), S2C.MobSpawn);
		assert.equal(core.packet(Uint8Array.of(S2C.VillagerHearts, ...spawn.subarray(1, 5))), S2C.VillagerHearts);
	}
	for (const parent of parents) {
		const event = core.takeVillagerHearts()!;
		assert.deepEqual(event, parent);
		const [x, y, z] = event.position;
		const hearts = spawnParticles({ kind: "heart", position: event.position }, 100, middle, {
			...source, frameCount: effect => Number(effect === "heart"),
		});
		assert.equal(hearts.length, 5);
		for (const heart of hearts) {
			assert.deepEqual(heart.position, [x, y + 1.9, z]);
			assert.equal(heart.velocity[1], 0.8);
			assert.equal(Math.hypot(heart.velocity[0], heart.velocity[2]), 0.15);
			assert.equal(heart.gravity, 0);
			assert.equal(heart.size, 0.3);
			assert.deepEqual(heart.art, { effect: "heart", frame: undefined });
			assert.deepEqual(heart.light, light);
		}
	}
	assert.equal(core.takeVillagerHearts(), null);
});

test("gravity uses seconds and bubbles expire in the first dry cell", () => {
	const [drop] = spawnParticles({ kind: "waterSplash", position }, 100, middle, source);
	const [x, y, z] = particlePosition(drop, 300);
	assert.ok(Math.abs(x - (10.5 - 0.2)) < 1e-9);
	assert.ok(Math.abs(y - (20.5 + 3 * 0.2 - 0.5 * 14 * 0.2 ** 2)) < 1e-9);
	assert.equal(z, 30.5);
	const [bubble] = spawnParticles({ kind: "bubble", position }, 100, middle, source);
	assert.deepEqual(updateParticles([drop, bubble], 599, ([, y]) => y === 20), [bubble]);
	assert.deepEqual(updateParticles([drop, bubble], 600, ([, y]) => y === 20), []);
	assert.deepEqual(updateParticles([bubble], 1600, () => true), []);
});

test("all particle types share the 768-particle cap, evicting the oldest emissions", () => {
	const [particle] = spawnParticles({ kind: "flame", position }, 0, middle, source);
	const active = Array.from({ length: MAX_PARTICLES }, (_, startedAt) => ({ ...particle, startedAt }));
	const spawned = spawnParticles({ kind: "explosion", position }, MAX_PARTICLES, middle, source);
	const kept = appendParticles(active, spawned);
	assert.equal(kept.length, 768);
	assert.equal(kept[0], active[21]);
	assert.deepEqual(kept.slice(-21), spawned);
	assert.equal(active.length, 768);
});

test("missing optional art suppresses every new particle type", () => {
	for (const [event] of batches) assert.deepEqual(spawnParticles(event, 0, middle, {
		...source, frameCount: () => 0, fragment: () => undefined,
	}), [], event.kind);
});

test("flipbooks advance over the lifetime, splash frames stay fixed and flames shrink", () => {
	const [crit] = spawnParticles({ kind: "crit", position }, 0, middle, source);
	const [splash] = spawnParticles({ kind: "waterSplash", position }, 0, middle, source);
	const [flame] = spawnParticles({ kind: "flame", position }, 0, middle, source);
	const frames = new Map([["crit", [12, 4]], ["waterSplash", [16, 4]], ["flame", [20, 1]]] as const);
	const render = (now: number) => particleVertices([crit, splash, flame], position, [1, 0, 0], [0, 1, 0], now, frames).effects;
	assert.deepEqual([0, 100, 200, 300].map(now => render(now)[6]), [12, 13, 14, 15]);
	assert.deepEqual([0, 100, 200, 300].map(now => render(now)[12 * 9 + 6]), [18, 18, 18, 18]);
	assert.equal(render(700).length, 0);
	const final = render(699);
	assert.ok(Math.abs((final[9] - final[0]) / flame.size - 0.6) < 0.001);
});

test("block fragments use four texels and mining starts just outside the hit face", () => {
	const face = miningFace({ x: 10, y: 20, z: 30, face: 3, hitY: 0.5, min: [0, 0, 0], max: [1, 1, 1] },
		[10.5, 20.5, 33], [0, 0, -1]);
	assert.deepEqual(face, { position: [10.5, 20.5, 31.015], normal: [0, 0, 1] });
	const [particle] = spawnParticles({ kind: "miningFragment", state: 1, ...face }, 0, middle, source);
	assert.deepEqual(particle.velocity, [0, 0, 1]);
	assert.deepEqual(particle.art, { texture: 12, tint: [7, 80, 29], uv: [6 / 16, 6 / 16, 10 / 16, 10 / 16] });
	const { fragments } = particleVertices([particle], position, [1, 0, 0], [0, 1, 0], 0, new Map());
	assert.equal(fragments[3], 6 / 16);
	assert.equal(fragments[4], 10 / 16);
	assert.equal(fragments[9], 1 + (7 | 80 << 8 | 29 << 16));
});

test("rain splashes use sampled rain heights within ten blocks of the camera", () => {
	const events = rainSplashes(position, 40, () => 0.999, () => 22);
	assert.equal(events.length, 40);
	for (const { position: [x, y, z] } of events) {
		assert.ok(Math.hypot(x - position[0], z - position[2]) <= 10);
		assert.equal(y, 22.02);
	}
	assert.deepEqual(rainSplashes(position, 40, middle, () => null), []);
});

test("torch scans visit only the 17 by 17 by 11 box and use the wall mesh cap", () => {
	const torch = { name: "wall_torch", model: "torch", stateName: "wall_torch[facing=west]" } as BlockStateInfo;
	let visits = 0;
	const torches = torchCells(position, ([x, y, z]) => {
		visits++;
		return x === 10 && y === 20 && z === 30 ? torch : undefined;
	});
	assert.equal(visits, 17 * 17 * 11);
	const [{ tip, phase }] = torches;
	assert.deepEqual(tip, [10.5 + 1 / 16, 20 + 13 / 16, 30.5]);
	assert.deepEqual(torchParticles(torches, position, phase - 1, phase).map(e => e.kind), ["flame", "torchSmoke"]);
	assert.deepEqual(torchParticles(torches, position, phase + 499, phase + 500).map(e => e.kind), ["flame"]);
	assert.deepEqual(torchParticles(torches, position, phase + 500, phase + 999), []);
});

test("water entry and submersion use the exposed height of the top water cell", () => {
	const water = { name: "water" } as BlockStateInfo;
	const flow = { name: "flowing_water", stateName: "flowing_water[level=4]" } as BlockStateInfo;
	const stateAt = ([, y]: readonly number[]) => Math.floor(y) === 20 ? water : Math.floor(y) === 21 ? flow : undefined;
	assert.deepEqual(splashSurface([10, 20, 30], stateAt), [10, 21.5, 30]);
	assert.equal(submerged([10, 20.99, 30], stateAt), true);
	assert.equal(submerged([10, 21.49, 30], stateAt), true);
	assert.equal(submerged([10, 21.5, 30], stateAt), false);
});

test("confirmed breaks share the audio event and retain the pre-prediction block for fragments", () => {
	const client = new WebAssembly.Module(readFileSync(new URL("../wasm/client.wasm", import.meta.url)));
	const server = new WebAssembly.Module(readFileSync(new URL("../wasm/server.wasm", import.meta.url)));
	const core = new ClientCore(new WebAssembly.Instance(client, {}));
	const bytes = ChunkGenCore.fromModule(server).generate(0n, 0, 0, 0);
	const chunk = new Uint8Array(9 + bytes.length);
	chunk[0] = S2C.ChunkData;
	chunk.set(bytes, 9);
	assert.equal(core.packet(chunk), S2C.ChunkData);
	const registry = core.blockRegistry();
	const stone = registry.findIndex(block => block.name === "stone");
	const water = registry.findIndex(block => block.name === "water");
	const events: ParticleEvent[] = [], sounds: string[] = [];
	const audio = new WorldAudio(core, registry, { hasPackSound: () => false, play: sound => sounds.push(sound.kind) },
		event => events.push(event));
	const update = (state: number) => {
		const bytes = new Uint8Array(14);
		bytes[0] = S2C.BlockUpdate;
		const view = new DataView(bytes.buffer);
		view.setInt32(5, 80);
		view.setUint8(13, state);
		assert.equal(audio.packet(bytes, [0.5, 80, 0.5], new Map(), 100), S2C.BlockUpdate);
	};
	update(stone);
	assert.equal(audio.predictBlock(0, 80, 0, 0, 50), true);
	assert.deepEqual(events, []);
	update(0);
	update(0);
	update(water);
	update(0);
	assert.deepEqual(events, [{ kind: "fragment", state: stone, position: [0.5, 80.5, 0.5] }]);
	assert.deepEqual(sounds.filter(kind => kind === "break"), ["break", "break"]);
	assert.equal(spawnParticles(events[0], 100, middle, source).length, 14);
});
