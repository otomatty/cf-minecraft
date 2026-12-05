import type { DecodedFsb } from "./fsb.ts";

export const MAX_PACK_SOUND_BYTES = 24 * 1024 ** 2;
export const MAX_SOUND_VARIANTS = 8;
export const soundRanges = { volume: [0, 4], pitch: [0.25, 4], weight: [0.01, 100] } as const;

export interface PackSound {
	bytes: Uint8Array;
	volume: number;
	pitch: number;
	weight: number;
}

export type PackSounds = Map<string, PackSound[]>;

export function chooseSound<T extends Pick<PackSound, "weight">>(variants: readonly T[], random: number): T | undefined {
	let target = variants.reduce((total, variant) => total + variant.weight, 0) * random;
	for (const variant of variants) {
		target -= variant.weight;
		if (target < 0) return variant;
	}
	return variants.at(-1);
}

export function floatPcm(samples: Int16Array, factor: number): Float32Array<ArrayBuffer> {
	const output = new Float32Array(samples.length * factor);
	for (let i = 0; i < samples.length; i++) {
		const start = samples[i];
		const delta = (samples[i + 1] ?? start) - start;
		for (let j = 0; j < factor; j++) output[i * factor + j] = (start + delta * j / factor) / 32768;
	}
	return output;
}

export function playbackPcm({ channels, sampleRate, sampleCount }: DecodedFsb) {
	const factor = Math.max(1, Math.ceil(8000 / sampleRate));
	const length = sampleCount * factor;
	// Bound allocations even if an FSB declares a very low custom rate.
	if (!length || length > 12_000_000) throw new Error("Unsupported PCM playback length");
	return { channels: channels.map(channel => floatPcm(channel, factor)), sampleRate: sampleRate * factor, length };
}
