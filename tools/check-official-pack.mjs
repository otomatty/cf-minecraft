import { loadOfficialPack } from "../apps/web/test/official-pack.mjs";
import { missingEntityArt, packArtDimensions } from "../apps/web/src/client/texture-pack.ts";
import { entityNames } from "../apps/web/src/client/mobs/catalog.ts";

function report(version, names, missing) {
	console.log(`Bedrock Samples v${version}`);
	console.log(`Resolved: ${names.length - missing.length}/${names.length}`);
	console.log(`Unresolved: ${missing.join(", ") || "none"}`);
	if (missing.length) process.exitCode = 1;
}

async function checkPack(path) {
	const { layout, pack } = await loadOfficialPack(path);
	const names = [...new Set(layout.names)];
	const art = [...packArtDimensions.keys()];
	const required = [...names, ...art, ...entityNames, "fire", "explosion"];
	const missingVisuals = missingEntityArt(pack);
	report(pack.version, required, [...names.filter(name => !pack.tiles.has(name)),
		...art.filter(path => !pack.art.has(path)).map(path => path + ".png"), ...missingVisuals]);
	console.log(`Cracks, sky and HUD: ${pack.art.size}/${art.length}`);
	for (const name of [...entityNames, "fire", "explosion"]) {
		console.log(`${name}: ${missingVisuals.includes(name) ? "missing" : "resolved"}`);
	}
}

const [path] = process.argv.slice(2);
if (process.argv.length !== 3) {
	console.error("Usage: node tools/check-official-pack.mjs <zip>");
	process.exitCode = 1;
} else {
	try {
		await checkPack(path);
	} catch (error) {
		console.error(error.message);
		process.exitCode = 1;
	}
}
