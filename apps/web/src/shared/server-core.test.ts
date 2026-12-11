import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { ClientCore, S2C } from "../client/client-core.ts";
import { ChunkGenCore, Generator, parseGenerator, parseWeather, ServerCore } from "./server-core.ts";

const module = new WebAssembly.Module(readFileSync(new URL("../wasm/server.wasm", import.meta.url)));
const clientModule = new WebAssembly.Module(readFileSync(new URL("../wasm/client.wasm", import.meta.url)));

test("new local worlds default to Terrain2+Flora and explicit generator names keep their IDs", () => {
	assert.deepEqual(Generator, { Flat: 0, DebugHills: 1, Terrain: 2, Terrain2: 3, Terrain2Villages: 4, Terrain2VillagesV2: 5, Terrain2Wild: 6, Terrain2Flora: 7 });
	for (const [query, expected] of [
		["", 7], ["gen=unknown", 7], ["gen=flora", 7], ["gen=7", 7], ["gen=terrain2", 3], ["gen=villages", 4], ["gen=villages2", 5], ["gen=wild", 6], ["gen=terrain", 2], ["gen=flat", 0], ["gen=hills", 1],
	]) {
		assert.equal(parseGenerator(new URLSearchParams(query).get("gen")), expected, query);
	}
});

test("parseWeather accepts only decimal strings with valid remaining ticks", () => {
	for (const value of ["2", "3", "24001", "0000000000000024001", "40000000", "40000001"]) {
		assert.equal(parseWeather(value), BigInt(value), value);
	}
	for (const value of [undefined, null, 24001, 24001n, "", "rain", "-1", "0", "1", "40000002", "9999999999999999999", "00000000000000000002"]) {
		assert.equal(parseWeather(value), null, String(value));
	}
});

test("weather data round trips through the WASM core and rejects out-of-range values", () => {
	const server = ServerCore.fromModule(module);
	server.start(2026n, Generator.Flat);
	assert.equal(server.setWeather(24_001n), true);
	const saved = server.weather;
	assert.equal(saved, 24_001n);

	const restored = ServerCore.fromModule(module);
	restored.start(2026n, Generator.Flat);
	assert.equal(restored.setWeather(saved), true);
	for (const value of [0n, 1n, -1n, 40_000_002n, (1n << 64n) + 2n]) {
		assert.equal(restored.setWeather(value), false);
		assert.equal(restored.weather, saved);
	}
});

test("external generation delivers the same chunks through Node WASM wrappers", () => {
	const gen = ChunkGenCore.fromModule(module);
	for (const generator of [Generator.Terrain, Generator.Terrain2, Generator.Terrain2Villages, Generator.Terrain2VillagesV2, Generator.Terrain2Wild, Generator.Terrain2Flora, Generator.Flat, Generator.DebugHills]) {
		const server = ServerCore.fromModule(module);
		const local = ServerCore.fromModule(module);
		const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
		server.start(2026n, generator);
		local.start(2026n, generator);
		server.setExternalGeneration(3);
		for (const core of [server, local]) {
			core.connect(1);
			core.packet(1, client.encodeHello(2));
		}
		server.tick();
		local.tick();
		for (const { data } of server.takeOutbox()) client.packet(data);
		assert.equal(client.chunkCount, 0);
		const requests = server.takeGenerationRequests();
		assert.equal(requests.length, 3);
		server.tick();
		assert.deepEqual(server.takeGenerationRequests(), []);
		const generated = requests.map(([cx, cz]) => gen.generate(2026n, generator, cx, cz));
		// Later calls and seed switches must not invalidate earlier returned bytes.
		gen.generate(-71n, Generator.Terrain, -2, 3);
		for (let i = 0; i < requests.length; i++) {
			const [cx, cz] = requests[i];
			assert.equal(server.deliverGenerated(cx, cz, generated[i]), true);
		}
		server.tick();
		const delivered = server.takeOutbox().filter(({ data }) => data[0] === 0x01);
		const expected = local.takeOutbox().filter(({ data }) => data[0] === 0x01);
		assert.equal(delivered.length, 3);
		assert.deepEqual(delivered, expected.slice(0, 3));
		for (const { data } of delivered) client.packet(data);
		assert.equal(client.chunkCount, 3);
		assert.equal(server.dirtyChunks, 0);
		assert.equal(server.takeDirty(), null);
		const fallback = server.takeGenerationRequests();
		assert.equal(fallback.length, 3);
		server.generateNow(...fallback[0]);
		assert.equal(server.deliverGenerated(...fallback[0], new Uint8Array()), false);
		assert.equal(server.deliverGenerated(...fallback[1], new Uint8Array([1, 2, 3])), false);
		assert.equal(server.loadedChunks, 5);
	}
});

