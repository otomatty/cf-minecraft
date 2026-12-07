import { containsWater } from "./audio/events.ts";
import { FACE_NORMALS, type RayHit } from "./client-core.ts";
import { writeSprite } from "./entities.ts";
import type { Vec3 } from "./mobs/model.ts";
import type { BlockStateInfo } from "./placement.ts";
import type { EffectName } from "./texture-pack.ts";
import { TEX_SIZE } from "./textures.ts";

export const MAX_PARTICLES = 768;
export const EXPLOSION_SMOKE_SHADE = 0.68;
export const EMISSIVE_LIGHT = [16, 16] as const;

const particleStyles = {
	fragment: { count: 14, lifetime: [400, 900], size: [0.10, 0.16], gravity: 14 },
	miningFragment: { count: 2, lifetime: [300, 600], size: [0.10, 0.16], gravity: 14 },
	waterSplash: { count: 12, lifetime: [300, 600], size: [0.15, 0.24], gravity: 14, effect: "waterSplash" },
	rainSplash: { count: 1, lifetime: [250, 250], size: [0.14, 0.22], gravity: 0, effect: "rainSplash" },
	flame: { count: 1, lifetime: [700, 700], size: [0.12, 0.16], gravity: 0, effect: "flame" },
	torchSmoke: { count: 1, lifetime: [900, 900], size: [0.14, 0.20], gravity: 0, effect: "smoke" },
	crit: { count: 6, lifetime: [300, 500], size: [0.14, 0.22], gravity: 0, effect: "crit" },
	lavaSpark: { count: 1, lifetime: [600, 1000], size: [0.13, 0.19], gravity: 9, effect: "lavaSpark" },
	lavaSmoke: { count: 1, lifetime: [700, 900], size: [0.20, 0.28], gravity: 0, effect: "smoke" },
	deathPuff: { count: 8, lifetime: [500, 800], size: [0.28, 0.45], gravity: 0, effect: "deathPuff" },
	bubble: { count: 1, lifetime: [1500, 1500], size: [0.10, 0.15], gravity: 0, effect: "bubble" },
	heart: { count: 5, lifetime: [900, 1300], size: [0.25, 0.35], gravity: 0, effect: "heart" },
} as const;

export type ParticleKind = keyof typeof particleStyles | "explosionFlash" | "explosionSmoke";
export const particleKinds: readonly ParticleKind[] = [
	...Object.keys(particleStyles) as (keyof typeof particleStyles)[], "explosionFlash", "explosionSmoke",
];
type FragmentArt = { texture: number; tint?: readonly number[] };
type ParticleArt = { effect: EffectName; frame?: number } | (FragmentArt & { uv: readonly [number, number, number, number] });

export interface Particle {
	kind: ParticleKind;
	position: Vec3;
	velocity: Vec3;
	gravity: number;
	startedAt: number;
	lifetime: number;
	size: number;
	art: ParticleArt;
	light: readonly [number, number];
}

export type ParticleEvent =
	| { kind: "fragment"; position: Vec3; state: number }
	| { kind: "miningFragment"; position: Vec3; state: number; normal: Vec3 }
	| { kind: Exclude<keyof typeof particleStyles, "fragment" | "miningFragment"> | "explosion"; position: Vec3 };

interface ParticleSource {
	frameCount(effect: EffectName): number;
	fragment(state: number, position: Vec3): FragmentArt | undefined;
	light(position: Vec3): Particle["light"];
}

type Random = () => number;
const between = (random: Random, min: number, max: number) => min + random() * (max - min);

function radial(random: Random, min: number, max: number, y: number): Vec3 {
	const angle = random() * 2 * Math.PI;
	const speed = between(random, min, max);
	return [Math.cos(angle) * speed, y, Math.sin(angle) * speed];
}

