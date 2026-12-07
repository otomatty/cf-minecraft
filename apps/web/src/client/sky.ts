// Presentation only; never used by the deterministic simulation. See docs/sky.md.
export type SkyColor = readonly [number, number, number];
export const DEFAULT_BRIGHTNESS = 50;
export const BLOCK_LIGHT_TINT = [1, 0.9, 0.76] as const;
const clamp = (x: number) => Math.max(0, Math.min(1, x));
const mod = (x: number, n: number) => ((x % n) + n) % n;

export function celestialAngle(dayTime: number): number {
	const f = mod(dayTime / 24000 - 0.25, 1);
	return f + (1 - (Math.cos(f * Math.PI) + 1) / 2 - f) / 3;
}

/** Extrapolate between 1-second time packets at 20 TPS, freezing on a stale connection. */
export function partialDayTicks(now: number, receivedAt: number, connected: boolean): number {
	return connected ? Math.max(0, Math.min(20, (now - receivedAt) / 50)) : 0;
}

/** Only nonnegative, exactly representable integer ticks are accepted from the URL. */
export function parseStartTime(value: string | null): number | null {
	if (value === null || !/^\d+$/.test(value)) return null;
	const tick = Number(value);
	return Number.isSafeInteger(tick) ? tick : null;
}

function overcast(color: SkyColor, mix: number): SkyColor {
	const gray = (0.3 * color[0] + 0.59 * color[1] + 0.11 * color[2]) * 0.6;
	return color.map(c => c + (gray - c) * mix) as [number, number, number];
}

export function skyState(dayTime: number, viewDistance = 8, rain = 0) {
	const angle = celestialAngle(dayTime);
	const sunHeight = Math.cos(angle * Math.PI * 2);
	const brightness = clamp(sunHeight * 2 + 0.5);
	const skyColor: SkyColor = [0x78 / 255 * brightness, 0xa7 / 255 * brightness, brightness];
	const baseFog = [0xc0 / 255 * (brightness * 0.94 + 0.06), 0xd8 / 255 * (brightness * 0.94 + 0.06), brightness * 0.91 + 0.09];
	const skyMix = 1 - Math.pow(0.25 + 0.75 * clamp(viewDistance / 32), 0.25);
	const fogColor = baseFog.map((c, i) => c + (skyColor[i] - c) * skyMix) as [number, number, number];
	const twilight = Math.abs(sunHeight) <= 0.4 ? sunHeight / 0.4 * 0.5 + 0.5 : 0;
	const band = Math.abs(sunHeight) <= 0.4 ? (1 - (1 - Math.sin(twilight * Math.PI)) * 0.99) ** 2 : 0;
	const sunsetColor: SkyColor = [0.7 + twilight * 0.3, 0.2 + twilight * twilight * 0.7, 0.2];
	return {
		angle, sunHeight,
		skyColor: rain === 0 ? skyColor : overcast(skyColor, 0.75 * rain),
		fogColor: rain === 0 ? fogColor : overcast(fogColor, 0.5 * rain),
		sunsetColor, sunsetStrength: band * (1 - rain),
		skyBrightness: brightness * (1 - 0.4 * rain),
		starBrightness: clamp(1 - (sunHeight * 2 + 0.25)) ** 2 * 0.5 * (1 - rain),
		celestial: 1 - rain,
		moonPhase: mod(Math.floor(dayTime / 24000), 8),
		// Sky contribution to the terrain lightmap, including moonlit nights.
		skylight: (0.18 + 0.82 * clamp(sunHeight * 2 + 0.2)) * (1 - rain * 5 / 16),
	};
}


export function lightCurve(level: number, brightness = DEFAULT_BRIGHTNESS): number {
	const x = level / 15;
	const q = x / (4 - 3 * x);
	const r = 1 - (1 - x) ** 3;
	return q + (r - q) * clamp(brightness / 100);
}

/** RGBA8 lightmap: x = block light, y = sky light. See docs/lighting.md.
 * Curve and colour mixing are presentation only; stored light stays integer.
 */
export function lightmap(skylight: number, brightness = DEFAULT_BRIGHTNESS): Uint8Array<ArrayBuffer> {
	const pixels = new Uint8Array(16 * 16 * 4);
	const curve = Array.from({ length: 16 }, (_, level) => lightCurve(level, brightness));
	for (let sky = 0; sky < 16; sky++) {
		const s = curve[sky] * clamp(skylight);
		for (let block = 0; block < 16; block++) {
			const b = curve[block];
			for (let channel = 0; channel < 3; channel++) {
				const warm = b * BLOCK_LIGHT_TINT[channel];
				const mixed = Math.max(s, warm) + 0.15 * Math.min(s, warm);
				pixels[(sky * 16 + block) * 4 + channel] = Math.round(255 * (0.04 + 0.96 * clamp(mixed)));
			}
			pixels[(sky * 16 + block) * 4 + 3] = 255;
		}
	}
	return pixels;
}
