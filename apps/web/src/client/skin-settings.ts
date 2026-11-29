import type { TexturePack } from "./texture-pack.ts";

type SkinKind = "steve" | "alex" | "custom";
type SkinModel = "classic" | "slim";
type Skin = { kind: SkinKind; model: SkinModel; hash: string | null };
type SkinImage = { png: Blob; face: HTMLCanvasElement };

async function skinFetch(path: string, init?: RequestInit, needsImageStorage = false): Promise<Response> {
	const response = await fetch(path, init).catch(() => {
		throw new Error("通信できません。再度お試しください");
	});
	if (response.ok) return response;
	const body = await response.json().catch(() => null) as { error?: unknown } | null;
	if (needsImageStorage && response.status === 503) {
		throw new Error("自分の画像は今は保存できません(サーバーの準備中)");
	}
	if (response.status === 401) throw new Error("タイトル画面でログインしてください");
	if (typeof body?.error === "string") throw new Error(body.error);
	throw new Error(`スキンの操作に失敗しました (${response.status})`);
}

function drawFace(canvas: HTMLCanvasElement, source: CanvasImageSource, scale = 1): void {
	const ctx = canvas.getContext("2d")!;
	const size = 8 * scale;
	ctx.clearRect(0, 0, canvas.width, canvas.height);
	ctx.imageSmoothingEnabled = false;
	ctx.drawImage(source, size, size, size, size, 0, 0, 64, 64);
	ctx.drawImage(source, 5 * size, size, size, size, 0, 0, 64, 64);
}

async function readImage(png: Blob): Promise<SkinImage> {
	if (png.size > 16 * 1024) throw new Error("画像は 16 KiB 以下である必要があります");
	const header = new DataView(await png.slice(0, 24).arrayBuffer());
	// PNG signature and the first chunk's IHDR fields precede the compressed pixels.
	if (header.byteLength < 24 || header.getBigUint64(0) !== 0x89504e470d0a1a0an ||
		header.getUint32(8) !== 13 || header.getUint32(12) !== 0x49484452) {
		throw new Error("PNG の画像を選んでください");
	}
	const width = header.getUint32(16), height = header.getUint32(20);
	if (width !== 64 || (height !== 64 && height !== 32)) {
		throw new Error("幅は 64、高さは 64 または 32 である必要があります");
	}
	const bitmap = await createImageBitmap(png).catch(() => {
		throw new Error("PNG の画像を読み込めません");
	});
	try {
		const face = document.createElement("canvas");
		face.width = face.height = 64;
		drawFace(face, bitmap);
		return { png, face };
	} finally {
		bitmap.close();
	}
}

