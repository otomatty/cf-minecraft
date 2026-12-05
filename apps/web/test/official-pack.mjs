import { openAsBlob } from "node:fs";
import { readFile } from "node:fs/promises";
import { basename } from "node:path";
import { inflateSync } from "node:zlib";
import { BlobReader, Uint8ArrayWriter, ZipReader } from "@zip.js/zip.js/lib/zip-core-custom.js";
import { MAX_FSB_BYTES } from "../src/client/audio/fsb.ts";
import { ClientCore, gameTextureLayout } from "../src/client/client-core.ts";
import { importTexturePack, parseAtlas, texturePackRoot } from "../src/client/texture-pack.ts";
import { TEX_SIZE } from "../src/client/textures.ts";
import { crc32 } from "../src/shared/world-archive.ts";

// Validate PNG payloads without the browser's image decoder.
function checkPng(bytes, width, height) {
	const png = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	const depth = png[24], color = png[25], interlace = png[28];
	const formats = new Map([[0, [1, 1, 2, 4, 8, 16]], [2, [3, 8, 16]], [3, [1, 1, 2, 4, 8]],
		[4, [2, 8, 16]], [6, [4, 8, 16]]]);
	const [channels, ...depths] = formats.get(color) ?? [];
	if (!depths.includes(depth) || png[26] || png[27] || interlace > 1) throw new Error("Invalid PNG format");
	const data = [];
	let palette = false, complete = false;
	for (let at = 8; at < png.length;) {
		const length = png.readUInt32BE(at), end = at + 8 + length;
		const kind = png.toString("latin1", at + 4, at + 8);
		if (crc32(png.subarray(at + 4, end)) !== png.readUInt32BE(end)) throw new Error("Invalid PNG CRC");
		if (kind === "PLTE") palette = length > 0 && length % 3 === 0 && length <= 768;
		else if (kind === "IDAT") data.push(png.subarray(at + 8, end));
		else if (kind === "IEND") complete = length === 0 && end + 4 === png.length;
		else if (kind !== "IHDR" && /^[A-Z]/.test(kind)) throw new Error(`Unknown critical PNG chunk: ${kind}`);
		at = end + 4;
	}
	if (!complete || !data.length || (color === 3 && !palette)) throw new Error("Incomplete PNG");
	const passes = interlace ? [[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4],
		[0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]] : [[0, 0, 1, 1]];
	const rows = passes.flatMap(([x, y, dx, dy]) => {
		const columns = Math.ceil((width - x) / dx);
		const count = Math.ceil((height - y) / dy);
		return columns > 0 && count > 0 ? Array(count).fill(1 + Math.ceil(columns * channels * depth / 8)) : [];
	});
	const size = rows.reduce((sum, row) => sum + row, 0);
	const filtered = inflateSync(Buffer.concat(data), { maxOutputLength: size });
	let offset = 0;
	for (const row of rows) {
		if (filtered[offset] > 4) throw new Error("Invalid PNG row filter");
		offset += row;
	}
	if (filtered.length !== size) throw new Error("Invalid PNG pixel data");
}

async function checkTile(bytes, width, frame) {
	if (frame === 0) {
		const height = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(20);
		checkPng(bytes, width, height);
	}
	return new Uint8Array(TEX_SIZE ** 2 * 4);
}

function checkArt(bytes, width, height) {
	checkPng(bytes, width, height);
	return new Uint8Array(width * height * 4);
}

export async function loadOfficialPack(path, onEntryRead) {
	const wasm = await readFile(new URL("../src/wasm/client.wasm", import.meta.url));
	const { instance } = await WebAssembly.instantiate(wasm, {});
	const layout = gameTextureLayout(new ClientCore(instance));
	const file = new File([await openAsBlob(path)], basename(path));
	const pack = await importTexturePack(file, layout, undefined, checkTile, checkArt, onEntryRead);
	return { file, layout, pack };
}

export async function readOfficialPackInventory(file) {
	const zip = new ZipReader(new BlobReader(file), { strictness: "strict", filenameValidation: "strict" });
	try {
		const paths = [];
		const files = new Map();
		for await (const entry of zip.getEntriesGenerator()) {
			if (entry.directory) continue;
			paths.push(entry.filename);
			if (!entry.symlink) files.set(entry.filename, entry);
		}
		const root = texturePackRoot(files);
		const readAtlas = async name => parseAtlas(await files.get(root + "resource_pack/textures/" + name + ".json")
			.getData(new Uint8ArrayWriter(), { checkSignature: true, useWebWorkers: false }));
		const terrain = await readAtlas("terrain_texture");
		const items = await readAtlas("item_texture");
		return { paths, root, terrain, items };
	} finally {
		await zip.close();
	}
}

export async function* readOfficialPackSounds(file) {
	const zip = new ZipReader(new BlobReader(file), { strictness: "strict", filenameValidation: "strict" });
	try {
		const entries = await zip.getEntries();
		const files = new Map(entries.filter(entry => !entry.directory && !entry.symlink).map(entry => [entry.filename, entry]));
		const prefix = texturePackRoot(files) + "resource_pack/sounds/";
		for (const [path, entry] of files) {
			if (!path.startsWith(prefix) || !path.endsWith(".fsb")) continue;
			yield [path.slice(prefix.length), async () => {
				if (entry.uncompressedSize > MAX_FSB_BYTES) throw new Error("FSB5 input exceeds 4 MiB");
				return entry.getData(new Uint8ArrayWriter(), { checkSignature: true, useWebWorkers: false });
			}];
		}
	} finally {
		await zip.close();
	}
}
