import { S2C, type ClientCore, type InventorySlot, type PlayerState } from "../client-core.ts";
import type { DigState } from "../dig.ts";
import type { ParticleEvent } from "../particles.ts";
import type { Vec3 } from "../math.ts";
import type { BlockStateInfo } from "../placement.ts";
import type { GameAudio } from "./engine.ts";
import { armorMaterials, arrowHitPosition, arrowStopped, blockSound, containsWater, creeperIgnited, materialFor, mobRemovalSound, playerSounds } from "./events.ts";
import { initialMovementAudio, movementSounds } from "./movement-audio.ts";
import { caveSound, fireSounds, fluidSounds, initialCaveAudio, initialFireAudio, initialFluidAudio } from "./ambient-audio.ts";

const CORRELATION_MS = 250;
const STEP_DISTANCE = 1.65;
const DIG_INTERVAL_MS = 220;
// Movement voice intervals, in protocol kind order.
const baseMobVoiceIntervals = { 7: 3000, 8: 5000, 9: 4000 } as const;
const MOB_VOICE_INTERVAL_MS: Readonly<Partial<Record<number, number>>> = {
	...baseMobVoiceIntervals, 14: baseMobVoiceIntervals[7], 16: baseMobVoiceIntervals[8],
	18: baseMobVoiceIntervals[8], 19: baseMobVoiceIntervals[8], 20: baseMobVoiceIntervals[8],
};

function blockCell(data: Uint8Array): Vec3 | null {
	if (data[0] !== S2C.BlockUpdate || data.length < 13) return null;
	const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
	return [view.getInt32(1), view.getInt32(5), view.getInt32(9)];
}

function itemCounts(inventory: readonly (InventorySlot | null)[]) {
	const counts = new Map<number, number>();
	for (const stack of inventory) {
		if (stack) counts.set(stack.item, (counts.get(stack.item) ?? 0) + stack.count);
	}
	return counts;
}

/** Observe the client mirror around packet application, including local block prediction. */
export class WorldAudio {
	private predictedBlocks = new Map<string, { state: number; at: number }>();
	private stuckArrows = new Set<number>();
	private nextMobVoice = new Map<number, number>();
	private hits: { position: Vec3; at: number }[] = [];
	private pickups: { item: number; count: number; position: Vec3; at: number }[] = [];
	private receivedInventory = false;
	private toolBroke = false;
	private readonly armorMaterialByItem: ReadonlyMap<number, typeof armorMaterials[keyof typeof armorMaterials]>;
	private stepDistance = 0;
	private movement = initialMovementAudio;
	private hardLandingAt = -Infinity;
	private fluids = initialFluidAudio;
	private fire = initialFireAudio;
	private cave = initialCaveAudio;
	private digStarted = -Infinity;
	private nextDig = 0;
	private core: ClientCore;
	private registry: readonly BlockStateInfo[];
	private audio: Pick<GameAudio, "play" | "hasPackSound">;
	private readonly emitParticle?: (event: ParticleEvent, now: number) => void;

	constructor(core: ClientCore, registry: readonly BlockStateInfo[], audio: Pick<GameAudio, "play" | "hasPackSound">,
		emitParticle?: (event: ParticleEvent, now: number) => void) {
		this.core = core;
		this.registry = registry;
		this.audio = audio;
		this.emitParticle = emitParticle;
		this.armorMaterialByItem = new Map(core.itemRegistry().filter(item => item.armor).map(item => [
			item.id, armorMaterials[item.name.split("_")[0] as keyof typeof armorMaterials],
		]));
	}

	reset(): void {
		this.predictedBlocks.clear();
		this.stuckArrows.clear();
		this.nextMobVoice.clear();
		this.hits = [];
		this.pickups = [];
		this.receivedInventory = false;
		this.toolBroke = false;
		this.fluids = initialFluidAudio;
		this.fire = initialFireAudio;
		this.cave = initialCaveAudio;
		this.resetMovement();
	}

	resetMovement(): void {
		this.stepDistance = 0;
		this.digStarted = -Infinity;
		this.movement = initialMovementAudio;
		this.hardLandingAt = -Infinity;
	}

	predictBlock(x: number, y: number, z: number, block: number, now = performance.now()): boolean {
		const state = this.core.getBlock(x, y, z);
		if (!this.core.predictBlock(x, y, z, block)) return false;
		for (const [key, pending] of this.predictedBlocks) {
			if (now - pending.at > 5000) this.predictedBlocks.delete(key);
		}
		const key = [x, y, z].join(",");
		if (!this.predictedBlocks.has(key)) this.predictedBlocks.set(key, { state, at: now });
		return true;
	}

