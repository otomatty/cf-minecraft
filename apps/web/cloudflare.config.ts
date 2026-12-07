import { bindings, defineConfig, exports } from "cf/config";
import * as entrypoint from "./src/edge/index.ts" with { type: "cf-worker" };

export default defineConfig(({ mode }) => ({
	worker: {
		name: "edgeblocks",
		compatibilityDate: "2026-11-04",
		entrypoint,
		// Everything else is a static asset (the game client).
		assets: { runWorkerFirst: ["/api/*", "/ws/*"] },
		env: {
			// Debug endpoints burn CPU on request; they exist in development only.
			GEN_OFFLOAD: bindings.text("1"),
			DEBUG: bindings.text(mode === "development" ? "1" : "0"),
			// Operator access for production probes.
			ACCESS_TOKEN: bindings.secret(),
			DB: bindings.d1({ name: "cf-minecraft" }),
			SKINS: bindings.r2({ name: "cf-minecraft-skins" }),
			BACKUPS: bindings.r2({ name: "cf-minecraft-backups" }),
			METRICS: bindings.analyticsEngineDataset({ name: "cf_minecraft_world" }),
			// Tags metrics with the deployed version, to compare offload on and off (issue #76).
			VERSION: bindings.versionMetadata(),
			IP_LIMIT: bindings.rateLimit({ namespace: "1001", simple: { limit: 120, period: 60 } }),
			AUTH_LIMIT: bindings.rateLimit({ namespace: "1002", simple: { limit: 20, period: 60 } }),
			USER_LIMIT: bindings.rateLimit({ namespace: "1003", simple: { limit: 30, period: 60 } }),
			BETTER_AUTH_SECRET: bindings.secret(),
			GOOGLE_CLIENT_ID: bindings.secret(),
			GOOGLE_CLIENT_SECRET: bindings.secret(),
			TURNSTILE_SECRET_KEY: bindings.secret(),
			TURNSTILE_SITE_KEY: bindings.secret(),
			WORLD_CREATORS: bindings.secret(),
		},
		exports: {
			ChunkGen: exports.worker(),
			WorldDO: exports.durableObject({ storage: "sqlite" }),
		},
	},
}));
