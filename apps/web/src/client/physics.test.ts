import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { advancePlayerFrame, ClientCore, S2C } from "./client-core.ts";
import { Generator, ServerCore } from "../shared/server-core.ts";

const clientModule = new WebAssembly.Module(readFileSync(new URL("../wasm/client.wasm", import.meta.url)));
const serverModule = new WebAssembly.Module(readFileSync(new URL("../wasm/server.wasm", import.meta.url)));
function fixture(): ClientCore {
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	const server = ServerCore.fromModule(serverModule);
	server.start(2026n, Generator.Flat);
	server.connect(1);
	server.packet(1, client.encodeHello(2));
	for (let i = 0; i < 20; i++) {
		server.tick();
		for (const packet of server.takeOutbox()) client.packet(packet.data);
	}
	// Use the same y=0 floor as the native fixture, inside loaded chunks.
	for (let x = -2; x <= 2; x++) {
		for (let z = -2; z <= 14; z++) assert.equal(client.predictBlock(x, -1, z, 1), true);
	}
	client.resetPlayer(0.5, 0, 0.5);
	return client;
}

test("WASM mirror and native physics match the fixed tick trajectory", () => {
	const client = fixture();
	assert.equal(client.toggleFlight(), false);
	client.tickPlayer(0, 0, 0, false, false, false);
	assert.equal(client.tickPlayer(0, 0, 0, false, false, false).onGround, true);
	const csv = readFileSync(new URL("../../../../crates/physics/tests/trajectory.csv", import.meta.url), "utf8");
	for (const line of csv.trim().split("\n").filter(line => !line.startsWith("#"))) {
		const [tick, flags, ...expected] = line.split(",").map(Number);
		const state = client.tickPlayer(1, 0, 0, !!(flags & 1), !!(flags & 2), false);
		for (const [axis, value] of [...state.position, ...state.velocity].entries()) {
			assert.ok(Math.abs(value - expected[axis]) < 1e-14, `tick ${tick}, component ${axis}: ${value} != ${expected[axis]}`);
		}
		assert.equal(state.onGround, !!expected[6], `tick ${tick}`);
		assert.equal(state.flying, false);
	}
});

test("survival server accepts the WASM ladder trajectory and clears fall damage", () => {
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	const server = ServerCore.fromModule(serverModule);
	server.start(2026n, Generator.Flat);
	server.connect(1, true);
	server.packet(1, client.encodeHello(2));
	const tickServer = () => {
		server.tick();
		for (const packet of server.takeOutbox()) {
			assert.notEqual(client.packet(packet.data), S2C.PlayerCorrect);
		}
	};
	for (let i = 0; i < 20; i++) tickServer();
	const [x, y, z] = client.spawn.map(Math.floor);
	const ladder = client.blockRegistry().findIndex(b => b.stateName === "ladder[facing=north]");
	assert.ok(ladder > 0);
	for (let dy = 0; dy < 4; dy++) {
		server.packet(1, client.encodeSetBlock(x, y + dy, z + 1, 1));
		server.packet(1, client.encodeSetBlock(x, y + dy, z, ladder));
	}
	tickServer();
	for (let dy = 0; dy < 4; dy++) assert.equal(client.getBlock(x, y + dy, z), ladder);
	server.setGameMode("survival");

	const start = (feet: number) => {
		server.packet(1, client.encodeTeleport(x + 0.5, feet, z + 0.5));
		client.resetPlayer(x + 0.5, feet, z + 0.5);
		// The client joined in creative, so reset starts in flight.
		assert.equal(client.toggleFlight(), false);
		tickServer();
	};
	const move = (forward = 0, jump = false, sneak = false) => {
		const predicted = client.tickPlayer(forward, 0, 0, jump, false, sneak);
		server.packet(1, client.encodePlayerPos(0, 0));
		tickServer();
		assert.deepEqual(server.clientPosition(1), predicted.position);
		return predicted;
	};

	start(y);
	for (let i = 0; i < 10; i++) assert.equal(move(1).velocity[1], 0.20);
	for (let i = 0; i < 5; i++) assert.equal(move(0, true).velocity[1], 0.20);
	const height = client.playerPosition[1];
	for (let i = 0; i < 25; i++) assert.equal(move(1, true, true).position[1], height);
	assert.equal(move().velocity[1], -0.08);

	start(y + 12);
	for (let i = 0; i < 100 && client.playerPosition[1] > y; i++) move();
	assert.equal(client.playerPosition[1], y);
	assert.equal(client.health, 20);
});

test("flight starts stationary, collides with mirrored blocks, and refuses walking inside blocks", () => {
	const client = fixture();
	for (let i = 0; i < 10; i++) {
		const state = client.tickPlayer(0, 0, 0, false, false, false);
		assert.deepEqual(state.position, [0.5, 0, 0.5]);
		assert.equal(state.flying, true);
	}
	client.predictBlock(0, 0, 2, 1);
	client.predictBlock(0, 1, 2, 1);
	for (let i = 0; i < 40; i++) client.tickPlayer(1, 0, 0, false, false, false);
	const stopped = client.tickPlayer(1, 0, 0, false, false, false);
	assert.equal(stopped.position[2], 2 - Math.fround(0.6) / 2);
	assert.equal(stopped.velocity[2], 0);
	client.resetPlayer(0.5, 0, 2.5);
	assert.equal(client.toggleFlight(), true);
	// Escape an overlapping block in flight, then walking is safe again.
	for (let i = 0; i < 40; i++) client.tickPlayer(-1, 0, 0, false, false, false);
	assert.equal(client.toggleFlight(), false);
	// A reset (the debug setCamera path) discards old velocity and resumes flight.
	client.resetPlayer(0.5, 5, 0.5);
	assert.deepEqual(client.tickPlayer(0, 0, 0, false, false, false).position, [0.5, 5, 0.5]);
});

