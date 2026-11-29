import { SERVICE_RESTART } from "../shared/close-codes.ts";
import { isOperator, tokenFromRequest } from "./access.ts";
import { hasAuthSecrets } from "./auth-config.ts";
import type { AuthSecrets } from "./auth-config.ts";
import { DEV_SKIN_USER } from "./db.ts";
import type { GameMode, Role, SkinModel, WorldDB, WorldWriteGuard } from "./db.ts";
import { clientIP } from "./ratelimit.ts";
import { MAX_SKIN_PNG_BYTES, sha256Hex, skinObjectKey, validateSkinPng } from "./skin.ts";
import type { Limiter } from "./ratelimit.ts";

const WORLD_NAME = /^[a-z0-9][a-z0-9_-]{0,31}$/;

export interface User {
	id: string;
	name: string;
	email: string;
	emailVerified: boolean;
	image?: string | null;
}

export interface RouterDeps {
	env: AuthSecrets & { DEBUG: string; ACCESS_TOKEN?: string; WORLD_CREATORS?: string };
	worlds: {
		getByName(name: string): {
			fetch(request: Request): Promise<Response>;
			metrics(): Promise<unknown>;
			revoke(userId: string): Promise<number>;
			refreshRole(userId: string, world: string): Promise<number>;
			disconnectAll(code: number, reason: string): Promise<number>;
			getGameMode(): Promise<GameMode>;
			getGameModeRevision(): Promise<number>;
			setGameMode(mode: GameMode, revision?: number, createdAt?: number): Promise<void>;
			evict(): Promise<void>;
			createWorld(name: string, userId: string, email: string, gameMode: GameMode): Promise<"created" | "exists" | "limit" | "reset failed">;
			deleteWorld(name: string, ownerId: string, createdAt: number): Promise<"deleted" | "not found" | "forbidden" | "data deletion failed">;
			scenario(seed: string, ticks: number): Promise<unknown>;
		};
	};
	auth: {
		handler(request: Request): Promise<Response>;
		getSession(request: Request): Promise<{ user: User; session: { id: string } } | null>;
	};
	db: WorldDB;
	limiter: Limiter;
	turnstile(token: string, ip: string | null): Promise<boolean>;
	/** Absent when the SKINS R2 binding is not configured. */
	skins?: SkinBucket;
}

export interface SkinBucket {
	put(key: string, value: Uint8Array): Promise<unknown>;
	get(key: string): Promise<{ arrayBuffer(): Promise<ArrayBuffer> } | null>;
}

export function json(body: unknown, status = 200): Response {
	return Response.json(body, { status, headers: { "Cache-Control": "no-store" } });
}

const error = (message: string, status: number) => json({ error: message }, status);
const limited = () => error("rate limited", 429);

async function worldWriteDenial(db: WorldDB, name: string, guard: WorldWriteGuard): Promise<Response | undefined> {
	const world = await db.world(name);
	if (!world || world.createdAt !== guard.createdAt) return error("not found", 404);
	const actor = await db.member(name, guard.actorEmail);
	if (actor?.role !== "operator") return error("forbidden", 403);
}

function isGameMode(value: unknown): value is GameMode {
	return value === "creative" || value === "survival";
}

function canCreate(env: RouterDeps["env"], user: User | null): boolean {
	return (
		!!user?.emailVerified &&
		(env.WORLD_CREATORS ?? "")
			.split(",")
			.some(email => email.trim().toLowerCase() === user.email.toLowerCase())
	);
}

async function body(request: Request): Promise<Record<string, unknown> | null> {
	// Read at most 2KB, including for requests with no Content-Length.
	if (!request.body) {
		return null;
	}
	const reader = request.body.getReader();
	const chunks: Uint8Array[] = [];
	let size = 0;
	try {
		while (true) {
			const { done, value } = await reader.read();
			if (done) {
				break;
			}
			size += value.byteLength;
			if (size > 2048) {
				await reader.cancel();
				return null;
			}
			chunks.push(value);
		}
		const bytes = new Uint8Array(size);
		let offset = 0;
		for (const chunk of chunks) {
			bytes.set(chunk, offset);
			offset += chunk.byteLength;
		}
		const parsed: unknown = JSON.parse(new TextDecoder().decode(bytes));
		return parsed !== null && typeof parsed === "object" && !Array.isArray(parsed)
			? (parsed as Record<string, unknown>)
			: null;
	} catch {
		return null;
	} finally {
		reader.releaseLock();
	}
}

