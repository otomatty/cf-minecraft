import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { createDB, MAX_MEMBERS_PER_WORLD, MAX_WORLDS_PER_CREATOR } from "./db.ts";
import { emptyTestDB, testDB } from "./d1-shim.test.ts";
import { developmentMigrations } from "./dev-migrations.ts";

const migrationDir = new URL("../../migrations/", import.meta.url);
const migrationFiles = readdirSync(migrationDir).filter(name => name.endsWith(".sql")).sort();
const migrationSources = Object.fromEntries(migrationFiles.toReversed().map(name => [
	`../../migrations/${name}`, readFileSync(new URL(name, migrationDir), "utf8"),
]));
const loadMigrationSources = () => migrationSources;

function migrationHistory(fixture: ReturnType<typeof emptyTestDB>) {
	return fixture.sqlite.prepare("SELECT name FROM d1_migrations ORDER BY id").all().map(row => row.name);
}

test("development D1 initializes an empty database in order and shares the result across requests", async t => {
	const f = emptyTestDB();
	t.after(f.close);
	const migrate = developmentMigrations(loadMigrationSources);
	const env = { DEBUG: "1", DB: f.db };
	const first = migrate(env);
	assert.equal(migrate(env), first);
	assert.equal(await first, true);

	const tables = f.sqlite.prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name").all();
	assert.deepEqual(tables.map(row => row.name), [
		"account", "d1_migrations", "session", "skin", "sqlite_sequence", "user", "verification", "world", "world_member",
	]);
	assert.deepEqual(migrationHistory(f), ["0001_auth.sql", "0002_world_game_mode.sql", "0003_skin.sql"]);
	assert.deepEqual(await createDB(f.db).skin("dev"), { kind: "steve", model: "classic", hash: null });
	await createDB(f.db).ensureDevUser();

	const prepare = t.mock.method(f.db, "prepare");
	assert.equal(await migrate(env), true);
	assert.equal(prepare.mock.callCount(), 0);

	const batch = t.mock.method(f.db, "batch");
	assert.equal(await developmentMigrations(loadMigrationSources)(env), true);
	assert.equal(batch.mock.callCount(), 0);
	assert.deepEqual(migrationHistory(f), migrationFiles);
});

test("development D1 applies only files missing from the CLI migration history", async t => {
	const f = emptyTestDB();
	t.after(f.close);
	f.sqlite.exec(readFileSync(new URL(migrationFiles[0], migrationDir), "utf8"));
	f.sqlite.exec(`CREATE TABLE d1_migrations (
		id INTEGER PRIMARY KEY AUTOINCREMENT,
		name TEXT UNIQUE,
		applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP NOT NULL
	)`);
	f.sqlite.prepare("INSERT INTO d1_migrations (name) VALUES (?)").run(migrationFiles[0]);
	const batch = t.mock.method(f.db, "batch");
	assert.equal(await developmentMigrations(loadMigrationSources)({ DEBUG: "1", DB: f.db }), true);
	assert.equal(batch.mock.callCount(), 2);
	assert.deepEqual(migrationHistory(f), migrationFiles);
	assert.deepEqual(await createDB(f.db).skin("dev"), { kind: "steve", model: "classic", hash: null });
});

test("development D1 logs a failed batch and retries unapplied files on the next request", async t => {
	const f = emptyTestDB();
	t.after(f.close);
	const batch = f.db.batch.bind(f.db);
	t.mock.method(f.db, "batch", statements => {
		if (migrationHistory(f).length === 1) {
			return batch([...statements, f.db.prepare("SELECT * FROM missing_table")]);
		}
		return batch(statements);
	});
	const errors = t.mock.method(console, "error", () => {});
	const migrate = developmentMigrations(loadMigrationSources);
	const env = { DEBUG: "1", DB: f.db };
	assert.equal(await migrate(env), false);
	assert.deepEqual(migrationHistory(f), [migrationFiles[0]]);
	assert.equal(errors.mock.callCount(), 1);
	assert.ok(!f.sqlite.prepare("PRAGMA table_info(world)").all().some(row => row.name === "game_mode"));
	f.db.batch.mock.restore();
	assert.equal(await migrate(env), true);
	assert.deepEqual(migrationHistory(f), migrationFiles);
});

test("production D1 skips the development migration runner", t => {
	const f = emptyTestDB();
	t.after(f.close);
	const prepare = t.mock.method(f.db, "prepare");
	const load = t.mock.fn(loadMigrationSources);
	const migrate = developmentMigrations(load);
	assert.equal(migrate({ DEBUG: "0", DB: f.db }), undefined);
	assert.equal(migrate({ DB: f.db }), undefined);
	assert.equal(prepare.mock.callCount(), 0);
	assert.equal(load.mock.callCount(), 0);
});