test("inventory and game mode cross the server/client ABI and survive reconnect", () => {
	const server = ServerCore.fromModule(module);
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	const join = (inventory?: Uint8Array) => {
		server.connect(1, false, undefined, inventory);
		server.packet(1, client.encodeHello(2)); server.tick();
		const packets = server.takeOutbox();
		assert.equal(packets[0].data[0], 0);
		assert.equal(packets[1].data[0], 6);
		for (const { data } of packets) assert.notEqual(client.packet(data), -1);
	};
	server.start(2026n, Generator.Flat);
	server.setGameMode("survival"); join();
	assert.equal(client.gameMode, "survival");
	assert.equal(client.health, 20);
	assert.equal(client.air, 300);
	assert.equal(client.dead, false);
	assert.equal(client.deathCause, 0);
	client.resetPlayer(...client.spawn);
	assert.equal(client.toggleFlight(), false);
	assert.equal(client.tickPlayer(0, 0, 0, false, false, false).flying, false);
	assert.deepEqual(client.encodeRespawn(), new Uint8Array([12]));
	assert.deepEqual(client.inventory, Array(36).fill(null));
	server.packet(1, client.encodeCreativeSetSlot(0, 1, 64)); server.tick();
	for (const { data } of server.takeOutbox()) client.packet(data);
	assert.equal(client.inventory[0], null);
	server.disconnect(1);
	server.setGameMode("creative"); join(new Uint8Array([0]));
	const items = client.itemRegistry();
	assert.equal(items.find(i => i.id === client.inventory[0]!.item)?.name, "stone");
	for (const [tier, max] of [["wooden", 48], ["stone", 96], ["copper", 160], ["iron", 256]] as const) {
		for (const kind of ["pickaxe", "axe", "shovel", "hoe"]) {
			assert.equal(items.find(i => i.name === `${tier}_${kind}`)?.durability, max);
		}
	}
	assert.equal(items.find(i => i.name === "bow")?.durability, 128);
	assert.equal(items.find(i => i.name === "bucket")?.durability, null);
	const slab = items.find(i => i.name === "oak_slab")!;
	assert.equal(slab.maxStack, 64);
	assert.equal(client.blockRegistry()[slab.block!].name, "oak_slab");
	server.packet(1, client.encodeSelectSlot(8));
	server.packet(1, client.encodeCreativeSetSlot(35, slab.id, 17)); server.tick();
	assert.equal(server.takeOutbox().filter(p => p.data[0] === 6).length, 1);
	const saved = server.inventoryData(1)!;
	assert.equal(saved[0], 9);
	assert.equal(saved.length, 280);
	server.disconnect(1);
	assert.equal(server.inventoryData(1), undefined);
	join(saved);
	assert.equal(client.selectedSlot, 8);
	assert.deepEqual(client.inventory[35], { item: slab.id, count: 17, damage: 0 });
	assert.deepEqual(server.inventoryData(1), saved);
});

test("a worn tool survives the WASM player save and inventory packet", () => {
	const server = ServerCore.fromModule(module);
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	server.start(2026n, Generator.Flat);
	server.setGameMode("survival");
	const item = client.itemRegistry().find(i => i.name === "iron_pickaxe")!.id;
	const damage = 217;
	const save = new Uint8Array(259);
	const view = new DataView(save.buffer);
	save[0] = 7;
	view.setUint16(2, item);
	save[4] = 1;
	view.setUint16(5, damage);
	save.set([20, 1, 44, 0, 0, 20], 252);

	server.connect(1, false, undefined, save);
	server.packet(1, client.encodeHello(2));
	server.tick();
	for (const { data } of server.takeOutbox()) client.packet(data);
	assert.deepEqual(client.inventory[0], { item, count: 1, damage });
	const upgraded = new Uint8Array(280);
	upgraded.set(save);
	upgraded[0] = 9;
	assert.deepEqual(server.inventoryData(1), upgraded);
});

test("returnCrafting clears transient stacks before taking a multiplayer snapshot", () => {
	const server = ServerCore.fromModule(module);
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	server.start(2026n, Generator.Flat);
	server.connect(1);
	server.packet(1, client.encodeHello(2)); server.tick(); server.takeOutbox();
	for (const slot of [4, 36, 2]) server.packet(1, client.encodeClickSlot(slot, 0, false));
	server.tick(); server.takeOutbox();
	const before = server.inventoryData(1)!;
	assert.equal(new DataView(before.buffer, before.byteOffset).getUint16(182), 8);
	assert.equal(new DataView(before.buffer, before.byteOffset).getUint16(202), 5);
	server.returnCrafting(1);
	const saved = server.inventoryData(1)!;
	assert.equal(saved[0], 9);
	assert.ok(saved.slice(182, 252).every(byte => byte === 0));
	server.disconnect(1);
	server.connect(1, false, undefined, saved);
	assert.deepEqual(server.inventoryData(1), saved);
});