function spawnExplosionParticles(center: Vec3, now: number, random: Random, light: ParticleSource["light"]): Particle[] {
	const particles: Particle[] = [];
	for (const [smoke, count] of [[false, 5], [true, 16]] as const) {
		for (let i = 0; i < count; i++) {
			const angle = (i + random()) * 2 * Math.PI / count;
			const x = Math.cos(angle), z = Math.sin(angle);
			const offset = 0.15 + random() * 0.45;
			const speed = 0.35 + random() * (smoke ? 0.65 : 3);
			const position: Vec3 = [center[0] + x * offset, center[1] + (random() - 0.3) * 0.65, center[2] + z * offset];
			particles.push({
				kind: smoke ? "explosionSmoke" : "explosionFlash",
				position,
				velocity: [x * speed, 0.4 + random() * 0.6, z * speed],
				gravity: 0,
				startedAt: now + (smoke ? 45 + random() * 100 : 0),
				lifetime: smoke ? 1050 + random() * 300 : 150 + random() * 90,
				size: smoke ? 0.65 + random() * 0.55 : 1.2 + random() * 0.65,
				art: { effect: smoke ? "smoke" : "explosion" },
				light: smoke ? light(position) : EMISSIVE_LIGHT,
			});
		}
	}
	return particles;
}

export function spawnParticles(event: ParticleEvent, now: number, random: Random, source: ParticleSource): Particle[] {
	const { kind, position: origin } = event;
	if (kind === "explosion") return spawnExplosionParticles(origin, now, random, source.light);
	const style = particleStyles[kind];
	let fragment: FragmentArt | undefined;
	let effect: EffectName | undefined;
	let frames = 0;
	if ("effect" in style) {
		effect = style.effect;
		frames = source.frameCount(effect);
		if (!frames) return [];
	} else if ("state" in event) {
		fragment = source.fragment(event.state, origin);
		if (!fragment) return [];
	}

	return Array.from({ length: style.count }, () => {
		let position = origin;
		let velocity: Vec3;
		switch (kind) {
			case "fragment": {
				const dx = random() - 0.5, dz = random() - 0.5;
				position = [origin[0] + dx, origin[1] + random() - 0.5, origin[2] + dz];
				const speed = between(random, 0.5, 2) / (Math.hypot(dx, dz) || 1);
				velocity = dx || dz ? [dx * speed, between(random, 1, 3), dz * speed] : radial(random, 0.5, 2, between(random, 1, 3));
				break;
			}
			case "miningFragment": {
				const speed = between(random, 0.5, 1.5);
				velocity = [event.normal[0] * speed, event.normal[1] * speed, event.normal[2] * speed];
				break;
			}
			case "waterSplash": velocity = radial(random, 0.5, 1.5, between(random, 2, 4)); break;
			case "rainSplash": velocity = [0, 0.6, 0]; break;
			case "flame": velocity = [0, 0.15, 0]; break;
			case "torchSmoke": velocity = [0, 0.4, 0]; break;
			case "crit": {
				const pitch = random() * 2 - 1;
				const speed = between(random, 1, 2.5);
				const horizontal = speed * Math.sqrt(1 - pitch ** 2);
				velocity = radial(random, horizontal, horizontal, speed * pitch);
				break;
			}
			case "lavaSpark": velocity = radial(random, 0, 0.8, between(random, 2, 3.5)); break;
			case "lavaSmoke": velocity = radial(random, 0, 0.15, 0.8); break;
			case "deathPuff":
				position = [origin[0] + between(random, -0.25, 0.25), origin[1] + between(random, 0.25, 0.85),
					origin[2] + between(random, -0.25, 0.25)];
				velocity = radial(random, 0.3, 1, 0.3);
				break;
			case "bubble": velocity = [0, 1, 0]; break;
			case "heart":
				position = [origin[0], origin[1] + 1.9, origin[2]];
				velocity = radial(random, 0, 0.3, between(random, 0.6, 1));
				break;
		}
		let art: ParticleArt;
		if (effect) {
			art = { effect, frame: kind === "waterSplash" || kind === "rainSplash" ? Math.floor(random() * frames) : undefined };
		} else {
			const width = 4 / TEX_SIZE;
			const u = Math.floor(random() * (TEX_SIZE - 3)) / TEX_SIZE;
			const v = Math.floor(random() * (TEX_SIZE - 3)) / TEX_SIZE;
			art = { ...fragment!, uv: [u, v, u + width, v + width] };
		}
		return {
			kind, position, velocity, gravity: style.gravity, startedAt: now, art,
			lifetime: between(random, style.lifetime[0], style.lifetime[1]),
			size: between(random, style.size[0], style.size[1]),
			light: kind === "flame" || kind === "lavaSpark" ? EMISSIVE_LIGHT : source.light(position),
		};
	});
}

