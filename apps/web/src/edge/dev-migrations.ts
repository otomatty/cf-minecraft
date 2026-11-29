// Keep this table compatible with cf and Wrangler's D1 migration history.
const createHistory = `CREATE TABLE IF NOT EXISTS d1_migrations (
	id INTEGER PRIMARY KEY AUTOINCREMENT,
	name TEXT UNIQUE,
	applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP NOT NULL
)`;

// D1 prepares one statement at a time. Treat quoted text and comments as whole
// tokens so their semicolons do not split a statement.
function migrationStatements(sql: string): string[] {
	const statements: string[] = [];
	const tokens = /--[^\r\n]*|\/\*[\s\S]*?\*\/|'(?:''|[^'])*'|"(?:""|[^"])*"|`(?:``|[^`])*`|\[[^\]]*\]|[\w]+|[^\s]/g;
	let start: number | undefined;
	let prefix: string[] = [];
	let previous = "";
	let beforePrevious = "";
	for (const match of sql.matchAll(tokens)) {
		const token = match[0];
		if (token.startsWith("--") || token.startsWith("/*")) continue;
		if (token === ";") {
			const trigger = /^CREATE (?:TEMP(?:ORARY)? )?TRIGGER\b/.test(prefix.join(" "));
			if (!trigger || (beforePrevious === ";" && previous === "END")) {
				if (start !== undefined) statements.push(sql.slice(start, match.index + 1));
				start = undefined;
				prefix = [];
			}
		} else {
			start ??= match.index;
			if (prefix.length < 3) prefix.push(token.toUpperCase());
		}
		beforePrevious = previous;
		previous = token.toUpperCase();
	}
	if (start !== undefined) statements.push(sql.slice(start).trimEnd());
	return statements;
}

async function applyMigrations(db: D1Database, loadSources: () => Record<string, string>): Promise<void> {
	const sources = loadSources();
	await db.prepare(createHistory).run();
	const { results } = await db.prepare("SELECT name FROM d1_migrations").all<{ name: string }>();
	const applied = new Set(results.map(row => row.name));
	for (const path of Object.keys(sources).sort()) {
		const name = path.slice(path.lastIndexOf("/") + 1);
		if (applied.has(name)) continue;
		const statements = migrationStatements(sources[path]).map(sql => db.prepare(sql));
		statements.push(db.prepare("INSERT INTO d1_migrations (name) VALUES (?)").bind(name));
		// Roll back the entire file if any statement or the history insert fails.
		await db.batch(statements);
	}
}

export function developmentMigrations(loadSources: () => Record<string, string>) {
	let ready: Promise<boolean> | undefined;
	return ({ DEBUG, DB }: { DEBUG?: string; DB: D1Database }): Promise<boolean> | undefined => {
		if (DEBUG !== "1") return;
		return ready ??= applyMigrations(DB, loadSources).then(() => true, cause => {
			ready = undefined;
			console.error("development D1 migrations failed", cause);
			return false;
		});
	};
}