async function revokeWithRetry(
	worlds: RouterDeps["worlds"],
	name: string,
	userId: string,
): Promise<boolean> {
	for (let attempt = 0; attempt < 2; attempt++) {
		try {
			await worlds.getByName(name).revoke(userId);
			return true;
		} catch {
			// Retry once before reporting that a connection could still be active.
		}
	}
	return false;
}

async function refreshRoleWithRetry(
	worlds: RouterDeps["worlds"],
	name: string,
	userId: string,
): Promise<boolean> {
	for (let attempt = 0; attempt < 2; attempt++) {
		try {
			await worlds.getByName(name).refreshRole(userId, name);
			return true;
		} catch {
			// Retry once before reporting that a live permission could still be stale.
		}
	}
	return false;
}

export async function handle(request: Request, deps: RouterDeps): Promise<Response> {
	const authorizedAt = Date.now();
	const { env, worlds, auth, db } = deps;
	const url = new URL(request.url);
	const parts = url.pathname.split("/").filter(Boolean);
	const open = env.DEBUG === "1";
	const ip = clientIP(request);
	const limit: Limiter = async (name, key) => open || deps.limiter(name, key);

	if (url.pathname === "/api/debug/disconnect" || url.pathname === "/api/debug/evict" ||
		url.pathname === "/api/debug/gamemode") {
		if (!open) return error("not found", 404);
		if (request.method !== "POST") return error("method not allowed", 405);
		const origin = request.headers.get("Origin");
		if (origin !== null && origin !== url.origin) return error("forbidden origin", 403);
		const world = url.searchParams.get("world") ?? "";
		if (!WORLD_NAME.test(world)) return error("invalid world name", 400);
		if (url.pathname === "/api/debug/gamemode") {
			const gameMode = url.searchParams.get("mode");
			if (!isGameMode(gameMode)) return error("invalid game mode", 400);
			let hasWorld = false;
			try {
				hasWorld = Boolean(await db.world(world));
			} catch {
				// Unmigrated development databases use WorldDO's local revision.
			}
			const worldDO = worlds.getByName(world);
			let revision: number | undefined;
			if (hasWorld) {
				try {
					const revisionFloor = await worldDO.getGameModeRevision();
					revision = await db.setWorldGameMode(world, gameMode, revisionFloor);
				} catch (cause) {
					console.error("game mode update failed", world, cause);
					return error("game mode update failed", 500);
				}
			}
			await worldDO.setGameMode(gameMode, revision);
			return json({ gameMode });
		}
		if (url.pathname === "/api/debug/evict") {
			await worlds.getByName(world).evict();
			return json({ evicted: true });
		}
		const disconnected = await worlds.getByName(world).disconnectAll(SERVICE_RESTART, "debug disconnect");
		return json({ disconnected });
	}

	// Preserve the development-only scenario endpoint, including its method check.
	if (url.pathname === "/api/debug/scenario") {
		if (request.method !== "GET") {
			return error("method not allowed", 405);
		}
		if (!open) {
			return error("not found", 404);
		}
		const seed = url.searchParams.get("seed") ?? "2026";
		const ticks = Number(url.searchParams.get("ticks") ?? "600");
		if (!/^-?\d{1,19}$/.test(seed) || !Number.isInteger(ticks) || ticks < 1 || ticks > 2000) {
			return error("bad seed or ticks", 400);
		}
		return json(await worlds.getByName("debug-scenario").scenario(seed, ticks));
	}

	const ws = parts[0] === "ws" && parts.length === 2;
	if (ws && !WORLD_NAME.test(parts[1])) {
		return error("invalid world name", 400);
	}
	if (ws && request.headers.has("Origin") && request.headers.get("Origin") !== url.origin) {
		return error("forbidden origin", 403);
	}
	if ((parts[0] === "api" || parts[0] === "ws") && !(parts[0] === "api" && parts[1] === "debug")) {
		if (!(await limit("IP_LIMIT", ip))) {
			return limited();
		}
	}
	if (
		(request.method === "POST" || request.method === "PUT" || request.method === "DELETE" || request.method === "PATCH") &&
		request.headers.get("Origin") !== url.origin
	) {
		return error("forbidden origin", 403);
	}

	const authRoute = url.pathname.startsWith("/api/auth/");
	if (authRoute) {
		if (
			!(request.method === "GET" && url.pathname === "/api/auth/get-session") &&
			!(await limit("AUTH_LIMIT", ip))
		) {
			return limited();
		}
		if (!hasAuthSecrets(env)) {
			return error("unavailable", 503);
		}
		const signingOut = request.method === "POST" && url.pathname === "/api/auth/sign-out";
		const signingOutSession = signingOut ? await auth.getSession(request) : null;
		const signingOutUser = signingOutSession?.user;
		const response = await auth.handler(request);
		if (response.ok && signingOutSession) {
			try {
				// Better Auth can report success even when deleting the session fails.
				if (await db.sessionExists(signingOutSession.session.id)) {
					console.error("sign-out incomplete", signingOutUser?.id);
					return error("sign-out incomplete", 503);
				}
			} catch (cause) {
				console.error("sign-out verification failed", signingOutUser?.id, cause);
				return error("sign-out incomplete", 503);
			}
		}
		if (response.ok && signingOutUser?.emailVerified) {
			try {
				const memberships = await db.worlds(signingOutUser.id, signingOutUser.email.toLowerCase());
				await Promise.all(
					memberships.map(async world => {
						if (!(await revokeWithRetry(worlds, world.name, signingOutUser.id))) {
							console.error("revoke failed", world.name, signingOutUser.id);
						}
					}),
				);
			} catch (cause) {
				console.error("sign-out revoke failed", signingOutUser.id, cause);
			}
		}
		const headers = new Headers(response.headers);
		headers.set("Cache-Control", "no-store");
		return new Response(response.body, {
			status: response.status,
			statusText: response.statusText,
			headers,
		});
	}

	const me = url.pathname === "/api/me";
	const worldRoute = parts[0] === "api" && parts[1] === "worlds";
	const skinRoute = url.pathname === "/api/skin" || (parts[0] === "api" && parts[1] === "skins");
	if (!me && !worldRoute && !ws && !skinRoute) {
		return error("not found", 404);
	}
	if (!open && !hasAuthSecrets(env)) {
		return error("unavailable", 503);
	}
	const session = hasAuthSecrets(env) ? await auth.getSession(request) : null;
	const user = session?.user ?? null;
	if (me) {
		if (request.method !== "GET") {
			return error("method not allowed", 405);
		}
		return json({
			open,
			user: user
				? { id: user.id, name: user.name, email: user.email, image: user.image ?? null }
				: null,
			canCreateWorlds: canCreate(env, user),
			turnstileSiteKey: env.TURNSTILE_SITE_KEY || null,
		});
	}

	if (skinRoute) return handleSkin(request, url, deps, open, user, limit);

	const metrics = worldRoute && parts.length === 4 && parts[3] === "metrics";
	if (metrics && request.method !== "GET") {
		return error("method not allowed", 405);
	}
	let ops = false;
	if (ws || metrics) {
		ops = await isOperator(request, env.ACCESS_TOKEN);
		if (tokenFromRequest(request) !== null && !ops && !(await limit("AUTH_LIMIT", ip))) {
			return limited();
		}
	}

	const name = ws ? parts[1] : parts[2];
	if (name !== undefined && !WORLD_NAME.test(name)) {
		return error("invalid world name", 400);
	}
	if (ws || metrics) {
		let gameMode: GameMode | undefined;
		let gameModeRevision: number | undefined;
		let memberRole: Role | undefined;
		if (!open && !ops) {
			if (!user) {
				return error("unauthorized", 401);
			}
			const world = await db.world(name);
			if (!world) {
				return error("not found", 404);
			}
			const member = user.emailVerified ? await db.member(name, user.email.toLowerCase()) : null;
			if (!member || (metrics && member.role !== "operator")) {
				return error("forbidden", 403);
			}
			memberRole = member.role;
			gameMode = world.gameMode;
			gameModeRevision = world.gameModeRevision;
		}
		if (metrics) {
			return json(await worlds.getByName(name).metrics());
		}
		const headers = new Headers(request.headers);
		headers.delete("X-MC-User");
		headers.delete("X-MC-Authorized-At");
		headers.delete("X-MC-Session");
		headers.delete("X-MC-Name");
		headers.delete("X-MC-Role");
		headers.delete("X-MC-Game-Mode");
		headers.delete("X-MC-Game-Mode-Revision");
		headers.delete("X-MC-Skin");
		headers.delete("X-MC-Skin-Model");
		headers.delete("X-MC-Skin-Hash");
		if (gameMode !== undefined && gameModeRevision !== undefined) {
			headers.set("X-MC-Game-Mode", gameMode);
			headers.set("X-MC-Game-Mode-Revision", String(gameModeRevision));
		}
		let skinKind = "steve";
		let skinModel = "classic";
		let skinHash: string | null = null;
		const skinUserId = user?.id ?? (open ? DEV_SKIN_USER : undefined);
		if (!ops && skinUserId !== undefined) {
			const skin = await db.skin(skinUserId);
			skinKind = skin.kind;
			skinModel = skin.model;
			skinHash = skin.hash;
		}
		headers.set("X-MC-Skin", skinKind);
		headers.set("X-MC-Skin-Model", skinModel);
		if (skinHash) headers.set("X-MC-Skin-Hash", skinHash);
		if (!ops && session) headers.set("X-MC-Session", session.session.id);
		headers.set("X-MC-Authorized-At", String(authorizedAt));
		const identity = ops ? `ops:${crypto.randomUUID()}` : user ? user.id : `dev:${crypto.randomUUID()}`;
		const displayName = ops ? "operator" : user ? user.name : `dev-${identity.slice(4, 8)}`;
		headers.set("X-MC-User", identity);
		headers.set("X-MC-Name", encodeURIComponent(displayName.toWellFormed()));
		let role: Role = "player";
		if (ops || !user) {
			role = "operator";
		} else if (memberRole) {
			role = memberRole;
		} else {
			const row = user.emailVerified ? await db.member(name, user.email.toLowerCase()) : null;
			role = row?.role === "operator" ? "operator" : "player";
		}
		headers.set("X-MC-Role", role);
		return worlds.getByName(name).fetch(new Request(request, { headers }));
	}

	if (worldRoute && parts.length === 3 && request.method === "GET" && open) {
		return json({ name, role: "operator", owner: false, gameMode: await worlds.getByName(name).getGameMode() });
	}
	if (!user) {
		return error("unauthorized", 401);
	}
	if (!user.emailVerified) {
		return error("forbidden", 403);
	}
	const email = user.email.toLowerCase();
	if (request.method === "POST" || request.method === "DELETE" || request.method === "PATCH") {
		if (!(await limit("USER_LIMIT", user.id))) {
			return limited();
		}
	}

	if (parts.length === 2) {
		if (request.method === "GET") {
			const worlds = await db.worlds(user.id, email);
			return json({
				worlds: worlds.map(({ name, role, owner, gameMode }) => ({ name, role, owner, gameMode })),
			});
		}
		if (request.method !== "POST") {
			return error("method not allowed", 405);
		}
		if (!canCreate(env, user)) {
			return error("forbidden", 403);
		}
		const input = await body(request);
		const gameMode = input?.gameMode === undefined ? "creative" : input.gameMode;
		if (
			!input ||
			typeof input.name !== "string" ||
			!WORLD_NAME.test(input.name) ||
			typeof input.turnstileToken !== "string" ||
			!isGameMode(gameMode)
		) {
			return error("bad request", 400);
		}
		if (!(await deps.turnstile(input.turnstileToken, request.headers.get("CF-Connecting-IP")))) {
			return error("forbidden", 403);
		}
		try {
			const result = await worlds.getByName(input.name).createWorld(input.name, user.id, email, gameMode);
			if (result === "exists") return error("already exists", 409);
			if (result === "limit") return limited();
			if (result === "reset failed") return error("world reset failed", 502);
			return json({ name: input.name }, 201);
		} catch (cause) {
			console.error("world reset failed", input.name, cause);
			return error("world reset failed", 502);
		}
	}

	if (parts.length > 5 || (parts.length >= 4 && parts[3] !== "members")) {
		return error("not found", 404);
	}

	if (parts.length === 3 && request.method === "DELETE") {
		try {
			const world = await db.world(name);
			if (!world) return error("not found", 404);
			const member = await db.member(name, email);
			if (!member || world.owner_id !== user.id) return error("forbidden", 403);
			const result = await worlds.getByName(name).deleteWorld(name, user.id, world.createdAt);
			if (result === "not found") return error("not found", 404);
			if (result === "forbidden") return error("forbidden", 403);
			if (result === "data deletion failed") return error("world data deletion failed", 502);
			return json({});
		} catch (cause) {
			console.error("world data deletion failed", name, cause);
			return error("world data deletion failed", 502);
		}
	}

	const world = await db.world(name);
	if (!world) {
		return error("not found", 404);
	}
	const member = await db.member(name, email);
	if (!member) {
		return error("forbidden", 403);
	}
	const guard = { createdAt: world.createdAt, actorEmail: email };
	if (parts.length === 3) {
		if (request.method === "GET") {
			return json({ name, role: member.role, owner: world.owner_id === user.id, gameMode: world.gameMode });
		}
		if (request.method !== "PATCH") {
			return error("method not allowed", 405);
		}
		if (member.role !== "operator") {
			return error("forbidden", 403);
		}
		const gameMode = (await body(request))?.gameMode;
		if (!isGameMode(gameMode)) {
			return error("invalid game mode", 400);
		}
		const revision = await db.setWorldGameMode(name, gameMode, undefined, guard);
		if (revision === null) {
			return (await worldWriteDenial(db, name, guard)) ?? error("forbidden", 403);
		}
		try {
			await worlds.getByName(name).setGameMode(gameMode, revision, world.createdAt);
		} catch (cause) {
			console.error("game mode update failed", name, cause);
			return error("game mode update failed", 502);
		}
		return json({ gameMode });
	}

	if (member.role !== "operator") {
		return error("forbidden", 403);
	}
	if (parts.length === 4 && request.method === "GET") {
		return json({ members: await db.members(name) });
	}
	if (parts.length === 4 && request.method === "POST") {
		const input = await body(request);
		if (
			!input ||
			typeof input.email !== "string" ||
			input.email.length > 254 ||
			!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(input.email) ||
			(input.role !== "operator" && input.role !== "player")
		) {
			return error("bad request", 400);
		}
		const target = input.email.toLowerCase();
		if (target === world.owner_email && input.role !== "operator") {
			return error("owner cannot be demoted", 400);
		}
		if (!(await db.putMember(name, target, input.role, guard))) {
			return (await worldWriteDenial(db, name, guard)) ?? limited();
		}
		const role: Role = input.role === "operator" ? "operator" : "player";
		const userIds = await db.userIds(target);
		const updated = await Promise.all(userIds.map(id => refreshRoleWithRetry(worlds, name, id)));
		if (updated.some(success => !success)) {
			return error("role update failed", 502);
		}
		return json({ email: target, role });
	}

	if (parts.length === 5 && request.method === "DELETE") {
		let target: string;
		try {
			target = decodeURIComponent(parts[4]).toLowerCase();
		} catch {
			return error("bad request", 400);
		}
		if (target === world.owner_email) {
			return error("owner cannot be removed", 400);
		}
		if (!(await db.deleteMember(name, target, guard))) {
			const denial = await worldWriteDenial(db, name, guard);
			if (denial) return denial;
		}
		const userIds = await db.userIds(target);
		const revoked = await Promise.all(userIds.map(id => revokeWithRetry(worlds, name, id)));
		if (revoked.some(success => !success)) {
			return error("revoke failed", 502);
		}
		return json({});
	}

	return error("method not allowed", 405);
}