/** Input order is emission order, including particles whose animation starts later. */
export function appendParticles(active: readonly Particle[], spawned: readonly Particle[]): Particle[] {
	return [...active, ...spawned].slice(-MAX_PARTICLES);
}

export function particlePosition(particle: Particle, now: number): Vec3 {
	const [x, y, z] = particle.position, [vx, vy, vz] = particle.velocity;
	const seconds = (now - particle.startedAt) / 1000;
	return [x + vx * seconds, y + vy * seconds - 0.5 * particle.gravity * seconds ** 2, z + vz * seconds];
}

export function updateParticles(particles: readonly Particle[], now: number, isWater: (position: Vec3) => boolean): Particle[] {
	return particles.filter(particle => {
		if (now >= particle.startedAt + particle.lifetime) return false;
		if (particle.kind !== "bubble") return true;
		const [x, y, z] = particle.position;
		const top = particlePosition(particle, now)[1];
		for (let cell = Math.floor(y); cell <= Math.floor(top); cell++) {
			if (!isWater([x, cell, z])) return false;
		}
		return true;
	});
}

type BlockAt = (position: Vec3) => BlockStateInfo | undefined;

// Match the exposed fluid top in the terrain mesh.
function waterHeight(water: BlockStateInfo | undefined): number {
	const level = water?.name === "flowing_water" ? Number(/level=(\d+)/.exec(water.stateName)?.[1]) : NaN;
	return Number.isFinite(level) ? 1 - level / 8 : 8 / 9;
}

export function submerged([x, y, z]: Vec3, stateAt: BlockAt): boolean {
	const water = stateAt([x, y, z]);
	if (!containsWater(water)) return false;
	const cell = Math.floor(y);
	return y < cell + waterHeight(water) || containsWater(stateAt([x, cell + 1, z]));
}

/** Find the surface of the water column entered by the player's feet. */
export function splashSurface([x, feetY, z]: Vec3, stateAt: BlockAt): Vec3 {
	let y = Math.floor(feetY + 0.4);
	let water = stateAt([x, y, z]);
	let above = stateAt([x, y + 1, z]);
	while (containsWater(above)) {
		y++;
		water = above;
		above = stateAt([x, y + 1, z]);
	}
	return [x, y + waterHeight(water), z];
}

export function miningFace(hit: RayHit, eye: Vec3, direction: Vec3): { position: Vec3; normal: Vec3 } {
	const normal = FACE_NORMALS[hit.face];
	const axis = normal.findIndex(value => value !== 0);
	const cell = [hit.x, hit.y, hit.z];
	const plane = cell[axis] + (normal[axis] > 0 ? hit.max : hit.min)[axis];
	const distance = direction[axis] === 0 ? 0 : (plane - eye[axis]) / direction[axis];
	const position = eye.map((value, i) => value + direction[i] * distance + normal[i] * 0.015);
	return { position: [position[0], position[1], position[2]], normal };
}

export function rainSplashes(camera: Vec3, count: number, random: Random, heightAt: (x: number, z: number) => number | null): ParticleEvent[] {
	const events: ParticleEvent[] = [];
	for (let i = 0; i < count; i++) {
		const angle = random() * Math.PI * 2;
		const radius = Math.sqrt(random()) * 10;
		const x = camera[0] + Math.cos(angle) * radius, z = camera[2] + Math.sin(angle) * radius;
		const height = heightAt(Math.floor(x), Math.floor(z));
		if (height !== null) events.push({ kind: "rainSplash", position: [x, height + 0.02, z] });
	}
	return events;
}

