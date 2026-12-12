import { bowPullingTextures, castRodTexture, fishingHookTexture, fishingItemTextures, type TextureLayout } from "./textures.ts";
import type { BlockStateInfo } from "./placement.ts";
import type { LayerCounts } from "./mesh-layers.ts";
import type { LightMutation } from "./light-pool.ts";
import type { ChatLine } from "./chat.ts";
import type { DigBounds } from "./dig.ts";

// Wrapper around the client WebAssembly module (crates/wasm-client): the
// local mirror of the world, packet codec, mesher and ray casts.

export interface ItemInfo { id: number; name: string; maxStack: number; block: number | null; texture: string | null; food: number | null; compostChance?: number | null; spawnMob?: MobKind | null; durability: number | null; armor: { slot: ArmorSlot; defense: number } | null }
export type ArmorSlot = 0 | 1 | 2 | 3; // Head, chest, legs, feet.
export interface InventorySlot { item: number; count: number; damage: number }
export interface TradeOffer {
	payment: [InventorySlot, InventorySlot | null];
	result: InventorySlot;
	remaining: number;
}
export interface TradeOffers {
	stage: number;
	selected: number | null;
	offers: TradeOffer[];
}

export interface ItemEntity extends InventorySlot { id: number; position: [number, number, number]; previous: [number, number, number] }
export type MobKind = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20;
export type WoolColor = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15;
export interface EggEntity { id: number; position: [number, number, number]; previous: [number, number, number] }
export interface ArrowEntity { id: number; position: [number, number, number]; previous: [number, number, number]; velocity: [number, number, number]; fresh: boolean }
export interface MobEntity { id: number; kind: MobKind; position: [number, number, number]; previous: [number, number, number]; yaw: number; hurt: number; fuse: number; burning: boolean; woolColor: WoolColor; sheared: boolean; profession: number; villagerBiome: number; baby: boolean }
export interface PlayerSkin {
	kind: "steve" | "alex" | "custom";
	model: "classic" | "slim";
	/** Lowercase SHA-256 hex. Present only for a custom skin. */
	hash: string | null;
}
export interface PlayerEntity { id: number; name: string; position: [number, number, number]; previous: [number, number, number]; yaw: number; pitch: number; skin: PlayerSkin }
export interface ClientExports {
	client_abi_version(): number;
	client_cartography_map(generator: number, x: number, z: number): number;
	client_enc_use_entity(id: number): number;
	client_enc_attack(id: number): number;
	client_enc_attack_player(id: number): number;
	client_enc_dig_start(x: number, y: number, z: number): number;
	client_enc_dig_abort(): number;
	client_mining_ticks(block: number, held: number): number;
	client_mining_drops(block: number, held: number): boolean;
	client_entities(): number;
	client_mobs(): number;
	client_players(): number;
	client_player_armor(id: number, slot: number): number;
	client_arrows(): number;
	client_eggs(): number;
	client_bobbers(): number;
	client_entity_light(x: number, y: number, z: number): number;
	client_enc_drop_item(x: number, y: number, z: number): number;
	client_game_mode(): number;
	client_health(): number;
	client_air(): number;
	client_food(): number;
	client_dead(): number;
	client_sleeping(): number;
	client_death_cause(): number;
	client_enc_respawn(): number;
	client_enc_stop_sleeping(): number;
	client_enc_use_item(): number;
	client_enc_stop_using_item(): number;
	client_enc_cancel_using_item(): number;
	client_enc_click_slot(slot: number, button: number, shift: number): number;
	client_enc_close_inventory(): number;
	client_enc_use_block(x: number, y: number, z: number): number;
	client_enc_use_bucket(x: number, y: number, z: number): number;
	client_screen(): number;
	client_furnace_time(index: number): number;
	client_selected_slot(): number;
	client_slot_item(slot: number): number;
	client_slot_count(slot: number): number;
	client_slot_damage(slot: number): number;
	client_item_registry(): number;
	client_enc_select_slot(slot: number): number;
	client_enc_creative_set_slot(slot: number, item: number, count: number): number;
	memory: WebAssembly.Memory;
	mc_alloc(len: number): number;
	mc_free(ptr: number, len: number): void;
	client_new(): void;
	client_player_reset(x: number, y: number, z: number): void;
	client_player_toggle_flight(): number;
	client_player_tick(forward: number, strafe: number, yaw: number, flags: number): void;
	client_reset_world(): void;
	client_out_ptr(): number;
	client_mesh_ptr(): number;
	client_mesh_count(layer: number): number;
	client_packet(ptr: number, len: number): number;
	client_take_chat(): number;
	client_take_explosion(): number;
	client_take_villager_hearts(): number;
	client_enc_chat(ptr: number, len: number): number;
	client_predict_block(x: number, y: number, z: number, block: number): number;
	client_seed(): bigint;
	client_spawn(axis: number): number;
	client_view_distance(): number;
	client_game_time(): bigint;
	client_day_time(): bigint;
	client_raining(): number;
	client_rain_height(x: number, z: number): number;
	client_chunk_count(): number;
	client_dirty_count(): number;
	client_hidden_dirty_count(): number;
	client_visible_count(): number;
	client_update_visibility(x: number, y: number, z: number, enabled: number): number;
	client_pop_dirty(x: number, y: number, z: number): number;
	client_padded(cx: number, sy: number, cz: number): number;
	client_padded_ptr(): number;
	mesh_padded(ptr: number, len: number, sky: number, block: number): number;
	client_light_step(x: number, z: number): number;
	client_light_pending(): number;
	client_external_light(enabled: number): void;
	client_light_generation(cx: number, cz: number, generation: number): void;
	client_light_export_mode(): void;
	client_take_light_updates(): number;
	client_apply_light_updates(ptr: number, len: number): number;
	client_padded_light(cx: number, sy: number, cz: number): number;
	client_padded_sky_ptr(): number;
	client_padded_block_ptr(): number;
	client_is_dirty(cx: number, sy: number, cz: number): number;
	client_requeue_dirty(cx: number, sy: number, cz: number): void;
	client_mesh(cx: number, sy: number, cz: number): number;
	client_take_unloaded(): number;
	client_get_block(x: number, y: number, z: number): number;
	client_box_blocked(minX: number, minY: number, minZ: number, maxX: number, maxY: number, maxZ: number): number;
	client_torch_placement(x: number, y: number, z: number, face: number): number;
	client_has_full_face(x: number, y: number, z: number, face: number): number;
	client_selection_bounds(x: number, y: number, z: number): number;
	client_raycast(ox: number, oy: number, oz: number, dx: number, dy: number, dz: number, max: number): number;
	client_raycast_sources(ox: number, oy: number, oz: number, dx: number, dy: number, dz: number, max: number): number;
	client_enc_hello(view: number): number;
	client_player_position(axis: number): number;
	client_enc_teleport(x: number, y: number, z: number): number;
	client_enc_pos(x: number, y: number, z: number, yaw: number, pitch: number): number;
	client_enc_spawn_egg(x: number, y: number, z: number, face: number): number;
	client_enc_set_block(x: number, y: number, z: number, block: number): number;
	client_biome_colors(): number;
	client_map_palette(): number;
	client_biome_precipitation(): number;
	tint_biome_cells(seed: bigint, generator: number, cx: number, cz: number): number;
	tint_out_ptr(): number;
	client_texture_names(): number;
	client_sprite_start(): number;
	client_block_names(): number;
	client_block_registry(): number;
}

