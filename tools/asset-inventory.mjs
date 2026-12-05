import { writeFile } from "node:fs/promises";
import { parseArgs } from "node:util";
import { loadOfficialPack, readOfficialPackInventory } from "../apps/web/test/official-pack.mjs";
import { renderInventory, summarizeInventory } from "./asset-inventory-report.mjs";

try {
	const { positionals: [path, ...extra], values: { out } } = parseArgs({
		allowPositionals: true,
		options: { out: { type: "string" } },
	});
	if (!path || extra.length || out === "") throw new Error("Usage: node tools/asset-inventory.mjs <zip> [--out docs/asset-inventory.md]");

	const usedPaths = new Set();
	const { file, pack } = await loadOfficialPack(path, name => usedPaths.add(name));
	const input = await readOfficialPackInventory(file);
	const markdown = renderInventory(pack.version, summarizeInventory({ ...input, usedPaths }));
	if (out === undefined) process.stdout.write(markdown);
	else await writeFile(out, markdown);
} catch (error) {
	console.error(error.message);
	process.exitCode = 1;
}
