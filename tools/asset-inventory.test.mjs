import assert from "node:assert/strict";
import test from "node:test";
import { renderInventory, summarizeInventory } from "./asset-inventory-report.mjs";

const paths = [
	"resource_pack/textures/blocks/stone.png",
	"resource_pack/textures/blocks/alternate.tga",
	"resource_pack/textures/blocks/stone.texture_set.json",
	"resource_pack/textures/blocks/independent_mers.tga",
	"resource_pack/textures/blocks/stone_normal.png",
	"resource_pack/textures/blocks/stone_heightmap.png",
	"resource_pack/textures/blocks/sandstone_normal.png",
	"resource_pack/textures/models/stone_normal.png",
	"resource_pack/textures/items/spade.tga",
	"resource_pack/textures/lights/sky.hdr",
	"resource_pack/textures/root.png",
	"resource_pack/textures/item_texture.json",
	"resource_pack/textures/flipbook_textures.json",
	"resource_pack/textures/ui/panel.json",
	"resource_pack/manifest.json",
	"resource_pack/entity/cow.entity.json",
	"resource_pack/entity/pig.entity.json",
	"resource_pack/entity/nested/other.entity.json",
	"resource_pack/particles/z.json",
	"resource_pack/particles/a.json",
	"resource_pack/particles/nested/b.json",
	"resource_pack/models/entity/cow.geo.json",
	"resource_pack/animations/cow.animation.json",
	"resource_pack/animation_controllers/cow.json",
	"resource_pack/render_controllers/cow.json",
	"resource_pack/attachables/spade.json",
	"resource_pack/sounds/mob/cow/hurt.ogg",
	"resource_pack/sounds/sound_definitions.json",
	"resource_pack/sounds/ambient/sample.FSB",
	"resource_pack/sounds/ambient/extensionless",
	"resource_pack/ui/main.json",
	"resource_pack/texts/ja_JP.lang",
	"resource_pack/fogs/fog.json",
	"resource_pack/atmospherics/sky.json",
	"resource_pack/lighting/sunny.json",
	"resource_pack/color_grading/day.json",
	"resource_pack/biomes/plain.json",
	"behavior_pack/recipes/spade.json",
	"behavior_pack/manifest.json",
	"metadata/game/blocks.json",
	"metadata/game/",
	"documentation/guide.md",
	"README.md",
];
const input = {
	paths: [...paths.map(path => "sample/" + path), "resource_pack/entity/cow.entity.json", "documentation/setup.md"],
	root: "sample/",
	terrain: {
		unused: { textures: "textures/blocks/not_there" },
		stone: { textures: ["textures/blocks/alternate", { path: "textures/blocks/stone.png" }, "textures/blocks/stone"] },
		alias: { textures: "textures/blocks/stone" },
		all: { textures: ["textures/blocks/stone", { path: "textures/items/spade" }] },
	},
	items: {
		spade: { textures: { path: "textures/items/spade.png" } },
		unused: { textures: ["textures/items/other"] },
		broken: { textures: { tint: "#ffffff" } },
	},
	usedPaths: new Set([
		"resource_pack/textures/blocks/stone.png",
		"resource_pack/textures/items/spade.tga",
		"resource_pack/textures/item_texture.json",
		"resource_pack/manifest.json",
		"resource_pack/entity/cow.entity.json",
		"resource_pack/particles/z.json",
		"resource_pack/models/entity/cow.geo.json",
	]),
};

