// Connects scripted players to a world's Durable Object over WebSocket and
// measures the tick loop from both sides.
//
//   node tools/tick-probe.mjs [--edge http://localhost:5173] [--world probe]
//                             [--players 1] [--seconds 30] [--view 6]
//                             [--mode measure|load|edit|verify]
//   MC_ACCESS_TOKEN=... node tools/tick-probe.mjs --edge https://<デプロイ先>
//
// measure  players walk and edit blocks; reports tick cadence and traffic
// load     players join a new world and stand still; reports how long the
//          surrounding chunks take to arrive and the tick rate meanwhile
//          (issue #76). Loading has settled after --settle ms (default 3000)
//          without a new chunk and with no generation pending on the server;
//          --seconds is the time limit.
// edit     one player places a marker block, then leaves
// verify   one player joins and checks the marker block is still there
//
// The client-side rate is derived from TimeUpdate packets (one per 20 ticks):
// game ticks advanced divided by wall-clock time between first and last.
// When `clock.state` is "frozen", measure ignores ticksSkipped and judges by
// client-side TPS only (issue #25). Servers without `clock` are judged as before.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { ClientCore, S2C } from "../apps/web/src/client/client-core.ts";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const arg = (name, fallback) => {
	const i = process.argv.indexOf(`--${name}`);
	return i >= 0 ? process.argv[i + 1] : fallback;
};
const edge = arg("edge", "http://localhost:5173");
const world = arg("world", "probe");
const players = Number(arg("players", "1"));
const seconds = Number(arg("seconds", "30"));
const view = Number(arg("view", "6"));
const mode = arg("mode", "measure");
const settleMs = Number(arg("settle", "3000"));
const accessToken = process.env.MC_ACCESS_TOKEN ?? "";

const clientModule = new WebAssembly.Module(readFileSync(join(root, "apps/web/src/wasm/client.wasm")));
const MARKER = { dx: 0, dy: 3, dz: 0, block: 9 }; // Same dry spawn column on every generator.
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function connect(index) {
	const core = new ClientCore(new WebAssembly.Instance(clientModule, {}));
	const wsUrl = `${edge.replace(/^http/, "ws")}/ws/${world}`;
	const ws = accessToken
		? new WebSocket(wsUrl, { headers: { Authorization: `Bearer ${accessToken}` } })
		: new WebSocket(wsUrl);
	ws.binaryType = "arraybuffer";
	const p = {
		index,
		core,
		ws,
		joined: false,
		closed: null,
		chunks: 0,
		bytes: 0,
		packets: 0,
		blockUpdates: 0,
		times: [],
		pos: [0, 0, 0],
	};
	p.opened = new Promise((resolve, reject) => {
		ws.onopen = () => {
			ws.send(core.encodeHello(view));
			resolve();
		};
		ws.onerror = () => reject(new Error(`player ${index}: connection failed`));
	});
	ws.onclose = (e) => (p.closed = `${e.code} ${e.reason}`);
	ws.onmessage = (e) => {
		if (!(e.data instanceof ArrayBuffer)) return; // Host generator metadata is a text frame.
		const data = new Uint8Array(e.data);
		p.bytes += data.length;
		p.packets++;
		const id = core.packet(data);
		if (id === S2C.Welcome) {
			p.joined = true;
			p.welcomeAt = performance.now();
			const [x, , z] = core.spawn;
			// Spread the players out so each loads its own area.
			p.pos = [x + index * 300, 240, z]; // Above Terrain's maximum; keep spread-out probes clear of mountains.
			ws.send(core.encodeTeleport(...p.pos));
		} else if (id === S2C.PlayerCorrect) p.pos = core.playerPosition;
		else if (id === S2C.ChunkData) {
			p.chunks++;
			p.lastChunkAt = performance.now();
		}
		else if (id === S2C.BlockUpdate) p.blockUpdates++;
		else if (id === S2C.TimeUpdate) p.times.push([performance.now(), core.gameTime]);
	};
	return p;
}

async function waitFor(check, label, timeoutMs = 15000) {
	const start = performance.now();
	while (!check()) {
		if (performance.now() - start > timeoutMs) throw new Error(`timed out waiting for ${label}`);
		await sleep(20);
	}
}