/** Server-to-client packet ids (crates/protocol). */
export const S2C = { Welcome: 0, ChunkData: 1, UnloadChunk: 2, BlockUpdate: 3, TimeUpdate: 4, PlayerCorrect: 5, Inventory: 6, EntitySpawn: 7, EntityMove: 8, EntityCount: 9, EntityRemove: 10, DigProgress: 11, PlayerStatus: 12, MobSpawn: 13, MobMove: 14, MobHurt: 15, ArrowSpawn: 16, ArrowMove: 17, MobFuse: 18, Chat: 19, PlayerKnockback: 20, MobBurning: 21, Explosion: 22, PlayerSpawn: 23, PlayerMove: 24, PlayerRemove: 25, ToolBreak: 26, SheepAppearance: 27, Shear: 28, EggSpawn: 29, EggSound: 30, Sleeping: 31, Weather: 32, PlayerArmor: 33, CartographyMap: 34, VillagerAppearance: 35, TradeOffers: 36, MobHearts: 37, MapData: 38, Dye: 39, FishingSpawn: 40, FishingMove: 41, FishingSplash: 42 } as const;

export const CLIENT_ABI_VERSION = 1;
export const WORDS_PER_QUAD = 8;
export const LIGHT_FRAME_BUDGET_MS = 2;
export const MIN_Y = -64;

