import type { TradeOffers } from "./client-core.ts";
import { BARREL_SCREEN, BLAST_FURNACE_SCREEN, CARTOGRAPHY_SCREEN, CONTAINER_KINDS, JOB_SITE_SCREENS, SMOKER_SCREEN, STONECUTTER_CHOICES, STONECUTTER_SCREEN, TRADING_SCREEN, MAX_TRADE_OFFERS, tradeOfferDisplay, bindInventorySlot, containerScreenVisible, updateClosePending, inventoryDisplay, SCREEN_ROWS, type InventoryScreenKind } from "./inventory-screen.ts";
import { GameAudio } from "./audio/engine.ts";
import { inventoryScreenSounds, shouldPlayBubblePop, VOLUME_CONTROLS } from "./audio/events.ts";
import { WorldAudio } from "./audio/world-audio.ts";
import { advanceDig, digSelection, updateDigSelection, newDigState, observeDigBlockUpdate, type DigOverlay } from "./dig.ts";
// Client entry point: wires the WebAssembly mirror, the renderer, a transport
// and input together: fixed-step player prediction, interpolated rendering,
// block breaking and placing, and a debug overlay.
//
// URL parameters:
//   server=local|ws   integrated server in a Web Worker (default) or the Durable Object
//   world=<name>      world to open (default "main")
//   view=<chunks>     view distance, 2..12 (default 8)
//   gen=flat|hills|terrain|terrain2|villages|villages2|wild  generator for a new local world (default wild)
//   seed=<int64>      seed for a new local world
//   time=<tick>       starting day time for the local server
//   cull=0            disable section visibility culling
//   autopilot=1       no input needed: the camera circles above the spawn point

import { PROTOCOL_MISMATCH } from "../shared/close-codes.ts";
import { clearProtocolReload, disconnectMessage, reconnectMessage, recordProtocolReload } from "./reconnect.ts";
import { TintMap, tintBudgetMs, type CellTint } from "./tint-map.ts";
import { Generator, isTerrainGenerator, parseGenerator, ServerCore } from "../shared/server-core.ts";
import clientWasmUrl from "../wasm/client.wasm?url";
import serverWasmUrl from "../wasm/server.wasm?url";
import { advancePlayerFrame, type InventorySlot, type PlayerSkin, type RayHit, ClientCore, gameTextureLayout, MIN_Y, PLAYER_TICK_SECONDS, S2C } from "./client-core.ts";
import { cameraDirection, clearDistance, followDistance, HIDE_SELF_DISTANCE, nextCameraMode, SELF_PLAYER_ID, THIRD_PERSON_DISTANCE, viewCamera, type CameraMode } from "./camera-view.ts";
import { ACTIONS, type Action, defaultSettings, keyLabel, duplicateKeys, effectiveKeyConflicts, implicitEnterOpensChat, implicitSlashOpensChat, keyOpensChat, LOCKABLE_CODES, loadSettings, matchesKey, mouseDegrees, saveSettings, sprintKey, validKey } from "./input-settings.ts";
import { PAD, PAD_ACTIONS, PAD_ACTION_LABELS, PadButtons, lookDelta, padButtonLabel, snapshotPad, stickToMove } from "./gamepad.ts";
import { chooseActivePad, padHasInput, startPadNavigation } from "./gamepad-nav.ts";
import { appendChatInput, appendChatLine, CHAT_VISIBLE_MS, formatChatLine, limitChatInput, recallChatInput, visibleChatLines, type ChatInputRecall, type TimedChatLine } from "./chat.ts";
import { loadInstalledPack, setupTexturePack } from "./texture-pack-settings.ts";
import { setupSkinSettings } from "./skin-settings.ts";
import { emptyArmorSlotImages, hotbarSlotPaths, packArtDimensions, type EffectName, type TexturePack } from "./texture-pack.ts";
import { hasPlaySession } from "./title-route.ts";
import { durabilityBar, hotbarStates, iconTintChanged, pickBlockItem } from "./hotbar.ts";
import { blockInteraction, bucketTarget, canFertilize, canStrip, canTill, canUseBerryBush, placementState, useEntityTarget, usesFluidSourceRay } from "./placement.ts";
import { applyMapData, FILLED_MAP_ITEM, HeldMapPanel } from "./map-item.ts";
import { LightPool } from "./light-pool.ts";
import { MeshPool, meshWorkerCount } from "./mesh-pool.ts";
import { fishingRodTip, dropBlockFaces, interpolateEntity, mobBeforeBlock, playerBeforeTargets, type RenderMob, type RenderPlayer } from "./entities.ts";
import { fishHitboxes, isFishKind, itemArmorSkin } from "./mobs/catalog.ts";
import { appendParticles, MAX_PARTICLES, miningFace, particleKinds, rainSplashes, spawnParticles, splashSurface, submerged, torchCells, torchParticles, updateParticles, type Particle, type ParticleEvent, type ParticleKind } from "./particles.ts";
import { containsWater } from "./audio/events.ts";
import { PlayerNames } from "./player-names.ts";
import { forward, type Vec3 } from "./math.ts";
import { type Camera, type FrameStats, Renderer } from "./renderer.ts";
import type { Precipitation } from "./precipitation.ts";
import { parseStartTime, partialDayTicks } from "./sky.ts";
import { BOW_MAX_DRAW, bowTexture, castRodTexture, fishingHookTexture, TEX_SIZE, textureIconPixels } from "./textures.ts";
import { blockIconPixels, ICON_SIZE } from "./block-icon.ts";
import { blockItemTint, GRASS_TINT, LEAVES_TINT, type BlockItemTint } from "./block-tints.ts";
import { LocalTransport, type ServerStats, type Transport, type TransportHandlers, WebSocketTransport } from "./transport.ts";
import { pageCacheActions, type PageCacheAction } from "./page-cache.ts";
import { armorStates, bubbleCount, deathCauses, foodStates, heartStates, MAX_AIR, MAX_FOOD } from "./vitals.ts";

const EYE_HEIGHT = 1.62;
/** Block interaction and mob attack range. */
const REACH = 5;
const LEFT_REPEAT_MS = 250;
const MOB_HURT_MS = 500;
const PLAYER_MOVING_DISTANCE_SQUARED = 0.01 ** 2;
const STEVE_SKIN: PlayerSkin = { kind: "steve", model: "classic", hash: null };
const DOUBLE_TAP_TICKS = 7;
const MESH_BUDGET_MS = 4;

const params = new URLSearchParams(location.search);
const serverKind = params.get("server") === "ws" ? "ws" : "local";
const worldName = /^[a-z0-9][a-z0-9_-]{0,31}$/.test(params.get("world") ?? "") ? params.get("world")! : "main";
const viewDistance = Math.max(2, Math.min(12, Math.round(Number(params.get("view") ?? 8) || 8)));
const seedParam = /^-?\d{1,19}$/.test(params.get("seed") ?? "") ? params.get("seed") : null;
const requestedGenerator = parseGenerator(params.get("gen"));
const startTime = parseStartTime(params.get("time"));
const autopilot = params.get("autopilot") === "1";
const debugParam = params.get("debug") === "1";
let hudVisible = debugParam;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const canvas = $<HTMLCanvasElement>("view");
const hud = $<HTMLPreElement>("hud");
hud.hidden = !hudVisible;
const overlay = $<HTMLDivElement>("overlay");
const statusLine = $<HTMLParagraphElement>("status");
const hotbar = $<HTMLDivElement>("hotbar");
const deathScreen = $<HTMLDialogElement>("death-screen");
const sleepOverlay = $("sleep-overlay");

type MenuView = "start" | "menu" | "controls" | "settings";
let failed = false;
let menuView: MenuView = "start";
let padPlaying = false;
let prepareMenuView: (view: MenuView) => void = () => {};
function showMenuView(view: MenuView): void {
	padPlaying = false;
	if (failed) view = "start";
	menuView = view;
	prepareMenuView(view);
	for (const [name, id] of Object.entries({ start: "start-panel", menu: "game-menu", controls: "controls-panel", settings: "settings-panel" })) {
		$(id).hidden = name !== view;
	}
	if (view === "menu") $("menu-message").textContent = "";
	overlay.hidden = autopilot || document.pointerLockElement !== null;
	if (!overlay.hidden) overlay.querySelector<HTMLElement>(".menu-panel:not([hidden]) button")?.focus();
}

function fail(message: string): void {
	failed = true;
	statusLine.textContent = message;
	statusLine.className = "error";
	$("start-to-title").hidden = false;
	$("block-picker").hidden = true;
	deathScreen.close();
	sleepOverlay.hidden = true;
	if (document.pointerLockElement !== null) document.exitPointerLock();
	showMenuView("start");
	hud.textContent = message;
	hudVisible = true;
	hud.hidden = false;
}

interface DebugHandle {
	ready: boolean;
	error: string | null;
	frames: number;
	stats(): Record<string, unknown> & Partial<{ cameraMode: CameraMode; view: Camera; selfDrawn: boolean }>;
	tint(x: number, z: number): CellTint | null;
	sendRawPosition(x: number, y: number, z: number): void;
	setCamera(x: number, y: number, z: number, yaw: number, pitch: number): void;
	toggleCamera(): void;
	setDayTime(tick: number): boolean;
	setBlock(x: number, y: number, z: number, block: number): boolean;
	getBlock(x: number, y: number, z: number): number;
	stateName(id: number): string;
	stateId(name: string): number;
	playerPosition(): readonly number[];
	raycast(origin: readonly number[], direction: readonly number[], max: number): RayHit | null;
	toggleFlight(): boolean;
	runScenario(seed: string, ticks: number): Promise<string>;
	flush(): void;
	exportWorld(): Promise<Uint8Array>;
	importWorld(name: string, bytes: Uint8Array): Promise<void>;
}

declare global {
	interface Window {
		__mc: DebugHandle;
	}
}

async function playSession(): Promise<{ open?: boolean; user?: object | null }> {
	const response = await fetch("/api/me").catch(() => { throw new Error("ログインを確認できません。再度お試しください"); });
	if (response.status === 503) throw new Error("本番の認証設定が未完了です");
	if (!response.ok) throw new Error(`ログイン確認に失敗しました (${response.status})`);
	return response.json();
}

async function loadSelfSkin(): Promise<PlayerSkin> {
	try {
		const response = await fetch("/api/skin");
		if (!response.ok) return STEVE_SKIN;
		const skin: unknown = await response.json();
		if (typeof skin === "object" && skin !== null && "kind" in skin && "model" in skin && "hash" in skin) {
			const { kind, model, hash } = skin;
			if (kind === "steve" && model === "classic" && hash === null) return STEVE_SKIN;
			if (kind === "alex" && model === "slim" && hash === null) return { kind, model, hash };
			if (kind === "custom" && (model === "classic" || model === "slim")
				&& typeof hash === "string" && /^[0-9a-f]{64}$/.test(hash)) return { kind, model, hash };
		}
	} catch { /* Keep Steve when the skin cannot be loaded. */ }
	return STEVE_SKIN;
}

async function canEnterWorld(): Promise<boolean> {
	const stop = (message: string): false => {
		fail(message);
		const link = document.createElement("a");
		link.href = `/?next=${encodeURIComponent(location.pathname + location.search)}`;
		link.textContent = "タイトル画面でログイン";
		link.style.color = "#aaccff";
		$("start-panel").append(link);
		return false;
	};
	const world = await fetch(`/api/worlds/${encodeURIComponent(worldName)}`);
	if (world.status === 404) return stop(`ワールド ${worldName} はありません`);
	if (world.status === 403) return stop("このワールドに招待されていません");
	if (world.status === 401) return stop("マルチプレイにはログインが必要です");
	if (world.status === 503) throw new Error("本番の認証設定が未完了です");
	if (!world.ok) throw new Error(`ワールドの確認に失敗しました (${world.status})`);
	return true;
}

async function runScenario(seed: string, ticks: number): Promise<string> {
	const { instance } = await WebAssembly.instantiateStreaming(fetch(serverWasmUrl), {});
	return new ServerCore(instance).runScenario(BigInt(seed), ticks);
}

