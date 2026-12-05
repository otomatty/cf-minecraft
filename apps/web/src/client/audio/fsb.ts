export const MAX_FSB_BYTES = 4 * 1024 * 1024;
const MAX_SAMPLE_COUNT = 4_000_000;
const HEADER_BYTES = 60;
const FRAME_BYTES = 140;
const FRAME_SAMPLES = 256;
const SAMPLE_RATES = [4000, 8000, 11000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 96000];
const PREDICTORS = [[0, 0], [60, 0], [122, 60], [115, 52], [98, 55], [0, 0], [0, 0]];

export interface DecodedFsb {
	channels: Int16Array[];
	sampleRate: number;
	sampleCount: number;
	loop?: { start: number; end: number };
}

function decodeFrame(view: DataView, offset: number, output: Int16Array, start: number): void {
	const predictors = view.getUint32(offset, true);
	const scales = view.getUint32(offset + 4, true);
	let previous = view.getInt16(offset + 8, true);
	let older = view.getInt16(offset + 10, true);
	const count = Math.min(FRAME_SAMPLES, output.length - start);
	for (let group = 0; group * 32 < count; group++) {
		const [c1, c2] = PREDICTORS[((predictors >>> (group * 4)) & 15) % PREDICTORS.length];
		const scale = 1 << ((scales >>> (group * 4)) & 15);
		const end = Math.min(count, (group + 1) * 32);
		for (let i = group * 32; i < end; i++) {
			const packed = view.getUint8(offset + 12 + (i >> 1));
			const nibble = (packed >>> ((i & 1) * 4)) & 15;
			const delta = ((nibble << 28) >> 28) * scale;
			const prediction = (previous * c1 - older * c2) >> 6;
			const sample = Math.max(-32768, Math.min(32767, delta + prediction));
			output[start + i] = sample;
			older = previous;
			previous = sample;
		}
	}
}

/** Decode a single FSB5 sound into one signed PCM array per channel. */
export function decodeFsb(bytes: Uint8Array): DecodedFsb {
	if (bytes.length > MAX_FSB_BYTES) throw new Error("FSB5 input exceeds 4 MiB");
	if (bytes.length < HEADER_BYTES) throw new Error("Truncated FSB5 file header");
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	if (view.getUint32(0) !== 0x46534235) throw new Error("Invalid FSB5 magic");
	if (view.getUint32(4, true) !== 1) throw new Error("Unsupported FSB5 version (expected 1)");
	if (view.getUint32(8, true) !== 1) throw new Error("Expected exactly one sound in FSB5");
	const mode = view.getUint32(24, true);
	if (mode !== 2 && mode !== 16) throw new Error(`Unsupported FSB5 mode ${mode}`);

	const headerEnd = HEADER_BYTES + view.getUint32(12, true);
	const dataStart = headerEnd + view.getUint32(16, true);
	const dataBytes = view.getUint32(20, true);
	if (headerEnd < HEADER_BYTES + 8 || headerEnd > bytes.length) throw new Error("Invalid FSB5 sample header size");
	if (dataStart > bytes.length) throw new Error("FSB5 name table exceeds input size");
	if (dataStart + dataBytes > bytes.length) throw new Error("FSB5 data exceeds input size");

	const sampleHeader = view.getBigUint64(HEADER_BYTES, true);
	const rateCode = Number((sampleHeader >> 1n) & 15n);
	if (rateCode >= SAMPLE_RATES.length) throw new Error(`Invalid FSB5 sample rate code ${rateCode}`);
	let sampleRate = SAMPLE_RATES[rateCode];
	let channelCount = 1 + Number((sampleHeader >> 5n) & 1n);
	if (((sampleHeader >> 6n) & 0xfffffffn) !== 0n) throw new Error("Expected zero FSB5 data offset for a single sound");
	const sampleCount = Number(sampleHeader >> 34n);
	if (sampleCount > MAX_SAMPLE_COUNT) throw new Error("FSB5 sample count exceeds 4,000,000 per channel");

	let moreChunks = Boolean(sampleHeader & 1n);
	let cursor = HEADER_BYTES + 8;
	let loop: DecodedFsb["loop"];
	while (moreChunks) {
		if (cursor + 4 > headerEnd) throw new Error("Truncated FSB5 chunk header");
		const chunk = view.getUint32(cursor, true);
		moreChunks = Boolean(chunk & 1);
		const size = (chunk >>> 1) & 0xffffff;
		const type = chunk >>> 25;
		cursor += 4;
		if (cursor + size > headerEnd) throw new Error("FSB5 chunk exceeds sample header");
		switch (type) {
			case 1:
				if (size !== 1) throw new Error("Invalid FSB5 channel chunk size");
				channelCount = view.getUint8(cursor);
				break;
			case 2:
				if (size !== 4) throw new Error("Invalid FSB5 sample rate chunk size");
				sampleRate = view.getUint32(cursor, true);
				break;
			case 3:
				if (size !== 8) throw new Error("Invalid FSB5 loop chunk size");
				loop = { start: view.getUint32(cursor, true), end: view.getUint32(cursor + 4, true) };
				break;
		}
		cursor += size;
	}
	if (sampleRate === 0) throw new Error("Missing or invalid FSB5 sample rate");
	if (channelCount !== 1 && channelCount !== 2) throw new Error(`Unsupported FSB5 channel count ${channelCount}`);

	const frameCount = Math.ceil(sampleCount / FRAME_SAMPLES);
	const bytesPerChannel = mode === 2 ? sampleCount * 2 : frameCount * FRAME_BYTES;
	if (bytesPerChannel * channelCount > dataBytes) throw new Error("FSB5 data is too short for the declared sample count");

	const channels = Array.from({ length: channelCount }, () => new Int16Array(sampleCount));
	if (mode === 2) {
		let offset = dataStart;
		for (let i = 0; i < sampleCount; i++) {
			for (const channel of channels) {
				channel[i] = view.getInt16(offset, true);
				offset += 2;
			}
		}
	} else {
		let offset = dataStart;
		for (let frame = 0; frame < frameCount; frame++) {
			for (const channel of channels) {
				decodeFrame(view, offset, channel, frame * FRAME_SAMPLES);
				offset += FRAME_BYTES;
			}
		}
	}
	return { channels, sampleRate, sampleCount, loop };
}
