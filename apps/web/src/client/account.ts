import { ClientCore, gameTextureLayout } from "./client-core.ts";
import { setupSkinSettings } from "./skin-settings.ts";
import { loadInstalledPack } from "./texture-pack-settings.ts";
import type { TexturePack } from "./texture-pack.ts";
import clientWasmUrl from "../wasm/client.wasm?url";

let pack: TexturePack | undefined;
const settings = setupSkinSettings(document.getElementById("skin-settings")!, () => pack);
void settings.load();
void ClientCore.load(clientWasmUrl)
	.then(core => loadInstalledPack(gameTextureLayout(core).names))
	.catch(() => undefined)
	.then(installed => {
		pack = installed;
		settings.refreshPreview();
	});
