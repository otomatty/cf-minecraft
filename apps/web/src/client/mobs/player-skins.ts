import { cubeFaces } from "./model.ts";

export const SKIN_SIZE = 64;
export const MAX_CUSTOM_SKINS = 64;
const RETRY_MS = 60_000;

// Origins of the six base-layer UV nets in the 64×64 layout.
const BASE_PARTS = {
	head: { uv: [0, 0], size: [8, 8, 8] },
	body: { uv: [16, 16], size: [8, 12, 4] },
	rightLeg: { uv: [0, 16], size: [4, 12, 4] },
	rightArm: { uv: [40, 16], size: [4, 12, 4] },
	leftLeg: { uv: [16, 48], size: [4, 12, 4] },
	leftArm: { uv: [32, 48], size: [4, 12, 4] },
} as const;

const baseFaces = (part: keyof typeof BASE_PARTS) =>
	cubeFaces({ origin: [0, 0, 0], ...BASE_PARTS[part] }).map(rect => rect!);
const baseRects = Object.keys(BASE_PARTS).flatMap(part => baseFaces(part as keyof typeof BASE_PARTS));

/** Expand the classic 64×32 layout and force opacity on the base faces. */
export function normalizeSkin(source: Uint8Array, height: number): Uint8Array<ArrayBuffer> {
	const pixels = new Uint8Array(SKIN_SIZE ** 2 * 4);
	pixels.set(source);
	const offset = (x: number, y: number) => (y * SKIN_SIZE + x) * 4;
	if (height === 32) {
		for (const [right, left] of [["rightLeg", "leftLeg"], ["rightArm", "leftArm"]] as const) {
			const from = baseFaces(right);
			for (const [face, [x, y, w, h]] of baseFaces(left).entries()) {
				// Swap the two sides and flip each face horizontally.
				const [sx, sy] = from[[2, 1, 0, 3, 4, 5][face]];
				for (let row = 0; row < h; row++) for (let col = 0; col < w; col++) {
					const start = offset(sx + w - 1 - col, sy + row);
					pixels.set(source.subarray(start, start + 4), offset(x + col, y + row));
				}
			}
		}
	}
	for (const [x, y, w, h] of baseRects) {
		for (let row = 0; row < h; row++) for (let col = 0; col < w; col++) {
			pixels[offset(x + col, y + row) + 3] = 255;
		}
	}
	return pixels;
}

async function decodeSkin(blob: Blob): Promise<{ pixels: Uint8Array<ArrayBuffer>; legacy: boolean }> {
	const bitmap = await createImageBitmap(blob);
	try {
		const { width, height } = bitmap;
		if (width !== SKIN_SIZE || (height !== SKIN_SIZE && height !== 32)) throw new Error("Invalid skin dimensions");
		let ctx: OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D | null =
			typeof OffscreenCanvas === "undefined" ? null : new OffscreenCanvas(width, height).getContext("2d");
		if (!ctx) {
			const canvas = document.createElement("canvas");
			canvas.width = width;
			canvas.height = height;
			ctx = canvas.getContext("2d");
		}
		if (!ctx) throw new Error("Skin canvas is unavailable");
		ctx.drawImage(bitmap, 0, 0);
		const pixels = normalizeSkin(new Uint8Array(ctx.getImageData(0, 0, width, height).data.buffer), height);
		return { pixels, legacy: height === 32 };
	} finally {
		bitmap.close();
	}
}

export interface SkinLayer {
	layer: number;
	legacy: boolean;
}

interface CachedSkin {
	layer: number;
	ready?: SkinLayer;
}

/** The cache owns the assignments of hashes to reusable GPU array layers. */
export class PlayerSkinCache {
	private readonly entries = new Map<string, CachedSkin>();
	private readonly failed = new Map<string, number>();
	private readonly freeLayers = Array.from({ length: MAX_CUSTOM_SKINS }, (_, i) => MAX_CUSTOM_SKINS - 1 - i);
	private readonly controller = new AbortController();
	private readonly upload: (layer: number, pixels: Uint8Array<ArrayBuffer>) => void;
	private readonly fetchImage: typeof fetch;
	private readonly decode: typeof decodeSkin;
	private readonly now: () => number;

	constructor(upload: (layer: number, pixels: Uint8Array<ArrayBuffer>) => void,
		fetchImage: typeof fetch = (...args) => fetch(...args), decode = decodeSkin, now = () => performance.now()) {
		this.upload = upload;
		this.fetchImage = fetchImage;
		this.decode = decode;
		this.now = now;
	}

	layersFor(hashes: ReadonlySet<string>): ReadonlyMap<string, SkinLayer> {
		const ready = new Map<string, SkinLayer>();
		if (this.controller.signal.aborted) return ready;
		const now = this.now();
		for (const [hash, retryAt] of this.failed) {
			if (now < retryAt) break;
			this.failed.delete(hash);
		}
		for (const hash of hashes) {
			const entry = this.entries.get(hash);
			if (entry) {
				this.entries.delete(hash);
				this.entries.set(hash, entry);
				if (entry.ready) ready.set(hash, entry.ready);
				continue;
			}
			if (this.failed.has(hash) || !/^[a-f0-9]{64}$/.test(hash)) continue;
			let layer = this.freeLayers.pop();
			if (layer === undefined) {
				for (const [unusedHash, unused] of this.entries) {
					// Pending loads reserve their layer. Current draws retain theirs until the next frame.
					if (!unused.ready || hashes.has(unusedHash)) continue;
					this.entries.delete(unusedHash);
					layer = unused.layer;
					break;
				}
			}
			if (layer === undefined) continue;
			const next = { layer };
			this.entries.set(hash, next);
			void this.load(hash, next);
		}
		return ready;
	}

	private async load(hash: string, entry: CachedSkin): Promise<void> {
		const { signal } = this.controller;
		try {
			const response = await this.fetchImage(`/api/skins/${hash}.png`, { signal });
			if (!response.ok) throw new Error(`Skin request failed (${response.status})`);
			const { pixels, legacy } = await this.decode(await response.blob());
			if (signal.aborted) return;
			this.upload(entry.layer, pixels);
			entry.ready = { layer: entry.layer, legacy };
		} catch {
			if (signal.aborted) return;
			this.entries.delete(hash);
			this.freeLayers.push(entry.layer);
			this.failed.set(hash, this.now() + RETRY_MS);
		}
	}

	dispose(): void {
		this.controller.abort();
		this.entries.clear();
		this.failed.clear();
	}
}