test("migration, atomic creation, membership queries, and world quota", async t => {
	const fixture = testDB();
	t.after(fixture.close);
	fixture.user("owner", "owner@example.com");
	const db = createDB(fixture.db);
	for (let i = 0; i < MAX_WORLDS_PER_CREATOR; i++) {
		assert.equal(await db.createWorld(`world-${i}`, "owner", "owner@example.com"), "created");
	}
	assert.equal(await db.createWorld("extra", "owner", "owner@example.com"), "limit");
	assert.equal(await db.world("extra"), null);
	assert.equal((await db.worlds("owner", "owner@example.com")).length, 5);
	assert.deepEqual(await db.member("world-0", "owner@example.com"), { role: "operator" });
	assert.equal((await db.world("world-0"))?.owner_email, "owner@example.com");
});

test("duplicate creation is rolled back and foreign keys cascade", async t => {
	const f = testDB();
	t.after(f.close);
	f.user("o", "o@example.com");
	f.user("p", "p@example.com");
	const db = createDB(f.db);
	assert.equal(await db.createWorld("lobby", "o", "o@example.com"), "created");
	assert.equal(await db.createWorld("lobby", "p", "p@example.com"), "exists");
	assert.equal(await db.member("lobby", "p@example.com"), null);
	f.sqlite.prepare('DELETE FROM "user" WHERE id = ?').run("o");
	assert.equal(await db.world("lobby"), null);
	assert.deepEqual(await db.members("lobby"), []);
});

test("game mode migration defaults legacy worlds and stores mode changes", async t => {
	const f = testDB(sqlite => {
		sqlite.exec(`INSERT INTO "user"(id, name, email, emailVerified, createdAt, updatedAt)
			VALUES ('owner', 'owner', 'owner@example.com', 1, 0, 0);
			INSERT INTO world(name, owner_id, created_at) VALUES ('legacy', 'owner', 0);`);
	});
	t.after(f.close);
	const db = createDB(f.db);
	assert.equal((await db.world("legacy"))?.gameMode, "creative");
	assert.equal((await db.world("legacy"))?.gameModeRevision, 0);
	assert.equal((await db.world("legacy"))?.createdAt, 0);
	assert.equal(await db.createWorld("new", "owner", "owner@example.com", "survival"), "created");
	assert.equal((await db.world("new"))?.gameMode, "survival");
	assert.equal((await db.world("new"))?.gameModeRevision, 1);
	assert.deepEqual(await db.worlds("owner", "owner@example.com"), [
		{ name: "new", role: "operator", owner: true, gameMode: "survival", gameModeRevision: 1 },
	]);
	assert.equal(await db.setWorldGameMode("legacy", "survival"), 1);
	assert.equal((await db.world("legacy"))?.gameModeRevision, 1);
	assert.equal(await db.setWorldGameMode("new", "creative"), 2);
	assert.equal((await db.world("new"))?.gameMode, "creative");
	assert.equal((await db.world("new"))?.gameModeRevision, 2);
	assert.equal(await db.setWorldGameMode("new", "creative"), 3);
	assert.equal((await db.world("new"))?.gameMode, "creative");
	assert.equal((await db.world("new"))?.gameModeRevision, 3);
	assert.deepEqual(await db.worlds("owner", "owner@example.com"), [
		{ name: "new", role: "operator", owner: true, gameMode: "creative", gameModeRevision: 3 },
	]);
	assert.throws(() => f.sqlite.exec("UPDATE world SET game_mode = 'invalid'"), /CHECK constraint failed/);
});

test("deleteWorld explicitly removes the world and its members", async t => {
	const f = testDB();
	t.after(f.close);
	f.user("o", "o@example.com");
	const db = createDB(f.db);
	assert.equal(await db.createWorld("lobby", "o", "o@example.com"), "created");
	assert.equal(await db.createWorld("other", "o", "o@example.com"), "created");
	assert.equal(await db.putMember("lobby", "p@example.com", "player"), true);
	f.sqlite.exec("PRAGMA foreign_keys = OFF");

	await db.deleteWorld("lobby");

	assert.equal(await db.world("lobby"), null);
	assert.deepEqual(await db.members("lobby"), []);
	assert.ok(await db.world("other"));
	assert.deepEqual(await db.members("other"), [{ email: "o@example.com", role: "operator" }]);
});

test("game mode changes increment past the stored revision and the optional floor", async t => {
	const f = testDB();
	t.after(f.close);
	f.user("o", "o@example.com");
	const db = createDB(f.db);
	assert.equal(await db.createWorld("lobby", "o", "o@example.com"), "created");
	assert.equal(await db.setWorldGameMode("lobby", "survival", 7), 8);
	assert.equal(await db.setWorldGameMode("lobby", "creative", 3), 9);
	assert.equal(await db.setWorldGameMode("lobby", "survival"), 10);
	assert.equal((await db.world("lobby"))?.gameModeRevision, 10);
	assert.equal((await db.world("lobby"))?.gameMode, "survival");
	await assert.rejects(db.setWorldGameMode("missing", "creative"), /game mode revision update failed/);
});