async function readBytes(request: Request, max: number): Promise<Uint8Array | "too-large"> {
	if (!request.body) return new Uint8Array();
	const reader = request.body.getReader();
	const chunks: Uint8Array[] = [];
	let size = 0;
	try {
		while (true) {
			const { done, value } = await reader.read();
			if (done) break;
			size += value.byteLength;
			if (size > max) {
				await reader.cancel();
				return "too-large";
			}
			chunks.push(value);
		}
	} finally {
		reader.releaseLock();
	}
	const bytes = new Uint8Array(size);
	let offset = 0;
	for (const chunk of chunks) {
		bytes.set(chunk, offset);
		offset += chunk.byteLength;
	}
	return bytes;
}

async function handleSkin(
	request: Request,
	url: URL,
	deps: RouterDeps,
	open: boolean,
	user: User | null,
	limit: Limiter,
): Promise<Response> {
	const parts = url.pathname.split("/").filter(Boolean);
	if (user && !user.emailVerified) return error("forbidden", 403);
	if (!user && !open) return error("unauthorized", 401);
	const userId = user ? user.id : DEV_SKIN_USER;
	const image = parts[1] === "skins";
	if (image) {
		if (parts.length !== 3) return error("not found", 404);
		if (request.method !== "GET") return error("method not allowed", 405);
		const match = /^([0-9a-f]{64})\.png$/.exec(parts[2]);
		if (!match) return error("ハッシュの形式が不正です", 400);
		if (!deps.skins) return error("unavailable", 503);
		const object = await deps.skins.get(skinObjectKey(match[1]));
		if (!object) return error("not found", 404);
		return new Response(await object.arrayBuffer(), {
			headers: {
				"Content-Type": "image/png",
				"Cache-Control": "private, max-age=31536000, immutable",
				"X-Content-Type-Options": "nosniff",
			},
		});
	}
	if (request.method !== "GET" && request.method !== "PUT" && request.method !== "DELETE") {
		return error("method not allowed", 405);
	}
	if (request.method !== "GET" && !(await limit("USER_LIMIT", userId))) return limited();
	if (request.method === "GET") return json(await deps.db.skin(userId));
	if (request.method === "DELETE") {
		await deps.db.clearSkin(userId);
		return json(await deps.db.skin(userId));
	}
	const contentType = request.headers.get("Content-Type")?.split(";")[0]?.trim().toLowerCase();
	if (contentType === "image/png") {
		const model = url.searchParams.get("model");
		if (model !== "classic" && model !== "slim") {
			return error("腕の型は classic または slim を指定してください", 400);
		}
		const png = await readBytes(request, MAX_SKIN_PNG_BYTES);
		if (png === "too-large") return error("画像は 16 KiB 以下である必要があります", 400);
		const problem = validateSkinPng(png);
		if (problem) return error(problem, 400);
		if (!deps.skins) return error("unavailable", 503);
		const hash = await sha256Hex(png);
		try {
			await deps.skins.put(skinObjectKey(hash), png);
		} catch (cause) {
			console.error("skin upload failed", cause);
			return error("skin upload failed", 500);
		}
		if (!user) await deps.db.ensureDevUser();
		await deps.db.setSkin(userId, "custom", model, hash);
		return json(await deps.db.skin(userId));
	}
	const input = await body(request);
	const kind = input?.kind;
	if (kind !== "steve" && kind !== "alex") {
		return error("種類は steve または alex を指定してください", 400);
	}
	const model: SkinModel = kind === "alex" ? "slim" : "classic";
	if (!user) await deps.db.ensureDevUser();
	await deps.db.setSkin(userId, kind, model, null);
	return json({ kind, model, hash: null });
}
