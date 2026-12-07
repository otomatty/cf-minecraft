import { S2C } from "./client-core.ts";

const SIDE = 128;
const AREA = SIDE * 2;
const HEADER_SIZE = 15;
export const FILLED_MAP_ITEM = 611;

type MapItem = { ax: number; az: number; pixels: Uint8Array };
type MapPatch = MapItem & { number: number; x0: number; z0: number; w: number; h: number };

export function decodeMapData(data: Uint8Array): MapPatch | undefined {
	if (data.length < HEADER_SIZE || data[0] !== S2C.MapData) return;
	const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
	const number = view.getUint16(1), ax = view.getInt32(3), az = view.getInt32(7);
	const x0 = data[11], z0 = data[12], w = data[13], h = data[14];
	if (!number || !w || !h || x0 + w > SIDE || z0 + h > SIDE || data.length !== HEADER_SIZE + w * h) return;
	return { number, ax, az, x0, z0, w, h, pixels: data.subarray(HEADER_SIZE) };
}

export function applyMapData(maps: Map<number, MapItem>, data: Uint8Array): void {
	const patch = decodeMapData(data);
	if (!patch) return;
	const { number, ax, az, x0, z0, w, h, pixels } = patch;
	if (w === SIDE && h === SIDE) {
		maps.set(number, { ax, az, pixels: pixels.slice() });
		return;
	}
	const map = maps.get(number);
	if (!map || map.ax !== ax || map.az !== az) return;
	for (let row = 0; row < h; row++) {
		map.pixels.set(pixels.subarray(row * w, (row + 1) * w), (z0 + row) * SIDE + x0);
	}
	// A new record tells the panel to repaint while retaining its pixel buffer.
	maps.set(number, { ...map });
}

type MapPlayer = { position: readonly number[]; yaw: number };

export class HeldMapPanel {
	readonly maps = new Map<number, MapItem>();
	private readonly panel: HTMLElement;
	private readonly context: CanvasRenderingContext2D;
	private readonly image: ImageData;
	private readonly rgba: Uint32Array;
	private readonly palette: Uint32Array;
	private readonly markers: HTMLElement[] = [];
	private painted: MapItem | undefined;
	private number: number | null = null;

	constructor(panel: HTMLElement, palette: Uint8Array<ArrayBuffer>) {
		this.panel = panel;
		this.context = panel.querySelector("canvas")!.getContext("2d")!;
		this.image = this.context.createImageData(SIDE, SIDE);
		this.rgba = new Uint32Array(this.image.data.buffer);
		this.palette = new Uint32Array(palette.buffer, palette.byteOffset, palette.byteLength / 4);
	}

	reset(): void {
		this.maps.clear();
		this.panel.hidden = true;
		this.painted = undefined;
		this.number = null;
	}

	setArt(background: string, icons: string): void {
		this.panel.style.backgroundImage = background;
		this.panel.style.setProperty("--map-icons", icons || "none");
		this.panel.toggleAttribute("data-map-icons", Boolean(icons));
	}

	update(number: number | null, visible: boolean, camera: { x: number; z: number; yaw: number }, players: readonly MapPlayer[]): void {
		this.panel.hidden = !visible || number === null;
		if (number === null) {
			this.number = null;
			return;
		}
		if (!visible) return;
		const map = this.maps.get(number);
		if (this.number !== number || this.painted !== map) {
			if (map) {
				for (let i = 0; i < this.rgba.length; i++) this.rgba[i] = this.palette[map.pixels[i]];
				this.context.putImageData(this.image, 0, 0);
			} else this.context.clearRect(0, 0, SIDE, SIDE);
			this.number = number;
			this.painted = map;
		}

		let count = 0;
		if (map && this.panel.hasAttribute("data-map-icons")) {
			const ox = map.ax * AREA, oz = map.az * AREA;
			for (const { position: [x, , z], yaw } of players) {
				const px = x - ox, pz = z - oz;
				if (insideMap(px, pz)) this.placeMarker(count++, px, pz, 0, 3, yaw + 180);
			}
			const px = camera.x - ox, pz = camera.z - oz;
			// The arrows point north in the sheet, and yaw 0 points south.
			if (insideMap(px, pz)) this.placeMarker(count++, px, pz, 0, 0, camera.yaw + 180);
			else this.placeMarker(count++, clampToMap(px), clampToMap(pz), 1, 2, 0);
		}
		while (this.markers.length > count) this.markers.pop()!.remove();
	}

	private placeMarker(index: number, x: number, z: number, row: number, col: number, angle: number): void {
		let marker = this.markers[index];
		if (!marker) {
			marker = document.createElement("span");
			marker.className = "held-map-marker";
			this.panel.append(marker);
			this.markers.push(marker);
		}
		marker.style.backgroundPosition = `${-col * 32}px ${-row * 32}px`;
		marker.style.transform = `translate(${x}px, ${z}px) rotate(${angle}deg)`;
	}
}

function insideMap(x: number, z: number): boolean {
	return x >= 0 && x < AREA && z >= 0 && z < AREA;
}

function clampToMap(value: number): number {
	return Math.max(0, Math.min(AREA, value));
}
