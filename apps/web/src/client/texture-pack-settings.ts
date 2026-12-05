import { effectNames, MAX_EFFECT_FRAMES, importTexturePack, isPackVersion, packArtDimensions, packLabel, packMissingNotice, type PackProgress, type TexturePack } from "./texture-pack.ts";
import { MAX_FSB_BYTES } from "./audio/fsb.ts";
import { MAX_PACK_SOUND_BYTES, MAX_SOUND_VARIANTS, soundRanges, type PackSounds } from "./audio/pack-sounds.ts";
import { entityAssetKeys } from "./mobs/catalog.ts";
import { validMobAsset } from "./mobs/model.ts";
import { TEX_SIZE, WATER_FRAME_COUNT, type TextureLayout } from "./textures.ts";

const storageError = "テクスチャをこのブラウザに保存できません。サイトデータの保存を許可して、もう一度お試しください。";

function installedSounds(value: unknown): PackSounds | undefined {
	if (!(value instanceof Map)) return;
	const bytesSeen = new Set<Uint8Array>();
	let size = 0;
	for (const [event, variants] of value) {
		if (typeof event !== "string" || !/^\S+$/.test(event) || !Array.isArray(variants) ||
			!variants.length || variants.length > MAX_SOUND_VARIANTS) return;
		for (const variant of variants) {
			if (!variant || typeof variant !== "object") return;
			const { bytes, volume, pitch, weight } = variant;
			const within = (input: unknown, [min, max]: readonly [number, number]) =>
				typeof input === "number" && input >= min && input <= max;
			if (!(bytes instanceof Uint8Array) || !bytes.length || bytes.length > MAX_FSB_BYTES ||
				!within(volume, soundRanges.volume) || !within(pitch, soundRanges.pitch) ||
				!within(weight, soundRanges.weight)) return;
			if (bytesSeen.has(bytes)) continue;
			bytesSeen.add(bytes);
			size += bytes.length;
			if (size > MAX_PACK_SOUND_BYTES) return;
		}
	}
	return value;
}

export function installedPack(value: unknown, names: readonly string[]): TexturePack | undefined {
	const pack = (value as { pack?: Partial<TexturePack> } | null)?.pack;
	if (!isPackVersion(pack?.version) || !(pack.tiles instanceof Map) || !pack.tiles.size ||
		!(pack.waterFrames instanceof Map) || !(pack.art instanceof Map) ||
		!(pack.entities instanceof Map) || !(pack.effects instanceof Map)) return;
	const { requested } = pack;
	if (requested !== undefined) {
		// Historical keys may no longer exist in the current layout.
		if (!Array.isArray(requested) || new Set(requested).size !== requested.length) return;
		for (const key of requested) {
			if (typeof key !== "string" || !/^(?:tile|art|entity|effect|sound):\S+$/.test(key)) return;
		}
	}
	const known = new Set(names);
	const validTile = (pixels: unknown): pixels is Uint8Array => pixels instanceof Uint8Array && pixels.length === TEX_SIZE ** 2 * 4;
	for (const [name, pixels] of pack.tiles) {
		if (!known.has(name) || !validTile(pixels)) return;
	}
	for (const [name, frames] of pack.waterFrames) {
		if ((name !== "water" && name !== "water_flow") || !Array.isArray(frames) || !frames.length ||
			frames.length > WATER_FRAME_COUNT || frames[0] !== pack.tiles.get(name)) return;
		for (const frame of frames) if (!validTile(frame)) return;
	}
	for (const name of ["water", "water_flow"]) {
		if (pack.tiles.has(name) && !pack.waterFrames.has(name)) return;
	}
	for (const [path, pixels] of pack.art) {
		const size = packArtDimensions.get(path);
		if (!size || !(pixels instanceof Uint8Array) || pixels.length !== size[0] * size[1] * 4) return;
	}
	for (const [key, asset] of pack.entities) {
		if (!entityAssetKeys.includes(key) || !validMobAsset(asset)) return;
	}
	for (const [key, frames] of pack.effects) {
		if (!effectNames.includes(key) || !Array.isArray(frames) || !frames.length ||
			frames.length > MAX_EFFECT_FRAMES || !Array.from(frames).every(validTile)) return;
	}
	const sounds = installedSounds(pack.sounds);
	return { version: pack.version, tiles: pack.tiles, waterFrames: pack.waterFrames, art: pack.art,
		entities: pack.entities, effects: pack.effects, ...(sounds === undefined ? {} : { sounds }),
		...(requested === undefined ? {} : { requested }) };
}

async function storedPack(names: readonly string[], next?: TexturePack): Promise<TexturePack | undefined> {
	try {
		const db = await new Promise<IDBDatabase>((resolve, reject) => {
			const open = indexedDB.open("cf-minecraft.texture-pack", 1);
			open.onupgradeneeded = () => open.result.createObjectStore("settings");
			open.onsuccess = () => resolve(open.result);
			open.onerror = () => reject(open.error);
			open.onblocked = () => {
				open.onsuccess = () => open.result.close();
				reject(new Error(storageError));
			};
		});
		try {
			return await new Promise<TexturePack | undefined>((resolve, reject) => {
				const tx = db.transaction("settings", "readwrite");
				const store = tx.objectStore("settings");
				let pack = next;
				tx.oncomplete = () => resolve(pack);
				tx.onabort = () => reject(tx.error);
				if (next) store.put({ pack: next }, "selection");
				else {
					const read = store.get("selection");
					read.onsuccess = () => {
						pack = installedPack(read.result, names);
						if (read.result !== undefined && !pack) store.delete("selection");
					};
				}
			});
		} finally { db.close(); }
	} catch {
		throw new Error(storageError);
	}
}

export function loadInstalledPack(names: readonly string[]): Promise<TexturePack | undefined> {
	return storedPack(names);
}

export async function installPack(file: File, layout: TextureLayout, onProgress?: PackProgress): Promise<TexturePack> {
	const pack = await importTexturePack(file, layout, onProgress);
	await storedPack(layout.names, pack);
	return pack;
}

export function setupTexturePack(
	panel: HTMLElement, layout: TextureLayout, initial: TexturePack, apply: (pack: TexturePack) => void,
): void {
	const file = panel.querySelector("input")!;
	const choose = panel.querySelector("button")!;
	const current = panel.querySelector("output")!;
	const message = panel.querySelector('[role="status"]')!;
	const missing = panel.querySelector<HTMLElement>("[data-pack-missing]")!;
	const showPack = (pack: TexturePack) => {
		current.textContent = packLabel(pack);
		missing.textContent = packMissingNotice(pack, layout.names);
		missing.hidden = !missing.textContent;
	};
	showPack(initial);
	choose.onclick = () => file.click();
	file.onchange = async () => {
		const chosen = file.files?.[0];
		if (!chosen || choose.disabled) return;
		file.value = "";
		choose.disabled = file.disabled = true;
		message.textContent = "テクスチャを取り出しています…";
		try {
			const pack = await installPack(chosen, layout, (done, total) => {
				if (total) message.textContent = `テクスチャを取り出しています… ${done} / ${total}`;
			});
			apply(pack);
			showPack(pack);
			message.textContent = "テクスチャを適用しました";
		} catch (error) {
			message.textContent = `テクスチャを変更できませんでした。${error instanceof Error ? error.message : ""}`;
		} finally {
			choose.disabled = file.disabled = false;
		}
	};
}