test("crafting table screen and grid cross the WASM ABI and return before multiplayer reconnect", () => {
	const server = ServerCore.fromModule(module);
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	server.start(2026n, Generator.Flat);
	server.connect(1);
	server.packet(1, client.encodeHello(2)); server.tick();
	const receive = () => { for (const { data } of server.takeOutbox()) assert.notEqual(client.packet(data), -1); };
	receive();
	const [px, py, pz] = client.spawn;
	const pos = [Math.floor(px) + 1, Math.floor(py), Math.floor(pz)] as const;
	const table = client.blockRegistry().find(b => b.name === "crafting_table")!;
	server.packet(1, client.encodeSetBlock(...pos, table.first));
	server.packet(1, client.encodeUseBlock(...pos)); server.tick(); receive();
	assert.equal(client.screen, 1);
	server.packet(1, client.encodeClickSlot(4, 0, false));
	server.packet(1, client.encodeClickSlot(49, 0, false)); server.tick(); receive();
	assert.deepEqual(client.table[8], { item: 8, count: 1, damage: 0 });
	assert.deepEqual(client.craftingResult, { item: 5, count: 4, damage: 0 });
	const before = server.inventoryData(1)!;
	assert.equal(before[0], 9);
	assert.equal(new DataView(before.buffer, before.byteOffset).getUint16(247), 8);
	server.returnCrafting(1);
	const saved = server.inventoryData(1)!;
	assert.ok(saved.slice(182, 252).every(byte => byte === 0));
	server.disconnect(1);
	server.connect(1, false, undefined, saved);
	server.packet(1, client.encodeHello(2)); server.tick(); receive();
	assert.equal(client.screen, 0);
	assert.deepEqual(client.table, Array(9).fill(null));
	assert.equal(client.inventory.filter(s => s?.item === 8).reduce((n, s) => n + s!.count, 0), 1);
});

test("armor equips and swaps through WASM and syncs after a remote player spawns", () => {
	const server = ServerCore.fromModule(module);
	const clients = new Map([1, 2].map(id => [id, new ClientCore(new WebAssembly.Instance(clientModule, {}))] as const));
	const wearer = clients.get(1)!;
	const viewer = clients.get(2)!;
	server.start(2026n, Generator.Flat);
	const save = new Uint8Array(259);
	save[0] = 7;
	save.set([0, 210, 1, 0, 19], 2);
	save.set([0, 214, 1, 0, 28], 7);
	save.set([20, 1, 44, 0, 0, 20], 252);
	server.connect(1, false, undefined, save);
	server.packet(1, wearer.encodeHello(2));
	const deliver = () => server.takeOutbox().map(({ client, data }) => ({ id: client, tag: clients.get(client)!.packet(data) }));
	server.tick();
	deliver();
	assert.deepEqual(wearer.armor, [null, null, null, null]);
	assert.deepEqual(wearer.itemRegistry().find(item => item.id === 210)?.armor, { slot: 0, defense: 1 });

	server.packet(1, wearer.encodeUseItem());
	server.tick();
	assert.ok(deliver().every(packet => packet.tag !== S2C.PlayerArmor));
	assert.deepEqual(wearer.armor[0], { item: 210, count: 1, damage: 19 });
	assert.equal(wearer.inventory[0], null);

	server.connect(2);
	server.packet(2, viewer.encodeHello(2));
	server.tick();
	const toViewer = deliver().filter(packet => packet.id === 2);
	const spawn = toViewer.findIndex(packet => packet.tag === S2C.PlayerSpawn);
	assert.ok(spawn >= 0);
	assert.equal(toViewer[spawn + 1].tag, S2C.PlayerArmor);
	assert.deepEqual(viewer.playerArmor(1), [210, 0, 0, 0]);

	server.packet(1, wearer.encodeSelectSlot(1));
	server.packet(1, wearer.encodeUseItem());
	server.tick();
	assert.deepEqual(deliver().filter(packet => packet.tag === S2C.PlayerArmor).map(packet => packet.id), [2]);
	assert.deepEqual(viewer.playerArmor(1), [214, 0, 0, 0]);
	assert.deepEqual(wearer.armor[0], { item: 214, count: 1, damage: 28 });
	assert.deepEqual(wearer.inventory[1], { item: 210, count: 1, damage: 19 });
	assert.deepEqual([...server.inventoryData(1)!.slice(259, 264)], [0, 214, 1, 0, 28]);
	server.tick();
	assert.ok(deliver().every(packet => packet.tag !== S2C.PlayerArmor));

	server.disconnect(1);
	deliver();
	assert.deepEqual(viewer.playerArmor(1), [0, 0, 0, 0]);
});