export const PLAYER_TICK_SECONDS = 1 / 20;

/** Keep every resolved tick in the report stream, even during frame catch-up. */
export function advancePlayerFrame(accumulatedSeconds: number, tick: () => void, report: () => void): number {
	while (accumulatedSeconds >= PLAYER_TICK_SECONDS) {
		tick();
		report();
		accumulatedSeconds -= PLAYER_TICK_SECONDS;
	}
	return accumulatedSeconds;
}

export interface PlayerState {
	position: [number, number, number];
	velocity: [number, number, number];
	onGround: boolean;
	flying: boolean;
}

export interface RayHit {
	/** Intersection Y relative to the hit cell, including 1 at its top edge. */
	hitY: number;
	/** Local selection bounds in block units. */
	min: readonly [number, number, number];
	max: readonly [number, number, number];
	x: number;
	y: number;
	z: number;
	/** Face that was hit, in the game's Direction order: down, up, north, south, west, east. */
	face: number;
}

export const FACE_NORMALS: ReadonlyArray<readonly [number, number, number]> = [
	[0, -1, 0],
	[0, 1, 0],
	[0, 0, -1],
	[0, 0, 1],
	[-1, 0, 0],
	[1, 0, 0],
];

export interface FishingEntity extends EggEntity {
	owner: number;
	own: boolean;
	biting: boolean;
}

export class ClientCore {
	get entities(): ItemEntity[] {
		const bytes = this.out(this.x.client_entities());
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		const result: ItemEntity[] = [];
		// Each packed record has a seven-byte header followed by six f64 coordinates and two bytes of damage.
		for (let offset = 0; offset < bytes.length; offset += 57) {
			result.push({
				id: view.getUint32(offset), item: view.getUint16(offset + 4), count: view.getUint8(offset + 6), damage: view.getUint16(offset + 55),
				position: [view.getFloat64(offset + 7), view.getFloat64(offset + 15), view.getFloat64(offset + 23)],
				previous: [view.getFloat64(offset + 31), view.getFloat64(offset + 39), view.getFloat64(offset + 47)],
			});
		}
		return result;
	}

	get mobs(): MobEntity[] {
		const bytes = this.out(this.x.client_mobs());
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		const result: MobEntity[] = [];
		// Nine bytes for ID, kind and yaw, six f64 coordinates, a u32 hurt sequence, and one byte each for fuse, burning, wool color, sheared, profession, villager biome and baby.
		for (let offset = 0; offset < bytes.length; offset += 68) {
			result.push({
				// Wasm only stores kinds accepted by the protocol decoder.
				id: view.getUint32(offset), kind: view.getUint8(offset + 4) as MobKind, yaw: view.getFloat32(offset + 5),
				position: [view.getFloat64(offset + 9), view.getFloat64(offset + 17), view.getFloat64(offset + 25)],
				previous: [view.getFloat64(offset + 33), view.getFloat64(offset + 41), view.getFloat64(offset + 49)],
				hurt: view.getUint32(offset + 57),
				fuse: view.getUint8(offset + 61),
				burning: view.getUint8(offset + 62) !== 0,
				woolColor: view.getUint8(offset + 63) as WoolColor,
				sheared: view.getUint8(offset + 64) !== 0,
				profession: view.getUint8(offset + 65),
				villagerBiome: view.getUint8(offset + 66),
				baby: view.getUint8(offset + 67) !== 0,
			});
		}
		return result;
	}

	playerArmor(id: number): [number, number, number, number] {
		return [
			this.x.client_player_armor(id, 0),
			this.x.client_player_armor(id, 1),
			this.x.client_player_armor(id, 2),
			this.x.client_player_armor(id, 3),
		];
	}