	packet(data: Uint8Array, feet: Vec3, mobHurtAt: ReadonlyMap<number, number>, now = performance.now()): number {
		const { core, audio } = this;
		const cell = blockCell(data);
		const key = cell?.join(",");
		const pending = key === undefined ? undefined : this.predictedBlocks.get(key);
		const priorBlock = cell ? (pending && now - pending.at <= 5000 ? pending.state : core.getBlock(...cell)) : -1;
		const type = data[0];
		const removed = type === S2C.EntityRemove;
		const itemChanged = removed || type === S2C.EntityCount;
		const entityPacket = itemChanged || type === S2C.MobSpawn || type === S2C.MobMove || type === S2C.MobHurt || type === S2C.MobFuse
			|| type === S2C.ArrowMove || type === S2C.ArrowSpawn;
		const entity = entityPacket && data.length >= 5 ? new DataView(data.buffer, data.byteOffset, data.byteLength).getUint32(1) : -1;
		const priorMob = removed || type === S2C.MobFuse ? core.mobs.find(mob => mob.id === entity) : undefined;
		const priorItem = itemChanged && !priorMob ? core.entities.find(item => item.id === entity) : undefined;
		const priorArrow = (removed && !priorMob && !priorItem) || type === S2C.ArrowMove
			? core.arrows.find(arrow => arrow.id === entity) : undefined;
		const priorVitals = type === S2C.PlayerStatus ? { health: core.health, food: core.food, dead: core.dead } : null;
		const priorInventory = type === S2C.Inventory && this.pickups.length ? core.inventory : null;
		const priorArmor = type === S2C.Inventory && this.receivedInventory ? core.armor : null;

		const id = core.packet(data);
		if (id === S2C.BlockUpdate && cell && key !== undefined) {
			this.predictedBlocks.delete(key);
			const state = core.getBlock(...cell);
			const before = this.registry[priorBlock], after = this.registry[state];
			const sound = before?.waterlogged && after?.waterlogged ? null
				: blockSound(before?.name, before?.waterlogged && after?.name === "water" ? "air" : after?.name,
					!pending && audio.hasPackSound({ kind: "fizz" }));
			const source: Vec3 = [cell[0] + 0.5, cell[1] + 0.5, cell[2] + 0.5];
			if (sound) {
				audio.play(sound, source);
				if (sound.kind === "break" && sound.material !== "water" && sound.material !== "lava") {
					this.emitParticle?.({ kind: "fragment", position: source, state: priorBlock }, now);
				}
			} else if (before?.name.endsWith("_slab") && before.stateName !== after?.stateName
				&& before.first === after?.first && state === before.first + 2) {
				audio.play({ kind: "place", material: materialFor(before.name) }, source);
			} else if (after?.model === "door" && (state ^ priorBlock) === 1 && ((state - after.first) & 2) === 0) {
				audio.play({ kind: (state - after.first) & 1 ? "doorOpen" : "doorClose", cherry: after.name === "cherry_door" }, source);
			}
		} else if (id === S2C.FishingSound) {
			const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
			const kind = (["arrowShoot", "splash", "pickup"] as const)[view.getUint8(25)];
			if (kind) audio.play({ kind }, [view.getFloat64(1), view.getFloat64(9), view.getFloat64(17)]);
		} else if (id === S2C.EggSound) {
			const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
			audio.play({ kind: view.getUint8(25) ? "eggBreak" : "eggThrow" },
				[view.getFloat64(1), view.getFloat64(9), view.getFloat64(17)]);
		} else if (id === S2C.Shear) {
			audio.play({ kind: "shear" });
		} else if (id === S2C.Dye) {
			audio.play({ kind: "dye" });
		} else if (id === S2C.ToolBreak) {
			// The break packet precedes the Inventory snapshot that removes the item.
			this.toolBroke = true;
			audio.play({ kind: "toolBreak" });
		} else if (id === S2C.PlayerStatus && priorVitals) {
			for (const sound of playerSounds(priorVitals, core, now - this.hardLandingAt)) {
				audio.play(sound);
				if (sound.kind === "playerHurt" || sound.kind === "fallBig" || sound.kind === "fallSmall") {
					this.rememberHit([feet[0], feet[1] + 0.9, feet[2]], now);
				}
			}
			if (core.dead) this.resetCave();
		} else if (id === S2C.MobSpawn && MOB_VOICE_INTERVAL_MS[data[5]] !== undefined) {
			this.nextMobVoice.set(entity, 0);
		} else if (id === S2C.MobMove && now >= (this.nextMobVoice.get(entity) ?? Infinity)) {
			const mob = core.mobs.find(mob => mob.id === entity);
			const interval = mob && MOB_VOICE_INTERVAL_MS[mob.kind];
			if (mob && interval !== undefined) {
				const [x, y, z] = mob.position;
				const [px, py, pz] = mob.previous;
				const horizontal = mob.kind === 7 || mob.kind === 14;
				const distance = Math.hypot(x - px, horizontal ? 0 : y - py, z - pz);
				if (distance >= 0.01) {
					audio.play({ kind: "mobAmbient", mob: mob.kind }, mob.position);
					this.nextMobVoice.set(entity, now + interval);
				}
			}
		} else if (id === S2C.MobHurt) {
			const mob = core.mobs.find(mob => mob.id === entity);
			if (mob) {
				audio.play({ kind: "mobHurt", mob: mob.kind }, mob.position);
				const hit: Vec3 = [mob.position[0], mob.position[1] + 0.65, mob.position[2]];
				this.rememberHit(hit, now);
				this.emitParticle?.({ kind: "crit", position: hit }, now);
			}
		} else if (id === S2C.MobFuse && priorMob?.kind === 6 && creeperIgnited(priorMob.fuse, data[5])) {
			audio.play({ kind: "fuse" }, priorMob.position);
		} else if (id === S2C.ArrowSpawn || id === S2C.ArrowMove) {
			const arrow = core.arrows.find(arrow => arrow.id === entity);
			if (arrow?.fresh && id === S2C.ArrowSpawn) audio.play({ kind: "arrowShoot" }, arrow.position);
			else if (arrow && priorArrow && arrowStopped(priorArrow, arrow) && !this.stuckArrows.has(entity)) {
				this.stuckArrows.add(entity);
				audio.play({ kind: "arrowStick" }, arrow.position);
			}
		} else if (priorItem && (id === S2C.EntityRemove || id === S2C.EntityCount) && !core.dead) {
			const remaining = id === S2C.EntityRemove ? 0 : core.entities.find(item => item.id === entity)?.count;
			const [x, y, z] = priorItem.position;
			if (remaining !== undefined && remaining < priorItem.count &&
				Math.abs(x - feet[0]) <= 1.6 && Math.abs(z - feet[2]) <= 1.6 && Math.abs(y - feet[1] - 0.9) <= 1.8) {
				this.pickups = this.pickups.filter(pickup => now - pickup.at <= CORRELATION_MS);
				this.pickups.push({ item: priorItem.item, count: priorItem.count - remaining, position: priorItem.position, at: now });
			}
		} else if (id === S2C.EntityRemove) {
			if (priorMob) {
				this.nextMobVoice.delete(entity);
				const sound = mobRemovalSound(priorMob, now - (mobHurtAt.get(entity) ?? -Infinity));
				if (sound) audio.play(sound, priorMob.position);
				if (sound?.kind === "mobDeath") this.emitParticle?.({ kind: "deathPuff", position: priorMob.position }, now);
				// A lethal arrow can remove a mob without a final MobHurt packet.
				if (sound?.kind !== "explosion") this.rememberHit([priorMob.position[0], priorMob.position[1] + 0.65, priorMob.position[2]], now);
			} else if (priorArrow && !this.stuckArrows.delete(entity)) {
				const nearbyHits = this.hits.filter(hit => now - hit.at <= CORRELATION_MS);
				const point = arrowHitPosition(priorArrow, nearbyHits.map(hit => hit.position));
				if (point) audio.play({ kind: "arrowHit" }, point);
			}
		} else if (id === S2C.Inventory) {
			if (priorArmor) {
				for (const [slot, stack] of core.armor.entries()) {
					if (stack?.item === priorArmor[slot]?.item) continue;
					if (stack) {
						audio.play({ kind: "armorEquip", material: this.armorMaterialByItem.get(stack.item) ?? "generic" });
					} else if (!this.toolBroke) {
						audio.play({ kind: "armorEquip", material: "generic" });
					}
				}
			}
			this.receivedInventory = true;
			this.toolBroke = false;
			if (!priorInventory) return id;
			const before = itemCounts(priorInventory), after = itemCounts(core.inventory);
			for (const pickup of this.pickups) {
				if (now - pickup.at > CORRELATION_MS) continue;
				const gained = (after.get(pickup.item) ?? 0) - (before.get(pickup.item) ?? 0);
				if (gained <= 0) continue;
				audio.play({ kind: "pickup" }, pickup.position);
				after.set(pickup.item, (after.get(pickup.item) ?? 0) - pickup.count);
			}
			this.pickups = [];
		}
		return id;
	}

