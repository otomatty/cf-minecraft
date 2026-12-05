import type { Vec3 } from "../math.ts";
import { isLava, type AmbientSound } from "./events.ts";

type CanPlay = (sound: AmbientSound) => boolean;
type BlockAt = (x: number, y: number, z: number) => string | undefined;
type PositionedSound = { sound: AmbientSound; position: Vec3 };

const SCAN_INTERVAL = 1000;

// Choose actual cell centers within the sphere. Reserve space for the closest
// center on each of the remaining axes before choosing on the current axis.
function nearbyCell([x, y, z]: Vec3, random: () => number): Vec3 {
	const closestY = Math.floor(y) + 0.5 - y, closestZ = Math.floor(z) + 0.5 - z;
	const choose = (origin: number, radiusSquared: number) => {
		const radius = Math.sqrt(radiusSquared);
		const min = Math.ceil(origin - radius - 0.5);
		const max = Math.floor(origin + radius - 0.5);
		return min + Math.floor(random() * (max - min + 1));
	};
	const bx = choose(x, 64 - closestY ** 2 - closestZ ** 2);
	const remaining = 64 - (bx + 0.5 - x) ** 2;
	const by = choose(y, remaining - closestZ ** 2);
	const bz = choose(z, remaining - (by + 0.5 - y) ** 2);
	return [bx, by, bz];
}

interface FluidAudioState {
	scanAt: number;
	lavaPop: number;
	lavaAmbient: number;
	waterAmbient: number;
}

export const initialFluidAudio: FluidAudioState = { scanAt: 0, lavaPop: 0, lavaAmbient: 0, waterAmbient: 0 };

export function fluidSounds(previous: FluidAudioState, now: number, feet: Vec3, blockAt: BlockAt,
	random: () => number, canPlay: CanPlay) {
	const sounds: PositionedSound[] = [];
	if (now < previous.scanAt) return { state: previous, sounds };
	const state = { ...previous, scanAt: now + SCAN_INTERVAL };
	const hasPop = canPlay({ kind: "lavaPop" });
	const hasLava = canPlay({ kind: "lavaAmbient" });
	const hasWater = canPlay({ kind: "waterAmbient" });
	if (!hasPop && !hasLava && !hasWater) return { state, sounds };
	const pop = hasPop && now >= state.lavaPop;
	const lava = hasLava && now >= state.lavaAmbient;
	const water = hasWater && now >= state.waterAmbient;
	let exposedLava: Vec3 | undefined, flowingWater: Vec3 | undefined;
	for (let i = 0; i < 24; i++) {
		const [x, y, z] = nearbyCell(feet, random);
		const block = blockAt(x, y, z);
		if ((pop || lava) && !exposedLava && isLava(block) && blockAt(x, y + 1, z) === "air") {
			exposedLava = [x + 0.5, y + 0.5, z + 0.5];
		}
		if (water && !flowingWater && block === "flowing_water") flowingWater = [x + 0.5, y + 0.5, z + 0.5];
	}
	const emit = (kind: "lavaPop" | "lavaAmbient" | "waterAmbient", position: Vec3, interval: number) => {
		state[kind] = now + interval;
		sounds.push({ sound: { kind }, position });
	};
	if (exposedLava && pop) emit("lavaPop", exposedLava, 1500);
	if (exposedLava && lava) emit("lavaAmbient", exposedLava, 8000 + random() * 6000);
	if (flowingWater && water) emit("waterAmbient", flowingWater, 6000 + random() * 4000);
	return { state, sounds };
}

interface FireAudioState {
	recent: readonly number[];
	nextByMob: ReadonlyMap<number, number>;
}

export const initialFireAudio: FireAudioState = { recent: [], nextByMob: new Map() };

export function fireSounds(previous: FireAudioState, now: number, feet: Vec3,
	mobs: readonly { id: number; burning?: boolean; position: Vec3 }[], random: () => number) {
	if (previous.recent.length >= 2 && now - previous.recent[0] < 1000) return { state: previous, sounds: [] };
	const recent = previous.recent.filter(at => now - at < 1000);
	const sounds: PositionedSound[] = [];
	let nextByMob: Map<number, number> | undefined;
	for (const mob of mobs) {
		if (!mob.burning || now < (previous.nextByMob.get(mob.id) ?? 0)) continue;
		const [x, y, z] = mob.position;
		if (Math.hypot(x - feet[0], y - feet[1], z - feet[2]) > 16) continue;
		sounds.push({ sound: { kind: "fire" }, position: mob.position });
		nextByMob ??= new Map([...previous.nextByMob].filter(([, at]) => now < at));
		nextByMob.set(mob.id, now + 1200 + random() * 800);
		recent.push(now);
		if (recent.length === 2) break;
	}
	return { state: nextByMob ? { recent, nextByMob } : previous, sounds };
}

interface CaveAudioState {
	checkAt: number;
	darkSince: number | null;
	nextSound: number;
}

export const initialCaveAudio: CaveAudioState = { checkAt: 0, darkSince: null, nextSound: 0 };

export function caveSound(previous: CaveAudioState, now: number,
	light: (() => readonly [sky: number, block: number]) | null, random: () => number) {
	if (!light) return { state: previous.checkAt === 0 ? previous : { ...previous, checkAt: 0, darkSince: null }, play: false };
	if (now < previous.checkAt) return { state: previous, play: false };
	const [sky, block] = light();
	const darkSince = sky <= 2 && block <= 7 ? previous.darkSince ?? now : null;
	const play = darkSince !== null && now - darkSince >= 20000 && now >= previous.nextSound;
	return {
		state: { checkAt: now + SCAN_INTERVAL, darkSince, nextSound: play ? now + 90000 + random() * 150000 : previous.nextSound },
		play,
	};
}
