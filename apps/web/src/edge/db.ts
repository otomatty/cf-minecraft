export const MAX_WORLDS_PER_CREATOR = 5;
export const MAX_MEMBERS_PER_WORLD = 64;
/** Skin API identity when DEBUG=1 and there is no session. Not a WebSocket user. */
export const DEV_SKIN_USER = "dev";
export type Role = "operator" | "player";
export type GameMode = "creative" | "survival";
export type SkinKind = "steve" | "alex" | "custom";
export type SkinModel = "classic" | "slim";

export interface Skin {
	kind: SkinKind;
	model: SkinModel;
	hash: string | null;
}

const STEVE: Skin = { kind: "steve", model: "classic", hash: null };
const SKIN_HASH = /^[0-9a-f]{64}$/;

export function isSkin(kind: SkinKind, model: SkinModel, hash: string | null): boolean {
	if (kind === "steve") return model === "classic" && hash === null;
	if (kind === "alex") return model === "slim" && hash === null;
	return (model === "classic" || model === "slim") && hash !== null && SKIN_HASH.test(hash);
}

export interface World {
	name: string;
	owner_id: string;
	owner_email: string;
	createdAt: number;
	gameMode: GameMode;
	gameModeRevision: number;
}

export interface WorldWriteGuard {
	createdAt: number;
	actorEmail: string;
}

function worldWriteCondition(name: string, guard?: WorldWriteGuard) {
	if (!guard) return { sql: "", args: [] };
	return {
		sql: " AND EXISTS (SELECT 1 FROM world WHERE name = ? AND created_at = ?)" +
			" AND EXISTS (SELECT 1 FROM world_member WHERE world = ? AND email = ? AND role = 'operator')",
		args: [name, guard.createdAt, name, guard.actorEmail],
	};
}