	private rememberHit(position: Vec3, now: number): void {
		this.hits = this.hits.filter(hit => now - hit.at <= CORRELATION_MS);
		this.hits.push({ position, at: now });
	}

	private blockAt(x: number, y: number, z: number) {
		return this.registry[this.core.getBlock(Math.floor(x), Math.floor(y), Math.floor(z))];
	}

	private floorMaterial([x, y, z]: Vec3) {
		const floor = this.blockAt(x, y - 0.05, z)?.name;
		const block = floor && floor !== "air" ? floor : this.blockAt(x, y - 0.55, z)?.name;
		return block && block !== "air" ? materialFor(block) : null;
	}

	move(before: Vec3, player: PlayerState, jump: boolean, now: number): void {
		const [x, y, z] = player.position;
		const inWater = containsWater(this.blockAt(x, y + 0.4, z));
		const wasInWater = containsWater(this.blockAt(before[0], before[1] + 0.4, before[2]));
		const result = movementSounds(this.movement, before[1], y, player.onGround, player.flying, jump, wasInWater, inWater);
		this.movement = result.state;
		if (result.splash) {
			this.audio.play({ kind: "splash" }, player.position);
			this.emitParticle?.({ kind: "waterSplash", position: player.position }, now);
		}
		if (result.drop >= 3) this.hardLandingAt = now;
		if (result.jump || result.drop >= 1) {
			const material = this.floorMaterial(result.jump ? before : player.position);
			if (material && material !== "water" && material !== "lava") {
				this.audio.play({ kind: result.jump ? "jump" : "land", material }, player.position);
			}
		}
	}

