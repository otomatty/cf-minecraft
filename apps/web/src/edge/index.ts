/// <reference types="vite/client" />

import { WorkerEntrypoint } from "cloudflare:workers";
import { ChunkGenCore, Generator } from "../shared/server-core.ts";
import serverWasm from "../wasm/server.wasm";
import { isolateId } from "./isolate.ts";

let chunkGenerator: ChunkGenCore | undefined;

/** A generated chunk and the isolate that generated it (issue #76). */
export interface GeneratedChunk {
	bytes: Uint8Array;
	isolate: string;
}

export class ChunkGen extends WorkerEntrypoint {
	async generate(seed: string, generator: number, cx: number, cz: number): Promise<GeneratedChunk> {
		if (typeof seed !== "string" || !/^-?\d{1,19}$/.test(seed)) throw new Error("Invalid seed");
		const value = BigInt(seed);
		if (BigInt.asIntN(64, value) !== value) throw new Error("Seed outside i64");
		if (!Object.values(Generator).some(known => known === generator)) throw new Error("Invalid generator");
		// Match the ~30 million block movement boundary, allowing the maximum
		// view distance (12 chunks) beyond the last valid player column.
		if (![cx, cz].every(n => Number.isInteger(n) && Math.abs(n) <= 1_875_011)) throw new Error("Invalid chunk coordinates");
		chunkGenerator ??= ChunkGenCore.fromModule(serverWasm);
		return { bytes: chunkGenerator.generate(value, generator, cx, cz), isolate: isolateId() };
	}
}

import { createAuth, hasAuthSecrets } from "./auth.ts";
import { listBackups } from "./backup.ts";
import { createDB } from "./db.ts";
import { developmentMigrations } from "./dev-migrations.ts";
import { createLimiter } from "./ratelimit.ts";
import { handle, json } from "./router.ts";
import { verifyTurnstile } from "./turnstile.ts";

export { WorldDO } from "./world-do.ts";

const migrateDevelopmentDB = developmentMigrations(() =>
	import.meta.glob<string>("../../migrations/*.sql", { eager: true, import: "default", query: "?raw" }),
);

export default {
	async fetch(request, env, ctx): Promise<Response> {
		const migrations = migrateDevelopmentDB(env);
		if (migrations && !await migrations) return json({ error: "database initialization failed" }, 503);
		// Development worlds can run without auth secrets.
		let auth: ReturnType<typeof createAuth> | undefined;
		const getAuth = () => auth ??= createAuth(env, new URL(request.url).origin);
		const bucket = env.BACKUPS;
		return handle(request, {
			env,
			worlds: ctx.exports.WorldDO,
			db: createDB(env.DB),
			limiter: createLimiter(env),
			auth: {
				handler: request => hasAuthSecrets(env) ? getAuth().handler(request) : Promise.resolve(json({ error: "unavailable" }, 503)),
				getSession: request => getAuth().api.getSession({ headers: request.headers }),
			},
			turnstile: (token, ip) => verifyTurnstile(env.TURNSTILE_SECRET_KEY, token, ip),
			skins: env.SKINS,
			backups: bucket ? {
				list: prefix => listBackups(bucket, prefix),
				get: key => bucket.get(key),
			} : undefined,
		});
	},
} satisfies ExportedHandler<Env>;