	get players(): PlayerEntity[] {
		const bytes = this.out(this.x.client_players());
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		const result: PlayerEntity[] = [];
		// ID u32, name length u8, name UTF-8, yaw f32, pitch f32, current xyz f64, previous xyz f64,
		// skin kind u8, skin model u8, and 32 hash bytes when kind is custom.
		let offset = 0;
		while (offset < bytes.length) {
			const id = view.getUint32(offset);
			const nameLen = view.getUint8(offset + 4);
			const nameStart = offset + 5;
			const name = this.chatDecoder.decode(bytes.subarray(nameStart, nameStart + nameLen));
			const base = nameStart + nameLen;
			const kindByte = view.getUint8(base + 56);
			const modelByte = view.getUint8(base + 57);
			const kind = kindByte === 1 ? "alex" : kindByte === 2 ? "custom" : "steve";
			const model = modelByte === 1 ? "slim" : "classic";
			let hash: string | null = null;
			let next = base + 58;
			if (kind === "custom") {
				hash = [...bytes.subarray(next, next + 32)].map(byte => byte.toString(16).padStart(2, "0")).join("");
				next += 32;
			}
			result.push({
				id,
				name,
				yaw: view.getFloat32(base),
				pitch: view.getFloat32(base + 4),
				position: [view.getFloat64(base + 8), view.getFloat64(base + 16), view.getFloat64(base + 24)],
				previous: [view.getFloat64(base + 32), view.getFloat64(base + 40), view.getFloat64(base + 48)],
				skin: { kind, model, hash },
			});
			offset = next;
		}
		return result;
	}

	get bobbers(): FishingEntity[] {
		const bytes = this.out(this.x.client_bobbers());
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		const result: FishingEntity[] = [];
		for (let offset = 0; offset < bytes.length; offset += 58) {
			result.push({
				id: view.getUint32(offset), owner: view.getUint32(offset + 4),
				own: view.getUint8(offset + 8) !== 0, biting: view.getUint8(offset + 9) !== 0,
				position: [view.getFloat64(offset + 10), view.getFloat64(offset + 18), view.getFloat64(offset + 26)],
				previous: [view.getFloat64(offset + 34), view.getFloat64(offset + 42), view.getFloat64(offset + 50)],
			});
		}
		return result;
	}

	get eggs(): EggEntity[] {
		const bytes = this.out(this.x.client_eggs());
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		const result: EggEntity[] = [];
		for (let offset = 0; offset < bytes.length; offset += 52) {
			result.push({
				id: view.getUint32(offset),
				position: [view.getFloat64(offset + 4), view.getFloat64(offset + 12), view.getFloat64(offset + 20)],
				previous: [view.getFloat64(offset + 28), view.getFloat64(offset + 36), view.getFloat64(offset + 44)],
			});
		}
		return result;
	}

	get arrows(): ArrowEntity[] {
		const bytes = this.out(this.x.client_arrows());
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		const result: ArrowEntity[] = [];
		const readVec = (offset: number): [number, number, number] =>
			[view.getFloat64(offset), view.getFloat64(offset + 8), view.getFloat64(offset + 16)];
		for (let offset = 0; offset < bytes.length; offset += 77) {
			result.push({
				id: view.getUint32(offset),
				position: readVec(offset + 4),
				previous: readVec(offset + 28),
				velocity: readVec(offset + 52),
				fresh: view.getUint8(offset + 76) === 1,
			});
		}
		return result;
	}

	entityLight(position: readonly number[]): [number, number] {
		const value = this.x.client_entity_light(Math.floor(position[0]), Math.floor(position[1]), Math.floor(position[2]));
		return [value >> 4, value & 15];
	}

	encodeDropItem(dir: readonly number[]): Uint8Array<ArrayBuffer> {
		return this.out(this.x.client_enc_drop_item(dir[0], dir[1], dir[2]));
	}

	private readonly x: ClientExports;
	private readonly decoder = new TextDecoder();
	private readonly chatDecoder = new TextDecoder("utf-8", { ignoreBOM: true });
	observeLight: ((change: LightMutation) => void) | undefined;

	constructor(instance: WebAssembly.Instance) {
		this.x = instance.exports as unknown as ClientExports;
		const abi = this.x.client_abi_version?.();
		if (abi !== CLIENT_ABI_VERSION) {
			throw new Error(`client.wasm ABI ${abi ?? "unversioned"}, host expects ${CLIENT_ABI_VERSION}`);
		}
		this.x.client_new();
	}

	static async load(url: string): Promise<ClientCore> {
		const { instance } = await WebAssembly.instantiateStreaming(fetch(url), {});
		return new ClientCore(instance);
	}

	private out(len: number): Uint8Array<ArrayBuffer> {
		const ptr = this.x.client_out_ptr();
		return new Uint8Array(this.x.memory.buffer).slice(ptr, ptr + len);
	}

