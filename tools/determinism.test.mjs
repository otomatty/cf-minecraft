import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFile, mkdir, mkdtemp, open, readFile, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

test("--no-native reaches the WASM comparison when a stale native server exists", { skip: process.platform === "win32" }, async t => {
	const root = await mkdtemp(join(tmpdir(), "determinism-test-"));
	t.after(() => rm(root, { recursive: true, force: true }));
	await mkdir(join(root, "tools"));
	await mkdir(join(root, "target", "release"), { recursive: true });
	await symlink(fileURLToPath(new URL("../apps", import.meta.url)), join(root, "apps"));
	const script = join(root, "tools", "determinism.mjs");
	await copyFile(new URL("./determinism.mjs", import.meta.url), script);
	await writeFile(join(root, "target", "release", "native-server"), `#!/bin/sh
case "$1" in
villages2) echo 'unknown command: villages2' >&2; exit 1 ;;
*) echo '{}' ;;
esac
`, { mode: 0o755 });
	const args = [script, "--ticks", "1"];
	const native = spawnSync(process.execPath, args, { encoding: "utf8" });
	assert.equal(native.status, 1, native.stderr);
	assert.match(native.stderr, /unknown command: villages2/);
	// File output is synchronous even when the CLI exits for a missing second host.
	const logPath = join(root, "wasm.log");
	const log = await open(logPath, "w");
	try {
		const wasm = spawnSync(process.execPath, [...args, "--no-native"], { stdio: ["ignore", log.fd, log.fd] });
		const output = await readFile(logPath, "utf8");
		assert.equal(wasm.status, 2, output);
		assert.match(output, /villages2=[0-9a-f]{16}\s+wild=[0-9a-f]{16}\s+flora=[0-9a-f]{16}\s+node .* \(wasm\)/);
		assert.match(output, /need at least two hosts to compare/);
	} finally {
		await log.close();
	}
});