	walk(before: Vec3, player: PlayerState, walking: boolean): void {
		if (!walking || player.flying) {
			this.stepDistance = 0;
			return;
		}
		const [x, y, z] = player.position;
		const water = containsWater(this.blockAt(x, y + 0.4, z));
		if (!player.onGround && !water) {
			this.stepDistance = 0;
			return;
		}
		const distance = water ? Math.hypot(x - before[0], y - before[1], z - before[2]) : Math.hypot(x - before[0], z - before[2]);
		this.stepDistance += distance;
		if (this.stepDistance < STEP_DISTANCE) return;
		this.stepDistance %= STEP_DISTANCE;
		const material = water ? "water" : this.floorMaterial(player.position);
		if (material) {
			this.audio.play({ kind: "step", material }, player.position);
		}
	}

	resetCave(): void {
		if (this.cave.checkAt !== 0) this.cave = { ...this.cave, checkAt: 0, darkSince: null };
	}

	ambient(now: number, feet: Vec3, camera: Vec3, mobs: Parameters<typeof fireSounds>[3],
		active: boolean, random: () => number, lavaParticles = false): Vec3 | undefined {
		if (!active) {
			this.resetCave();
			return;
		}
		const fluids = fluidSounds(this.fluids, now, feet, (x, y, z) => this.blockAt(x, y, z)?.name, random,
			sound => (lavaParticles && sound.kind === "lavaPop") || this.audio.hasPackSound(sound));
		this.fluids = fluids.state;
		for (const { sound, position } of fluids.sounds) {
			if (sound.kind !== "lavaPop" || this.audio.hasPackSound(sound)) this.audio.play(sound, position);
		}

		if (this.audio.hasPackSound({ kind: "fire" })) {
			const fire = fireSounds(this.fire, now, feet, mobs, random);
			this.fire = fire.state;
			for (const { sound, position } of fire.sounds) this.audio.play(sound, position);
		}
		const light = this.audio.hasPackSound({ kind: "cave" }) ? () => this.core.entityLight(camera) : null;
		const cave = caveSound(this.cave, now, light, random);
		this.cave = cave.state;
		if (cave.play) this.audio.play({ kind: "cave" });
		return fluids.sounds.find(({ sound }) => sound.kind === "lavaPop")?.position;
	}

	dig(active: DigState["active"], now: number): boolean {
		if (!active) {
			this.digStarted = -Infinity;
			return false;
		}
		if (active.started !== this.digStarted) {
			this.digStarted = active.started;
			this.nextDig = active.started + 100;
		}
		if (now < this.nextDig) return false;
		this.nextDig = now + DIG_INTERVAL_MS;
		const block = this.registry[active.state];
		if (!block) return false;
		const material = materialFor(block.name);
		this.audio.play({ kind: "dig", material }, [active.x + 0.5, active.y + 0.5, active.z + 0.5]);
		return material !== "water" && material !== "lava";
	}
}