export function torchCells(camera: Vec3, stateAt: BlockAt) {
	const [cx, cy, cz] = camera.map(Math.floor);
	const torches: { cell: Vec3; tip: Vec3; phase: number }[] = [];
	for (let x = cx - 8; x <= cx + 8; x++) for (let z = cz - 8; z <= cz + 8; z++) {
		for (let y = cy - 5; y <= cy + 5; y++) {
			const torch = stateAt([x, y, z]);
			if (torch?.model !== "torch") continue;
			const wall = torch.name === "wall_torch";
			// The upright cap is at 10/16. Wall deformation lifts it by 3/16 and offsets it by -normal/16.
			const normal = wall ? FACE_NORMALS[2 + ["north", "south", "west", "east"].findIndex(facing => torch.stateName.endsWith(`=${facing}]`))] : FACE_NORMALS[1];
			const tip: Vec3 = [x + 0.5 - normal[0] / 16, y + (wall ? 13 : 10) / 16, z + 0.5 - normal[2] / 16];
			const phase = ((Math.imul(x, 353) + Math.imul(y, 547) + Math.imul(z, 733)) >>> 0) % 1000;
			torches.push({ cell: [x, y, z], tip, phase });
		}
	}
	return torches;
}

export function torchParticles(torches: ReturnType<typeof torchCells>, camera: Vec3, previous: number, now: number): ParticleEvent[] {
	const [cx, cy, cz] = camera.map(Math.floor);
	const events: ParticleEvent[] = [];
	for (const { cell: [x, y, z], tip, phase } of torches) {
		if (Math.abs(x - cx) > 8 || Math.abs(y - cy) > 5 || Math.abs(z - cz) > 8) continue;
		if (Math.floor((now - phase) / 500) > Math.floor((previous - phase) / 500)) events.push({ kind: "flame", position: tip });
		if (Math.floor((now - phase) / 1000) > Math.floor((previous - phase) / 1000)) events.push({ kind: "torchSmoke", position: tip });
	}
	return events;
}

type EffectFrames = ReadonlyMap<EffectName, readonly [firstFrame: number, frameCount: number]>;

export function particleVertices(particles: readonly Particle[], camera: Vec3, side: Vec3, up: Vec3, now: number,
	frames: EffectFrames, fallbackLayer = 0): { effects: Float32Array<ArrayBuffer>; fragments: Float32Array<ArrayBuffer> } {
	const effects: number[] = [], fragments: number[] = [];
	for (const particle of particles) {
		const { art, kind, size, light, startedAt, lifetime } = particle;
		const age = now - startedAt;
		if (age < 0 || age >= lifetime) continue;
		const progress = age / lifetime;
		const explosion = kind === "explosionFlash" || kind === "explosionSmoke";
		let scale = kind === "flame" ? 1 - 0.4 * progress : 1;
		let texture: number, shade = 1;
		if ("effect" in art) {
			const [first, count] = frames.get(art.effect) ?? [0, 0];
			if (!count && !explosion) continue;
			texture = count ? first + (art.frame ?? Math.floor(progress * count)) : fallbackLayer;
			if (explosion) scale = count ? 1 - 0.45 * progress : 0.3 + progress;
			if (count && (kind === "explosionSmoke" || kind === "torchSmoke" || kind === "lavaSmoke")) shade = EXPLOSION_SMOKE_SHADE;
		} else {
			texture = art.texture;
		}
		const half = size * scale / 2;
		const position = particlePosition(particle, now);
		const point = (horizontal: number, vertical: number): Vec3 => {
			const coordinate = (axis: number) => position[axis] - camera[axis] + half * (side[axis] * horizontal + up[axis] * vertical);
			return [coordinate(0), coordinate(1), coordinate(2)];
		};
		const fragment = "uv" in art ? art : undefined;
		writeSprite(fragment ? fragments : effects, {
			corners: [point(-1, -1), point(1, -1), point(1, 1), point(-1, 1)],
			texture, shade, light, uv: fragment?.uv, tint: fragment?.tint,
		}, Boolean(fragment));
	}
	return { effects: new Float32Array(effects), fragments: new Float32Array(fragments) };
}