function edgeIsLocal(url) {
	const host = new URL(url).hostname;
	return host === "localhost" || host === "127.0.0.1" || host === "[::1]";
}

async function ensureAccess() {
	if (!accessToken && !edgeIsLocal(edge)) {
		console.error("MC_ACCESS_TOKEN が必要です");
		process.exit(1);
	}
	if (!edgeIsLocal(edge) && new URL(edge).protocol !== "https:") {
		console.error("リモート接続先には HTTPS が必要です");
		process.exit(1);
	}
	const res = await fetch(`${edge}/api/worlds/${encodeURIComponent(world)}/metrics`, {
		headers: accessToken ? { Authorization: `Bearer ${accessToken}` } : undefined,
	});
	if (res.status === 401) {
		console.error("MC_ACCESS_TOKEN が違います");
		process.exit(1);
	}
	if (res.status === 503) {
		console.error("本番の認証設定が未完了です");
		process.exit(1);
	}
	if (!res.ok) {
		console.error(`入場確認に失敗しました (${res.status})`);
		process.exit(1);
	}
}

async function metrics(timeoutMs = 15000) {
	const headers = accessToken ? { Authorization: `Bearer ${accessToken}` } : undefined;
	const res = await fetch(`${edge}/api/worlds/${world}/metrics`, { headers, signal: AbortSignal.timeout(Math.max(1, Math.ceil(timeoutMs))) });
	if (!res.ok) throw new Error(`metrics request failed (${res.status})`);
	const body = await res.json();
	// A world's metrics always carry these; anything else is not a metrics payload.
	if (typeof body?.ticking !== "boolean" || !("generation" in body)) throw new Error("unexpected metrics response");
	return body;
}

/** Game ticks per wall-clock second and the worst TimeUpdate drift, from [ms, gameTime] samples. */
function cadence(times) {
	// TimeUpdate comes every 20 ticks; a short load may see fewer than two.
	if (times.length < 2) return { tps: null, timeUpdates: times.length, worstSecondDriftMs: null };
	const first = times[0];
	const last = times[times.length - 1];
	const tps = ((last[1] - first[1]) / (last[0] - first[0])) * 1000;
	// Jitter of the once-per-second time packet around its ideal 1000 ms spacing.
	const gaps = times.slice(1).map((t, i) => t[0] - times[i][0]);
	const worst = gaps.reduce((m, g) => Math.max(m, Math.abs(g - 1000)), 0);
	return { tps: Math.round(tps * 1000) / 1000, timeUpdates: times.length, worstSecondDriftMs: Math.round(worst * 10) / 10 };
}

async function load() {
	// --seconds bounds the whole run, from the first connection.
	const deadline = performance.now() + seconds * 1000;
	const remaining = () => Math.max(0, deadline - performance.now());
	const all = Array.from({ length: players }, (_, i) => connect(i));
	let timer;
	await Promise.race([
		Promise.all(all.map((p) => p.opened)),
		new Promise((_, reject) => { timer = setTimeout(() => reject(new Error("timed out waiting for connections")), remaining()); }),
	]).finally(() => clearTimeout(timer));
	await waitFor(() => all.every((p) => p.joined), "welcome", remaining());
	const settled = () => {
		if (!all.every((p) => p.lastChunkAt !== undefined)) return false;
		return performance.now() - Math.max(...all.map((p) => p.lastChunkAt)) >= settleMs;
	};
	// Silence alone is not enough: a stalled RPC can stay quiet for longer than
	// the settle window before the server falls back. Also wait for the
	// server's generation queue to drain, and for silence to hold across the
	// metrics request (chunks queued for sending can still arrive meanwhile).
	let server;
	const checkDeadline = (pending) => {
		if (remaining() === 0) throw new Error(`timed out with ${pending ?? "unknown"} generation request(s) pending`);
	};
	for (;;) {
		checkDeadline();
		await waitFor(settled, "chunks to settle", remaining());
		checkDeadline();
		server = await metrics(remaining());
		const pending = (server.generation?.inFlight ?? 0) + (server.generation?.queued ?? 0);
		checkDeadline(pending);
		if (pending === 0 && settled()) break;
		await sleep(Math.min(200, remaining()));
	}
	for (const p of all) p.ws.close();

	const perPlayer = all.map((p) => ({
		loadMs: Math.round(p.lastChunkAt - p.welcomeAt),
		chunks: p.chunks,
		chunksPerSecond: Math.round((p.chunks / ((p.lastChunkAt - p.welcomeAt) / 1000)) * 10) / 10,
		// Only TimeUpdates received while chunks were still arriving.
		...cadence(p.times.filter(([at]) => at <= p.lastChunkAt)),
		closed: p.closed,
	}));
	console.log(JSON.stringify({ mode, world, players, view, settleMs, perPlayer, server }, null, 2));
	if (perPlayer.some((p) => p.closed)) {
		console.error("FAIL: a connection dropped while loading");
		process.exit(1);
	}
	const slowest = Math.max(...perPlayer.map((p) => p.loadMs));
	console.log(`OK: ${players} player(s) loaded their surroundings in ${slowest} ms (generation: ${server.generationMode ?? "unknown"})`);
}

