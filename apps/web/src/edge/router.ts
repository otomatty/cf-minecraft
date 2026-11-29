import { Hono } from "hono";
import type { Context, MiddlewareHandler } from "hono";

import { SERVICE_RESTART } from "../shared/close-codes.ts";
import { isOperator, tokenFromRequest } from "./access.ts";
import { hasAuthSecrets } from "./auth-config.ts";
import type { AuthSecrets } from "./auth-config.ts";
import { archiveKey, backupTime, type BackupFailure, type BackupInfo, type BackupOutcome } from "./backup.ts";
import { DEV_SKIN_USER } from "./db.ts";
import type { GameMode, Role, SkinModel, World, WorldDB, WorldWriteGuard } from "./db.ts";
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
			backup(world: string, createdAt?: number): Promise<BackupOutcome>;
			backupPrefix(world: string, createdAt?: number): Promise<string | null>;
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
	backups?: BackupStore;
}

export interface BackupStore {
	list(prefix: string): Promise<BackupInfo[]>;
	get(key: string): Promise<{ body: ReadableStream; size: number } | null>;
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

interface Session {
	user: User;
	session: { id: string };
}

interface Variables {
	/** When the request arrived. WorldDO bounds how long this authorization can admit a connection. */
	authorizedAt: number;
	url: URL;
	/** Path segments as sent. World names and emails are read from these, never from decoded parameters. */
	parts: string[];
	/** DEBUG=1: development, no sign-in and no rate limits. */
	open: boolean;
	limit: Limiter;
	session: Session | null;
	user: User | null;
	/** The signed-in user with a verified email, and that email in lower case. */
	account: User;
	email: string;
	world: World;
	member: { role: Role };
}

// The dependencies travel as Hono's bindings, so tests can pass their own.
type AppEnv = { Bindings: RouterDeps; Variables: Variables };
type Ctx = Context<AppEnv>;
type Middleware = MiddlewareHandler<AppEnv>;

const methodNotAllowed = () => error("method not allowed", 405);

// ---- Development-only endpoints -------------------------------------------

async function debugWorld(c: Ctx, action: "disconnect" | "evict" | "gamemode"): Promise<Response> {
	const { db, worlds } = c.env;
	const { url, open } = c.var;
	if (!open) return error("not found", 404);
	if (c.req.method !== "POST") return methodNotAllowed();
	const origin = c.req.header("Origin") ?? null;
	if (origin !== null && origin !== url.origin) return error("forbidden origin", 403);
	const world = url.searchParams.get("world") ?? "";
	if (!WORLD_NAME.test(world)) return error("invalid world name", 400);
	if (action === "gamemode") {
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
	if (action === "evict") {
		await worlds.getByName(world).evict();
		return json({ evicted: true });
	}
	const disconnected = await worlds.getByName(world).disconnectAll(SERVICE_RESTART, "debug disconnect");
	return json({ disconnected });
}

// The method is checked before DEBUG, unlike the endpoints above.
async function debugScenario(c: Ctx): Promise<Response> {
	const { url, open } = c.var;
	if (c.req.method !== "GET" && c.req.method !== "HEAD") return methodNotAllowed();
	if (!open) return error("not found", 404);
	const seed = url.searchParams.get("seed") ?? "2026";
	const ticks = Number(url.searchParams.get("ticks") ?? "600");
	if (!/^-?\d{1,19}$/.test(seed) || !Number.isInteger(ticks) || ticks < 1 || ticks > 2000) {
		return error("bad seed or ticks", 400);
	}
	return json(await c.env.worlds.getByName("debug-scenario").scenario(seed, ticks));
}

// ---- Checks shared by every route -----------------------------------------

const setup: Middleware = async (c, next) => {
	const deps = c.env;
	const url = new URL(c.req.url);
	const open = deps.env.DEBUG === "1";
	c.set("authorizedAt", Date.now());
	c.set("url", url);
	c.set("parts", url.pathname.split("/").filter(Boolean));
	c.set("open", open);
	c.set("limit", async (name, key) => open || deps.limiter(name, key));
	await next();
};

// Runs before the rate limit: a malformed join is refused without spending it.
const webSocketOrigin: Middleware = async (c, next) => {
	const { url, parts } = c.var;
	if (!WORLD_NAME.test(parts[1])) return error("invalid world name", 400);
	const origin = c.req.header("Origin");
	if (origin !== undefined && origin !== url.origin) return error("forbidden origin", 403);
	await next();
};

const MUTATING = new Set(["POST", "PUT", "DELETE", "PATCH"]);

const rateLimitAndOrigin: Middleware = async (c, next) => {
	const { url, parts, limit } = c.var;
	if ((parts[0] === "api" || parts[0] === "ws") && !(parts[0] === "api" && parts[1] === "debug")) {
		if (!(await limit("IP_LIMIT", clientIP(c.req.raw)))) return limited();
	}
	if (MUTATING.has(c.req.method) && c.req.header("Origin") !== url.origin) {
		return error("forbidden origin", 403);
	}
	await next();
};

// ---- Better Auth -----------------------------------------------------------

async function authRoute(c: Ctx): Promise<Response> {
	const { env, auth, db, worlds } = c.env;
	const { url, limit } = c.var;
	const request = c.req.raw;
	// The route pattern also matches the bare "/api/auth".
	if (!url.pathname.startsWith("/api/auth/")) return error("not found", 404);
	if (
		!(request.method === "GET" && url.pathname === "/api/auth/get-session") &&
		!(await limit("AUTH_LIMIT", clientIP(request)))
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

// ---- Who is asking ---------------------------------------------------------

const withSession: Middleware = async (c, next) => {
	const { env, auth } = c.env;
	if (!c.var.open && !hasAuthSecrets(env)) {
		return error("unavailable", 503);
	}
	const session = hasAuthSecrets(env) ? await auth.getSession(c.req.raw) : null;
	c.set("session", session);
	c.set("user", session?.user ?? null);
	await next();
};

/** A verified user. POST, DELETE and PATCH also spend that user's rate limit. */
const requireAccount: Middleware = async (c, next) => {
	const { user, limit } = c.var;
	if (!user) {
		return error("unauthorized", 401);
	}
	if (!user.emailVerified) {
		return error("forbidden", 403);
	}
	if (c.req.method === "POST" || c.req.method === "DELETE" || c.req.method === "PATCH") {
		if (!(await limit("USER_LIMIT", user.id))) {
			return limited();
		}
	}
	c.set("account", user);
	c.set("email", user.email.toLowerCase());
	await next();
};

const validWorldName: Middleware = async (c, next) => {
	if (!WORLD_NAME.test(c.var.parts[2])) return error("invalid world name", 400);
	await next();
};

/** The world exists and the user is one of its members. */
const worldMember: Middleware = async (c, next) => {
	const { db } = c.env;
	const name = c.var.parts[2];
	const world = await db.world(name);
	if (!world) {
		return error("not found", 404);
	}
	const member = await db.member(name, c.var.email);
	if (!member) {
		return error("forbidden", 403);
	}
	c.set("world", world);
	c.set("member", member);
	await next();
};

const requireOperator: Middleware = async (c, next) => {
	if (c.var.member.role !== "operator") {
		return error("forbidden", 403);
	}
	await next();
};

function me(c: Ctx): Response {
	const { env } = c.env;
	const { open, user } = c.var;
	return json({
		open,
		user: user
			? { id: user.id, name: user.name, email: user.email, image: user.image ?? null }
			: null,
		canCreateWorlds: canCreate(env, user),
		turnstileSiteKey: env.TURNSTILE_SITE_KEY || null,
	});
}

// ---- World access, joining, metrics and backups ----------------------------

async function worldAccess(c: Ctx, name: string, operatorOnly: boolean): Promise<
	Response | { ops: boolean; world?: World; memberRole?: Role }
> {
	const { env, db } = c.env;
	const { open, limit, user } = c.var;
	const request = c.req.raw;
	const ops = await isOperator(request, env.ACCESS_TOKEN);
	if (tokenFromRequest(request) !== null && !ops && !(await limit("AUTH_LIMIT", clientIP(request)))) {
		return limited();
	}
	if (!WORLD_NAME.test(name)) {
		return error("invalid world name", 400);
	}
	if (open || ops) return { ops };
	if (!user) {
		return error("unauthorized", 401);
	}
	const world = await db.world(name);
	if (!world) {
		return error("not found", 404);
	}
	const member = user.emailVerified ? await db.member(name, user.email.toLowerCase()) : null;
	if (!member || (operatorOnly && member.role !== "operator")) {
		return error("forbidden", 403);
	}
	return { ops, world, memberRole: member.role };
}

async function metrics(c: Ctx): Promise<Response> {
	const name = c.var.parts[2];
	const access = await worldAccess(c, name, true);
	return access instanceof Response ? access : json(await c.env.worlds.getByName(name).metrics());
}

async function enterWorld(c: Ctx): Promise<Response> {
	const { worlds, db } = c.env;
	const { parts, open, user, session, authorizedAt } = c.var;
	const request = c.req.raw;
	const name = parts[1];
	const access = await worldAccess(c, name, false);
	if (access instanceof Response) return access;
	const { ops, world, memberRole } = access;
	const gameMode = world?.gameMode;
	const gameModeRevision = world?.gameModeRevision;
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

const backupErrors: Record<BackupFailure, readonly [string, number]> = {
	unavailable: ["backups unavailable", 503],
	gone: ["not found", 404],
	busy: ["backup in progress", 409],
	"too-soon": ["backup too soon", 429],
	empty: ["world has no data", 409],
	"too-large": ["world too large", 413],
	"save-failed": ["backup failed", 502],
	failed: ["backup failed", 502],
};

async function worldBackups(c: Ctx, download = false): Promise<Response> {
	const { method } = c.req.raw;
	if (method !== "GET" && method !== "HEAD" && (method !== "POST" || download)) return methodNotAllowed();
	const { parts, open, user, limit } = c.var;
	const name = parts[2];
	const access = await worldAccess(c, name, true);
	if (access instanceof Response) return access;
	const id = parts[4];
	if (download && Number.isNaN(backupTime(id))) return error("invalid backup id", 400);
	if (method === "POST" && !open && !access.ops && user && !(await limit("USER_LIMIT", user.id))) return limited();
	const { backups, worlds } = c.env;
	if (!backups) return error(...backupErrors.unavailable);
	const world = worlds.getByName(name);
	// The operator token and development mode do not authorize against a D1 world generation.
	const generation: [createdAt?: number] = access.world ? [access.world.createdAt] : [];
	if (method === "POST") {
		const result = await world.backup(name, ...generation);
		return result.ok ? json({ backup: result.backup }, 201) : error(...backupErrors[result.reason]);
	}
	const prefix = await world.backupPrefix(name, ...generation);
	if (!download) return json({ backups: prefix === null ? [] : await backups.list(prefix) });
	const object = prefix === null ? null : await backups.get(archiveKey(prefix, id));
	if (!object) return error("not found", 404);
	return new Response(object.body, {
		headers: {
			"Content-Type": "application/octet-stream",
			"Content-Disposition": `attachment; filename="${name}-${id}.mcworld"`,
			"Content-Length": String(object.size),
			"Cache-Control": "private, no-store",
			"X-Content-Type-Options": "nosniff",
		},
	});
}

// ---- Worlds and their members ----------------------------------------------

async function listWorlds(c: Ctx): Promise<Response> {
	const worlds = await c.env.db.worlds(c.var.account.id, c.var.email);
	return json({
		worlds: worlds.map(({ name, role, owner, gameMode }) => ({ name, role, owner, gameMode })),
	});
}

async function createWorld(c: Ctx): Promise<Response> {
	const { env, worlds, turnstile } = c.env;
	const { account, email } = c.var;
	const request = c.req.raw;
	if (!canCreate(env, account)) {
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
	if (!(await turnstile(input.turnstileToken, request.headers.get("CF-Connecting-IP")))) {
		return error("forbidden", 403);
	}
	try {
		const result = await worlds.getByName(input.name).createWorld(input.name, account.id, email, gameMode);
		if (result === "exists") return error("already exists", 409);
		if (result === "limit") return limited();
		if (result === "reset failed") return error("world reset failed", 502);
		return json({ name: input.name }, 201);
	} catch (cause) {
		console.error("world reset failed", input.name, cause);
		return error("world reset failed", 502);
	}
}

async function deleteWorld(c: Ctx): Promise<Response> {
	const { db, worlds } = c.env;
	const { account, email, parts } = c.var;
	const name = parts[2];
	try {
		const world = await db.world(name);
		if (!world) return error("not found", 404);
		const member = await db.member(name, email);
		if (!member || world.owner_id !== account.id) return error("forbidden", 403);
		const result = await worlds.getByName(name).deleteWorld(name, account.id, world.createdAt);
		if (result === "not found") return error("not found", 404);
		if (result === "forbidden") return error("forbidden", 403);
		if (result === "data deletion failed") return error("world data deletion failed", 502);
		return json({});
	} catch (cause) {
		console.error("world data deletion failed", name, cause);
		return error("world data deletion failed", 502);
	}
}

function worldInfo(c: Ctx): Response {
	const { world, member, account } = c.var;
	return json({ name: world.name, role: member.role, owner: world.owner_id === account.id, gameMode: world.gameMode });
}

async function changeGameMode(c: Ctx): Promise<Response> {
	const { db, worlds } = c.env;
	const { world, email } = c.var;
	const { name, createdAt } = world;
	const gameMode = (await body(c.req.raw))?.gameMode;
	if (!isGameMode(gameMode)) {
		return error("invalid game mode", 400);
	}
	const guard = { createdAt, actorEmail: email };
	const revision = await db.setWorldGameMode(name, gameMode, undefined, guard);
	if (revision === null) {
		return (await worldWriteDenial(db, name, guard)) ?? error("forbidden", 403);
	}
	try {
		await worlds.getByName(name).setGameMode(gameMode, revision, createdAt);
	} catch (cause) {
		console.error("game mode update failed", name, cause);
		return error("game mode update failed", 502);
	}
	return json({ gameMode });
}

async function listMembers(c: Ctx): Promise<Response> {
	return json({ members: await c.env.db.members(c.var.world.name) });
}

async function putMember(c: Ctx): Promise<Response> {
	const { db, worlds } = c.env;
	const { world, email } = c.var;
	const input = await body(c.req.raw);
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
	const guard = { createdAt: world.createdAt, actorEmail: email };
	if (!(await db.putMember(world.name, target, input.role, guard))) {
		return (await worldWriteDenial(db, world.name, guard)) ?? limited();
	}
	const role: Role = input.role === "operator" ? "operator" : "player";
	const userIds = await db.userIds(target);
	const updated = await Promise.all(userIds.map(id => refreshRoleWithRetry(worlds, world.name, id)));
	if (updated.some(success => !success)) {
		return error("role update failed", 502);
	}
	return json({ email: target, role });
}

async function removeMember(c: Ctx): Promise<Response> {
	const { db, worlds } = c.env;
	const { world, email, parts } = c.var;
	let target: string;
	try {
		target = decodeURIComponent(parts[4]).toLowerCase();
	} catch {
		return error("bad request", 400);
	}
	if (target === world.owner_email) {
		return error("owner cannot be removed", 400);
	}
	const guard = { createdAt: world.createdAt, actorEmail: email };
	if (!(await db.deleteMember(world.name, target, guard))) {
		const denial = await worldWriteDenial(db, world.name, guard);
		if (denial) return denial;
	}
	const userIds = await db.userIds(target);
	const revoked = await Promise.all(userIds.map(id => revokeWithRetry(worlds, world.name, id)));
	if (revoked.some(success => !success)) {
		return error("revoke failed", 502);
	}
	return json({});
}

// ---- Skins -----------------------------------------------------------------

/** A verified user, or anyone when DEBUG=1 (stored under DEV_SKIN_USER). */
const skinIdentity: Middleware = async (c, next) => {
	const { user, open } = c.var;
	if (user && !user.emailVerified) return error("forbidden", 403);
	if (!user && !open) return error("unauthorized", 401);
	await next();
};

const skinUser = (c: Ctx): string => c.var.user?.id ?? DEV_SKIN_USER;

const skinRateLimit: Middleware = async (c, next) => {
	if (!(await c.var.limit("USER_LIMIT", skinUser(c)))) return limited();
	await next();
};

async function skinImage(c: Ctx): Promise<Response> {
	const { skins } = c.env;
	const match = /^([0-9a-f]{64})\.png$/.exec(c.var.parts[2]);
	if (!match) return error("ハッシュの形式が不正です", 400);
	if (!skins) return error("unavailable", 503);
	const object = await skins.get(skinObjectKey(match[1]));
	if (!object) return error("not found", 404);
	return new Response(await object.arrayBuffer(), {
		headers: {
			"Content-Type": "image/png",
			"Cache-Control": "private, max-age=31536000, immutable",
			"X-Content-Type-Options": "nosniff",
		},
	});
}

async function getSkin(c: Ctx): Promise<Response> {
	return json(await c.env.db.skin(skinUser(c)));
}

async function clearSkin(c: Ctx): Promise<Response> {
	const { db } = c.env;
	await db.clearSkin(skinUser(c));
	return json(await db.skin(skinUser(c)));
}

async function putSkin(c: Ctx): Promise<Response> {
	const { db, skins } = c.env;
	const { url, user } = c.var;
	const request = c.req.raw;
	const userId = skinUser(c);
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
		if (!skins) return error("unavailable", 503);
		const hash = await sha256Hex(png);
		try {
			await skins.put(skinObjectKey(hash), png);
		} catch (cause) {
			console.error("skin upload failed", cause);
			return error("skin upload failed", 500);
		}
		if (!user) await db.ensureDevUser();
		await db.setSkin(userId, "custom", model, hash);
		return json(await db.skin(userId));
	}
	const input = await body(request);
	const kind = input?.kind;
	if (kind !== "steve" && kind !== "alex") {
		return error("種類は steve または alex を指定してください", 400);
	}
	const model: SkinModel = kind === "alex" ? "slim" : "classic";
	if (!user) await db.ensureDevUser();
	await db.setSkin(userId, kind, model, null);
	return json({ kind, model, hash: null });
}

// ---- Routes ----------------------------------------------------------------
//
// Hono runs the handlers that match a request in the order they are registered
// here, so the order of this table is the order of the checks. A path with no
// route falls through the middleware that matches it and ends as 404.
//
// Paths are matched as sent: no percent-decoding, and no trailing slash. A
// world name is therefore only ever accepted in its one canonical spelling.

const app = new Hono<AppEnv>({ getPath: request => new URL(request.url).pathname });

app.notFound(() => error("not found", 404));
// An uncaught exception is the runtime's to report, as it was before Hono.
app.onError(cause => {
	throw cause;
});

app.use(setup);

// Development only. Registered before the rate limit, which they do not spend.
for (const action of ["disconnect", "evict", "gamemode"] as const) {
	app.all(`/api/debug/${action}`, c => debugWorld(c, action));
}
app.all("/api/debug/scenario", debugScenario);

app.use("/ws/:name", webSocketOrigin);
app.use(rateLimitAndOrigin);

app.all("/api/auth/*", authRoute);

// Everything below needs to know who is asking.
for (const path of ["/api/me", "/api/skin", "/api/skins/*", "/api/worlds/*", "/ws/:name"]) {
	app.use(path, withSession);
}

app.get("/api/me", me);
app.all("/api/me", methodNotAllowed);

app.use("/api/skin", skinIdentity);
app.use("/api/skins/*", skinIdentity);
app.get("/api/skins/:file", skinImage);
app.all("/api/skins/:file", methodNotAllowed);
app.get("/api/skin", getSkin);
app.put("/api/skin", skinRateLimit, putSkin);
app.delete("/api/skin", skinRateLimit, clearSkin);
app.all("/api/skin", methodNotAllowed);

// These routes also accept the operator token, so they do their own authorization.
app.get("/api/worlds/:name/metrics", metrics);
app.all("/api/worlds/:name/metrics", methodNotAllowed);
app.all("/api/worlds/:name/backups", c => worldBackups(c));
app.all("/api/worlds/:name/backups/:id", c => worldBackups(c, true));
app.all("/ws/:name", enterWorld);

app.use("/api/worlds/:name/*", validWorldName);
// Development: any world can be described without signing in.
app.get("/api/worlds/:name", async (c, next) => {
	if (!c.var.open) return next();
	const name = c.var.parts[2];
	return json({ name, role: "operator", owner: false, gameMode: await c.env.worlds.getByName(name).getGameMode() });
});
app.use("/api/worlds/*", requireAccount);

app.get("/api/worlds", listWorlds);
app.post("/api/worlds", createWorld);
app.all("/api/worlds", methodNotAllowed);

app.delete("/api/worlds/:name", deleteWorld);
for (const path of ["/api/worlds/:name", "/api/worlds/:name/members", "/api/worlds/:name/members/:email"]) {
	app.use(path, worldMember);
}
app.get("/api/worlds/:name", worldInfo);
app.patch("/api/worlds/:name", requireOperator, changeGameMode);
app.all("/api/worlds/:name", methodNotAllowed);

app.use("/api/worlds/:name/members", requireOperator);
app.use("/api/worlds/:name/members/:email", requireOperator);
app.get("/api/worlds/:name/members", listMembers);
app.post("/api/worlds/:name/members", putMember);
app.all("/api/worlds/:name/members", methodNotAllowed);
app.delete("/api/worlds/:name/members/:email", removeMember);
app.all("/api/worlds/:name/members/:email", methodNotAllowed);

export async function handle(request: Request, deps: RouterDeps): Promise<Response> {
	return app.fetch(request, deps);
}