	private outInts(count: number): Int32Array {
		return new Int32Array(this.out(count * 4).buffer);
	}

	/** Feeds one server packet to the mirror. Returns the packet id, or -1 if it was malformed. */
	packet(data: Uint8Array): number {
		const ptr = this.x.mc_alloc(data.length);
		new Uint8Array(this.x.memory.buffer).set(data, ptr);
		const id = this.x.client_packet(ptr, data.length);
		this.x.mc_free(ptr, data.length);
		if (id === S2C.ChunkData || id === S2C.UnloadChunk || id === S2C.BlockUpdate) this.observeLight?.({ type: "packet", data: data.slice() });
		return id === 0xffffffff ? -1 : id;
	}

	resetPlayer(x: number, y: number, z: number): void {
		this.x.client_player_reset(x, y, z);
	}

	toggleFlight(): boolean {
		return this.x.client_player_toggle_flight() !== 0;
	}

	tickPlayer(forward: number, strafe: number, yaw: number, jump: boolean, sprint: boolean, sneak: boolean): PlayerState {
		this.x.client_player_tick(forward, strafe, yaw, Number(jump) | (Number(sprint) << 1) | (Number(sneak) << 2));
		const bytes = this.out(50);
		const view = new DataView(bytes.buffer);
		return {
			position: [view.getFloat64(0, true), view.getFloat64(8, true), view.getFloat64(16, true)],
			velocity: [view.getFloat64(24, true), view.getFloat64(32, true), view.getFloat64(40, true)],
			onGround: bytes[48] !== 0,
			flying: bytes[49] !== 0,
		};
	}

	resetWorld(): void {
		this.x.client_reset_world();
		this.observeLight?.({ type: "reset" });
	}

	get spawn(): [number, number, number] {
		return [this.x.client_spawn(0), this.x.client_spawn(1), this.x.client_spawn(2)];
	}

	get seed(): bigint {
		return this.x.client_seed();
	}

	get viewDistance(): number {
		return this.x.client_view_distance();
	}

	get gameTime(): number {
		return Number(this.x.client_game_time());
	}

	get dayTime(): number {
		return Number(this.x.client_day_time());
	}

	get raining(): boolean {
		return this.x.client_raining() !== 0;
	}

	rainHeight(x: number, z: number): number | null {
		const height = this.x.client_rain_height(x, z);
		return height === -2147483648 ? null : height;
	}

	get chunkCount(): number {
		return this.x.client_chunk_count();
	}

	externalLight(enabled: boolean): void { this.x.client_external_light(Number(enabled)); }
	lightGeneration(cx: number, cz: number, generation: number): void { this.x.client_light_generation(cx, cz, generation); }
	exportLight(): void { this.x.client_light_export_mode(); }
	takeLightUpdates(): Uint8Array<ArrayBuffer> { return this.out(this.x.client_take_light_updates()); }
	applyLightUpdates(records: Uint8Array[]): void {
		const len = records.reduce((n, record) => n + record.length, 0);
		const ptr = this.x.mc_alloc(len);
		try {
			const bytes = new Uint8Array(this.x.memory.buffer, ptr, len);
			let offset = 0;
			for (const record of records) { bytes.set(record, offset); offset += record.length; }
			this.x.client_apply_light_updates(ptr, len);
		} finally { this.x.mc_free(ptr, len); }
	}

	get lightPending(): number { return this.x.client_light_pending(); }

	stepLight(x: number, z: number): number {
		const start = performance.now();
		while (this.lightPending && performance.now() - start < LIGHT_FRAME_BUDGET_MS) {
			if (!this.x.client_light_step(x, z)) break;
		}
		return performance.now() - start;
	}

	paddedLight(cx: number, sy: number, cz: number): { sky: Uint8Array<ArrayBuffer>; block: Uint8Array<ArrayBuffer> } {
		const len = this.x.client_padded_light(cx, sy, cz);
		const bytes = new Uint8Array(this.x.memory.buffer, this.x.client_padded_sky_ptr(), len * 2).slice();
		return { sky: bytes.subarray(0, len), block: bytes.subarray(len) };
	}

	get dirtyCount(): number {
		return this.x.client_dirty_count();
	}

	get hiddenDirty(): number { return this.x.client_hidden_dirty_count(); }
	get visibleSections(): number { return this.x.client_visible_count(); }