export function setupSkinSettings(container: HTMLElement, getPack: () => TexturePack | undefined) {
	container.innerHTML = `
		<form class="skin-settings">
			<fieldset class="skin-fields" disabled>
				<legend>スキンの種類</legend>
				<div class="skin-options">
					<label><input type="radio" name="skin-kind" value="steve" checked /> スティーブ</label>
					<label><input type="radio" name="skin-kind" value="alex" /> アレックス</label>
					<label><input type="radio" name="skin-kind" value="custom" /> 自分の画像</label>
				</div>
				<div class="skin-custom" hidden>
					<label>PNG 画像 <input type="file" accept="image/png,.png" /></label>
					<label>腕の型
						<select name="skin-model">
							<option value="classic">太い腕(クラシック)</option>
							<option value="slim">細い腕(スリム)</option>
						</select>
					</label>
				</div>
				<canvas width="64" height="64" role="img" aria-label="スキンの顔の見本" hidden></canvas>
				<div class="skin-actions">
					<button class="btn green" type="submit" disabled>保存</button>
					<button class="btn outline" type="button">スティーブに戻す</button>
				</div>
			</fieldset>
			<p class="skin-note">スキンの変更は、次にワールドに入ったときから反映されます</p>
			<p role="status"></p>
		</form>`;
	const form = container.querySelector("form")!;
	const fields = form.querySelector("fieldset")!;
	const custom = form.querySelector<HTMLElement>(".skin-custom")!;
	const file = form.querySelector<HTMLInputElement>('input[type="file"]')!;
	const model = form.querySelector("select")!;
	const preview = form.querySelector("canvas")!;
	const save = form.querySelector<HTMLButtonElement>('button[type="submit"]')!;
	const reset = form.querySelector<HTMLButtonElement>('button[type="button"]')!;
	const status = form.querySelector<HTMLElement>('[role="status"]')!;
	const kinds = form.elements.namedItem("skin-kind") as RadioNodeList;
	const kind = () => kinds.value as SkinKind;

	let savedImage: SkinImage | undefined;
	let selectedImage: SkinImage | undefined;
	let fileError = "";
	let busy = false;

	function currentImage() {
		return file.files?.length ? selectedImage : savedImage;
	}

	function refreshPreview(): void {
		const choice = kind();
		custom.hidden = choice !== "custom";
		const image = currentImage();
		save.disabled = choice === "custom" && !image;
		preview.hidden = true;
		if (choice === "custom") {
			if (!image) return;
			const ctx = preview.getContext("2d")!;
			ctx.clearRect(0, 0, 64, 64);
			ctx.drawImage(image.face, 0, 0);
		} else {
			const asset = getPack()?.entities.get(choice === "alex" ? "player/slim" : "player");
			if (!asset) return;
			const { width, height, pixels } = asset.texture;
			const source = document.createElement("canvas");
			source.width = width;
			source.height = height;
			source.getContext("2d")!.putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height), 0, 0);
			drawFace(preview, source, width / asset.uvWidth);
		}
		preview.hidden = false;
	}

	function applySkin(skin: Skin): void {
		kinds.value = skin.kind;
		model.value = skin.model;
		file.value = "";
		selectedImage = undefined;
		fileError = "";
		refreshPreview();
	}

	function showError(error: unknown): void {
		status.textContent = error instanceof Error ? error.message : "スキンの操作に失敗しました";
	}

	async function run(task: () => Promise<void>): Promise<void> {
		if (busy) return;
		busy = fields.disabled = true;
		status.textContent = "";
		try {
			await task();
		} catch (error) {
			showError(error);
		} finally {
			busy = fields.disabled = false;
		}
	}

	function load(): Promise<void> {
		return run(async () => {
			const response = await skinFetch("/api/skin");
			const skin: Skin = await response.json();
			savedImage = undefined;
			applySkin(skin);
			if (skin.kind === "custom" && skin.hash) {
				const image = await skinFetch(`/api/skins/${skin.hash}.png`, undefined, true);
				savedImage = await readImage(await image.blob());
				refreshPreview();
			}
		});
	}

	form.querySelector(".skin-options")!.addEventListener("change", () => {
		refreshPreview();
		status.textContent = kind() === "custom" ? fileError : "";
	});
	file.addEventListener("change", async () => {
		const chosen = file.files?.[0];
		selectedImage = undefined;
		status.textContent = fileError = "";
		refreshPreview();
		if (!chosen) return;
		try {
			const image = await readImage(chosen);
			if (file.files?.[0] !== chosen) return;
			selectedImage = image;
		} catch (error) {
			if (file.files?.[0] !== chosen) return;
			fileError = error instanceof Error ? error.message : "PNG の画像を読み込めません";
			if (kind() === "custom" && !busy) status.textContent = fileError;
		}
		refreshPreview();
	});

	async function update(method: "PUT" | "DELETE"): Promise<void> {
		const choice = kind();
		const image = method === "PUT" && choice === "custom" ? currentImage() : undefined;
		if (method === "PUT" && choice === "custom" && !image) return;
		await run(async () => {
			const path = image ? `/api/skin?model=${model.value}` : "/api/skin";
			const body = image ? image.png : method === "PUT" ? JSON.stringify({ kind: choice }) : undefined;
			const headers = body === undefined ? undefined : { "Content-Type": image ? "image/png" : "application/json" };
			const response = await skinFetch(path, { method, body, headers }, Boolean(image));
			const skin: Skin = await response.json();
			savedImage = image;
			applySkin(skin);
			status.textContent = method === "DELETE" ? "スティーブに戻しました" : "スキンを保存しました";
		});
	}

	form.addEventListener("submit", event => {
		event.preventDefault();
		void update("PUT");
	});
	reset.addEventListener("click", () => { void update("DELETE"); });
	return { load, refreshPreview };
}