async function main(): Promise<void> {
	const titleUrl = "/?" + new URLSearchParams({ next: location.pathname + location.search });
	const me = await playSession();
	if (!hasPlaySession(me)) return location.replace(titleUrl);
	const core = await ClientCore.load(clientWasmUrl);
	const layout = gameTextureLayout(core);
	const textureNames = layout.names;
	const pack = await loadInstalledPack(textureNames);
	if (!pack) return location.replace(titleUrl);
	if (serverKind === "ws" && !me.open && !await canEnterWorld()) return;
	const lightPool = new LightPool(core, () => new Worker(new URL("./light.worker.ts", import.meta.url), { type: "module" }));
	const arrowTexture = textureNames.indexOf("arrow");
	const hookLayer = textureNames.indexOf(fishingHookTexture);
	const eggTexture = textureNames.indexOf("egg");
	const renderer = await Renderer.create(canvas, layout, new PlayerNames($("player-names")), pack);
	const tintMap = new TintMap(core.biomeColors(), (cx, cz) => core.tintCells(core.seed, generator!, cx, cz));
	const biomePrecipitation = core.biomePrecipitation();
	const heldMap = new HeldMapPanel($("held-map"), core.mapPalette());
	const registry = core.blockRegistry();
	const items = core.itemRegistry();
	const armorSkins = new Map(items.map(item => [item.id, itemArmorSkin(item)]));
	const dropLayers = new Map(items.map(item => [item.id, Math.max(0, textureNames.indexOf(item.texture ?? registry[item.block ?? 0]?.texture))]));
	const dropFaces = new Map(items.map(item => [item.id, dropBlockFaces(item, registry, textureNames)]));
	let mainThreadMeshMs = 0;
	const meshPool = new MeshPool(meshWorkerCount(navigator.hardwareConcurrency),
		() => new Worker(new URL("./mesh.worker.ts", import.meta.url), { type: "module" }),
		(section, vertices, counts) => renderer.setSection(...section, vertices, counts),
		section => core.requeueDirty(...section),
		section => !core.isDirty(...section) && core.getBlock(section[0] * 16, -64, section[2] * 16) !== -1);
	function removeUnloaded(): void {
		for (const [cx, cz] of core.takeUnloaded()) {
			meshPool.invalidateChunk(cx, cz);
			renderer.removeChunk(cx, cz);
		}
	}

	const camera: Camera = { x: 0.5, y: 80, z: 0.5, yaw: 0, pitch: 20 };
	let cameraMode: CameraMode = "first";
	let viewMode: CameraMode = "first";
	let view = camera;
	let cameraDistance = 0;
	let selfSkin = STEVE_SKIN;
	const boxBlocked = core.boxBlocked.bind(core);
	const crosshair = $("crosshair");
	function toggleCamera(): void {
		cameraMode = nextCameraMode(cameraMode);
		if (cameraMode === "first") cameraDistance = 0;
	}
	const audio = new GameAudio(camera, pack.sounds);
	let particlePack = pack;
	const stateAt = ([x, y, z]: readonly number[]) => registry[core.getBlock(Math.floor(x), Math.floor(y), Math.floor(z))];
	const waterAt = (point: readonly number[]) => containsWater(stateAt(point));
	const defaultParticleTint: BlockItemTint = { grass: [...GRASS_TINT], leaves: [...LEAVES_TINT] };
	const particleSource = {
		frameCount: (effect: EffectName) => particlePack.effects.get(effect)?.length ?? 0,
		fragment: (state: number, [x, , z]: readonly number[]) => {
			const name = registry[state]?.faces[2];
			if (!name || !particlePack.tiles.has(name)) return;
			const texture = textureNames.indexOf(name);
			if (texture >= 0) return { texture, tint: blockItemTint(name, tintMap.tint(x, z) ?? defaultParticleTint) };
		},
		light: (point: readonly number[]) => core.entityLight(point),
	};
	let particles: Particle[] = [];
	const particlesSpawned = Object.fromEntries(particleKinds.map(kind => [kind, 0])) as Record<ParticleKind, number>;
	let torches: ReturnType<typeof torchCells> = [];
	let nextTorchScan = 0, nextBubble = 0, rainRemainder = 0;

	function emitParticles(event: ParticleEvent, now: number): void {
		if (event.kind === "waterSplash") {
			if (!particleSource.frameCount("waterSplash")) return;
			event = { ...event, position: splashSurface(event.position, stateAt) };
		}
		const spawned = spawnParticles(event, now, Math.random, particleSource);
		if (!spawned.length) return;
		for (const { kind } of spawned) particlesSpawned[kind]++;
		particles = appendParticles(particles, spawned);
	}
	const worldAudio = new WorldAudio(core, registry, audio, emitParticles);
	let position: [number, number, number] = [camera.x, camera.y - EYE_HEIGHT, camera.z];
	let previousPosition = [...position];
	let movementTime = 0;
	let movementTick = 0;
	let lastJumpTap = -Infinity;
	let pendingJump = false;
	let pendingFlightToggle = false;
	function resetPlayer(feet: [number, number, number] = [camera.x, camera.y - EYE_HEIGHT, camera.z]): void {
		position = feet;
		previousPosition = [...position];
		movementTime = 0;
		lastJumpTap = -Infinity;
		pendingJump = pendingFlightToggle = false;
		core.resetPlayer(...position);
		worldAudio.resetMovement();
	}
	let joined = false;
	let joinedGameTime: number | null = null;
	let autopilotStartedAt: number | null = null;
	let opened = false;
	let connection: "open" | "reconnecting" | "closed" = "closed";
	let reconnects = 0;
	let closePending = false;
	let positionsCorrected = 0;
	let packetSequence = 0;
	let knockbacksReceived = 0;
	let lastKnockback: { seq: number; velocity: Vec3; position: readonly number[]; receivedAt: number; positionsCorrected: number } | null = null;
	let explosionsReceived = 0;
	let lastExplosion: { seq: number; center: Vec3; receivedAt: number } | null = null;
	let renderedExplosionParticles = 0;
	let closed: string | null = null;
	let selected = 1;
	let lightMs = 0;
	let serverStats: ServerStats | null = null;
	let scenarioLine = "";
	let generator: number | null = null;
	let seedReady = false;
	let weatherReady = false;
	let rain = 0;
	let cameraPrecipitation: Precipitation = "none";
	const pendingTintCells = new Map<string, Uint8Array>();
	function precipitationAt(x: number, z: number): Precipitation {
		if (!seedReady || generator === null) return "none";
		if (!isTerrainGenerator(generator)) return "rain";
		let biome = tintMap.tint(x, z)?.biome;
		if (biome === undefined) {
			// Use the same cells even when the frame's tint upload budget has run out.
			const cx = Math.floor(x / 16), cz = Math.floor(z / 16);
			const key = `${cx},${cz}`;
			let cells = pendingTintCells.get(key);
			if (!cells) {
				cells = core.tintCells(core.seed, generator, cx, cz);
				pendingTintCells.set(key, cells);
			}
			biome = cells[((z >> 2) & 3) * 4 + ((x >> 2) & 3)];
		}
		const kind = biomePrecipitation[biome];
		return kind === 1 ? "rain" : kind === 2 ? "snow" : "none";
	}
	const generatorName = () => {
		switch (generator) {
			case null: return "unknown";
			case Generator.Flat: return "Flat";
			case Generator.Terrain: return "Terrain";
			case Generator.Terrain2: return "Terrain2";
			case Generator.Terrain2Villages: return "Terrain2+Villages";
			case Generator.Terrain2VillagesV2: return "Terrain2+Villages2";
			case Generator.Terrain2Wild: return "Terrain2+Wild";
			case Generator.Terrain2Flora: return "Terrain2+Flora";
			default: return "DebugHills";
		}
	};
	const timeSamples: Array<[number, number]> = [];
	let target: RayHit | null = null;
	let frame: FrameStats = { sections: 0, drawn: 0, quads: 0, skyBrightness: 1, precipitation: 0, babyVillagersDrawn: 0, lambsDrawn: 0, selfDrawn: false };
	let timeReceivedAt = performance.now();
	let fps = 0;
	const entityReceivedAt = new Map<number, number>();
	const playerReceivedAt = new Map<number, number>();
	const mobHurtAt = new Map<number, number>();
	let tradeOffers: TradeOffers | null = null;
	let renderMobs: Array<RenderMob & { id: number }> = [];
	let renderPlayers: RenderPlayer[] = [];

	const chatPanel = $("chat");
	const chatLog = $("chat-log");
	const chatInput = $<HTMLInputElement>("chat-input");
	let chatOpen = false;
	let chatOpeningKey = "";
	let chatHistory: TimedChatLine[] = [];
	let chatInputHistory: string[] = [];
	let chatInputRecall: ChatInputRecall | null = null;
	const chatLineClasses = ["chat-player", "chat-join", "chat-leave", "chat-system", "chat-emote", "chat-whisper-from", "chat-whisper-to"];
	let chatExpiry: ReturnType<typeof setTimeout> | undefined;
	function renderChat(): void {
		clearTimeout(chatExpiry);
		const now = performance.now();
		const visible = visibleChatLines(chatHistory, chatOpen, now);
		const atBottom = chatLog.scrollHeight - chatLog.clientHeight - chatLog.scrollTop <= 1;
		const scrollTop = chatLog.scrollTop;
		chatPanel.hidden = !chatOpen && visible.length === 0;
		chatLog.replaceChildren(...visible.map(({ line, receivedAt }) => {
			const row = document.createElement("div");
			row.className = chatLineClasses[line.kind];
			row.textContent = formatChatLine(line);
			if (!chatOpen) row.style.animationDelay = `-${now - receivedAt}ms`;
			return row;
		}));
		chatLog.scrollTop = chatOpen && !atBottom ? scrollTop : chatLog.scrollHeight;
		if (!chatOpen && visible.length > 0) {
			chatExpiry = setTimeout(renderChat, visible[0].receivedAt + CHAT_VISIBLE_MS - now);
		}
	}

	function closeChat(resume: boolean): void {
		if (!chatOpen) return;
		chatOpen = false;
		chatOpeningKey = "";
		chatInputRecall = null;
		chatInput.hidden = true;
		chatInput.value = "";
		chatPanel.classList.remove("open");
		renderChat();
		if (resume) {
			showMenuView("menu");
			void requestPointerLock();
		}
	}

	// ---- transport ---------------------------------------------------------
	const handlers: TransportHandlers = {
		onGenerator: (id: number) => { generator = id; },
		onOpen: () => {
			heldMap.reset();
			closePending = false;
			seedReady = false;
			weatherReady = false;
			previousHealth = null;
			worldAudio.reset();
			particles = [];
			torches = [];
			nextTorchScan = nextBubble = rainRemainder = 0;
			if (transport.kind !== "local") generator = null;
			tintMap.setWorld(null, null);
			if (opened) {
				meshPool.reset();
				core.resetWorld();
				entityReceivedAt.clear();
				playerReceivedAt.clear();
				mobHurtAt.clear();
				renderMobs = [];
				renderPlayers = [];
				remoteDigs.clear();
				dig = newDigState();
				removeUnloaded();
			}
			opened = true;
			transport.send(core.encodeHello(viewDistance));
		},
		onPacket: (data: Uint8Array) => {
			const seq = ++packetSequence;
			const previousMode = data[0] === S2C.Welcome ? core.gameMode : undefined;
			const id = worldAudio.packet(data, position, mobHurtAt);
			if (id === S2C.Weather && !weatherReady) {
				rain = Number(core.raining);
				weatherReady = true;
			}
			if (id === S2C.Chat) {
				const line = core.takeChat();
				if (line) {
					chatHistory = appendChatLine(chatHistory, line, performance.now());
					renderChat();
				}
				return;
			}
			if (id === S2C.Explosion) {
				const now = performance.now();
				for (let center = core.takeExplosion(); center; center = core.takeExplosion()) {
					explosionsReceived++;
					lastExplosion = { seq, center, receivedAt: now };
					emitParticles({ kind: "explosion", position: center }, now);
				}
				return;
			}
			if (id === S2C.PlayerSpawn || id === S2C.PlayerMove || id === S2C.PlayerRemove) {
				const player = new DataView(data.buffer, data.byteOffset, data.byteLength).getUint32(1);
				if (id === S2C.PlayerRemove) playerReceivedAt.delete(player);
				else playerReceivedAt.set(player, performance.now());
				return;
			}
			removeUnloaded();
			if (id === S2C.Inventory) {
				if (core.screen !== TRADING_SCREEN) tradeOffers = null;
				syncInventory();
				syncArmor();
				closePending = updateClosePending(closePending, { type: "inventory", screen: core.screen });
				const kind = !core.dead && CONTAINER_KINDS.find(kind => containerScreenVisible({ screen: core.screen, closePending }, kind));
				if (kind) {
					const view = inventoryViews[kind];
					const title = core.screen === BLAST_FURNACE_SCREEN ? "溶鉱炉"
						: core.screen === SMOKER_SCREEN ? "燻製器" : core.screen === BARREL_SCREEN ? "樽" : view.title;
					view.heading.textContent = title;
					view.screen.setAttribute("aria-label", title);
					if (view.screen.hidden) openInventoryScreen(kind);
				} else if (visibleInventory()?.kind) closeInventoryScreen(false);
			}
			if (id === S2C.TradeOffers) {
				if (core.screen === TRADING_SCREEN && !inventoryViews[TRADING_SCREEN].screen.hidden) {
					tradeOffers = core.tradeOffers(data);
					paintTradeOffers();
				}
				return;
			}
			if (id === S2C.MapData) {
				applyMapData(heldMap.maps, data);
				return;
			}
			if (id === S2C.CartographyMap) {
				const map = inventoryViews[CARTOGRAPHY_SCREEN].map;
				if (map && !inventoryViews[CARTOGRAPHY_SCREEN].screen.hidden) {
					const pixels = core.cartographyMap(data);
					map.getContext("2d")?.putImageData(new ImageData(new Uint8ClampedArray(pixels), 64, 64), 0, 0);
				}
				return;
			}
			if (id === S2C.BlockUpdate) {
				const v = new DataView(data.buffer, data.byteOffset, data.byteLength);
				const x = v.getInt32(1), y = v.getInt32(5), z = v.getInt32(9);
				dig = observeDigBlockUpdate(dig, x, y, z, core.getBlock(x, y, z), performance.now());
			}
			if (id === S2C.DigProgress) {
				const v = new DataView(data.buffer, data.byteOffset, data.byteLength);
				const player = v.getUint32(1), stage = v.getUint8(17);
				if (stage === 255) {
					const old = remoteDigs.get(player);
					if (old && old.x === v.getInt32(5) && old.y === v.getInt32(9) && old.z === v.getInt32(13)) remoteDigs.delete(player);
				}
				else remoteDigs.set(player, { x: v.getInt32(5), y: v.getInt32(9), z: v.getInt32(13), stage });
			}
			if (id === S2C.UnloadChunk) {
				const v = new DataView(data.buffer, data.byteOffset, data.byteLength);
				for (const [player, d] of remoteDigs) if ((d.x >> 4) === v.getInt32(1) && (d.z >> 4) === v.getInt32(5)) remoteDigs.delete(player);
			}
			if (id === S2C.EntitySpawn || id === S2C.EntityMove || id === S2C.MobSpawn || id === S2C.MobMove ||
				id === S2C.ArrowSpawn || id === S2C.ArrowMove || id === S2C.EggSpawn ||
				id === S2C.FishingSpawn || id === S2C.FishingMove) {
				const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
				entityReceivedAt.set(view.getUint32(1), performance.now());
			}
			if (id === S2C.MobHurt) {
				// Each MobHurt packet advances the mirror's hurt counter for this mob.
				mobHurtAt.set(new DataView(data.buffer, data.byteOffset, data.byteLength).getUint32(1), performance.now());
			}
			if (id === S2C.EntityRemove) {
				const entity = new DataView(data.buffer, data.byteOffset, data.byteLength).getUint32(1);
				entityReceivedAt.delete(entity);
				mobHurtAt.delete(entity);
			}
			if (id === S2C.Welcome) {
				if (serverKind === "ws") clearProtocolReload(() => window.sessionStorage);
				pendingSelectedSlot = null;
				vitals.hidden = core.gameMode !== "survival";
				seedReady = true;
				joinedGameTime = core.gameTime;
				timeReceivedAt = performance.now();
				const wasJoined = joined;
				if (!joined) {
					joined = true;
					if (serverKind === "ws") void loadSelfSkin().then(skin => { selfSkin = skin; });
					const [sx, sy, sz] = core.spawn;
					camera.x = sx;
					camera.y = sy + EYE_HEIGHT + (autopilot ? 14 : 2);
					camera.z = sz;
					resetPlayer();
				} else {
					// Keep camera/prediction at the previous location. The DO restores
					// its accepted position; PlayerCorrect still wins if they differ.
					reconnects++;
					if (core.gameMode !== previousMode) resetPlayer(position);
					sendPosition();
				}
				connection = "open";
				syncSleepScreen();
				timeSamples.length = 0;
				if (!failed) {
					$("start-to-title").hidden = true;
					statusLine.className = "";
					statusLine.textContent = "クリックして開始";
				}
				if (!locked()) showMenuView(wasJoined ? "menu" : "start");
				if (autopilot) overlay.hidden = true;
			} else if (id === S2C.Sleeping) {
				syncSleepScreen();
			} else if (id === S2C.PlayerStatus) {
				syncVitals();
			} else if (id === S2C.PlayerKnockback) {
				const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
				knockbacksReceived++;
				lastKnockback = {
					seq,
					velocity: [view.getFloat64(1), view.getFloat64(9), view.getFloat64(17)],
					position: core.playerPosition, receivedAt: performance.now(), positionsCorrected,
				};
			} else if (id === S2C.PlayerCorrect) {
				positionsCorrected++;
				worldAudio.resetMovement();
				position = core.playerPosition;
				previousPosition = [...position];
				movementTime = 0;
				camera.x = position[0];
				camera.y = position[1] + EYE_HEIGHT;
				camera.z = position[2];
			} else if (id === S2C.TimeUpdate) {
				timeReceivedAt = performance.now();
				timeSamples.push([performance.now(), core.gameTime]);
				if (timeSamples.length > 6) timeSamples.shift();
			}
		},
		onStats: (stats: ServerStats) => {
			serverStats = stats;
		},
		onReconnecting: (info) => {
			heldMap.reset();
			connection = "reconnecting";
			syncSleepScreen();
			closeChat(false);
			endUsingItem();
			picker.hidden = true;
			hideInventoryScreens();
			deathScreen.close();
			$("start-to-title").hidden = false;
			showMenuView("start");
			timeSamples.length = 0;
			if (!failed) {
				statusLine.className = "";
				statusLine.textContent = reconnectMessage(info);
			}
		},
		onClose: (reason: string, code?: number) => {
			heldMap.reset();
			connection = "closed";
			closeChat(false);
			endUsingItem();
			if (code === PROTOCOL_MISMATCH && recordProtocolReload(() => window.sessionStorage)) {
				location.reload();
				return;
			}
			closed = disconnectMessage(reason, code);
			picker.hidden = true;
			hideInventoryScreens();
			if (locked()) document.exitPointerLock();
			fail(closed);
		},
	};
	const transport: Transport =
		serverKind === "ws"
			? new WebSocketTransport(worldName, handlers)
			: new LocalTransport(serverWasmUrl, worldName, seedParam, requestedGenerator, handlers, startTime, params.get("genworkers") !== "0", params.get("mode") === "survival" ? "survival" : "creative");

	const local = () => {
		if (!(transport instanceof LocalTransport)) throw new Error("シングルプレイでのみ使えます");
		return transport;
	};
	const exportWorld = () => local().exportWorld();
	const importWorld = (name: string, bytes: Uint8Array) => local().importWorld(name, bytes);
	const toTitle = $<HTMLAnchorElement>("to-title");
	let returningToTitle = false;
	toTitle.addEventListener("click", async event => {
		event.stopPropagation();
		if (!(transport instanceof LocalTransport)) return;
		event.preventDefault();
		if (returningToTitle) return;
		returningToTitle = true;
		const text = toTitle.textContent;
		toTitle.setAttribute("aria-disabled", "true");
		toTitle.textContent = "保存しています…";
		try {
			await transport.saveNow();
			heldMap.reset();
			location.assign("/");
		} catch (error) {
			returningToTitle = false;
			toTitle.removeAttribute("aria-disabled");
			toTitle.textContent = text;
			$("menu-message").textContent = error instanceof Error ? error.message : String(error);
		}
	});
	$("world-archive").hidden = serverKind !== "local";
	const exportButton = $<HTMLButtonElement>("world-export");
	const importButton = $<HTMLButtonElement>("world-import");
	const archiveStatus = $("archive-status");
	const fileInput = $<HTMLInputElement>("world-file");
	async function archiveAction(action: () => Promise<void>): Promise<void> {
		exportButton.disabled = importButton.disabled = true;
		archiveStatus.textContent = "処理中…";
		try { await action(); }
		catch (error) { archiveStatus.textContent = `処理に失敗しました: ${error instanceof Error ? error.message : String(error)}`; }
		finally { exportButton.disabled = importButton.disabled = false; }
	}
	exportButton.addEventListener("click", () => void archiveAction(async () => {
		const bytes = await exportWorld();
		const url = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
		const link = document.createElement("a");
		link.href = url;
		link.download = `${worldName}-${new Date().toISOString().slice(0, 10)}.mcworld`;
		document.body.append(link);
		link.click(); link.remove();
		setTimeout(() => URL.revokeObjectURL(url), 1000);
		archiveStatus.textContent = "ワールドを書き出しました";
	}));
	importButton.addEventListener("click", () => { fileInput.value = ""; fileInput.click(); });
	fileInput.addEventListener("change", () => {
		const file = fileInput.files?.[0];
		if (!file) return;
		const defaultName = file.name.replace(/\.mcworld$/i, "").toLowerCase().replace(/[^a-z0-9_-]/g, "-").replace(/^[^a-z0-9]+/, "").slice(0, 32) || "imported";
		const name = window.prompt("新しいワールド名（英小文字・数字で始まる32文字以内の英小文字・数字・_・-）", defaultName);
		if (name === null) return;
		void archiveAction(async () => {
			if (!/^[a-z0-9][a-z0-9_-]{0,31}$/.test(name)) throw new Error("ワールド名の形式が正しくありません");
			if (file.size > 1024 ** 3) throw new Error("ファイルは 1 GiB 以下にしてください");
			await importWorld(name, new Uint8Array(await file.arrayBuffer()));
			archiveStatus.textContent = "ワールドを読み込みました";
			const url = new URL(location.href);
			url.searchParams.set("world", name);
			location.assign(url);
		});
	});

	// ---- hotbar ------------------------------------------------------------
	const slots: HTMLCanvasElement[] = [];
	let hotbarBlocks: number[] = Array(9).fill(0);
	let selectedSlot = 0;
	const icons = new Map<number, ImageData>();
	const biomeIcons = new Map<number, ImageData>();
	let iconTint: BlockItemTint | null = null;
	let pendingSelectedSlot: number | null = null;
	const eatProgress = $<HTMLProgressElement>("eat-progress");
	const rodItemId = items.find(item => item.name === "fishing_rod")?.id;
	const arrowItemId = items.find(item => item.name === "arrow")?.id;
	let usingItem: { kind: "food" | "bow"; item: number; count: number; startedAt: number } | null = null;
	function endUsingItem(release = false): void {
		if (!usingItem) return;
		const bow = usingItem.kind === "bow";
		usingItem = null;
		eatProgress.hidden = true;
		if (connection !== "open") return;
		if (bow && !release) {
			transport.send(core.encodeCancelUsingItem());
		} else {
			if (bow) sendPosition();
			transport.send(core.encodeStopUsingItem());
		}
	}
	function bowDraw(now: number): number {
		return usingItem?.kind === "bow"
			? Math.max(0, Math.min(BOW_MAX_DRAW, Math.floor((now - usingItem.startedAt) / (PLAYER_TICK_SECONDS * 1000))))
			: 0;
	}
	let dig = newDigState();
	let heldInventory = "";
	const bowItemId = items.find(item => item.name === "bow")?.id;
	let animatedHotbarSlot: number | null = null;
	let animatedHotbarTexture: string | undefined;
	const bedHead = registry.find(info => info.stateName === "bed[facing=north,part=head]");
	function paintIcon(c: HTMLCanvasElement, state: number, tint?: BlockItemTint | null): void {
		c.width = c.height = ICON_SIZE;
		c.title = "";
		if (!state) return;
		const info = registry[state];
		const cache = tint && info.faces.some(name => blockItemTint(name)) ? biomeIcons : icons;
		let icon = cache.get(state);
		if (!icon) {
			icon = new ImageData(blockIconPixels(info, renderer.texturePixels, tint, info.name === "bed" ? bedHead : undefined), ICON_SIZE, ICON_SIZE);
			cache.set(state, icon);
		}
		c.getContext("2d")!.putImageData(icon, 0, 0);
		c.title = info.name;
	}
	for (const block of hotbarBlocks) {
		const c = document.createElement("canvas");
		paintIcon(c, block);
		hotbar.append(c);
		slots.push(c);
	}
	function selectSlot(slot: number, send = true): void {
		if (slot !== selectedSlot) endUsingItem();
		const next = updateDigSelection(dig, heldInventory, slot, core.inventory[slot]);
		dig = next.state;
		heldInventory = next.selection;
		if (send) {
			pendingSelectedSlot = slot;
			transport.send(core.encodeSelectSlot(slot));
		}
		selectedSlot = slot;
		selected = hotbarBlocks[slot];
		hotbar.style.setProperty("--selected-slot", String(slot));
		slots.forEach((c, i) => c.classList.toggle("selected", i === slot));
	}
	function paintHotbar(inventory: readonly (InventorySlot | null)[]): void {
		for (let i = 0; i < 9; i++) {
			paintHotbarSlot(i, inventory[i]);
		}
	}
	function paintHotbarSlot(slot: number, stack: InventorySlot | null): void {
		const c = slots[slot];
		const animatedItem = animatedHotbarTexture === castRodTexture ? rodItemId : bowItemId;
		const texture = slot === animatedHotbarSlot && stack?.item === animatedItem ? animatedHotbarTexture : undefined;
		paintItemIcon(c, stack?.item, stack?.damage, iconTint, texture);
		const count = stack?.count ?? 0;
		c.dataset.count = String(count);
		if (count >= 2) {
			const icon = document.createElement("canvas");
			icon.width = c.width;
			icon.height = c.height;
			icon.getContext("2d")!.drawImage(c, 0, 0);
			c.width = c.height = 64;
			const ctx = c.getContext("2d")!;
			ctx.imageSmoothingEnabled = false;
			ctx.drawImage(icon, 0, 0, 64, 64);
			ctx.font = "bold 23px monospace";
			ctx.textAlign = "right";
			ctx.lineWidth = 4;
			ctx.strokeStyle = "black";
			ctx.strokeText(String(count), 62, 61);
			ctx.fillStyle = "white";
			ctx.fillText(String(count), 62, 61);
		}
	}
	function updateHotbarAnimation(texture: string | undefined): void {
		const slot = texture ? selectedSlot : null;
		if (slot !== animatedHotbarSlot || texture !== animatedHotbarTexture) {
			const previous = animatedHotbarSlot;
			animatedHotbarSlot = slot;
			animatedHotbarTexture = texture;
			const inventory = core.inventory;
			if (previous !== null && previous !== slot) paintHotbarSlot(previous, inventory[previous]);
			if (slot !== null) paintHotbarSlot(slot, inventory[slot]);
		}
	}
	function syncInventory(): void {
		const inventory = core.inventory;
		paintInventoryScreen();
		hotbarBlocks = hotbarStates(inventory, items);
		paintHotbar(inventory);
		if (pendingSelectedSlot === core.selectedSlot) pendingSelectedSlot = null;
		selectSlot(pendingSelectedSlot ?? core.selectedSlot, false);
		if (usingItem) {
			const stack = inventory[selectedSlot];
			if (stack?.item !== usingItem.item) {
				endUsingItem();
			} else if (usingItem.kind === "food") {
				if (stack.count < usingItem.count) {
					usingItem.startedAt = performance.now();
					eatProgress.value = 0;
				}
				usingItem.count = stack.count;
			}
		}
	}
	function paintItemIcon(c: HTMLCanvasElement, id?: number, damage = 0, tint?: BlockItemTint | null, sprite?: string): void {
		const item = items.find(item => item.id === id);
		const texture = sprite ?? item?.texture;
		paintIcon(c, texture ? 0 : item?.block ?? 0, tint);
		if (texture) {
			c.width = c.height = TEX_SIZE;
			const pixels = renderer.texturePixels.get(texture);
			if (pixels) c.getContext("2d")!.putImageData(new ImageData(textureIconPixels(texture, pixels, tint), TEX_SIZE, TEX_SIZE), 0, 0);
		}
		const max = item?.durability ?? null;
		if (item) c.title = item.name;
		if (max === null) delete c.dataset.durability;
		else c.dataset.durability = `${max - damage}/${max}`;
		const bar = durabilityBar(damage, max);
		if (bar) {
			const ctx = c.getContext("2d")!;
			const width = c.width - 4;
			ctx.fillStyle = "#181818";
			ctx.fillRect(2, c.height - 3, width, 2);
			ctx.fillStyle = bar.color;
			ctx.fillRect(2, c.height - 3, Math.max(1, Math.round(width * bar.fraction)), 1);
		}
	}
	selectSlot(0, false);

	// ---- input -------------------------------------------------------------
	let settings = defaultSettings();
	// Accessing localStorage itself may throw (for example when storage is disabled).
	try { settings = loadSettings(localStorage); } catch { /* Keep defaults. */ }
	audio.updateVolumes(settings.audio);
	audio.setVisible(!document.hidden);
	const padNotice = $("gamepad-notice");
	let padConnectionNotice = "";
	let waitingForAudio = false;
	const renderPadNotice = () => {
		const message = waitingForAudio ? "音を出すには、クリックかキーを1回押してください。" : padConnectionNotice;
		if (padNotice.textContent !== message) padNotice.textContent = message;
	};
	document.addEventListener("click", event => {
		if (!event.isTrusted) return;
		const button = event.target instanceof Element && event.target.closest("button, a.btn");
		audio.activate(Boolean(button));
	}, { capture: true });
	document.addEventListener("keydown", event => {
		if (event.isTrusted && !event.repeat) audio.activate(false);
	}, { capture: true });
	document.addEventListener("pointerdown", event => {
		if (event.isTrusted && waitingForAudio) audio.activate(false);
	}, { capture: true });
	const keys = new Set<string>();
	const pressed = (assigned: string) => [...keys].some(code => matchesKey(code, assigned));
	let sprinting = false;
	let lastForwardTap = -Infinity;
	const heldButtons = new Map<number, number>();
	const mouseButtons = new Set<number>();
	const padButtons = new PadButtons();
	let padIndex: number | null = null;
	let padLastUsed = false;
	let padSprint = false;
	let padSnapshot: ReturnType<typeof snapshotPad> | null = null;
	let blockedPadButtons: readonly boolean[] = [];
	let miningStartsAt = 0;
	const remoteDigs = new Map<number, DigOverlay>();
	const stopDig = () => {
		const a = dig.active;
		const next = advanceDig(dig, false, null, a ? core.getBlock(a.x, a.y, a.z) : null, performance.now());
		dig = next.state;
		if (!core.dead && connection === "open" && next.commands.length) transport.send(core.encodeDigAbort());
	};
	const locked = () => document.pointerLockElement === canvas;
	const playing = () => locked() || (padPlaying && Boolean(overlay.hidden));
	const clearInput = () => {
		keys.clear();
		sprinting = false;
		lastForwardTap = -Infinity;
		lastJumpTap = -Infinity;
		pendingJump = pendingFlightToggle = false;
		heldButtons.clear();
		mouseButtons.clear();
		blockedPadButtons = padSnapshot?.buttons ?? [];
		padButtons.reset();
		padSprint = false;
		stopDig();
		endUsingItem();
	};
	const wakeButton = $<HTMLButtonElement>("stop-sleeping");
	let wakeRequested = false;
	function requestWake(): void {
		if (!core.sleeping || connection !== "open") return;
		wakeRequested = true;
		transport.send(core.encodeStopSleeping());
	}
	wakeButton.addEventListener("click", requestWake);
	function syncSleepScreen(): void {
		const sleeping = core.sleeping && connection === "open" && !failed;
		if (sleepOverlay.hidden === !sleeping) {
			if (sleeping && locked()) document.exitPointerLock();
			return;
		}
		const resume = wakeRequested;
		wakeRequested = false;
		sleepOverlay.hidden = !sleeping;
		clearInput();
		if (sleeping) {
			padPlaying = false;
			closeChat(false);
			overlay.hidden = true;
			if (locked()) document.exitPointerLock();
			wakeButton.focus();
			previousPosition = [...position];
			movementTime = 0;
			camera.x = position[0];
			camera.y = position[1] + EYE_HEIGHT;
			camera.z = position[2];
		} else if (!locked() && !core.dead && connection === "open") {
			showMenuView("menu");
			if (resume) void requestPointerLock();
		}
	}
	const warning = $<HTMLElement>("settings-warning");
	let capturing: Action | null = null;
	const labels: Record<Action, string> = { forward: "前進", backward: "後退", left: "左", right: "右", up: "ジャンプ / 上昇", down: "スニーク / 下降", sprint: "ダッシュ", fullscreen: "全画面", inventory: "ブロック選択", drop: "アイテムを捨てる", chat: "チャット", camera: "視点の切り替え" };
	const bindingButtons = new Map<Action, HTMLButtonElement>();
	const gamepadRanges = { "gamepad-look-speed": "lookSpeed", "gamepad-deadzone": "deadzone" } as const;
	function refreshSettings(): void {
		for (const [action, button] of bindingButtons) {
			button.textContent = capturing === action ? "キーを押してください…" : keyLabel(settings.keys[action]);
		}
		for (const name of ["sensitivity", "fov", "brightness"] as const) {
			$<HTMLInputElement>(name).value = String(settings[name]);
			$(name + "-value").textContent = `${settings[name]}${name === "fov" ? "°" : "%"}`;
		}
		for (const channel of VOLUME_CONTROLS) {
			$<HTMLInputElement>(`volume-${channel}`).value = String(settings.audio[channel]);
			$(`volume-${channel}-value`).textContent = `${settings.audio[channel]}%`;
		}
		for (const [id, key] of Object.entries(gamepadRanges)) {
			$<HTMLInputElement>(id).value = String(settings.gamepad[key]);
			$(id + "-value").textContent = `${settings.gamepad[key]}%`;
		}
		$<HTMLInputElement>("gamepad-invert-y").checked = settings.gamepad.invertY;
	}
	function persistSettings(updateLock = true): void {
		audio.updateVolumes(settings.audio);
		try {
			warning.textContent = saveSettings(localStorage, settings) ? "" : "設定を保存できません。再読み込みまで適用します。";
		} catch { warning.textContent = "設定を保存できません。再読み込みまで適用します。"; }
		refreshSettings();
		refreshControls();
		if (updateLock && document.fullscreenElement === document.documentElement) void updateKeyboardLock();
	}
	for (const action of ACTIONS) {
		const label = document.createElement("label");
		label.textContent = labels[action];
		const button = document.createElement("button");
		button.type = "button";
		button.dataset.action = action;
		button.className = "btn gray";
		button.addEventListener("click", () => { capturing = action; warning.textContent = ""; refreshSettings(); });
		label.append(button);
		$("key-bindings").append(label);
		bindingButtons.set(action, button);
	}
	let skinPreviewPack = pack;
	const skinSettings = setupSkinSettings($("skin-tab-panel"), () => skinPreviewPack);
	const settingsTabs = ["keys", "mouse", "gamepad", "audio", "textures", "skin"] as const;
	function selectSettingsTab(tab: typeof settingsTabs[number]): void {
		capturing = null;
		$("settings-reset").hidden = tab === "textures" || tab === "skin";
		const changed = $(tab + "-tab-panel").hidden;
		const openSkin = tab === "skin" && changed;
		refreshSettings();
		for (const name of settingsTabs) {
			$(name + "-tab").setAttribute("aria-selected", String(name === tab));
			$(name + "-tab").tabIndex = name === tab ? 0 : -1;
			$(name + "-tab-panel").hidden = name !== tab;
		}
		if (changed && !$("settings-panel").hidden) audio.play({ kind: "pageTurn" });
		if (openSkin) void skinSettings.load();
	}
	for (const name of settingsTabs) {
		$(name + "-tab").addEventListener("click", () => selectSettingsTab(name));
		$(name + "-tab").addEventListener("keydown", event => {
			if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
			event.preventDefault();
			const direction = event.key === "ArrowLeft" ? -1 : 1;
			const index = (settingsTabs.indexOf(name) + direction + settingsTabs.length) % settingsTabs.length;
			const next = event.key === "Home" ? settingsTabs[0] : event.key === "End" ? settingsTabs.at(-1)! : settingsTabs[index];
			selectSettingsTab(next);
			$(next + "-tab").focus();
		});
	}
	function refreshControls(): void {
		const kbd = (code: string) => {
			const element = document.createElement("kbd");
			element.textContent = keyLabel(code);
			return element;
		};
		const key = (action: Action) => kbd(action === "sprint" ? sprintKey(settings, keyboardLocked) : settings.keys[action]);
		const chatKeys: Array<Node | string> = [key("chat")];
		if (implicitEnterOpensChat(settings.keys)) chatKeys.push(" / ", kbd("Enter"));
		if (implicitSlashOpensChat(settings.keys) && settings.keys.chat !== "Slash") chatKeys.push(" / ", kbd("Slash"));
		const groups: Array<[string, Array<[string, Array<Node | string>]>]> = [
			["移動", [
				["前後左右", [key("forward"), " / ", key("left"), " / ", key("backward"), " / ", key("right")]],
				["ジャンプ / 上昇", [key("up")]], ["スニーク / 下降", [key("down")]],
				["ダッシュ", [key("sprint"), " または前進を2回"]], ["飛行の切替", [key("up"), " を2回"]],
			]],
			["ブロック", [
				["壊す", ["左クリック"]], ["置く", ["右クリック"]], ["見ているブロックを持つ", ["中クリック"]],
				["ブロック一覧", [key("inventory")]], ["ホットバーの切替", ["1〜9 / ホイール"]],
			]],
			["画面", [["メニュー", [kbd("Esc")]], ["全画面", [key("fullscreen")]], [labels.camera, [key("camera")]], ["チャット", chatKeys], ["デバッグ表示の切替", [kbd("F3")]]]],
			["コントローラー", [
				["前後左右", ["左スティック"]], ["視点", ["右スティック"]],
				...(Object.keys(PAD_ACTIONS) as Array<keyof typeof PAD_ACTIONS>).map<[string, string[]]>(action => [
					PAD_ACTION_LABELS[action], [PAD_ACTIONS[action].map(padButtonLabel).join(" / ")],
				]),
			]],
			["開発者向け", [["決定論チェック", [kbd("F8")]]]],
		];
		$("controls-groups").replaceChildren(...groups.map(([title, rows]) => {
			const group = document.createElement("section");
			const heading = document.createElement("h3");
			heading.textContent = title;
			const list = document.createElement("dl");
			for (const [label, value] of rows) {
				const dt = document.createElement("dt");
				dt.textContent = label;
				const dd = document.createElement("dd");
				dd.append(...value);
				list.append(dt, dd);
			}
			group.append(heading, list);
			if (title === "画面") {
				const note = document.createElement("p");
				note.className = "controls-note";
				note.textContent = "全画面でキーボードを確保できたときは、ダッシュが左 Ctrl になります。";
				group.append(note);
			}
			return group;
		}));
	}
	prepareMenuView = view => {
		// Menu and Escape can open the menu without a pointerlockchange event.
		clearInput();
		capturing = null;
		if (view === "controls") refreshControls();
		if (view === "settings") selectSettingsTab("keys");
	};
	$("menu-world").textContent = worldName;
	const worldKind = document.createElement("span");
	worldKind.className = "world-kind";
	worldKind.textContent = serverKind === "local" ? "シングル" : "マルチ";
	$("menu-world").append(worldKind);
	$("menu-resume").addEventListener("click", () => { void requestPointerLock(); });
	$("menu-controls").addEventListener("click", () => showMenuView("controls"));
	$("settings-open").addEventListener("click", () => showMenuView("settings"));
	$("controls-to-settings").addEventListener("click", () => showMenuView("settings"));
	$("controls-close").addEventListener("click", () => showMenuView("menu"));
	$("settings-close").addEventListener("click", () => showMenuView("menu"));
	$("settings-reset").addEventListener("click", () => { settings = defaultSettings(); capturing = null; persistSettings(); });
	for (const name of ["sensitivity", "fov", "brightness"] as const) {
		$<HTMLInputElement>(name).addEventListener("input", event => {
			settings[name] = Number((event.target as HTMLInputElement).value);
			persistSettings();
		});
	}
	for (const channel of VOLUME_CONTROLS) {
		$<HTMLInputElement>(`volume-${channel}`).addEventListener("input", event => {
			settings.audio[channel] = Number((event.target as HTMLInputElement).value);
			persistSettings();
		});
	}
	for (const [id, key] of Object.entries(gamepadRanges)) {
		const input = $<HTMLInputElement>(id);
		input.addEventListener("input", () => {
			settings.gamepad[key] = input.valueAsNumber;
			persistSettings(false);
		});
	}
	const invertPadY = $<HTMLInputElement>("gamepad-invert-y");
	invertPadY.addEventListener("change", () => {
		settings.gamepad.invertY = invertPadY.checked;
		persistSettings(false);
	});
	refreshSettings();

	function createInventoryScreen(kind: InventoryScreenKind) {
		const screen = document.createElement("section");
		const jobSite = kind >= 7 ? JOB_SITE_SCREENS[kind as keyof typeof JOB_SITE_SCREENS] : undefined;
		const trading = kind === TRADING_SCREEN;
		screen.id = trading ? "trading-screen" : jobSite ? `${jobSite.block.replaceAll("_", "-")}-screen`
			: ["inventory-screen", "crafting-table-screen", "furnace-screen", "chest-screen"][kind];
		screen.className = "inventory-screen";
		screen.setAttribute("role", "dialog");
		screen.setAttribute("aria-modal", "true");
		const title = trading ? "村人との取引" : jobSite?.title ??
			(["インベントリ / クラフト", "作業台", "かまど", "チェスト"] as readonly string[])[kind];
		screen.setAttribute("aria-label", kind === 0 ? "インベントリとクラフト" : title);
		screen.hidden = true;
		const heading = document.createElement("h2");
		heading.textContent = title;
		screen.append(heading);
		const buttons = new Map<number, { button: HTMLButtonElement; canvas: HTMLCanvasElement; count: HTMLSpanElement }>();
		const labels = kind === 3 ? ["チェスト", "所持品", "ホットバー"]
			: ["所持品", "ホットバー", jobSite ? "材料" : kind === 2 ? "かまど（入力・燃料）" : "クラフト", "結果", jobSite ? "加工先" : "防具"];
		const craftingRow = document.createElement("div");
		craftingRow.className = "inventory-crafting";
		const tradeStage = trading ? document.createElement("h3") : undefined;
		const tradeButtons: Array<{
			button: HTMLButtonElement;
			payment: [HTMLSpanElement, HTMLSpanElement];
			plus: HTMLSpanElement;
			result: HTMLSpanElement;
			status: HTMLSpanElement;
		}> = [];
		if (tradeStage) {
			const panel = document.createElement("div");
			panel.className = "trade-panel";
			const list = document.createElement("div");
			list.className = "trade-offers";
			list.setAttribute("aria-label", "取引一覧");
			list.append(tradeStage);
			for (let index = 0; index < MAX_TRADE_OFFERS; index++) {
				const button = document.createElement("button");
				button.type = "button";
				button.hidden = true;
				button.className = "trade-offer";
				button.addEventListener("click", () => {
					const row = tradeOffers && tradeOfferDisplay(tradeOffers)[index];
					if (row && !row.disabled) transport.send(core.encodeClickSlot(row.slot, 0, false));
				});
				const first = document.createElement("span"), second = document.createElement("span");
				const plus = document.createElement("span"), arrow = document.createElement("span");
				const result = document.createElement("span"), status = document.createElement("span");
				plus.textContent = "+";
				arrow.textContent = "→";
				button.append(first, plus, second, arrow, result, status);
				list.append(button);
				tradeButtons.push({ button, payment: [first, second], plus, result, status });
			}
			panel.append(list, craftingRow);
			screen.append(panel);
		}
		for (const [index, row] of SCREEN_ROWS[kind].entries()) {
			if (row.length === 0) continue;
			const group = document.createElement("div");
			const label = trading && index === 2 ? "支払い" : labels[index];
			const chestSlots = kind === 3 && index === 0;
			const inputs = kind !== 3 && index === 2;
			const result = kind !== 3 && index === 3;
			const armorSlots = kind === 0 && index === 4;
			const choices = kind === STONECUTTER_SCREEN && index === 4;
			group.setAttribute("aria-label", label);
			group.className = "inventory-slots";
			if (chestSlots) group.classList.add("inventory-chest-grid");
			if (inputs) {
				group.classList.add("inventory-crafting-grid");
				if (kind === 2) group.classList.add("inventory-furnace-grid");
				if (kind === 1) group.classList.add("inventory-table-grid");
			}
			if (result) group.classList.add("inventory-result");
			if (armorSlots) group.classList.add("inventory-armor");
			if (choices) group.classList.add("stonecutter-choices");
			if (!result && !chestSlots && !armorSlots && !(trading && inputs)) {
				const title = document.createElement("h3");
				title.textContent = label;
				screen.append(title);
			}
			for (const slot of row) {
				const button = document.createElement("button");
				button.type = "button";
				button.dataset.slot = String(slot);
				button.setAttribute("aria-label", kind === 2 && slot >= 51 ? `${["入力", "燃料", "出力"][slot - 51]} 枠 ${slot}` : `枠 ${slot}`);
				if (jobSite && inputs) button.setAttribute("aria-label", jobSite.inputs[slot - 41]);
				if (trading && inputs) button.setAttribute("aria-label", `支払い ${slot - 40}`);
				if ((jobSite || trading) && result) button.setAttribute("aria-label", "結果を取る");
				if (armorSlots) button.setAttribute("aria-label", `防具・${["頭", "胴", "脚", "足"][slot - 81]}`);
				button.className = "inventory-slot";
				const canvas = document.createElement("canvas");
				canvas.style.cssText = "width:32px;height:32px;image-rendering:pixelated";
				const count = document.createElement("span");
				count.style.cssText = "position:absolute;right:2px;bottom:0;text-shadow:1px 1px black";
				button.append(canvas,count);
				bindInventorySlot(button, slot, (slot, button, shift) => {
					transport.send(core.encodeClickSlot(slot, button, shift));
				});
				buttons.set(slot,{button,canvas,count});
				group.append(button);
			}
			if (inputs) {
				craftingRow.append(group);
				if (!trading) screen.append(craftingRow);
			} else if (result) {
				const arrow = document.createElement("span");
				if (kind !== 2) arrow.className = "craft-arrow";
				arrow.textContent = "→";
				arrow.setAttribute("aria-hidden", "true");
				craftingRow.append(arrow, group);
			} else if (armorSlots) {
				craftingRow.append(group);
			} else {
				screen.append(group);
			}
		}
		let map: HTMLCanvasElement | undefined;
		if (kind === CARTOGRAPHY_SCREEN) {
			map = document.createElement("canvas");
			map.width = map.height = 64;
			map.className = "cartography-map";
			map.setAttribute("role", "img");
			map.setAttribute("aria-label", "製図台を中心とする 256×256 ブロックの地図。上が北");
			screen.append(map);
		}
		const gauges: { progress: HTMLProgressElement; art: HTMLSpanElement }[] = [];
		if (kind === 2) {
			const meters = document.createElement("div");
			meters.className = "furnace-gauges";
			for (const [index, name] of ["燃焼", "精錬"].entries()) {
				const label = document.createElement("label");
				const progress = document.createElement("progress");
				progress.id = `furnace-${index === 0 ? "burn" : "smelt"}`;
				progress.className = "sr-only-with-pack";
				progress.setAttribute("role", "progressbar");
				progress.setAttribute("aria-label", name);
				progress.setAttribute("aria-valuemin", "0");
				label.htmlFor = progress.id;
				const art = document.createElement("span");
				art.className = `furnace-gauge furnace-gauge-${index === 0 ? "burn" : "smelt"}`;
				art.setAttribute("aria-hidden", "true");
				label.append(name, progress, art);
				meters.append(label);
				gauges.push({ progress, art });
			}
			screen.append(meters);
		}
		const close = document.createElement("button");
		close.textContent = "閉じる (E / Esc)";
		close.addEventListener("click", () => closeInventoryScreen());
		screen.append(close);
		document.body.append(screen);
		return { screen, title, heading, buttons, kind, gauges, map, tradeStage, tradeButtons };
	}
	const inventoryViews = Object.fromEntries(([0, ...CONTAINER_KINDS] as const)
		.map(kind => [kind, createInventoryScreen(kind)])) as Record<InventoryScreenKind, ReturnType<typeof createInventoryScreen>>;
	const visibleInventory = () => Object.values(inventoryViews).find(view => !view.screen.hidden);
	const cursorIcon = document.createElement("div");
	cursorIcon.style.cssText = "position:fixed;pointer-events:none;z-index:30;color:white;text-shadow:1px 1px black";
	const cursorCanvas = document.createElement("canvas");
	cursorCanvas.style.cssText = "width:32px;height:32px;image-rendering:pixelated";
	const cursorCount = document.createElement("span");
	cursorIcon.append(cursorCanvas,cursorCount);
	cursorIcon.hidden = true;
	document.body.append(cursorIcon);
	document.addEventListener("mousemove", event => {
		cursorIcon.style.left = `${event.clientX+12}px`;
		cursorIcon.style.top = `${event.clientY+12}px`;
	});
	function paintTradeOffers(): void {
		const { tradeStage, tradeButtons } = inventoryViews[TRADING_SCREEN];
		tradeStage!.textContent = tradeOffers ? `段階 ${tradeOffers.stage}` : "取引一覧";
		const rows = tradeOffers ? tradeOfferDisplay(tradeOffers) : [];
		const format = (stack: { item: number; count: number }) =>
			`${items.find(item => item.id === stack.item)?.name ?? stack.item} ×${stack.count}`;
		for (const [index, view] of tradeButtons.entries()) {
			const row = rows[index];
			view.button.hidden = !row;
			if (!row) continue;
			view.button.dataset.slot = String(row.slot);
			view.button.dataset.remaining = String(row.remaining);
			view.button.disabled = row.disabled;
			view.button.setAttribute("aria-pressed", String(row.selected));
			view.payment[0].textContent = format(row.payment[0]);
			view.payment[1].textContent = row.payment[1] ? format(row.payment[1]) : "";
			view.plus.hidden = !row.payment[1];
			view.payment[1].hidden = !row.payment[1];
			view.result.textContent = format(row.result);
			view.status.textContent = row.status;
			view.status.setAttribute("aria-label", row.disabled ? "売り切れ" : row.status);
		}
	}

	for (const { screen } of Object.values(inventoryViews)) {
		screen.addEventListener("focusin", event => {
			if (!(event.target instanceof HTMLElement)) return;
			const rect = event.target.getBoundingClientRect();
			cursorIcon.style.left = `${rect.right}px`;
			cursorIcon.style.top = `${rect.bottom}px`;
		});
	}
	function paintInventoryScreen(): void {
		const active = visibleInventory() ?? inventoryViews[0];
		const slots = core.inventorySlots;
		const display = inventoryDisplay(slots, active.kind);
		for (const group of display.groups) for (const {slot,stack} of group) {
			const view = active.buttons.get(slot)!;
			paintItemIcon(view.canvas, stack?.item, stack?.damage, iconTint);
			view.count.textContent = stack && stack.count >= 2 ? String(stack.count) : "";
			view.canvas.dataset.count = String(stack?.count ?? 0);
			if (active.kind === STONECUTTER_SCREEN && STONECUTTER_CHOICES.includes(slot)) {
				view.button.hidden = !stack;
				view.button.setAttribute("aria-label", stack ? view.canvas.title : "加工先");
				view.button.setAttribute("aria-pressed", String(!!stack && stack.item === slots[40]?.item));
			}
			if (slot >= 81) {
				view.canvas.style.backgroundImage = stack ? "" : hudArt.get(emptyArmorSlotImages[slot - 81]) ?? "";
			}
		}
		const [remaining, total, smelt] = core.furnaceTimes;
		const smeltTicks = core.screen === BLAST_FURNACE_SCREEN || core.screen === SMOKER_SCREEN ? 80 : 160;
		for (const [index, { progress, art }] of inventoryViews[2].gauges.entries()) {
			const value = index === 0 ? remaining : smelt;
			const max = index === 0 ? total : smeltTicks;
			progress.max = Math.max(1, max);
			progress.value = value;
			progress.setAttribute("aria-valuenow", String(value));
			progress.setAttribute("aria-valuemax", String(max));
			progress.textContent = `${value} / ${max}`;
			const fraction = max > 0 ? Math.min(1, Math.max(0, value / max)) : 0;
			art.style.setProperty("--fill", String(fraction));
		}
		paintItemIcon(cursorCanvas, display.cursor?.item, display.cursor?.damage, iconTint);
		cursorCount.textContent = display.cursor && display.cursor.count >= 2 ? String(display.cursor.count) : "";
		cursorIcon.hidden = active.screen.hidden || !display.cursor;
	}
	function openInventoryScreen(kind: InventoryScreenKind = 0): void {
		closeChat(false);
		padPlaying = false;
		clearInput();
		setInventoryScreen(kind);
		picker.hidden = true;
		overlay.hidden = true;
		paintInventoryScreen();
		if (locked()) document.exitPointerLock();
	}
	function setInventoryScreen(kind: InventoryScreenKind | null): void {
		const previous = visibleInventory()?.kind ?? null;
		for (const view of Object.values(inventoryViews)) view.screen.hidden = view.kind !== kind;
		if (kind === TRADING_SCREEN || previous === TRADING_SCREEN) {
			tradeOffers = null;
			paintTradeOffers();
		}
		if (kind === CARTOGRAPHY_SCREEN) {
			const map = inventoryViews[kind].map!;
			map.getContext("2d")?.clearRect(0, 0, map.width, map.height);
		}
		for (const sound of inventoryScreenSounds(previous, kind)) audio.play(sound);
	}
	function hideInventoryScreens(): void {
		setInventoryScreen(null);
		cursorIcon.hidden = true;
	}
	function closeInventoryScreen(send = true): void {
		hideInventoryScreens();
		if (send) {
			closePending = updateClosePending(closePending, { type: "close" });
			transport.send(core.encodeCloseInventory());
		}
		clearInput();
		showMenuView(joined && !closed && connection === "open" ? "menu" : "start");
		void requestPointerLock();
	}
	const picker = $("block-picker");
	const pickerButtons: HTMLButtonElement[] = [];
	items.forEach(info => {
		const button = document.createElement("button");
		button.type = "button";
		button.dataset.block = info.name;
		button.title = info.name;
		const icon = document.createElement("canvas");
		paintItemIcon(icon, info.id);
		const label = document.createElement("span");
		label.textContent = info.name;
		button.append(icon, label);
		button.addEventListener("click", () => { if (core.gameMode === "creative") transport.send(core.encodeCreativeSetSlot(selectedSlot, info.id, 1)); });
		$("block-grid").append(button);
		pickerButtons.push(button);
	});
	setupTexturePack($("textures-tab-panel"), layout, pack, next => {
		skinPreviewPack = particlePack = next;
		particles = [];
		audio.setPackSounds(next.sounds);
		renderer.applyTexturePack(next);
		applyHudPack(next);
		icons.clear();
		biomeIcons.clear();
		paintHotbar(core.inventory);
		paintInventoryScreen();
		pickerButtons.forEach((button, i) => paintItemIcon(button.querySelector("canvas")!, items[i].id));
	});
	function openPicker(): void {
		if (core.gameMode !== "creative") return;
		picker.querySelector("p")!.textContent = `クリックで現在のホットバー枠に設定。${settings.keys.inventory} / Esc で閉じます。`;
		padPlaying = false;
		clearInput();
		picker.hidden = false;
		overlay.hidden = true;
		if (locked()) document.exitPointerLock();
		pickerButtons.find(button => button.dataset.block === slots[selectedSlot].title)?.focus();
	}
	function closePicker(reason: "inventory" | "escape" | "button"): void {
		picker.hidden = true;
		clearInput();
		showMenuView(joined && !closed && connection === "open" ? "menu" : "start");
		if (reason !== "escape") void requestPointerLock();
	}
	$("block-picker-close").addEventListener("click", () => closePicker("button"));

	type KeyboardLock = { lock(codes: string[]): Promise<void>; unlock(): void };
	const keyboard = (navigator as Navigator & { keyboard?: KeyboardLock }).keyboard;
	let keyboardLocked = false;
	let lockGeneration = 0;
	async function updateKeyboardLock(): Promise<void> {
		const generation = ++lockGeneration;
		keyboardLocked = false;
		clearInput();
		if (!keyboard?.lock) return;
		if (document.fullscreenElement !== document.documentElement) {
			keyboard.unlock();
			return;
		}
		try {
			await keyboard.lock(LOCKABLE_CODES);
			if (generation === lockGeneration && document.fullscreenElement === document.documentElement) keyboardLocked = true;
			else if (!document.fullscreenElement) keyboard.unlock();
		} catch { /* Unsupported or denied: keep the safe sprint key. */ }
	}
	document.addEventListener("fullscreenchange", () => { void updateKeyboardLock(); });
	async function toggleFullscreen(): Promise<void> {
		try {
			if (document.fullscreenElement) await document.exitFullscreen();
			else await document.documentElement.requestFullscreen();
		} catch {
			if (failed) return;
			if (menuView === "start") statusLine.textContent = "全画面に切り替えられませんでした。";
			else $("menu-message").textContent = "全画面に切り替えられませんでした。";
		}
	}
	async function requestPointerLock(): Promise<void> {
		if (failed || core.dead || core.sleeping || chatOpen) return;
		if (padLastUsed && padIndex !== null) {
			clearInput();
			padPlaying = true;
			$("menu-message").textContent = "";
			overlay.hidden = true;
			if (audio.state() === "suspended") {
				audio.activate(false);
				waitingForAudio = audio.state() === "suspended";
				renderPadNotice();
			}
			return;
		}
		try {
			await (canvas.requestPointerLock as (options: { unadjustedMovement: boolean }) => Promise<void> | void)({ unadjustedMovement: true });
		} catch {
			if (failed || core.dead) return;
			try { await canvas.requestPointerLock(); }
			catch { pointerLockFailed(); }
		}
	}
	function pointerLockFailed(): void {
		if (failed) return;
		if (menuView === "start") statusLine.textContent = "マウスをロックできませんでした。クリックして再試行してください。";
		else $("menu-message").textContent = "少し待ってから、もう一度押してください。";
	}
	const canResumeFromOverlay = () => joined && !closed && !failed && connection === "open" && picker.hidden
		&& !visibleInventory();
	overlay.addEventListener("click", event => {
		if (canResumeFromOverlay() && (menuView === "start" || event.target === overlay)) void requestPointerLock();
	});
	document.addEventListener("pointerlockchange", () => {
		if (!locked()) clearInput();
		if (failed) {
			if (locked()) document.exitPointerLock();
			showMenuView("start");
			return;
		}
		if (deathScreen.open) {
			if (locked()) document.exitPointerLock();
			return;
		}
		if (!sleepOverlay.hidden) {
			overlay.hidden = true;
			syncSleepScreen();
			return;
		}
		if (chatOpen) {
			overlay.hidden = true;
			if (!locked()) chatInput.focus();
			return;
		}
		if (locked()) { padPlaying = false; $("menu-message").textContent = ""; overlay.hidden = true; return; }
		if (autopilot) { overlay.hidden = true; return; }
		if (!picker.hidden || visibleInventory()) { overlay.hidden = true; return; }
		showMenuView(joined && !closed && connection === "open" ? "menu" : "start");
	});
	document.addEventListener("mousemove", (e) => {
		const draggingSleepView = e.target === sleepOverlay && (e.buttons & 1) !== 0;
		if ((!locked() && !draggingSleepView) || core.dead || chatOpen) return;
		const degrees = mouseDegrees(settings.sensitivity);
		camera.yaw = (camera.yaw + e.movementX * degrees) % 360;
		camera.pitch = Math.max(-90, Math.min(90, camera.pitch + e.movementY * degrees));
	});
	const limitInput = () => {
		const limited = limitChatInput(chatInput.value);
		if (chatInput.value !== limited) chatInput.value = limited;
	};
	chatInput.addEventListener("input", event => {
		if (!(event as InputEvent).isComposing) limitInput();
	});
	chatInput.addEventListener("compositionend", limitInput);
	function openChat(initial = ""): void {
		chatOpen = true;
		padPlaying = false;
		clearInput();
		chatInput.hidden = false;
		chatInput.value = initial;
		chatPanel.classList.add("open");
		renderChat();
		chatLog.scrollTop = chatLog.scrollHeight;
		if (locked()) document.exitPointerLock();
		chatInput.focus();
		chatInput.setSelectionRange(initial.length, initial.length);
	}
	function tapJump(): void {
		pendingJump = true;
		if (movementTick - lastJumpTap <= DOUBLE_TAP_TICKS) {
			pendingFlightToggle = !pendingFlightToggle;
			lastJumpTap = -Infinity;
		} else lastJumpTap = movementTick;
	}
	function openInventory(): void {
		if (core.gameMode === "survival") openInventoryScreen();
		else openPicker();
	}
	const markKeyboardOrMouse = (event: Event) => {
		if (event.isTrusted) padLastUsed = false;
	};
	document.addEventListener("mousedown", markKeyboardOrMouse, { capture: true });
	document.addEventListener("keydown", markKeyboardOrMouse, { capture: true });

	window.addEventListener("keydown", (e) => {
		if (e.code === "F3") {
			if (e.isComposing) return;
			if (!(capturing && !locked() && !overlay.hidden && menuView === "settings")) {
				e.preventDefault();
				if (!e.repeat) setHudVisible(!hudVisible);
				return;
			}
		}
		if (!sleepOverlay.hidden) {
			if (matchesKey(e.code, settings.keys.down)) {
				e.preventDefault();
				if (!e.repeat) requestWake();
			} else if (e.code === "Tab") e.preventDefault();
			return;
		}
		if (chatOpen) {
			if (e.isComposing) return;
			if (e.repeat && e.code === chatOpeningKey) {
				e.preventDefault();
				return;
			}
			if (e.key === "ArrowUp" || e.key === "ArrowDown") {
				e.preventDefault();
				const next = recallChatInput(chatInputHistory, chatInputRecall, chatInput.value, e.key === "ArrowUp" ? -1 : 1);
				if (next) {
					chatInputRecall = next.recall;
					chatInput.value = next.value;
				}
				return;
			}
			if (e.key === "Enter" || e.key === "Escape") {
				e.preventDefault();
				if (e.repeat) return;
				const text = limitChatInput(chatInput.value).trim();
				if (e.key === "Enter" && text && connection === "open") {
					transport.send(core.encodeChat(text));
					chatInputHistory = appendChatInput(chatInputHistory, text);
				}
				closeChat(true);
			}
			return;
		}
		if (core.dead && connection === "open" && !failed) {
			if (e.code === "Escape") e.preventDefault();
			return;
		}
		if (!locked() && !overlay.hidden && menuView === "settings") {
			if (capturing) {
				e.preventDefault();
				if (e.repeat) return;
				if (e.code === "Escape") { capturing = null; refreshSettings(); return; }
				if (!validKey(e.code)) { warning.textContent = "このキーは割り当てられません（Esc / F3 / F8 / F11 は予約済み）。"; return; }
				const next = { ...settings.keys, [capturing]: e.code };
				if (duplicateKeys(next).length) { warning.textContent = "そのキーは別の操作に割り当て済みです。"; return; }
				if (effectiveKeyConflicts({ ...settings, keys: next }).length) { warning.textContent = "ダッシュの切替先が別の操作と重複するため、割り当てられません。"; return; }
				settings.keys = next;
				capturing = null;
				persistSettings();
			} else if (e.code === "Escape") {
				e.preventDefault();
				showMenuView("menu");
			}
			return;
		}
		if (visibleInventory()) {
			if (matchesKey(e.code, settings.keys.inventory) || e.code === "Escape") {
				e.preventDefault();
				if (!e.repeat) closeInventoryScreen();
			}
			return;
		}
		if (!picker.hidden) {
			if (matchesKey(e.code, settings.keys.inventory) || e.code === "Escape") {
				e.preventDefault();
				if (!e.repeat) closePicker(e.code === "Escape" ? "escape" : "inventory");
			}
			return;
		}
		if (e.code === "Escape" && !locked() && !overlay.hidden) {
			e.preventDefault();
			if (menuView === "controls") showMenuView("menu");
			return;
		}
		if (e.code === "Escape" && !locked() && playing()) {
			e.preventDefault();
			if (!e.repeat) showMenuView("menu");
			return;
		}
		if (canInteract() && keyOpensChat(settings.keys, e.code, e.key)) {
			e.preventDefault();
			if (e.repeat) return;
			chatOpeningKey = e.code;
			openChat(e.key === "/" ? "/" : "");
			return;
		}
		if (matchesKey(e.code, settings.keys.inventory) && playing() && joined && !closed && !failed) {
			e.preventDefault();
			if (!e.repeat) openInventory();
			return;
		}
		if (matchesKey(e.code, settings.keys.fullscreen) && !e.repeat) {
			e.preventDefault();
			void toggleFullscreen();
			return;
		}
		if (matchesKey(e.code, settings.keys.drop) && playing() && joined && connection === "open") {
			e.preventDefault();
			if (!e.repeat) transport.send(core.encodeDropItem(forward(camera.yaw, camera.pitch)));
			return;
		}
		if (matchesKey(e.code, settings.keys.camera) && playing() && joined) {
			e.preventDefault();
			if (!e.repeat) toggleCamera();
			return;
		}
		if (e.code === "F8") {
			e.preventDefault();
			scenarioLine = "Scenario: 実行中…";
			runScenario("2026", 600).then(
				(hash) => (scenarioLine = `Scenario(2026, 600): ${hash}`),
				(err) => (scenarioLine = `Scenario: ${err}`),
			);
			return;
		}
		if (!playing()) return;
		e.preventDefault();
		if (matchesKey(e.code, settings.keys.forward) && !e.repeat) {
			if (movementTick - lastForwardTap <= DOUBLE_TAP_TICKS) sprinting = true;
			lastForwardTap = movementTick;
		}
		if (matchesKey(e.code, settings.keys.up) && !e.repeat && !pressed(settings.keys.up)) {
			tapJump();
		}
		if (e.code.startsWith("Digit") && !Object.values(settings.keys).some(assigned => matchesKey(e.code, assigned))) selectSlot(Number(e.code.slice(5)) >= 1 && Number(e.code.slice(5)) <= 9 ? Number(e.code.slice(5)) - 1 : selectedSlot);
		keys.add(e.code);
	});
	window.addEventListener("keyup", (e) => {
		keys.delete(e.code);
		if (matchesKey(e.code, settings.keys.forward)) sprinting = false;
	});
	window.addEventListener("blur", clearInput);
	const cycleSlot = (delta: number) => selectSlot((selectedSlot + delta + slots.length) % slots.length);
	canvas.addEventListener("wheel", (e) => {
		if (!playing() || core.dead || chatOpen) return;
		e.preventDefault();
		cycleSlot(Math.sign(e.deltaY));
	}, { passive: false });
	canvas.addEventListener("contextmenu", (e) => e.preventDefault());

	const sendPosition = () => {
		if (autopilot || core.dead || (core.sleeping && connection === "open")) return;
		// Rendering may interpolate through a corner; report only resolved physics feet.
		transport.send(core.encodePlayerPos(camera.yaw, camera.pitch));
	};
	const setBlock = (x: number, y: number, z: number, block: number): boolean => {
		if (connection !== "open" || core.dead || core.sleeping) return false;
		if (core.gameMode === "survival") {
			if (block === 0 || !hotbarBlocks[selectedSlot]) return false;
		}
		if (!worldAudio.predictBlock(x, y, z, block)) return false;
		// The server checks reach against the last position it knows.
		sendPosition();
		transport.send(core.encodeSetBlock(x, y, z, block));
		return true;
	};
	function aimedBlock(includeSources = false): RayHit | null {
		return core.raycast([camera.x, camera.y, camera.z], forward(camera.yaw, camera.pitch), REACH, includeSources);
	}
	// Pointer lock can take effect before pointerlockchange hides the overlay.
	const canInteract = () => playing() && joined && connection === "open" && !core.dead && !core.sleeping && !chatOpen && !failed
		&& picker.hidden && !visibleInventory();
	function aimedMobId(block: RayHit | null): number | null {
		return mobBeforeBlock([camera.x, camera.y, camera.z], forward(camera.yaw, camera.pitch), renderMobs, REACH, block);
	}
	function aimedPlayerId(block: RayHit | null): number | null {
		return playerBeforeTargets([camera.x, camera.y, camera.z], forward(camera.yaw, camera.pitch), renderPlayers, renderMobs, REACH, block);
	}
	function interactLeft(block: RayHit | null, mob: number | null, player: number | null): void {
		if (player !== null || mob !== null) {
			// Knockback can move the target off the ray before the next repeat.
			miningStartsAt = performance.now() + LEFT_REPEAT_MS;
			sendPosition();
			if (player !== null) {
				transport.send(core.encodeAttackPlayer(player));
				const victim = renderPlayers.find(({ id }) => id === player);
				if (victim) audio.play({ kind: "playerHurt" }, victim.position);
			} else if (mob !== null) {
				transport.send(core.encodeAttack(mob));
			}
			const held = core.inventory[selectedSlot];
			if (held && items.find(item => item.id === held.item)?.name.endsWith("_sword")) {
				audio.play({ kind: "swordSwing" });
			}
		} else if (block && core.gameMode === "creative") {
			setBlock(block.x, block.y, block.z, 0);
		}
	}
	function interact(button: number, repeat = false, shift = keys.has("ShiftLeft") || keys.has("ShiftRight")): void {
		// Recast each time: prediction and camera motion can change the target between repeats.
		const inventory = button === 2 ? core.inventory : [];
		const stack = inventory[selectedSlot];
		const held = stack && items.find(item => item.id === stack.item);
		const hit = aimedBlock(usesFluidSourceRay(held?.name));
		const state = hit ? core.getBlock(hit.x, hit.y, hit.z) : 0;
		const targetBlock = hit ? registry[state] : undefined;
		const useBerryBush = !shift && canUseBerryBush(targetBlock, state, held?.name);
		const compost = !shift && targetBlock?.name === "composter"
			&& (state - targetBlock.first === 8 || !!held?.compostChance);
		const edit = button === 2 && hit && selected && held?.spawnMob == null ? placementState(registry, selected, hit, camera.yaw,
			(x, y, z) => core.getBlock(x, y, z), target => core.torchPlacement(target),
			(x, y, z, face) => core.hasFullFace(x, y, z, face)) : null;
		if (button === 2 && !repeat && !usingItem && canInteract()) {
			const aimed = aimedMobId(hit);
			const target = renderMobs.find(mob => mob.id === aimed);
			const mob = useEntityTarget(held?.name, target);
			if (mob !== null) {
				heldButtons.delete(2);
				sendPosition();
				closePending = updateClosePending(closePending, { type: "use" });
				transport.send(core.encodeUseEntity(mob));
				return;
			}
			const useInstantly = held?.name === "egg" || held?.name === "fishing_rod" || held?.armor || held?.name === "empty_map" || held?.name === "filled_map";
			if (useInstantly && !compost && !useBerryBush && blockInteraction(targetBlock?.name, shift) !== "open") {
				heldButtons.delete(2);
				sendPosition();
				transport.send(core.encodeUseItem());
				return;
			}
			const survival = core.gameMode === "survival";
			const canDraw = held?.name === "bow" && (!survival || inventory.some(slot => slot !== null && slot.item === arrowItemId));
			const canEat = held?.food && survival && core.food < MAX_FOOD && !edit;
			const kind = canDraw ? "bow" : canEat ? "food" : null;
			if (stack && kind && !compost && !useBerryBush && blockInteraction(targetBlock?.name, kind === "bow" && shift) !== "open") {
				heldButtons.delete(2);
				transport.send(core.encodeUseItem());
				usingItem = { kind, item: stack.item, count: stack.count, startedAt: performance.now() };
				eatProgress.value = 0;
				eatProgress.hidden = kind !== "food";
				return;
			}
		}
		if (!hit) return;
		if (button === 2) {
			const block = targetBlock;
			const open = blockInteraction(block?.name, shift) === "open";
			const above = registry[core.getBlock(hit.x, hit.y + 1, hit.z)];
			if (open || compost || useBerryBush || canTill(held?.name, block?.name, above?.name)
				|| canStrip(held?.name, block?.name) || canFertilize(held?.name, block?.name, above?.name)) {
				if (!repeat) {
					heldButtons.delete(2);
					sendPosition();
					if (open && block?.model === "door") {
						const { x, y, z } = hit;
						const offset = state - block.first;
						const partnerY = y + (offset & 2 ? -1 : 1);
						const partner = block.first + (offset ^ 2);
						if (core.getBlock(x, partnerY, z) === partner) {
							worldAudio.predictBlock(x, y, z, block.first + (offset ^ 1));
							worldAudio.predictBlock(x, partnerY, z, block.first + (offset ^ 3));
						}
					} else if (open && block?.name !== "bed") {
						closePending = updateClosePending(closePending, { type: "use" });
					}
					transport.send(core.encodeUseBlock(hit.x, hit.y, hit.z));
				}
				return;
			}
			if (held?.spawnMob != null) {
				if (!repeat && canInteract()) {
					heldButtons.delete(2);
					sendPosition();
					transport.send(core.encodeSpawnEgg(hit));
					audio.play({ kind: "pickup" });
				}
				return;
			}
			if (held?.name === "bucket" || held?.name === "water_bucket" || held?.name === "lava_bucket") {
				if (!repeat) {
					heldButtons.delete(2);
					const target = bucketTarget(held.name, hit, (x, y, z) => registry[core.getBlock(x, y, z)], shift);
					if (target) {
						sendPosition();
						transport.send(core.encodeUseBucket(...target));
					}
				}
				return;
			}
			if (edit && setBlock(edit.x, edit.y, edit.z, edit.state)) {
				const other = edit.upper ?? edit.lower;
				if (other) worldAudio.predictBlock(other.x, other.y, other.z, other.state);
			}
		} else if (button === 1) {
			const item = pickBlockItem(registry[core.getBlock(hit.x, hit.y, hit.z)], items);
			if (!item) return;
			const slot = core.inventory.findIndex((stack, i) => i < 9 && stack?.item === item.id);
			if (slot >= 0) selectSlot(slot);
			else if (core.gameMode === "creative") transport.send(core.encodeCreativeSetSlot(selectedSlot, item.id, 1));
		}
	}
	function pressPrimary(): void {
		heldButtons.set(0, performance.now() + LEFT_REPEAT_MS);
		const hit = aimedBlock();
		const mob = aimedMobId(hit);
		const player = core.gameMode === "survival" ? aimedPlayerId(hit) : null;
		if (player === null && mob === null) miningStartsAt = 0;
		interactLeft(hit, mob, player);
	}
	function releasePrimary(): void {
		heldButtons.delete(0);
		stopDig();
	}
	function pressSecondary(shift: boolean): void {
		heldButtons.set(2, performance.now() + 200);
		interact(2, false, shift);
	}
	function releaseSecondary(release = Boolean(canInteract())): void {
		heldButtons.delete(2);
		endUsingItem(release);
	}
	const shiftHeld = () => keys.has("ShiftLeft") || keys.has("ShiftRight");
	canvas.addEventListener("mousedown", (e) => {
		if (padPlaying && !locked()) {
			e.preventDefault();
			void requestPointerLock();
			return;
		}
		if (!canInteract()) return;
		e.preventDefault();
		if (e.button === 0) {
			mouseButtons.add(0);
			if (!padButtons.held(PAD.RT)) pressPrimary();
		} else if (e.button === 2) {
			mouseButtons.add(2);
			if (!padButtons.held(PAD.LT)) pressSecondary(e.shiftKey);
		} else interact(e.button, false, e.shiftKey);
	});
	window.addEventListener("mouseup", e => {
		mouseButtons.delete(e.button);
		if (e.button === 0 && !padButtons.held(PAD.RT)) releasePrimary();
		if (e.button === 2 && !padButtons.held(PAD.LT)) releaseSecondary();
	});

	const activeInventory = () => visibleInventory()?.screen ?? null;
	const padNav = startPadNavigation({
		scope: () => {
			if (chatOpen) return null;
			if (deathScreen.open) return deathScreen;
			if (!sleepOverlay.hidden) return sleepOverlay;
			return activeInventory() ?? (!picker.hidden ? picker : overlay.hidden ? null : overlay);
		},
	});
	let padNoticeTimer: ReturnType<typeof setTimeout> | undefined;
	window.addEventListener("gamepadconnected", event => {
		padConnectionNotice = event.gamepad.mapping === "standard"
			? "コントローラーを接続しました"
			: "このコントローラーの配置には対応していません";
		renderPadNotice();
		clearTimeout(padNoticeTimer);
		padNoticeTimer = setTimeout(() => {
			padConnectionNotice = "";
			renderPadNotice();
		}, 3500);
	});
	function forgetPad(): void {
		padIndex = null;
		padSnapshot = null;
		padLastUsed = false;
		padSprint = false;
		blockedPadButtons = [];
		if (padPlaying || (padButtons.held(PAD.RT) && !mouseButtons.has(0))) releasePrimary();
		if (padPlaying || (padButtons.held(PAD.LT) && !mouseButtons.has(2))) releaseSecondary(false);
		padButtons.reset();
		if (padPlaying) {
			showMenuView("menu");
			$("menu-message").textContent = "コントローラーが切断されました";
		}
	}
	window.addEventListener("gamepaddisconnected", event => {
		if (event.gamepad.index === padIndex) forgetPad();
	});
	function pollPad(now: number, dt: number): void {
		if (autopilot || !document.hasFocus()) return;
		const pads = navigator.getGamepads?.() ?? [];
		if (padIndex !== null && !pads.some(pad => pad?.index === padIndex && pad.connected)) forgetPad();
		const pad = chooseActivePad(pads, padIndex, settings.gamepad, padSnapshot?.buttons ?? []);
		if (!pad) return;
		if (pad.index !== padIndex) {
			if (padButtons.held(PAD.RT) && !mouseButtons.has(0)) releasePrimary();
			if (padButtons.held(PAD.LT) && !mouseButtons.has(2)) releaseSecondary(false);
			padIndex = pad.index;
			padSnapshot = null;
			blockedPadButtons = [];
			padButtons.reset();
			padSprint = false;
		}
		const snapshot = snapshotPad(pad, padSnapshot?.buttons ?? []);
		padSnapshot = snapshot;
		// Require a release before a held button can act on the next screen.
		blockedPadButtons = blockedPadButtons.map((blocked, index) => blocked && snapshot.buttons[index]);
		padButtons.update(snapshot.buttons.map((held, index) => held && !blockedPadButtons[index]));
		if (padHasInput(pad, settings.gamepad, snapshot.buttons)) padLastUsed = true;

		if (canInteract()) {
			padNav.step(snapshot, padButtons, now);
			if (padButtons.down(PAD.START)) {
				document.documentElement.dataset.padNav = "";
				if (locked()) document.exitPointerLock();
				showMenuView("menu");
				return;
			}
			if (padButtons.down(PAD.Y)) { openInventory(); return; }
			if (padButtons.down(PAD.UP)) { openChat(); return; }
			if (padButtons.down(PAD.A)) tapJump();
			if (padButtons.down(PAD.L3)) padSprint = true;
			const look = lookDelta(snapshot.axes[2], snapshot.axes[3], dt, settings.gamepad);
			if (look.yaw) camera.yaw = (camera.yaw + look.yaw) % 360;
			if (look.pitch) camera.pitch = Math.max(-90, Math.min(90, camera.pitch + look.pitch));
			if (padButtons.down(PAD.LB) || padButtons.down(PAD.LEFT)) cycleSlot(-1);
			if (padButtons.down(PAD.RB) || padButtons.down(PAD.RIGHT)) cycleSlot(1);
			if (padButtons.down(PAD.DOWN)) transport.send(core.encodeDropItem(forward(camera.yaw, camera.pitch)));
			if (padButtons.down(PAD.X)) interact(1);
			if (padButtons.down(PAD.BACK)) toggleCamera();
			if (padButtons.down(PAD.RT) && !mouseButtons.has(0)) pressPrimary();
			if (padButtons.down(PAD.LT) && !mouseButtons.has(2)) pressSecondary(shiftHeld() || padButtons.held(PAD.B));
			if (padButtons.up(PAD.RT) && !mouseButtons.has(0)) releasePrimary();
			if (padButtons.up(PAD.LT) && !mouseButtons.has(2)) releaseSecondary();
			return;
		}

		const back = padButtons.down(PAD.B);
		const start = padButtons.down(PAD.START);
		const inventory = activeInventory();
		if (chatOpen) {
			if (back) closeChat(true);
			return;
		}
		if (!deathScreen.open && !sleepOverlay.hidden && back) {
			document.documentElement.dataset.padNav = "";
			requestWake();
			return;
		}
		if (!deathScreen.open && sleepOverlay.hidden) {
			const shortcut = padButtons.down(PAD.Y);
			const onSlot = document.activeElement?.matches(".inventory-slot");
			if (inventory && (back || (shortcut && !onSlot))) {
				closeInventoryScreen();
				return;
			}
			if (!picker.hidden && (back || shortcut)) {
				closePicker("inventory");
				return;
			}
			const resumeMenu = menuView === "menu" && (start || back);
			const resumeStart = menuView === "start" && canResumeFromOverlay() && (start || padButtons.down(PAD.A));
			if (!overlay.hidden && (resumeMenu || resumeStart)) {
				document.documentElement.dataset.padNav = "";
				void requestPointerLock();
				return;
			}
		}
		padNav.step(snapshot, padButtons, now);
	}

	let closedOnHide = false;
	const runPageCacheAction = (action: PageCacheAction): void => {
		switch (action) {
			case "flush":
				transport.flush();
				return;
			case "close":
				heldMap.reset();
				transport.close();
				closedOnHide = true;
				return;
			case "reload":
				location.reload();
				return;
			case "resume":
				transport.resume?.();
				return;
		}
	};
	let pageHidden = false;
	window.addEventListener("pagehide", (event) => {
		pageHidden = true;
		if (!event.persisted) heldMap.reset();
		audio.setVisible(false);
		worldAudio.resetCave();
		const persistence = transport instanceof LocalTransport ? transport.persistence : undefined;
		for (const action of pageCacheActions("pagehide", event.persisted, transport.kind, { persistence })) runPageCacheAction(action);
	});
	window.addEventListener("pageshow", (event) => {
		pageHidden = false;
		audio.setVisible(!document.hidden);
		for (const action of pageCacheActions("pageshow", event.persisted, transport.kind, { closedOnHide })) runPageCacheAction(action);
	});
	document.addEventListener("visibilitychange", () => {
		audio.setVisible(!pageHidden && !document.hidden);
		if (document.visibilityState === "hidden") {
			worldAudio.resetCave();
			transport.flush();
		}
	});

	// ---- simulation of the camera ---------------------------------------
	const spawnForAutopilot = () => core.spawn;
	function move(dt: number, timeMs: number): void {
		if (core.dead || (core.sleeping && connection === "open")) return;
		if (autopilot) {
			const [sx, sy, sz] = spawnForAutopilot();
			if (joined && autopilotStartedAt === null && core.chunkCount >= (2 * core.viewDistance + 1) ** 2 && core.dirtyCount === 0) {
				autopilotStartedAt = timeMs;
			}
			const angle = autopilotStartedAt === null ? 0 : (timeMs - autopilotStartedAt) / 9000;
			camera.x = sx + Math.cos(angle) * 28;
			camera.z = sz + Math.sin(angle) * 28;
			camera.y = sy + 22;
			// Look back at the spawn point.
			camera.yaw = (Math.atan2(camera.x - sx, sz - camera.z) * 180) / Math.PI;
			camera.pitch = 28;
			return;
		}
		// Keep ticking physics while a screen is open, with movement input disabled.
		const acceptsInput = overlay.hidden && canInteract();
		const movementKey = (key: string) => acceptsInput && pressed(key);
		const pad = acceptsInput && document.hasFocus() ? padSnapshot : null;
		const stick = pad ? stickToMove(pad.axes[0], pad.axes[1], settings.gamepad.deadzone) : { forward: 0, strafe: 0 };
		const keyboardForward = Number(movementKey(settings.keys.forward)) - Number(movementKey(settings.keys.backward));
		const keyboardStrafe = Number(movementKey(settings.keys.right)) - Number(movementKey(settings.keys.left));
		const fwd = Math.max(-1, Math.min(1, keyboardForward + stick.forward));
		const strafe = Math.max(-1, Math.min(1, keyboardStrafe + stick.strafe));
		if (!fwd && !strafe) padSprint = false;
		const padJump = pad !== null && padButtons.held(PAD.A);
		const padSneak = pad !== null && padButtons.held(PAD.B);
		movementTime = advancePlayerFrame(movementTime + dt, () => {
			previousPosition = [...position];
			if (acceptsInput && pendingFlightToggle) core.toggleFlight();
			pendingFlightToggle = false;
			const sprint = acceptsInput && (core.gameMode !== "survival" || core.food > 6)
				&& ((pad !== null && padSprint) || sprinting || movementKey(sprintKey(settings, keyboardLocked && document.fullscreenElement === document.documentElement)));
			const jump = (acceptsInput && pendingJump) || movementKey(settings.keys.up) || padJump;
			const state = core.tickPlayer(fwd, strafe, camera.yaw, jump, sprint, movementKey(settings.keys.down) || padSneak);
			if (connection === "open") worldAudio.move(position, state, jump, performance.now());
			worldAudio.walk(position, state, connection === "open" && Boolean(fwd || strafe || jump));
			pendingJump = false;
			position = state.position;
			movementTick++;
		}, sendPosition);
		const alpha = movementTime / PLAYER_TICK_SECONDS;
		camera.x = previousPosition[0] + (position[0] - previousPosition[0]) * alpha;
		camera.y = previousPosition[1] + (position[1] - previousPosition[1]) * alpha + EYE_HEIGHT;
		camera.z = previousPosition[2] + (position[2] - previousPosition[2]) * alpha;
	}

	// ---- HUD ---------------------------------------------------------------
	const vitals = $("vitals");
	const healthMeter = $("health");
	const armorMeter = $("armor");
	const airMeter = $("air");
	const foodMeter = $("food");
	const damageFlash = $("damage-flash");
	const respawn = $<HTMLButtonElement>("respawn");
	const hearts = heartStates(core.health).map(() => document.createElement("span"));
	for (const heart of hearts) heart.className = "heart";
	healthMeter.append(...hearts);
	const armorIcons = armorStates(0).map(() => document.createElement("span"));
	armorMeter.append(...armorIcons);
	const foodIcons = foodStates(core.food).map(() => document.createElement("span"));
	for (const icon of foodIcons) icon.className = "food";
	foodMeter.append(...foodIcons);
	const bubbles = Array.from({ length: bubbleCount(MAX_AIR) }, () => document.createElement("span"));
	for (const bubble of bubbles) bubble.className = "bubble";
	airMeter.append(...bubbles);
	let previousHealth: number | null = null, previousFood: number | null = null;
	let previousBubbleCount: number | null = null;
	const bubblePopTimers = new Map<number, number>();
	type MeterState = ReturnType<typeof heartStates>[number];
	let hudArt = new Map<string, string>();

	function meterImage(meter: "heart" | "hunger" | "armor", state: MeterState, blink = false): string {
		if (meter === "armor") return hudArt.get("armor_" + state) ?? "";
		const base = hudArt.get(meter + (blink ? "_blink" : "_background"));
		if ((blink && !base) || state === "empty") return base ?? "";
		const fill = hudArt.get(state === "full" && meter === "heart" ? "heart" : meter + "_" + state);
		return fill ? (base ? fill + ", " + base : fill) : "";
	}

	function setHudImage(icon: HTMLElement, image: string): void {
		icon.toggleAttribute("data-pack-icon", Boolean(image));
		icon.style.backgroundImage = image;
	}

	function applyHudPack(next: TexturePack): void {
		hudArt = new Map();
		const canvas = document.createElement("canvas");
		const ctx = canvas.getContext("2d")!;
		const drawArt = (path: string, x = 0) => {
			const [width, height] = packArtDimensions.get(path)!;
			ctx.putImageData(new ImageData(new Uint8ClampedArray(next.art.get(path)!), width, height), x, 0);
		};
		const dataUrl = () => `url("${canvas.toDataURL()}")`;
		const imageUrl = (path: string, size = packArtDimensions.get(path)!) => {
			if (!next.art.has(path)) return "";
			[canvas.width, canvas.height] = size;
			drawArt(path);
			return dataUrl();
		};
		const root = document.documentElement;
		const applyFeature = (feature: string, images: Record<string, string>) => {
			const enabled = Object.values(images).every(Boolean);
			root.toggleAttribute("data-pack-" + feature, enabled);
			for (const [name, image] of Object.entries(images)) {
				const property = "--pack-" + name;
				if (enabled) root.style.setProperty(property, image);
				else root.style.removeProperty(property);
			}
		};

		for (const path of next.art.keys()) {
			if (!path.startsWith("ui/") || path === "ui/bubble_pop") continue;
			const emptyArmorSlot = emptyArmorSlotImages.includes(path.slice(3));
			if (packArtDimensions.get(path)?.[0] !== 9 && !emptyArmorSlot) continue;
			hudArt.set(path.slice(3), imageUrl(path));
		}
		heldMap.setArt(imageUrl("map/map_background"), imageUrl("map/map_icons"));
		applyFeature("crosshair", { crosshair: imageUrl("gui/icons", [16, 16]) });
		const hotbarParts = ["ui/hotbar_start_cap", ...hotbarSlotPaths, "ui/hotbar_end_cap"];
		let strip = "";
		if (hotbarParts.every(path => next.art.has(path)) && next.art.has("ui/selected_hotbar_slot")) {
			const widths = hotbarParts.map(path => packArtDimensions.get(path)![0]);
			canvas.width = widths.reduce((total, width) => total + width, 0);
			canvas.height = 22;
			let x = 0;
			hotbarParts.forEach((path, index) => {
				drawArt(path, x);
				x += widths[index];
			});
			strip = dataUrl();
		}
		applyFeature("hotbar", { hotbar: strip, "hotbar-selection": imageUrl("ui/selected_hotbar_slot") });
		applyFeature("bubble-pop", { "bubble-pop": imageUrl("ui/bubble_pop") });
		applyFeature("screen", {
			"screen-panel": imageUrl("ui/dialog_background_opaque"),
			"screen-slot": imageUrl("ui/item_cell"),
		});
		applyFeature("craft-arrow", { "craft-arrow": imageUrl("ui/arrow_large") });
		applyFeature("furnace", {
			"flame-empty": imageUrl("ui/flame_empty_image"), "flame-full": imageUrl("ui/flame_full_image"),
			"arrow-inactive": imageUrl("ui/arrow_inactive"), "arrow-active": imageUrl("ui/arrow_active"),
		});
		for (const [meter, icons] of [["heart", hearts], ["hunger", foodIcons], ["armor", armorIcons]] as const) {
			for (const icon of icons) {
				icon.getAnimations().forEach(animation => animation.cancel());
				setHudImage(icon, meterImage(meter, (icon.dataset.state ?? "empty") as MeterState));
			}
		}
		bubblePopTimers.forEach(timer => window.clearTimeout(timer));
		bubblePopTimers.clear();
		const count = bubbleCount(core.air);
		bubbles.forEach((bubble, i) => {
			setHudImage(bubble, hudArt.get("bubble") ?? "");
			bubble.hidden = i >= count;
		});
	}
	applyHudPack(pack);

	function syncMeter(meter: "heart" | "hunger" | "armor", icons: HTMLElement[], states: MeterState[], decreased = false): void {
		states.forEach((state, i) => {
			const icon = icons[i];
			if (icon.dataset.state === state) return;
			icon.dataset.state = state;
			icon.getAnimations().forEach(animation => animation.cancel());
			const image = meterImage(meter, state);
			setHudImage(icon, image);
			const blink = decreased && meterImage(meter, state, true);
			if (image && blink) {
				icon.animate([blink, image, blink, image].map(backgroundImage => ({
					backgroundImage, easing: "steps(1, end)",
				})), 300);
			}
		});
	}

	respawn.addEventListener("click", () => {
		if (!core.dead || connection !== "open") return;
		respawn.disabled = true;
		transport.send(core.encodeRespawn());
	});
	deathScreen.addEventListener("cancel", event => event.preventDefault());

	function syncArmor(): void {
		const defense = core.armor.reduce((sum, stack) =>
			sum + (items.find(item => item.id === stack?.item)?.armor?.defense ?? 0), 0);
		armorMeter.hidden = defense === 0 || core.gameMode !== "survival";
		armorMeter.setAttribute("aria-valuenow", String(defense));
		syncMeter("armor", armorIcons, armorStates(defense));
	}

	function syncVitals(): void {
		const { health, air, food, dead, deathCause, gameMode } = core;
		if (dead || (usingItem?.kind === "food" && (food === MAX_FOOD || gameMode !== "survival"))) endUsingItem();
		vitals.hidden = gameMode !== "survival";
		syncArmor();
		if (!vitals.hidden) {
			healthMeter.setAttribute("aria-valuenow", String(health));
			syncMeter("heart", hearts, heartStates(health), previousHealth !== null && health < previousHealth);
			foodMeter.setAttribute("aria-valuenow", String(food));
			syncMeter("hunger", foodIcons, foodStates(food), previousFood !== null && food < previousFood);
			airMeter.setAttribute("aria-valuenow", String(air));
			airMeter.hidden = air === MAX_AIR;
			const count = bubbleCount(air);
			if (shouldPlayBubblePop(previousBubbleCount, count, dead)) audio.play({ kind: "bubblePop" });
			const canPop = document.documentElement.hasAttribute("data-pack-bubble-pop");
			bubbles.forEach((bubble, i) => {
				if (i < count) {
					if (bubblePopTimers.has(i)) {
						window.clearTimeout(bubblePopTimers.get(i));
						bubblePopTimers.delete(i);
						setHudImage(bubble, hudArt.get("bubble") ?? "");
					}
					bubble.hidden = false;
				} else if (canPop && previousBubbleCount !== null && i < previousBubbleCount) {
					setHudImage(bubble, "var(--pack-bubble-pop)");
					bubble.hidden = false;
					bubblePopTimers.set(i, window.setTimeout(() => {
						bubble.hidden = true;
						setHudImage(bubble, hudArt.get("bubble") ?? "");
						bubblePopTimers.delete(i);
					}, 200));
				} else if (!bubblePopTimers.has(i)) {
					bubble.hidden = true;
				}
			});
			previousBubbleCount = count;
			if (previousHealth !== null && health < previousHealth) {
				damageFlash.getAnimations().forEach(animation => animation.cancel());
				damageFlash.hidden = false;
				damageFlash.animate([{ opacity: 1 }, { opacity: 0 }], 300).onfinish = () => { damageFlash.hidden = true; };
			}
		} else previousBubbleCount = null;
		previousHealth = health;
		previousFood = food;

		if (failed) return;
		if (dead && !deathScreen.open) {
			closeChat(false);
			padPlaying = false;
			clearInput();
			hideInventoryScreens();
			picker.hidden = true;
			overlay.hidden = true;
			if (locked()) document.exitPointerLock();
			$("death-cause").textContent = deathCauses[deathCause];
			respawn.disabled = false;
			deathScreen.showModal();
		} else if (!dead && deathScreen.open) {
			deathScreen.close();
			showMenuView("menu");
			if (!autopilot) void requestPointerLock();
		}
	}

	const FACING = ["south (+Z)", "west (-X)", "north (-Z)", "east (+X)"];
	function measuredTps(): number {
		if (serverStats) return serverStats.tps;
		if (timeSamples.length < 2) return 0;
		const [t0, g0] = timeSamples[0];
		const [t1, g1] = timeSamples[timeSamples.length - 1];
		return ((g1 - g0) / (t1 - t0)) * 1000;
	}
	function setHudVisible(v: boolean): void {
		hudVisible = v;
		hud.hidden = !v;
		if (v) updateHud();
	}
	function updateHud(): void {
		if (!hudVisible) return;
		const mspt = serverStats && serverStats.msptMean !== null
			? `${serverStats.msptMean.toFixed(2)} (max ${serverStats.msptMax?.toFixed(2) ?? "n/a"})`
			: "n/a";
		const yaw = ((camera.yaw % 360) + 360) % 360;
		const day = core.dayTime;
		// Day time 0 is 06:00, 24000 ticks per day.
		const minutes = Math.floor((((day % 24000) + 6000) % 24000) * 0.06);
		const clock = `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`;
		const lines = [
			`cf-minecraft  [${renderer.adapterInfo}]`,
			`${fps.toFixed(0)} fps`,
			`XYZ: ${camera.x.toFixed(2)} / ${(camera.y - EYE_HEIGHT).toFixed(2)} / ${camera.z.toFixed(2)}   Chunk: ${Math.floor(camera.x) >> 4} ${Math.floor(camera.z) >> 4}`,
			`Facing: ${FACING[Math.round(yaw / 90) % 4]}  (${yaw.toFixed(1)} / ${camera.pitch.toFixed(1)})`,
			`Camera: ${viewMode}`,
			`Sections: ${frame.drawn}/${core.chunkCount * 24} drawn  visible ${core.visibleSections}  ${frame.quads} quads  mesh queue ${core.dirtyCount} pending + ${meshPool.inFlight} in flight + ${meshPool.pendingResults} awaiting upload  chunks ${core.chunkCount}`,
			`Server: ${transport.kind} "${worldName}"${connection === "reconnecting" ? "  reconnecting" : ""}  TPS ${measuredTps().toFixed(2)}` +
				(serverStats
					? `  MSPT ${mspt}  loaded ${serverStats.loadedChunks}  save ${serverStats.persistence}  wasm ${(serverStats.memoryBytes / 1048576).toFixed(0)} MiB`
					: ""),
			`Dig: ${dig.active ? `${dig.active.x},${dig.active.y},${dig.active.z} stage ${dig.active.stage}` : "-"}`,
			`Biome: ${serverStats?.biome ?? "?"}  Game mode: ${core.gameMode}  Entities: ${core.entities.length}`,
			`Weather: ${core.raining ? "rain" : "clear"}  (ここの降水: ${cameraPrecipitation})`,
			`Seed: ${core.seed}  Generator: ${generatorName()}  Day ${Math.floor(day / 24000)} ${clock}  (tick ${core.gameTime})`,
			target ? `Target: ${target.x} ${target.y} ${target.z}  ${registry[core.getBlock(target.x, target.y, target.z)]?.stateName ?? "?"}` : "Target: -",
		];
		if (scenarioLine) lines.push(scenarioLine);
		hud.textContent = lines.join("\n");
	}

	// ---- frame loop --------------------------------------------------------
	let last = performance.now();
	let hudAt = 0;
	let frames = 0;
	let fpsAt = last;
	function tick(now: number): void {
		if (renderer.lost) {
			closeChat(false);
			fail(`GPUデバイスが失われました: ${renderer.lost}`);
			return;
		}
		let fallbackMeshMs = 0;
		lightMs = 0;
		const frameDtMs = now - last;
		const dt = Math.min(0.1, frameDtMs / 1000);
		last = now;
		pollPad(now, dt);
		// Autoplay can leave resume() pending until the browser receives a user gesture.
		if (waitingForAudio && audio.state() !== "suspended") {
			waitingForAudio = false;
			renderPadNotice();
		}
		if (weatherReady) {
			const step = Math.max(0, frameDtMs) / 5000;
			rain = core.raining ? Math.min(1, rain + step) : Math.max(0, rain - step);
		}

		const held = joined ? core.inventory[selectedSlot] : null;
		const includeSources = usesFluidSourceRay(items.find(item => item.id === held?.item)?.name);
		const interactive = canInteract();
		const mining = interactive && core.gameMode === "survival" && heldButtons.has(0) && now >= miningStartsAt;
		let block: RayHit | null = null;
		let mob: number | null = null;
		let player: number | null = null;
		if (joined) move(dt, now);
		viewMode = !joined || autopilot || core.dead || core.sleeping ? "first" : cameraMode;
		cameraDistance = viewMode === "first" ? 0 : followDistance(cameraDistance,
			clearDistance(camera, cameraDirection(camera, viewMode), THIRD_PERSON_DISTANCE, boxBlocked), dt);
		view = viewCamera(camera, viewMode, cameraDistance);
		crosshair.hidden = viewMode === "front";

		if (joined) {
			removeUnloaded();
			const visible = core.updateVisibility(view.x, view.y, view.z, params.get("cull") !== "0");
			if (visible !== undefined) renderer.visibleSections = visible;
			lightMs = lightPool.step(camera.x, camera.z);
			const pop = () => core.popDirty(camera.x, camera.y, camera.z);
			if (meshPool.useFallback) {
				const start = performance.now();
				do {
					const section = pop();
					if (!section) break;
					const words = core.mesh(...section);
					renderer.setSection(...section, words, core.meshCounts());
				} while (performance.now() - start < MESH_BUDGET_MS);
				fallbackMeshMs = performance.now() - start;
			} else {
				meshPool.applyResults();
				meshPool.pump(pop, section => core.padded(...section), section => core.paddedLight(...section));
			}

			renderMobs = core.mobs.map(mob => {
				const elapsed = now - (entityReceivedAt.get(mob.id) ?? now);
				const dx = mob.position[0] - mob.previous[0], dz = mob.position[2] - mob.previous[2];
				const position = interpolateEntity(mob.previous, mob.position, elapsed);
				return {
					id: mob.id,
					kind: mob.kind,
					position,
					yaw: mob.yaw,
					moving: elapsed < 150 && dx * dx + dz * dz >= 0.01 * 0.01,
					swimming: isFishKind(mob.kind) && elapsed < 150
						&& dx * dx + dz * dz + (mob.position[1] - mob.previous[1]) ** 2 >= 0.01 * 0.01
						&& waterAt([mob.position[0], mob.position[1] + fishHitboxes[mob.kind].height / 2, mob.position[2]]),
					hurt: mob.hurt !== 0 && now - (mobHurtAt.get(mob.id) ?? -Infinity) < MOB_HURT_MS,
					fuse: mob.fuse,
					burning: mob.burning,
					woolColor: mob.woolColor,
					sheared: mob.sheared,
					profession: mob.profession,
					villagerBiome: mob.villagerBiome,
					baby: mob.baby,
					light: core.entityLight(position),
				};
			});
			renderPlayers = core.players.map(({ id, name, previous, position, yaw, pitch, skin }) => {
				const elapsed = now - (playerReceivedAt.get(id) ?? now);
				const dx = position[0] - previous[0], dz = position[2] - previous[2];
				const interpolated = interpolateEntity(previous, position, elapsed);
				return {
					id, name, yaw, pitch, skin,
					armor: core.playerArmor(id).map(item => armorSkins.get(item)),
					position: interpolated,
					moving: elapsed < 150 && dx * dx + dz * dz >= PLAYER_MOVING_DISTANCE_SQUARED,
					light: core.entityLight(interpolated),
				};
			});
			block = aimedBlock();
			mob = aimedMobId(block);
			player = core.gameMode === "survival" ? aimedPlayerId(block) : null;
			target = player !== null || mob !== null ? null : includeSources && !mining ? aimedBlock(true) : block;
		}

		const mapNumber = held?.item === FILLED_MAP_ITEM ? held.damage : null;
		heldMap.update(mapNumber,
			mapNumber !== null && connection === "open" && overlay.hidden && !failed && picker.hidden && !visibleInventory()
				&& !core.dead && !core.sleeping && !chatOpen, camera, renderPlayers);

		// Include worker replies/uploads between frames as well as this frame's dispatch.
		mainThreadMeshMs = fallbackMeshMs + meshPool.takeMainThreadMs();
		if (usingItem?.kind === "food") eatProgress.value = Math.min(eatProgress.max, now - usingItem.startedAt);
		if (core.gameMode === "survival" && !core.dead) {
			const hit = player === null && mob === null ? block : null;
			const blockState = hit ? core.getBlock(hit.x, hit.y, hit.z) : 0;
			const selection = digSelection(selectedSlot, held);
			const ticks = core.miningTicks(blockState, held?.item ?? 0);
			const digTarget = hit && ticks != null ? { x: hit.x, y: hit.y, z: hit.z, state: blockState, ticks, selection } : null;
			const a = dig.active;
			const next = advanceDig(dig, mining, digTarget,
				a ? core.getBlock(a.x, a.y, a.z) : null, now);
			dig = next.state;
			if (connection === "open") for (const command of next.commands) {
				if (command.type === "abort") transport.send(core.encodeDigAbort());
				else { const t = command.target; sendPosition(); transport.send(core.encodeDigStart(t.x,t.y,t.z)); }
			}
		}
		const eye: Vec3 = [camera.x, camera.y, camera.z];
		const particleAmbient = joined && connection === "open" && !core.dead && !pageHidden && !document.hidden;
		if (worldAudio.dig(mining ? dig.active : null, now) && dig.active && block) {
			const face = miningFace(block, eye, forward(camera.yaw, camera.pitch));
			emitParticles({ kind: "miningFragment", state: dig.active.state, ...face }, now);
		}
		const lavaPop = worldAudio.ambient(now, position, eye, renderMobs, particleAmbient, Math.random,
			Boolean(particleSource.frameCount("lavaSpark") || particleSource.frameCount("smoke")));
		if (lavaPop) {
			emitParticles({ kind: "lavaSpark", position: lavaPop }, now);
			emitParticles({ kind: "lavaSmoke", position: lavaPop }, now);
		}
		if (interactive) {
			for (const [button, next] of heldButtons) {
				if (now < next) continue;
				if (button === 0) interactLeft(block, mob, player);
				else interact(button, true, shiftHeld() || (padButtons.held(PAD.LT) && padButtons.held(PAD.B)));
				heldButtons.set(button, now + (button === 0 ? LEFT_REPEAT_MS : 200));
			}
		}
		tintMap.setWorld(seedReady ? core.seed : null, generator);
		tintMap.update(Math.floor(camera.x / 16), Math.floor(camera.z / 16), viewDistance + 1, tintBudgetMs(frameDtMs));
		renderer.writeTints(tintMap.takeUploads());
		const nextIconTint = joined ? tintMap.tint(position[0], position[2]) : null;
		if (iconTintChanged(iconTint, nextIconTint)) {
			iconTint = nextIconTint;
			biomeIcons.clear();
			paintHotbar(core.inventory);
			if (visibleInventory()) paintInventoryScreen();
		}
		const renderArrows = core.arrows.map(arrow => ({
			position: interpolateEntity(arrow.previous, arrow.position, now - (entityReceivedAt.get(arrow.id) ?? now)),
			velocity: arrow.velocity,
			texture: arrowTexture,
			light: core.entityLight(arrow.position),
		}));
		const renderEggs = core.eggs.map(egg => ({
			position: interpolateEntity(egg.previous, egg.position, now - (entityReceivedAt.get(egg.id) ?? now)),
			texture: eggTexture,
			flat: true,
			centered: true,
			light: core.entityLight(egg.position),
		}));
		const renderItems = core.entities.map(entity => {
			const item = items.find(item => item.id === entity.item);
			const dropPosition = interpolateEntity(entity.previous, entity.position, now - (entityReceivedAt.get(entity.id) ?? now));
			const blockFaces = dropFaces.get(entity.item);
			return {
				position: dropPosition,
				texture: dropLayers.get(entity.item) ?? 0,
				blockFaces,
				cellTint: blockFaces ? tintMap.tint(dropPosition[0], dropPosition[2]) : null,
				flat: item?.texture != null || item?.block == null,
				light: core.entityLight(entity.position),
			};
		});
		const renderDigs = [...remoteDigs.values(), ...(dig.active ? [dig.active] : [])].flatMap(d => {
			const bounds = core.selectionBounds(d.x, d.y, d.z);
			return bounds ? [{ ...d, bounds }] : [];
		});
		const draw = bowDraw(now);
		const bobbers = core.bobbers;
		const cast = held?.item === rodItemId && bobbers.some(bobber => bobber.own);
		const texture = cast ? castRodTexture : draw > 0 && held?.item === bowItemId ? bowTexture(draw) : undefined;
		updateHotbarAnimation(texture);
		const renderFishing = bobbers.map(bobber => {
			const owner = bobber.own ? undefined : renderPlayers.find(player => player.id === bobber.owner);
			const tip = bobber.own ? fishingRodTip(eye, camera.yaw, camera.pitch, true)
				: owner && fishingRodTip(owner.position, owner.yaw, owner.pitch, false);
			return {
				position: interpolateEntity(bobber.previous, bobber.position, now - (entityReceivedAt.get(bobber.id) ?? now)),
				tip, texture: hookLayer, biting: bobber.biting, light: core.entityLight(bobber.position),
			};
		});
		const fov = settings.fov * (1 - 0.1 * draw / BOW_MAX_DRAW);
		const dayTime = core.dayTime + partialDayTicks(now, timeReceivedAt, joined && connection === "open");
		if (joined) audio.updateMusic(dayTime);
		pendingTintCells.clear();
		const cameraX = Math.floor(camera.x), cameraZ = Math.floor(camera.z);
		cameraPrecipitation = precipitationAt(cameraX, cameraZ);
		const rainHeight = rain > 0 && cameraPrecipitation === "rain" ? core.rainHeight(cameraX, cameraZ) : null;
		audio.updateRain(rainHeight === null ? 0 : rain * (camera.y >= rainHeight ? 1 : 0.35));
		if (particleAmbient && rainHeight !== null && camera.y >= rainHeight && particleSource.frameCount("rainSplash")) {
			const budget = Math.min(MAX_PARTICLES, rainRemainder + 40 * rain * frameDtMs / 1000);
			const count = Math.floor(budget);
			rainRemainder = budget - count;
			for (const event of rainSplashes(eye, count, Math.random, (x, z) => {
				const height = precipitationAt(x, z) === "rain" ? core.rainHeight(x, z) : null;
				return height === MIN_Y ? null : height;
			})) emitParticles(event, now);
		} else rainRemainder = 0;

		if (particleAmbient && (particleSource.frameCount("flame") || particleSource.frameCount("smoke"))) {
			if (now >= nextTorchScan) {
				torches = torchCells(eye, stateAt);
				nextTorchScan = now + 1000;
			}
			for (const event of torchParticles(torches, eye, now - frameDtMs, now)) emitParticles(event, now);
		}

		if (particleAmbient && particleSource.frameCount("bubble") && submerged(eye, stateAt)) {
			if (now >= nextBubble) {
				const [dx, dy, dz] = forward(camera.yaw, camera.pitch);
				const front: Vec3 = [eye[0] + 0.3 * dx, eye[1] + 0.3 * dy, eye[2] + 0.3 * dz];
				emitParticles({ kind: "bubble", position: submerged(front, stateAt) ? front : eye }, now);
				nextBubble = now + 400;
			}
		} else nextBubble = 0;
		for (let event = core.takeVillagerHearts(); event; event = core.takeVillagerHearts()) {
			emitParticles({ kind: "heart", position: event.position }, now);
			// MobHearts covers villagers and sheep. A sheep answers with its own voice.
			const sheep = core.mobs.find(mob => mob.id === event.id)?.kind === 3;
			audio.play(sheep ? { kind: "mobAmbient", mob: 3 } : { kind: "villagerYes" }, event.position);
		}
		particles = updateParticles(particles, now, waterAt);
		let playersToDraw = renderPlayers;
		if (viewMode !== "first" && cameraDistance >= HIDE_SELF_DISTANCE) {
			const feet: Vec3 = [camera.x, camera.y - EYE_HEIGHT, camera.z];
			const dx = position[0] - previousPosition[0], dz = position[2] - previousPosition[2];
			playersToDraw = [...renderPlayers, {
				id: SELF_PLAYER_ID, self: true, name: "",
				position: feet, yaw: camera.yaw, pitch: camera.pitch,
				moving: dx * dx + dz * dz >= PLAYER_MOVING_DISTANCE_SQUARED,
				light: core.entityLight(feet),
				skin: selfSkin,
				// Both local inventory and PlayerArmor use head, chest, legs, feet.
				armor: core.armor.map(slot => slot ? armorSkins.get(slot.item) : undefined),
			}];
		}
		renderer.brightness = settings.brightness;
		frame = renderer.render(
			view, viewDistance, target, fov, dayTime,
			[...renderArrows, ...renderEggs, ...renderItems], now, renderDigs, renderMobs, particles, playersToDraw,
			{ strength: rain, kindAt: precipitationAt, rainHeight: (x, z) => core.rainHeight(x, z), eye }, renderFishing,
		);
		renderedExplosionParticles = particles.filter(particle => now >= particle.startedAt &&
			(particle.kind === "explosionFlash" || particle.kind === "explosionSmoke")).length;
		window.__mc.frames++;

		frames++;
		if (now - fpsAt >= 500) {
			fps = (frames * 1000) / (now - fpsAt);
			frames = 0;
			fpsAt = now;
		}
		if (now - hudAt >= 250) {
			hudAt = now;
			updateHud();
		}
		requestAnimationFrame(tick);
	}

	window.__mc = {
		ready: true,
		error: null,
		frames: 0,
		tint: (x, z) => tintMap.tint(x, z),
		stats: () => {
			const { precipitation: precipitationDrops, ...frameStats } = frame;
			return {
				audio: audio.stats(),
				chat: { open: chatOpen, lines: chatHistory.map(({ line }) => ({ ...line })) },
				gameMode: core.gameMode,
				health: core.health,
				food: core.food,
				dead: core.dead,
				sleeping: core.sleeping,
				screen: core.screen,
				entities: core.entities,
				mobs: core.mobs,
				aimedMob: aimedMobId(aimedBlock()),
				aimedPlayer: aimedPlayerId(aimedBlock()),
				players: core.players.map(({ id, name, position }) => ({ id, name, position })),
				bowDraw: bowDraw(performance.now()),
				eggs: core.eggs,
				bobbers: core.bobbers,
				arrows: core.arrows.map(({ id, position, velocity }) => ({ id, position, velocity })),
				dig: dig.active,
				inventory: core.inventory,
				selectedSlot: core.selectedSlot,
				joined,
				joinedGameTime,
				autopilotStarted: autopilotStartedAt !== null,
				closed,
				connection,
				reconnects,
				positionsCorrected,
				knockbacksReceived,
				lastKnockback,
				explosionsReceived,
				lastExplosion,
				lastExplosionCenter: lastExplosion?.center ?? null,
				explosionParticles: renderedExplosionParticles,
				particlesSpawned: { ...particlesSpawned },
				fps,
				playerTicks: movementTick,
				...frameStats,
				precipitationDrops,
				weather: { raining: core.raining, strength: rain, precipitation: cameraPrecipitation },
				sections: core.chunkCount * 24,
				visibleSections: core.visibleSections,
				hiddenDirty: core.hiddenDirty,
				meshQueue: core.dirtyCount + meshPool.visiblePending(renderer.visibleSections),
				lightQueue: lightPool.queue,
				lightFallback: lightPool.useFallback,
				lightMs,
				meshPendingResults: meshPool.pendingResults,
				meshPending: core.dirtyCount,
				meshInFlight: meshPool.inFlight,
				meshWorkers: meshPool.workerCount,
				mainThreadMeshMs,
				chunks: core.chunkCount,
				gameTime: core.gameTime,
				dayTime: core.dayTime,
				tps: measuredTps(),
				server: serverStats,
				adapter: renderer.adapterInfo,
				camera: { ...camera },
				cameraMode: viewMode,
				view: { ...view },
				spawn: core.spawn,
				generator,
				generatorName: generatorName(),
				seed: core.seed.toString(),
			};
		},
		sendRawPosition: (x, y, z) => transport.send(core.encodePos(x, y, z, camera.yaw, camera.pitch)),
		setCamera: (x, y, z, yaw, pitch) => {
			transport.send(core.encodeTeleport(x, y - EYE_HEIGHT, z));
			Object.assign(camera, { x, y, z, yaw, pitch });
			resetPlayer();
		},
		toggleCamera,
		setDayTime: tick => {
			if (!import.meta.env.DEV || connection !== "open" || !(transport instanceof LocalTransport)
				|| !Number.isInteger(tick) || tick < 0 || tick >= 24000) return false;
			transport.setDayTime(tick);
			return true;
		},
		setBlock,
		getBlock: (x, y, z) => core.getBlock(x, y, z),
		stateName: id => registry[id]?.stateName ?? "?",
		stateId: name => registry.findIndex(info => info.stateName === name || info.name === name),
		playerPosition: () => core.playerPosition,
		raycast: (origin, direction, max) => core.raycast(origin, direction, max),
		toggleFlight: () => core.toggleFlight(),
		runScenario,
		flush: () => transport.flush(),
		exportWorld,
		importWorld,
	};
	requestAnimationFrame(tick);
}

window.__mc = {
	ready: false,
	error: null,
	frames: 0,
	stats: () => ({}),
	tint: () => null,
	sendRawPosition: () => {},
	setCamera: () => {},
	toggleCamera: () => {},
	setDayTime: () => false,
	setBlock: () => false,
	getBlock: () => -1,
	stateName: () => "?",
	stateId: () => -1,
	playerPosition: () => [],
	raycast: () => null,
	toggleFlight: () => false,
	runScenario,
	flush: () => {},
	exportWorld: async () => { throw new Error("初期化中です"); },
	importWorld: async () => { throw new Error("初期化中です"); },
};

main().catch((err) => {
	window.__mc.error = String(err);
	fail(err instanceof Error ? err.message : String(err));
});