	/** undefined: unchanged; null: unrestricted; otherwise renderer section keys. */
	updateVisibility(x: number, y: number, z: number, enabled: boolean): Set<string> | null | undefined {
		const count = this.x.client_update_visibility(x, y, z, Number(enabled));
		if (count === -1) return undefined;
		if (count === -2) return null;
		const values = this.outInts(count * 3);
		const keys = new Set<string>();
		for (let i = 0; i < values.length; i += 3) keys.add(`${values[i]},${values[i + 1]},${values[i + 2]}`);
		return keys;
	}

	/** Stale section nearest to the camera, as [chunk x, section index, chunk z]. */
	popDirty(x: number, y: number, z: number): [number, number, number] | null {
		if (this.x.client_pop_dirty(x, y, z) === 0) return null;
		const v = this.outInts(3);
		return [v[0], v[1], v[2]];
	}

	/**
	 * Meshes a section. The returned view aliases WebAssembly memory and is
	 * only valid until the next call into the module.
	 */
	mesh(cx: number, sy: number, cz: number): Uint32Array {
		const quads = this.x.client_mesh(cx, sy, cz);
		return new Uint32Array(this.x.memory.buffer, this.x.client_mesh_ptr(), quads * WORDS_PER_QUAD);
	}

	meshCounts(): LayerCounts {
		return [this.x.client_mesh_count(0), this.x.client_mesh_count(1), this.x.client_mesh_count(2)];
	}

	padded(cx: number, sy: number, cz: number): Uint16Array<ArrayBuffer> {
		const len = this.x.client_padded(cx, sy, cz);
		return new Uint16Array(this.x.memory.buffer, this.x.client_padded_ptr(), len).slice();
	}

	isDirty(cx: number, sy: number, cz: number): boolean {
		return this.x.client_is_dirty(cx, sy, cz) !== 0;
	}

	requeueDirty(cx: number, sy: number, cz: number): void {
		this.x.client_requeue_dirty(cx, sy, cz);
	}

	takeUnloaded(): Array<[number, number]> {
		const len = this.x.client_take_unloaded();
		const v = this.outInts(len / 4);
		const out: Array<[number, number]> = [];
		for (let i = 0; i < v.length; i += 2) out.push([v[i], v[i + 1]]);
		return out;
	}

	/** Block id, or -1 when the chunk is not loaded. */
	getBlock(x: number, y: number, z: number): number {
		const b = this.x.client_get_block(x, y, z);
		return b === 0xffffffff ? -1 : b;
	}

	boxBlocked(min: readonly number[], max: readonly number[]): boolean {
		return this.x.client_box_blocked(min[0], min[1], min[2], max[0], max[1], max[2]) === 1;
	}

	torchPlacement(hit: RayHit): number {
		return this.x.client_torch_placement(hit.x, hit.y, hit.z, hit.face);
	}

	hasFullFace(x: number, y: number, z: number, face: number): boolean {
		return this.x.client_has_full_face(x, y, z, face) !== 0;
	}

	selectionBounds(x: number, y: number, z: number): DigBounds | null {
		const len = this.x.client_selection_bounds(x, y, z);
		if (!len) return null;
		const v = this.out(len);
		return { min: [v[0] / 16, v[1] / 16, v[2] / 16], max: [v[3] / 16, v[4] / 16, v[5] / 16] };
	}

	raycast(origin: readonly number[], dir: readonly number[], max: number, includeSources = false): RayHit | null {
		const cast = includeSources ? this.x.client_raycast_sources : this.x.client_raycast;
		if (cast(origin[0], origin[1], origin[2], dir[0], dir[1], dir[2], max) === 0) return null;
		const v = this.outInts(10);
		return { x: v[0], y: v[1], z: v[2], face: v[3], hitY: new DataView(this.out(48).buffer).getFloat64(40, true), min: [v[4] / 16, v[5] / 16, v[6] / 16], max: [v[7] / 16, v[8] / 16, v[9] / 16] };
	}

	predictBlock(x: number, y: number, z: number, block: number): boolean {
		const changed = this.x.client_predict_block(x, y, z, block) === 1;
		if (changed) this.observeLight?.({ type: "predict", x, y, z, block });
		return changed;
	}

	takeExplosion(): [number, number, number] | null {
		const bytes = this.out(this.x.client_take_explosion());
		if (bytes.length < 24) return null;
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		return [view.getFloat64(0), view.getFloat64(8), view.getFloat64(16)];
	}

