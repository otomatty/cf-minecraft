const FRAME_BYTES = 140;
const FRAME_SAMPLES = 256;
const PREDICTORS = [[0, 0], [60, 0], [122, 60], [115, 52], [98, 55]];

function packFsb(mode, data, {
	channelCount, sampleCount, sampleRate, rateCode = sampleRate === undefined ? 8 : 0, loop, name, chunks = [],
}) {
	const metadata = [...chunks];
	if (sampleRate !== undefined) {
		const payload = new Uint8Array(4);
		new DataView(payload.buffer).setUint32(0, sampleRate, true);
		metadata.push([2, payload]);
	}
	if (loop) {
		const payload = new Uint8Array(8);
		const view = new DataView(payload.buffer);
		view.setUint32(0, loop.start, true);
		view.setUint32(4, loop.end, true);
		metadata.push([3, payload]);
	}
	const headerSize = 8 + metadata.reduce((size, [, payload]) => size + 4 + payload.length, 0);
	const nameBytes = name === undefined ? undefined : new TextEncoder().encode(name);
	const nameSize = nameBytes ? 4 + nameBytes.length + 1 : 0;
	const bytes = new Uint8Array(60 + headerSize + nameSize + data.length);
	const view = new DataView(bytes.buffer);
	bytes.set([0x46, 0x53, 0x42, 0x35]);
	view.setUint32(4, 1, true);
	view.setUint32(8, 1, true);
	view.setUint32(12, headerSize, true);
	view.setUint32(16, nameSize, true);
	view.setUint32(20, data.length, true);
	view.setUint32(24, mode, true);
	const flags = (channelCount - 1) * 32 + rateCode * 2 + Number(metadata.length > 0);
	view.setBigUint64(60, (BigInt(sampleCount) << 34n) | BigInt(flags), true);
	let offset = 68;
	for (const [i, [type, payload]] of metadata.entries()) {
		const next = Number(i + 1 < metadata.length);
		view.setUint32(offset, type * 2 ** 25 + payload.length * 2 + next, true);
		bytes.set(payload, offset + 4);
		offset += 4 + payload.length;
	}
	if (nameBytes) {
		view.setUint32(offset, 4, true);
		bytes.set(nameBytes, offset + 4);
	}
	bytes.set(data, offset + nameSize);
	return bytes;
}

export function pcm16Fsb(channels, options = {}) {
	const sampleCount = channels[0].length;
	const data = new Uint8Array(sampleCount * channels.length * 2);
	const view = new DataView(data.buffer);
	for (let i = 0; i < sampleCount; i++) {
		for (const [channelIndex, channel] of channels.entries()) {
			view.setInt16((i * channels.length + channelIndex) * 2, channel[i], true);
		}
	}
	return packFsb(2, data, { channelCount: channels.length, sampleCount, ...options });
}

export function fadpcmFrame(nibbles, { predictors = 0, shifts = 0, hist1 = 0, hist2 = 0 } = {}) {
	const frame = new Uint8Array(FRAME_BYTES);
	const view = new DataView(frame.buffer);
	view.setUint32(0, predictors, true);
	view.setUint32(4, shifts, true);
	view.setInt16(8, hist1, true);
	view.setInt16(10, hist2, true);
	for (const [i, nibble] of nibbles.entries()) frame[12 + (i >> 1)] |= (nibble & 15) << ((i % 2) * 4);
	return frame;
}

export function fadpcmFsbFromFrames(frames, { channelCount = 1, sampleCount = frames.length / channelCount * FRAME_SAMPLES, ...options } = {}) {
	const data = new Uint8Array(frames.length * FRAME_BYTES);
	for (const [i, frame] of frames.entries()) data.set(frame, i * FRAME_BYTES);
	return packFsb(16, data, { channelCount, sampleCount, ...options });
}

function encodeFrame(channel, start) {
	const hist1 = channel[start - 1] ?? 0;
	const hist2 = channel[start - 2] ?? 0;
	let previous = hist1;
	let older = hist2;
	let predictors = 0;
	let shifts = 0;
	const nibbles = new Int8Array(FRAME_SAMPLES);
	for (let group = 0; group < 8; group++) {
		let best;
		for (const [index, [c1, c2]] of PREDICTORS.entries()) {
			for (let shift = 0; shift < 16; shift++) {
				const step = 2 ** shift;
				let last = previous;
				let beforeLast = older;
				let error = 0;
				const quantized = new Int8Array(32);
				for (let i = 0; i < 32; i++) {
					const target = channel[start + group * 32 + i] ?? 0;
					const prediction = Math.floor((c1 * last - c2 * beforeLast) / 64);
					const delta = Math.max(-8, Math.min(7, Math.round((target - prediction) / step)));
					const sample = Math.max(-32768, Math.min(32767, prediction + delta * step));
					error += (target - sample) ** 2;
					quantized[i] = delta;
					beforeLast = last;
					last = sample;
				}
				if (!best || error < best.error) best = { error, index, shift, quantized, last, beforeLast };
			}
		}
		predictors |= best.index << (group * 4);
		shifts |= best.shift << (group * 4);
		nibbles.set(best.quantized, group * 32);
		previous = best.last;
		older = best.beforeLast;
	}
	return fadpcmFrame(nibbles, { predictors, shifts, hist1, hist2 });
}

export function fadpcmFsb(channels, options = {}) {
	const sampleCount = channels[0].length;
	const frames = [];
	for (let start = 0; start < sampleCount; start += FRAME_SAMPLES) {
		for (const channel of channels) frames.push(encodeFrame(channel, start));
	}
	return fadpcmFsbFromFrames(frames, { channelCount: channels.length, sampleCount, ...options });
}
