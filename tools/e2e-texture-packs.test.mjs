import assert from "node:assert/strict";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import { BLOCK_ATLAS_LABELS } from "../apps/web/src/client/renderer.ts";
import { observeTexturePackUploads } from "./e2e-texture-packs.mjs";

function fakePage() {
	// Use the callback as a standalone function, as Puppeteer does on navigation.
	const page = {
		window: {},
		GPUQueue: class {
			writeTexture() {}
			writeBuffer() {}
		},
		GPUBuffer: class {
			destroy() {}
		},
		GPUBufferUsage: { UNIFORM: 1 },
		ArrayBuffer,
		atlasLabels: BLOCK_ATLAS_LABELS,
	};
	runInNewContext(`(${observeTexturePackUploads})(atlasLabels)`, page);
	return { window: page.window, queue: new page.GPUQueue() };
}

const rgba = (layer, variant) => [layer & 255, layer >> 8, variant, 255];

function upload(queue, label, start, count, variant, mipLevel = 0) {
	const side = 16 >> mipLevel;
	const bytesPerRow = side * 4;
	const bytesPerLayer = side * bytesPerRow;
	const data = new Uint8Array(count * bytesPerLayer);
	for (let layer = 0; layer < count; layer++) {
		data.set(rgba(start + layer, variant), layer * bytesPerLayer);
		data.set([variant, 0, 0, 127], layer * bytesPerLayer + 3 * bytesPerRow + 4 * 4);
	}
	queue.writeTexture({ texture: { label }, mipLevel }, data, { bytesPerRow }, [side, side, count]);
}

for (const firstLayers of [256, 283]) {
	test(`atlas capture keeps global layer indices with ${firstLayers} layers in the primary array`, () => {
		const { window, queue } = fakePage();
		const [primary, overflow] = BLOCK_ATLAS_LABELS;
		const globals = new ArrayBuffer(272);
		new Uint32Array(globals, 128, 2).set([255, 281]);

		for (const variant of [1, 2]) {
			upload(queue, primary, 0, firstLayers, variant);
			assert.equal(window.testAtlas.length, firstLayers);
			assert.equal(window.testWaterSamples[0].size, 0);
			upload(queue, "unrelated", 0, 100, 99);
			upload(queue, primary, 0, firstLayers, 99, 1);
			if (firstLayers < 283) upload(queue, overflow, firstLayers, 283 - firstLayers, variant);

			assert.equal(window.testAtlas.length, 283);
			assert.deepEqual(structuredClone(window.testStoneRGB), [0, 0, variant]);
			for (const layer of [255, 256, 281, 282]) {
				assert.deepEqual(structuredClone(window.testAtlas[layer]), rgba(layer, variant));
				assert.deepEqual(structuredClone(window.testWorldArt.cracks[layer]),
					[rgba(layer, variant), [variant, 0, 0, 127]]);
			}
			queue.writeBuffer({ usage: 1 }, 0, globals);
			assert.deepEqual(structuredClone(window.testWaterSamples[0].get(255)), rgba(255, variant));
			assert.deepEqual(structuredClone(window.testWaterSamples[1].get(281)), rgba(281, variant));
		}
	});
}