	takeVillagerHearts(): { id: number; position: [number, number, number] } | null {
		const bytes = this.out(this.x.client_take_villager_hearts());
		if (bytes.length < 28) return null;
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		return { id: view.getUint32(0), position: [view.getFloat64(4), view.getFloat64(12), view.getFloat64(20)] };
	}

	takeChat(): ChatLine | null {
		const bytes = this.out(this.x.client_take_chat());
		if (bytes.length < 2 || bytes[0] > 6) return null;
		const textStart = 2 + bytes[1];
		if (textStart > bytes.length) return null;
		return {
			kind: bytes[0] as ChatLine["kind"],
			sender: this.chatDecoder.decode(bytes.subarray(2, textStart)),
			text: this.chatDecoder.decode(bytes.subarray(textStart)),
		};
	}

	encodeChat(text: string): Uint8Array<ArrayBuffer> {
		const bytes = new TextEncoder().encode(text);
		const ptr = this.x.mc_alloc(bytes.length);
		try {
			new Uint8Array(this.x.memory.buffer).set(bytes, ptr);
			return this.out(this.x.client_enc_chat(ptr, bytes.length));
		} finally {
			this.x.mc_free(ptr, bytes.length);
		}
	}

	encodeHello(viewDistance: number): Uint8Array<ArrayBuffer> {
		return this.out(this.x.client_enc_hello(viewDistance));
	}

	encodePos(x: number, y: number, z: number, yaw: number, pitch: number): Uint8Array<ArrayBuffer> {
		return this.out(this.x.client_enc_pos(x, y, z, yaw, pitch));
	}

	/** Report the latest collision-resolved physics state, independent of rendering. */
	encodePlayerPos(yaw: number, pitch: number): Uint8Array<ArrayBuffer> {
		return this.encodePos(...this.playerPosition, yaw, pitch);
	}

	get playerPosition(): [number, number, number] {
		return [this.x.client_player_position(0), this.x.client_player_position(1), this.x.client_player_position(2)];
	}

	encodeTeleport(x: number, y: number, z: number): Uint8Array<ArrayBuffer> {
		return this.out(this.x.client_enc_teleport(x, y, z));
	}