test("unloaded chunks block movement and prevent switching to walking", () => {
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	client.resetPlayer(0.5, 5, 0.5);
	assert.equal(client.toggleFlight(), true);
	const loaded = fixture();
	loaded.resetPlayer(47.5, 5, 0.5); // edge of the loaded view (chunk 2)
	for (let i = 0; i < 80; i++) loaded.tickPlayer(0, -1, 0, false, true, false);
	const state = loaded.tickPlayer(0, -1, 0, false, true, false);
	assert.equal(state.position[0], 48 - Math.fround(0.6) / 2);
	assert.equal(state.velocity[0], 0);
});

test("WASM and native flight share the same sine-table trajectory", () => {
	const client = fixture();
	client.resetPlayer(0.5, 5, 0.5);
	const csv = readFileSync(new URL("../../../../crates/physics/tests/flight.csv", import.meta.url), "utf8");
	for (const line of csv.trim().split("\n").filter(line => !line.startsWith("#"))) {
		const [tick, forward, strafe, yaw, flags, ...expected] = line.split(",").map(Number);
		const state = client.tickPlayer(forward, strafe, yaw, !!(flags & 1), !!(flags & 2), !!(flags & 4));
		for (const [axis, value] of [...state.position, ...state.velocity].entries()) {
			assert.ok(Math.abs(value - expected[axis]) < 1e-14, `tick ${tick}, component ${axis}: ${value} != ${expected[axis]}`);
		}
		assert.equal(state.onGround, false);
		assert.equal(state.flying, true);
	}
});


test("server correction resets WASM prediction position and velocity", () => {
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	const server = ServerCore.fromModule(serverModule);
	server.start(1n, Generator.Flat);
	server.connect(1);
	server.packet(1, client.encodeHello(2));
	for (let i = 0; i < 20; i++) {
		server.tick();
		for (const packet of server.takeOutbox()) client.packet(packet.data);
	}
	client.resetPlayer(...client.spawn);
	for (let i = 0; i < 10; i++) client.tickPlayer(1, 0, 0, true, true, false);
	server.packet(1, client.encodePos(10000, 200, 10000, 0, 0));
	server.tick();
	const corrections = server.takeOutbox().filter(p => p.data[0] === S2C.PlayerCorrect);
	assert.equal(corrections.length, 1);
	assert.equal(client.packet(corrections[0].data), S2C.PlayerCorrect);
	assert.deepEqual(client.playerPosition, client.spawn);
	const state = client.tickPlayer(0, 0, 0, false, false, false);
	assert.deepEqual(state.position, client.spawn);
	assert.deepEqual(state.velocity, [0, 0, 0]);
});


test("position reports use resolved physics feet while rendering crosses a rising corner", () => {
	const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	const server = ServerCore.fromModule(serverModule);
	const start: [number, number, number] = [0.69, 64.9, 0.5];
	server.start(1n, Generator.Flat);
	server.connect(1, false, start);
	server.packet(1, client.encodeHello(2));
	for (let i = 0; i < 20; i++) {
		server.tick();
		for (const packet of server.takeOutbox()) client.packet(packet.data);
	}
	server.packet(1, client.encodeSetBlock(1, 64, 0, 9));
	server.tick();
	for (const packet of server.takeOutbox()) client.packet(packet.data);
	assert.equal(client.getBlock(1, 64, 0), 9);
	client.resetPlayer(...start);
	const state = client.tickPlayer(0, -1, 0, true, false, false);
	assert.ok(state.position[1] >= 65);
	// A rendered point can overlap the block despite clear physics endpoints.
	const rendered = start.map((v, axis) => v + (state.position[axis] - v) * 0.3);
	assert.ok(rendered[0] + Math.fround(0.6) / 2 > 1 && rendered[1] < 65);
	// This is the same encoder used by main.ts's sendPosition, with no camera input.
	const report = client.encodePlayerPos(0, 0);
	const view = new DataView(report.buffer, report.byteOffset, report.byteLength);
	assert.deepEqual([1, 9, 17].map(offset => view.getFloat64(offset)), state.position);
	server.packet(1, report);
	server.tick();
	assert.deepEqual(server.clientPosition(1), state.position);
	assert.equal(server.takeOutbox().filter(p => p.data[0] === S2C.PlayerCorrect).length, 0);
});


test("a two-tick frame sends both resolved positions before advancing again", () => {
	const client = fixture();
	const resolved: Array<[number, number, number]> = [];
	const reported: Array<[number, number, number]> = [];
	const events: string[] = [];
	const remaining = advancePlayerFrame(0.1, () => {
		events.push("tick");
		resolved.push(client.tickPlayer(1, 0, 0, true, true, false).position);
	}, () => {
		events.push("report");
		const packet = client.encodePlayerPos(0, 0);
		const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
		reported.push([view.getFloat64(1), view.getFloat64(9), view.getFloat64(17)]);
	});
	assert.equal(remaining, 0);
	assert.deepEqual(events, ["tick", "report", "tick", "report"]);
	assert.equal(reported.length, 2);
	assert.notDeepEqual(reported[0], reported[1]);
	assert.deepEqual(reported, resolved);
	// A frame shorter than a physics tick must not add a periodic report.
	assert.equal(advancePlayerFrame(0.01, () => assert.fail("unexpected tick"), () => assert.fail("unexpected report")), 0.01);
});