test("member cap permits updates, and deletion releases a slot", async t => {
	const f = testDB();
	t.after(f.close);
	f.user("o", "o@example.com");
	const db = createDB(f.db);
	await db.createWorld("lobby", "o", "o@example.com");
	for (let i = 1; i < MAX_MEMBERS_PER_WORLD; i++) {
		assert.equal(await db.putMember("lobby", `p${i}@example.com`, "player"), true);
	}
	assert.equal(await db.putMember("lobby", "extra@example.com", "player"), false);
	assert.equal(await db.putMember("lobby", "p1@example.com", "operator"), true);
	const world = await db.world("lobby");
	assert.ok(world);
	const guard = { createdAt: world.createdAt, actorEmail: "o@example.com" };
	assert.equal(await db.putMember("lobby", "extra@example.com", "player", guard), false);
	assert.equal(await db.putMember("lobby", "p1@example.com", "player", guard), true);
	await db.deleteMember("lobby", "p1@example.com");
	assert.equal(await db.putMember("lobby", "extra@example.com", "player"), true);
});

for (const state of ["current", "recreated", "demoted", "removed"] as const) {
	test(`guarded management writes with the actor and world state ${state}`, async t => {
		let now = 1_000;
		t.mock.method(Date, "now", () => now);
		const f = testDB();
		t.after(f.close);
		f.user("owner", "owner@example.com");
		f.user("new-owner", "new-owner@example.com");
		const db = createDB(f.db);
		assert.equal(await db.createWorld("lobby", "owner", "owner@example.com"), "created");
		assert.equal((await db.world("lobby"))?.createdAt, now);
		const guard = { createdAt: now, actorEmail: "actor@example.com" };
		if (state === "recreated") {
			await db.deleteWorld("lobby");
			now++;
			assert.equal(await db.createWorld("lobby", "new-owner", "new-owner@example.com"), "created");
			assert.equal((await db.world("lobby"))?.createdAt, now);
		}
		await db.putMember("lobby", guard.actorEmail, "operator");
		await db.putMember("lobby", "target@example.com", "player");
		if (state === "demoted") await db.putMember("lobby", guard.actorEmail, "player");
		if (state === "removed") await db.deleteMember("lobby", guard.actorEmail);

		const allowed = state === "current";
		assert.equal(await db.putMember("lobby", "invite@example.com", "player", guard), allowed);
		assert.equal(await db.putMember("lobby", "target@example.com", "operator", guard), allowed);
		assert.deepEqual(await db.member("lobby", "target@example.com"), { role: allowed ? "operator" : "player" });
		assert.equal(await db.deleteMember("lobby", "target@example.com", guard), allowed);
		assert.equal(await db.deleteMember("lobby", "missing@example.com", guard), false);
		assert.equal(await db.setWorldGameMode("lobby", "survival", 7, guard), allowed ? 8 : null);

		assert.deepEqual(await db.member("lobby", "invite@example.com"), allowed ? { role: "player" } : null);
		assert.deepEqual(await db.member("lobby", "target@example.com"), allowed ? null : { role: "player" });
		const world = await db.world("lobby");
		assert.equal(world?.gameMode, allowed ? "survival" : "creative");
		assert.equal(world?.gameModeRevision, allowed ? 8 : 1);
	});
}

test("skin defaults to steve and stores one row per user", async t => {
	const f = testDB();
	t.after(f.close);
	f.user("owner", "owner@example.com");
	f.user("other", "other@example.com");
	const db = createDB(f.db);
	assert.deepEqual(await db.skin("owner"), { kind: "steve", model: "classic", hash: null });
	const hash = "ab".repeat(32);
	await db.setSkin("owner", "custom", "slim", hash);
	assert.deepEqual(await db.skin("owner"), { kind: "custom", model: "slim", hash });
	await db.setSkin("other", "custom", "classic", hash);
	await db.setSkin("owner", "alex", "slim", null);
	assert.deepEqual(await db.skin("owner"), { kind: "alex", model: "slim", hash: null });
	assert.deepEqual(await db.skin("other"), { kind: "custom", model: "classic", hash });
	await db.clearSkin("other");
	assert.deepEqual(await db.skin("other"), { kind: "steve", model: "classic", hash: null });
	f.sqlite.prepare('DELETE FROM "user" WHERE id = ?').run("owner");
	assert.deepEqual(await db.skin("owner"), { kind: "steve", model: "classic", hash: null });
	assert.throws(() => f.sqlite.exec("INSERT INTO skin(user_id, kind, model, image_hash, updated_at) VALUES ('other', 'steve', 'slim', NULL, 0)"));
	assert.throws(() => f.sqlite.exec(`INSERT INTO skin(user_id, kind, model, image_hash, updated_at) VALUES ('other', 'custom', 'classic', '${"zz".repeat(32)}', 0)`));
});