test("inventory accounts for all ZIP files and counts atlas keys separately", () => {
	const { files, keys, named, otherUnused, soundFormats, total, used, unused, excludedCount } = summarizeInventory(input);
	assert.deepEqual({ total, used, unused, excludedCount }, { total: 44, used: 7, unused: 32, excludedCount: 5 });
	assert.equal(files.reduce((sum, row) => sum + row.used.length + row.unused.length + row.excluded, 0), total);
	const counts = Object.fromEntries(files.map(row => [row.label, [row.used.length, row.unused.length, row.excluded]]));
	assert.deepEqual(counts, {
		"エンティティ定義": [1, 1, 0],
		"パーティクル定義": [1, 2, 0],
		"テクスチャ画像 / blocks": [1, 2, 0],
		"テクスチャ画像 / items": [1, 0, 0],
		"テクスチャ画像 / lights": [0, 1, 0],
		"テクスチャ画像 / models": [0, 1, 0],
		"テクスチャ画像 / 直下": [0, 1, 0],
		"テクスチャの定義ファイル": [1, 1, 0],
		"テクスチャの定義ファイル / ui": [0, 1, 0],
		"PBR 用の補助ファイル / テクスチャセット定義": [0, 1, 0],
		"PBR 用の補助ファイル / 補助画像": [0, 3, 0],
		"resource_pack 直下": [1, 0, 0],
		"モデル": [1, 0, 0],
		"アニメーション": [0, 1, 0],
		"アニメーションコントローラー": [0, 1, 0],
		"レンダーコントローラー": [0, 1, 0],
		"アタッチャブル": [0, 1, 0],
		"音 / ambient": [0, 2, 0],
		"音 / mob": [0, 1, 0],
		"音 / 直下": [0, 1, 0],
		"UI 定義": [0, 1, 0],
		"文言": [0, 1, 0],
		"霧": [0, 1, 0],
		"大気": [0, 1, 0],
		"ライティング": [0, 1, 0],
		"カラーグレーディング": [0, 1, 0],
		"バイオーム": [0, 1, 0],
		"behavior_pack / recipes": [0, 0, 1],
		"behavior_pack / 直下": [0, 0, 1],
		"metadata / game": [0, 0, 1],
		"documentation / 直下": [0, 0, 2],
		"その他": [0, 3, 0],
	});
	assert.deepEqual(files.find(row => row.label === "PBR 用の補助ファイル / 補助画像").unused, [
		"resource_pack/textures/blocks/independent_mers.tga",
		"resource_pack/textures/blocks/stone_heightmap.png",
		"resource_pack/textures/blocks/stone_normal.png",
	]);
	assert.ok(files.find(row => row.label === "テクスチャ画像 / blocks").unused.includes(
		"resource_pack/textures/blocks/sandstone_normal.png"));
	assert.deepEqual(soundFormats, new Map([["fsb", 1], ["ogg", 1], ["json", 1], ["拡張子なし", 1]]));
	assert.deepEqual(otherUnused, ["README.md", "resource_pack/entity/cow.entity.json", "resource_pack/entity/nested/other.entity.json"]);
	assert.deepEqual(keys.map(({ used, partial, unused }) => [used, partial, unused]), [
		[["alias", "all"], ["stone (1/2)"], ["unused"]],
		[["spade"], [], ["broken", "unused"]],
	]);
	assert.deepEqual(named.slice(2).map(({ used, unused }) => [used, unused]), [
		[["cow.entity.json"], ["pig.entity.json"]],
		[["z.json"], ["a.json", "nested/b.json"]],
	]);
});

test("inventory Markdown is deterministic and lists partial keys and unclassified files", () => {
	const render = data => renderInventory("1.2.3.4", summarizeInventory(data));
	const markdown = render(input);
	assert.equal(markdown, render({
		...input,
		paths: [...input.paths].reverse(),
		terrain: Object.fromEntries(Object.entries(input.terrain).reverse()),
		usedPaths: new Set([...input.usedPaths].reverse()),
	}));
	assert.match(markdown, /Bedrock Samples v1\.2\.3\.4/);
	assert.match(markdown, /pnpm inventory:assets .* --out docs\/asset-inventory\.md/);
	assert.match(markdown, /\| \*\*合計\*\* \| \*\*44\*\* \| \*\*7\*\* \| \*\*32\*\* \|/);
	assert.match(markdown, /\| behavior_pack \/ recipes \| 1 \| — \| — \|/);
	assert.match(markdown, /\| documentation \/ 直下 \| 2 \| — \| — \|/);
	assert.match(markdown, /\| 音の形式（拡張子） \| 件数 \|\n\| --- \| ---: \|\n\| fsb \| 1 \|\n\| json \| 1 \|\n\| ogg \| 1 \|\n\| 拡張子なし \| 1 \|/);
	assert.match(markdown, /FMOD のサウンドバンク形式で、ゲームは FSB5 の FADPCM と PCM16 を復号して効果音に使う。音楽のファイルはパックに無いため、BGM は合成した音を使う。/);
	assert.match(markdown, /\| ブロックの画像キー \| 4 \| 2 \| 1 \| 1 \|/);
	assert.match(markdown, /\| アイテムの画像キー \| 3 \| 1 \| 0 \| 2 \|/);
	assert.equal(markdown.match(/<details>/g).length, 11);
	const [unused, rest] = markdown.split("## 一部使用の名前");
	const [partial, used] = rest.split("## 使用中の名前");
	assert.match(unused, /## 未使用の名前/);
	assert.match(unused, /<code>a\.json<\/code>, <code>nested\/b\.json<\/code>/);
	assert.match(unused, /<summary>その他（3 件）<\/summary>\n\n- <code>README\.md<\/code>, <code>resource_pack\/entity\/cow\.entity\.json<\/code>, <code>resource_pack\/entity\/nested\/other\.entity\.json<\/code>/);
	assert.match(partial, /<code>stone \(1\/2\)<\/code>/);
	assert.match(used, /<code>alias<\/code>, <code>all<\/code>/);
	assert.doesNotMatch(markdown, /cow\.geo\.json|hurt\.ogg|spade\.json|guide\.md|setup\.md/);
	assert.doesNotMatch(render({ ...input, paths: ["sample/resource_pack/manifest.json"] }), /<summary>その他/);
});