	encodeUseEntity(id: number): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_use_entity(id)); }
	encodeAttack(id: number): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_attack(id)); }
	encodeAttackPlayer(id: number): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_attack_player(id)); }
	encodeDigStart(x: number, y: number, z: number): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_dig_start(x,y,z)); }
	miningDrops(block: number, held: number): boolean { return Boolean(this.x.client_mining_drops(block, held)); }
	miningTicks(block: number, held: number): number | null { const ticks = this.x.client_mining_ticks(block, held); return ticks < 0 ? null : ticks; }
	encodeDigAbort(): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_dig_abort()); }
	encodeSpawnEgg({ x, y, z, face }: RayHit): Uint8Array<ArrayBuffer> {
		return this.out(this.x.client_enc_spawn_egg(x, y, z, face));
	}
	encodeSetBlock(x: number, y: number, z: number, block: number): Uint8Array<ArrayBuffer> {
		return this.out(this.x.client_enc_set_block(x, y, z, block));
	}

	mapPalette(): Uint8Array<ArrayBuffer> {
		return this.out(this.x.client_map_palette());
	}

	biomeColors(): Uint8Array<ArrayBuffer> {
		return this.out(this.x.client_biome_colors());
	}

	biomePrecipitation(): Uint8Array<ArrayBuffer> {
		return this.out(this.x.client_biome_precipitation());
	}

	tintCells(seed: bigint, generator: number, cx: number, cz: number): Uint8Array<ArrayBuffer> {
		const len = this.x.tint_biome_cells(seed, generator, cx, cz);
		return new Uint8Array(this.x.memory.buffer, this.x.tint_out_ptr(), len).slice();
	}

	spriteStart(): number {
		return this.x.client_sprite_start();
	}

	textureNames(): string[] {
		return this.decoder.decode(this.out(this.x.client_texture_names())).split("\n");
	}

	get gameMode(): "creative" | "survival" { return this.x.client_game_mode() === 1 ? "survival" : "creative"; }
	get health(): number { return this.x.client_health(); }
	get air(): number { return this.x.client_air(); }
	get food(): number { return this.x.client_food(); }
	get dead(): boolean { return this.x.client_dead() !== 0; }
	get sleeping(): boolean { return this.x.client_sleeping() !== 0; }
	get deathCause(): number { return this.x.client_death_cause(); }
	encodeRespawn(): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_respawn()); }
	encodeStopSleeping(): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_stop_sleeping()); }
	encodeUseItem(): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_use_item()); }
	encodeStopUsingItem(): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_stop_using_item()); }
	encodeCancelUsingItem(): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_cancel_using_item()); }
	get screen(): number { return this.x.client_screen(); }
	/** Render the coordinates from a CartographyMap packet accepted by packet(). */
	cartographyMap(packet: Uint8Array): Uint8Array<ArrayBuffer> {
		const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
		return this.out(this.x.client_cartography_map(view.getUint8(1), view.getInt32(2), view.getInt32(6)));
	}
	/** Read trade rows from a TradeOffers packet accepted by packet(). */
	tradeOffers(packet: Uint8Array): TradeOffers {
		const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
		const stage = view.getUint8(1);
		const selected = view.getUint8(2);
		let offset = 4;
		const stack = (): InventorySlot => {
			const slot = { item: view.getUint16(offset), count: view.getUint8(offset + 2), damage: view.getUint16(offset + 3) };
			offset += 5;
			return slot;
		};
		const offers = Array.from({ length: view.getUint8(3) }, (): TradeOffer => {
			const first = stack(), second = stack(), result = stack();
			return { payment: [first, second.item ? second : null], result, remaining: view.getUint8(offset++) };
		});
		return { stage, selected: selected === 255 ? null : selected, offers };
	}
	get table(): Array<InventorySlot | null> { return this.inventorySlots.slice(42, 51); }
	get craftingResult(): InventorySlot | null { return this.inventorySlots[40]; }
	encodeUseBucket(x: number, y: number, z: number): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_use_bucket(x, y, z)); }
	encodeUseBlock(x: number, y: number, z: number): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_use_block(x, y, z)); }
	get selectedSlot(): number { return this.x.client_selected_slot(); }
	get inventory(): Array<InventorySlot | null> { return this.inventorySlots.slice(0, 36); }
	// Display indices 51..53 are furnace input/fuel/output, followed by chest slots 54..80.
	get furnace(): Array<InventorySlot | null> { return this.inventorySlots.slice(51, 54); }
	get chest(): Array<InventorySlot | null> { return this.inventorySlots.slice(54, 81); }
	get armor(): Array<InventorySlot | null> { return this.inventorySlots.slice(81, 85); }
	get furnaceTimes(): number[] { return [0, 1, 2].map(i => this.x.client_furnace_time(i)); }
	get inventorySlots(): Array<InventorySlot | null> {
		return Array.from({ length: 85 }, (_, i) => {
			const item = this.x.client_slot_item(i);
			return item ? { item, count: this.x.client_slot_count(i), damage: this.x.client_slot_damage(i) } : null;
		});
	}
	encodeClickSlot(slot: number, button: number, shift: boolean): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_click_slot(slot, button, Number(shift))); }
	encodeCloseInventory(): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_close_inventory()); }
	itemRegistry(): ItemInfo[] { return JSON.parse(this.decoder.decode(this.out(this.x.client_item_registry()))); }
	encodeSelectSlot(slot: number): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_select_slot(slot)); }
	encodeCreativeSetSlot(slot: number, item: number, count: number): Uint8Array<ArrayBuffer> { return this.out(this.x.client_enc_creative_set_slot(slot, item, count)); }

	blockRegistry(): BlockStateInfo[] {
		return JSON.parse(this.decoder.decode(this.out(this.x.client_block_registry())));
	}

	blockNames(): string[] {
		return this.decoder.decode(this.out(this.x.client_block_names())).split("\n");
	}
}

export function gameTextureLayout(core: ClientCore): TextureLayout {
	const names = core.textureNames();
	// Keep the bow and rod frames in their historical order as sprites are appended.
	const fishing = names.indexOf("fishing_rod");
	const tail = fishing < 0 ? [] : names.splice(fishing);
	if (!names.includes("bow")) names.push("bow");
	const fishingSprites = tail.splice(0, fishingItemTextures.length);
	names.push(...bowPullingTextures, ...fishingSprites, castRodTexture, fishingHookTexture, ...tail);
	return { names, spriteStart: core.spriteStart() };
}
