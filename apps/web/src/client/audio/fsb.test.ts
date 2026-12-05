import assert from "node:assert/strict";
import test from "node:test";
import { decodeFsb, MAX_FSB_BYTES } from "./fsb.ts";
import { fadpcmFrame, fadpcmFsb, fadpcmFsbFromFrames, pcm16Fsb } from "../../../test/fsb-fixture.mjs";

test("PCM16 splits interleaved signed samples and reads metadata on a subarray", () => {
	const left = Int16Array.of(-32768, 12, 32767);
	const right = Int16Array.of(300, -256, 0);
	const loop = { start: 1, end: 2 };
	const fsb = pcm16Fsb([left, right], {
		name: "synthetic", sampleRate: 37035, loop,
		chunks: [[127, Uint8Array.of(1, 2, 3)], [1, Uint8Array.of(2)]],
	});
	// Give the channel chunk a different count from the base header.
	fsb[60] &= ~32;
	const padded = new Uint8Array(fsb.length + 9);
	padded.set(fsb, 5);
	assert.deepEqual(decodeFsb(padded.subarray(5, 5 + fsb.length)), {
		channels: [left, right], sampleRate: 37035, sampleCount: 3, loop,
	});
});

test("FSB5 rate codes 0 and 10 work without a sample rate chunk", () => {
	assert.equal(decodeFsb(pcm16Fsb([[1]], { rateCode: 0 })).sampleRate, 4000);
	assert.equal(decodeFsb(pcm16Fsb([[1]], { rateCode: 10 })).sampleRate, 96000);
});

test("FADPCM decodes signed nibbles, group shifts, and clipping", () => {
	const nibbles = Array(32).fill(0).concat([-8, 7, -8, 7]);
	nibbles.splice(0, 4, 1, -1, 7, -8);
	// Repeat index 8 maps to predictor 1 in the second group.
	const frame = fadpcmFrame(nibbles, { predictors: 0x80, shifts: 0xf3 });
	const decoded = decodeFsb(fadpcmFsbFromFrames([frame], { sampleCount: 36 }));
	assert.deepEqual(decoded.channels, [Int16Array.of(8, -8, 56, -64, ...Array(28).fill(0),
		-32768, 32767, -32768, 32767)]);
	assert.equal(decoded.sampleRate, 44100);
	assert.equal(decoded.sampleCount, 36);
	assert.equal(decoded.loop, undefined);
});

test("FADPCM interleaves whole stereo frames, resets history and trims the last frame", () => {
	const nibbles = Array(256).fill(1);
	const frames = [
		fadpcmFrame(nibbles),
		fadpcmFrame(nibbles, { shifts: 0x11111111 }),
		fadpcmFrame([], { predictors: 2, hist1: 100, hist2: 40 }),
		fadpcmFrame([], { predictors: 2, hist1: -100, hist2: -40 }),
	];
	const { channels } = decodeFsb(fadpcmFsbFromFrames(frames, { channelCount: 2, sampleCount: 258 }));
	assert.deepEqual(channels, [
		Int16Array.of(...Array(256).fill(1), 153, 197),
		Int16Array.of(...Array(256).fill(2), -154, -200),
	]);
});

test("FADPCM sine wave round trip stays close to the original", () => {
	const original = Int16Array.from({ length: 1001 }, (_, i) => Math.round(12000 * Math.sin(i * 0.075)));
	const { channels: [decoded] } = decodeFsb(fadpcmFsb([original]));
	assert.equal(decoded.length, original.length);
	const error = Float64Array.from(decoded, (sample, i) => Math.abs(sample - original[i]));
	assert.ok(Math.max(...error) < 256, "maximum error must be below 256 PCM units");
	assert.ok(Math.sqrt(error.reduce((sum, delta) => sum + delta ** 2, 0) / error.length) < 40,
		"RMS error must be below 40 PCM units");
});

function withUint32(offset: number, value: number): Uint8Array {
	const fsb = pcm16Fsb([[1]]);
	new DataView(fsb.buffer).setUint32(offset, value, true);
	return fsb;
}

const invalidCases: [string, () => Uint8Array, RegExp][] = [
	["input limit", () => new Uint8Array(MAX_FSB_BYTES + 1), /exceeds 4 MiB/],
	["short file header", () => new Uint8Array(59), /Truncated FSB5 file header/],
	["magic", () => withUint32(0, 0), /magic/],
	["version", () => withUint32(4, 0), /version/],
	["empty bank", () => withUint32(8, 0), /one sound/],
	["multiple sounds", () => withUint32(8, 2), /one sound/],
	["mode", () => withUint32(24, 1), /mode 1/],
	["short sample header", () => withUint32(12, 7), /sample header size/],
	["sample header outside the file", () => withUint32(12, 0xffffffff), /sample header size/],
	["name table outside the file", () => withUint32(16, 0xffffffff), /name table/],
	["data outside the file", () => withUint32(20, 0xffffffff), /data exceeds input/],
	["chunk header outside the sample header", () => withUint32(60, 17), /chunk header/],
	["chunk payload outside the sample header", () => {
		const fsb = pcm16Fsb([[1]], { chunks: [[127, Uint8Array.of(0)]] });
		fsb[68] = 4; // The chunk claims 2 bytes and only 1 fits in the header.
		return fsb;
	}, /chunk exceeds sample header/],
	["short channel chunk", () => pcm16Fsb([[1]], { chunks: [[1, new Uint8Array(0)]] }), /channel chunk size/],
	["short rate chunk", () => pcm16Fsb([[1]], { chunks: [[2, new Uint8Array(3)]] }), /sample rate chunk size/],
	["short loop chunk", () => pcm16Fsb([[1]], { chunks: [[3, new Uint8Array(7)]] }), /loop chunk size/],
	["reserved sample rate code", () => pcm16Fsb([[1]], { rateCode: 11 }), /sample rate code/],
	["zero sample rate chunk value", () => pcm16Fsb([[1]], { sampleRate: 0 }), /invalid FSB5 sample rate/],
	["zero channels", () => pcm16Fsb([[1]], { chunks: [[1, Uint8Array.of(0)]] }), /channel count 0/],
	["three channels", () => pcm16Fsb([[1]], { chunks: [[1, Uint8Array.of(3)]] }), /channel count 3/],
	["nonzero data offset", () => withUint32(60, 16 | 64), /data offset/],
	["short PCM16 data", () => pcm16Fsb([[1]], { sampleCount: 2 }), /declared sample count/],
	["short stereo FADPCM data", () => fadpcmFsbFromFrames([fadpcmFrame([])], { channelCount: 2, sampleCount: 1 }),
		/declared sample count/],
	["short FADPCM frame", () => {
		const fsb = fadpcmFsbFromFrames([fadpcmFrame([])], { sampleCount: 1 });
		new DataView(fsb.buffer).setUint32(20, 139, true);
		return fsb;
	}, /declared sample count/],
	["decoded sample limit", () => pcm16Fsb([[1]], { sampleCount: 4_000_001 }), /exceeds 4,000,000/],
];

for (const [name, input, message] of invalidCases) {
	test(`rejects FSB5 with ${name}`, () => assert.throws(() => decodeFsb(input()), { name: "Error", message }));
}
