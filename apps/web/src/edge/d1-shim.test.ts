import { DatabaseSync } from "node:sqlite";
import { readdirSync, readFileSync } from "node:fs";

export function testDB(beforeGameModeMigration?: (sqlite: DatabaseSync) => void) {
	const fixture = emptyTestDB();
	const migrations = new URL("../../migrations/", import.meta.url);
	for (const file of readdirSync(migrations).filter(name => name.endsWith(".sql")).sort()) {
		if (file === "0002_world_game_mode.sql") beforeGameModeMigration?.(fixture.sqlite);
		fixture.sqlite.exec(readFileSync(new URL(file, migrations), "utf8"));
	}
	return fixture;
}

export function emptyTestDB() {
	const sqlite = new DatabaseSync(":memory:");
	sqlite.exec("PRAGMA foreign_keys = ON");

	class Statement {
		sql: string;
		args: unknown[];

		constructor(sql: string, args: unknown[] = []) {
			this.sql = sql;
			this.args = args;
		}

		bind(...args: unknown[]) {
			return new Statement(this.sql, args);
		}

		async first(column?: string) {
			const row = sqlite.prepare(this.sql).get(...this.args) ?? null;
			return column && row ? row[column] : row ? { ...row } : null;
		}

		async all() {
			return {
				results: sqlite
					.prepare(this.sql)
					.all(...this.args)
					.map(row => ({ ...row })),
				success: true,
			};
		}

		async run() {
			return { success: true, meta: sqlite.prepare(this.sql).run(...this.args) };
		}
	}

	const db = {
		prepare: (sql: string) => new Statement(sql),
		async batch(statements: Statement[]) {
			sqlite.exec("BEGIN");
			try {
				const results = [];
				for (const statement of statements) {
					results.push(await statement.run());
				}
				sqlite.exec("COMMIT");
				return results;
			} catch (error) {
				sqlite.exec("ROLLBACK");
				throw error;
			}
		},
	} as unknown as D1Database;
	const user = (id: string, email: string) =>
		sqlite
			.prepare(
				'INSERT INTO "user"(id, name, email, emailVerified, createdAt, updatedAt) VALUES (?, ?, ?, 1, 0, 0)',
			)
			.run(id, id, email);
	return { db, sqlite, user, close: () => sqlite.close() };
}