async function measure() {
	const all = Array.from({ length: players }, (_, i) => connect(i));
	await Promise.all(all.map((p) => p.opened));
	await waitFor(() => all.every((p) => p.joined), "welcome");

	const started = performance.now();
	let step = 0;
	while (performance.now() - started < seconds * 1000) {
		for (const p of all) {
			p.pos[0] += 0.28; // creative sprint-fly is about 1.09 blocks per tick; a brisk walk
			p.ws.send(p.core.encodePos(p.pos[0], p.pos[1], p.pos[2], 0, 0));
			if (step % 5 === 0) {
				const [x, y, z] = p.pos.map(Math.floor);
				p.ws.send(p.core.encodeSetBlock(x + 1, y - 2 - (step % 3), z, 1 + (step % 9)));
			}
		}
		step++;
		await sleep(50);
	}
	const server = await metrics();
	for (const p of all) p.ws.close();

	const perPlayer = all.map((p) => {
		return {
			...cadence(p.times),
			chunks: p.chunks,
			blockUpdates: p.blockUpdates,
			kibPerSecond: Math.round(p.bytes / 1024 / seconds),
			closed: p.closed,
		};
	});
	console.log(JSON.stringify({ mode, world, players, seconds, view, perPlayer, server }, null, 2));
	if (server.clock?.state === "frozen") {
		console.log("server clock is frozen during work (production Workers): timerGap and ticksSkipped do not show lag; judged by client-side TPS only (issue #25)");
	}
	const bad = perPlayer.filter((p) => Math.abs(p.tps - 20) > 0.2 || p.closed);
	// A missing clock is an older server: keep judging ticksSkipped.
	if (bad.length > 0 || (server.clock?.state !== "frozen" && server.ticksSkipped > 0)) {
		console.error("FAIL: tick rate off target, ticks skipped, or a connection dropped");
		process.exit(1);
	}
	console.log(`OK: ${players} player(s) held 20 TPS for ${seconds}s`);
}

async function marker(write) {
	const p = connect(0);
	await p.opened;
	await waitFor(() => p.joined, "welcome");
	const [sx, sy, sz] = p.core.spawn.map(Math.floor);
	p.ws.send(p.core.encodeTeleport(sx + 0.5, sy + 1, sz + 0.5));
	const [x, y, z] = [sx + MARKER.dx, sy + MARKER.dy, sz + MARKER.dz];
	await waitFor(() => p.core.getBlock(x, y, z) >= 0, "spawn chunk");
	const before = p.core.getBlock(x, y, z);
	if (write) {
		p.ws.send(p.core.encodeSetBlock(x, y, z, MARKER.block));
		await waitFor(() => p.blockUpdates > 0, "server confirmation");
	}
	const after = p.core.getBlock(x, y, z);
	p.ws.close();
	console.log(JSON.stringify({ mode, world, position: [x, y, z], before, after, seed: p.core.seed.toString() }));
	if (after !== MARKER.block) {
		console.error(`FAIL: expected block ${MARKER.block} at the marker position`);
		process.exit(1);
	}
	console.log(write ? "OK: marker placed and confirmed" : "OK: marker survived");
}

await ensureAccess();
if (mode === "measure") await measure();
else if (mode === "load") await load();
else await marker(mode === "edit");