export function createDB(db: D1Database) {
	const query = (sql: string, ...args: unknown[]) => db.prepare(sql).bind(...args);

	function setWorldGameMode(name: string, gameMode: GameMode, revisionFloor?: number): Promise<number>;
	function setWorldGameMode(name: string, gameMode: GameMode, revisionFloor: number | undefined, guard?: WorldWriteGuard): Promise<number | null>;
	async function setWorldGameMode(name: string, gameMode: GameMode, revisionFloor = 0, guard?: WorldWriteGuard): Promise<number | null> {
		const condition = worldWriteCondition(name, guard);
		const row = await query(
			`UPDATE world SET game_mode = ?, game_mode_revision = max(game_mode_revision, ?) + 1
			WHERE name = ?${condition.sql} RETURNING game_mode_revision AS gameModeRevision`,
			gameMode,
			revisionFloor,
			name,
			...condition.args,
		).first<{ gameModeRevision: number }>();
		if (!row && guard) return null;
		const revision = Number(row?.gameModeRevision);
		if (!Number.isSafeInteger(revision)) throw new Error("game mode revision update failed");
		return revision;
	}

	return {
		async sessionExists(id: string): Promise<boolean> {
			return (await query("SELECT id FROM session WHERE id = ?", id).first<{ id: string }>()) !== null;
		},
		async userIds(email: string) {
			const result = await query('SELECT id FROM "user" WHERE lower(email) = ?', email).all<{
				id: string;
			}>();
			return result.results.map(row => row.id);
		},
		async world(name: string) {
			const row = await query(
				"SELECT w.name, w.owner_id, lower(u.email) AS owner_email, w.created_at AS createdAt, w.game_mode AS gameMode, " +
					"w.game_mode_revision AS gameModeRevision FROM world w " +
					'JOIN "user" u ON u.id = w.owner_id WHERE w.name = ?',
				name,
			).first<World>();
			if (!row) return null;
			return { ...row, createdAt: Number(row.createdAt), gameModeRevision: Number(row.gameModeRevision) };
		},
		member: (name: string, email: string) =>
			query("SELECT role FROM world_member WHERE world = ? AND email = ?", name, email).first<{
				role: Role;
			}>(),
		async worlds(userId: string, email: string) {
			return (
				await query(
					"SELECT w.name, m.role, w.owner_id = ? AS owner, w.game_mode AS gameMode, " +
						"w.game_mode_revision AS gameModeRevision FROM world w " +
						"JOIN world_member m ON w.name = m.world WHERE m.email = ? ORDER BY w.name",
					userId,
					email,
				).all<{ name: string; role: Role; owner: number; gameMode: GameMode; gameModeRevision: number }>()
			).results.map(row => ({ ...row, owner: !!row.owner, gameModeRevision: Number(row.gameModeRevision) }));
		},
		async createWorld(
			name: string,
			userId: string,
			email: string,
			gameMode: GameMode = "creative",
		): Promise<"created" | "exists" | "limit"> {
			// Conditional writes enforce the quota within the D1 batch transaction.
			// Revision 1 is newer than a WorldDO that has not stored one (0), so the
			// mode chosen at creation is applied on the first join. Migrated rows stay at 0.
			try {
				const results = await db.batch([
					query(
						"INSERT INTO world(name, owner_id, created_at, game_mode, game_mode_revision) SELECT ?, ?, ?, ?, 1 " +
							"WHERE (SELECT count(*) FROM world WHERE owner_id = ?) < ?",
						name,
						userId,
						Date.now(),
						gameMode,
						userId,
						MAX_WORLDS_PER_CREATOR,
					),
					query(
						"INSERT INTO world_member(world, email, role, created_at) " +
							"SELECT name, ?, 'operator', ? FROM world " +
							"WHERE name = ? AND owner_id = ? AND changes() = 1",
						email,
						Date.now(),
						name,
						userId,
					),
				]);
				return results[0].meta.changes ? "created" : "limit";
			} catch (error) {
				if (await this.world(name)) {
					return "exists";
				}
				throw error;
			}
		},
		async deleteWorld(name: string): Promise<void> {
			await db.batch([
				query("DELETE FROM world_member WHERE world = ?", name),
				query("DELETE FROM world WHERE name = ?", name),
			]);
		},
		setWorldGameMode,
		async members(name: string) {
			return (
				await query(
					"SELECT email, role FROM world_member WHERE world = ? ORDER BY email",
					name,
				).all<{ email: string; role: Role }>()
			).results;
		},
		async putMember(name: string, email: string, role: Role, guard?: WorldWriteGuard): Promise<boolean> {
			const condition = worldWriteCondition(name, guard);
			const result = await query(
				`INSERT INTO world_member(world, email, role, created_at)
				SELECT ?, ?, ?, ? WHERE (EXISTS (SELECT 1 FROM world_member WHERE world = ? AND email = ?)
				OR (SELECT count(*) FROM world_member WHERE world = ?) < ?)${condition.sql}
				ON CONFLICT(world, email) DO UPDATE SET role = excluded.role`,
				name,
				email,
				role,
				Date.now(),
				name,
				email,
				name,
				MAX_MEMBERS_PER_WORLD,
				...condition.args,
			).run();
			return result.meta.changes > 0;
		},
		async deleteMember(name: string, email: string, guard?: WorldWriteGuard): Promise<boolean> {
			const condition = worldWriteCondition(name, guard);
			const result = await query(
				`DELETE FROM world_member WHERE world = ? AND email = ?${condition.sql}`,
				name,
				email,
				...condition.args,
			).run();
			return result.meta.changes > 0;
		},
		async skin(userId: string): Promise<Skin> {
			const row = await query(
				"SELECT kind, model, image_hash AS hash FROM skin WHERE user_id = ?",
				userId,
			).first<Skin>();
			return row ?? STEVE;
		},
		async setSkin(userId: string, kind: SkinKind, model: SkinModel, hash: string | null): Promise<void> {
			if (!isSkin(kind, model, hash)) throw new Error("invalid skin");
			await query(
				`INSERT INTO skin(user_id, kind, model, image_hash, updated_at) VALUES (?, ?, ?, ?, ?)
				ON CONFLICT(user_id) DO UPDATE SET
					kind = excluded.kind,
					model = excluded.model,
					image_hash = excluded.image_hash,
					updated_at = excluded.updated_at`,
				userId,
				kind,
				model,
				hash,
				Date.now(),
			).run();
		},
		async clearSkin(userId: string): Promise<void> {
			await query("DELETE FROM skin WHERE user_id = ?", userId).run();
		},
		async ensureDevUser() {
			await query(
				`INSERT INTO "user"(id, name, email, emailVerified, createdAt, updatedAt)
				SELECT ?, 'dev', 'dev@local', 1, 0, 0
				WHERE NOT EXISTS (SELECT 1 FROM "user" WHERE id = ?)`,
				DEV_SKIN_USER,
				DEV_SKIN_USER,
			).run();
		},
	};
}

export type WorldDB = ReturnType<typeof createDB>;
