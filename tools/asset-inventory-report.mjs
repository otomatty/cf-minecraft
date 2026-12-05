import { posix } from "node:path";

const textureFiles = "テクスチャ画像";
const textureDefinitions = "テクスチャの定義ファイル";
const textureSetExtension = ".texture_set.json";
const pbr = "PBR 用の補助ファイル";
const resourceRoot = "resource_pack 直下";
const sounds = "音";
const entity = "エンティティ定義";
const particles = "パーティクル定義";
const other = "その他";
const excluded = ["behavior_pack", "metadata", "documentation"];
const modelFolders = [
	["models", "モデル"],
	["animations", "アニメーション"],
	["animation_controllers", "アニメーションコントローラー"],
	["render_controllers", "レンダーコントローラー"],
	["attachables", "アタッチャブル"],
];
const presentationFolders = [
	["ui", "UI 定義"],
	["texts", "文言"],
	["fogs", "霧"],
	["atmospherics", "大気"],
	["lighting", "ライティング"],
	["color_grading", "カラーグレーディング"],
	["biomes", "バイオーム"],
];
const resourceFolders = new Map([...modelFolders, ...presentationFolders]);
const categories = [entity, particles, textureFiles, textureDefinitions, pbr, resourceRoot,
	...modelFolders.map(([, label]) => label), sounds,
	...presentationFolders.map(([, label]) => label), ...excluded, other];
const imageExtension = /\.(?:png|tga|jpe?g|hdr|pdn|webp|gif|bmp|dds|exr|svg|tiff?)$/i;

function directFolder(path) {
	const slash = path.indexOf("/");
	return slash < 0 ? "直下" : path.slice(0, slash);
}

function classifyFile(path, textureSets) {
	const [pack, folder, ...parts] = path.split("/");
	if (excluded.includes(pack) && folder) return [pack, directFolder(path.slice(pack.length + 1))];
	if (pack !== "resource_pack" || !folder) return [other];
	if (!parts.length) return [resourceRoot];
	const name = parts.join("/");
	if (folder === "entity" && parts.length === 1 && name.endsWith(".entity.json")) return [entity, "", name];
	if (folder === "particles") return [particles, "", name];
	if (folder === "textures") {
		if (name.endsWith(textureSetExtension)) return [pbr, "テクスチャセット定義"];
		if (imageExtension.test(name)) {
			const stem = path.replace(imageExtension, "");
			const base = stem.replace(/_(?:normal|heightmap)$/, "");
			if (stem.endsWith("_mers") || (base !== stem && textureSets.has(base + textureSetExtension))) {
				return [pbr, "補助画像"];
			}
			return [textureFiles, directFolder(name)];
		}
		if (name.endsWith(".json")) {
			if (parts.length === 1) return [textureDefinitions];
			if (parts[0] === "ui") return [textureDefinitions, "ui"];
		}
	}
	if (folder === "sounds") return [sounds, directFolder(name)];
	return [resourceFolders.get(folder) ?? other];
}

// The importer treats PNG and TGA as alternatives for the same texture path.
const imagePath = path => path.replace(/\.(?:png|tga)$/, "");

function atlasKeys(atlas, usedImages, label) {
	const row = { label, used: [], partial: [], unused: [] };
	for (const name of Object.keys(atlas).sort()) {
		const textures = atlas[name]?.textures;
		const variants = Array.isArray(textures) ? textures : [textures];
		const references = new Set(variants
			.map(variant => typeof variant === "string" ? variant : variant?.path)
			.filter(path => typeof path === "string" && path.length > 0)
			.map(path => "resource_pack/" + imagePath(path)));
		const read = [...references].filter(path => usedImages.has(path)).length;
		if (read === 0) row.unused.push(name);
		else if (read === references.size) row.used.push(name);
		else row.partial.push(`${name} (${read}/${references.size})`);
	}
	return row;
}

export function summarizeInventory({ paths, root = "", terrain, items, usedPaths }) {
	const groups = new Map(categories.map(category => [category, new Map()]));
	const textureSets = new Set(paths
		.filter(path => path.startsWith(root + "resource_pack/textures/") && path.endsWith(textureSetExtension))
		.map(path => path.slice(root.length)));
	const soundFormats = new Map();
	let total = 0, used = 0, unused = 0, excludedCount = 0;
	for (const rawPath of [...paths].sort()) {
		if (rawPath.endsWith("/")) continue;
		const inPack = rawPath.startsWith(root);
		const path = inPack ? rawPath.slice(root.length) : rawPath;
		const [category, folder = "", name = path] = inPack || rawPath.startsWith("documentation/")
			? classifyFile(path, textureSets) : [other];
		const folders = groups.get(category);
		const row = folders.get(folder) ?? { label: folder ? `${category} / ${folder}` : category, used: [], unused: [], excluded: 0 };
		folders.set(folder, row);
		if (category === sounds) {
			const format = posix.extname(path).slice(1).toLowerCase() || "拡張子なし";
			soundFormats.set(format, (soundFormats.get(format) ?? 0) + 1);
		}
		total++;
		if (excluded.includes(category)) {
			row.excluded++;
			excludedCount++;
		} else if (inPack && usedPaths.has(path)) {
			row.used.push(name);
			used++;
		} else {
			row.unused.push(name);
			unused++;
		}
	}
	const files = [...groups.values()].flatMap(folders => [...folders.keys()].sort().map(key => folders.get(key)));
	const usedImages = new Set([...usedPaths].filter(path => imageExtension.test(path)).map(imagePath));
	const keys = [atlasKeys(terrain, usedImages, "ブロックの画像キー"), atlasKeys(items, usedImages, "アイテムの画像キー")];
	const named = [...keys, ...[entity, particles].map(label => groups.get(label).get("") ?? { label, used: [], unused: [] })];
	const otherUnused = [...(groups.get(other).get("")?.unused ?? [])].sort();
	return { files, keys, named, otherUnused, soundFormats, total, used, unused, excludedCount };
}

function renderDetails(rows, field) {
	return rows.flatMap(row => {
		const names = row[field];
		const lines = [];
		for (let index = 0; index < names.length; index += 6) {
			lines.push("- " + names.slice(index, index + 6).map(name => "<code>" + name
				.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;") + "</code>").join(", "));
		}
		return [
			"<details>",
			`<summary>${row.label}（${names.length} 件）</summary>`,
			"",
			...(lines.length ? lines : ["該当なし。"]),
			"",
			"</details>",
			"",
		];
	});
}

export function renderInventory(version, inventory) {
	const { files, keys, named, otherUnused, soundFormats, total, used, unused, excludedCount } = inventory;
	const row = ({ label, used, unused, excluded = 0 }) => {
		const escaped = label.replaceAll("|", "\\|");
		return `| ${escaped} | ${used.length + unused.length + excluded} | ${excluded ? "—" : used.length} | ${excluded ? "—" : unused.length} |`;
	};
	return [
		"# 公式パックのアセット棚卸し",
		"",
		`対象は Bedrock Samples v${version}。`,
		"このファイルはツールが生成する。手で直さない。",
		"",
		"```sh",
		"pnpm build:wasm",
		`pnpm inventory:assets /path/to/bedrock-samples-v${version}-full.zip --out docs/asset-inventory.md`,
		"```",
		"",
		"## 全体",
		"",
		"取り込み時に読み出した ZIP 項目を使用と数える。モデルには探索のために読み出した定義も含む。",
		"仕様は独自に設計するため、`behavior_pack/`、`metadata/`、`documentation/` は棚卸しの対象外とする。件数を示し、未使用候補から除く。",
		"",
		"| 区分（ファイル単位） | 総数 | 使用 | 未使用 |",
		"| --- | ---: | ---: | ---: |",
		...files.map(row),
		`| **合計** | **${total}** | **${used}** | **${unused}** |`,
		"",
		`合計の総数はディレクトリを除く ZIP の全項目数。使用・未使用の合計に対象外の ${excludedCount} 件を足すと総数になる。`,
		"",
		"| 音の形式（拡張子） | 件数 |",
		"| --- | ---: |",
		...[...soundFormats.keys()].sort().map(format => `| ${format} | ${soundFormats.get(format)} |`),
		"",
		"`.fsb` は FMOD のサウンドバンク形式で、ゲームは FSB5 の FADPCM と PCM16 を復号して効果音に使う。音楽のファイルはパックに無いため、BGM は合成した音を使う。",
		"",
		"| 区分（画像キー単位） | 総数 | 使用 | 一部使用 | 未使用 |",
		"| --- | ---: | ---: | ---: | ---: |",
		...keys.map(({ label, used, partial, unused }) =>
			`| ${label} | ${used.length + partial.length + unused.length} | ${used.length} | ${partial.length} | ${unused.length} |`),
		"",
		"画像キーが参照する画像をすべて読み出した場合は使用、一部を読み出した場合は一部使用と数える。どの画像も読み出していないキーや画像パスのないキーは未使用とする。",
		"同じ画像パスへの参照は 1 枚と数え、PNG と TGA は同じパスの代替形式として扱う。画像キーの件数は ZIP の合計に足さない。",
		"",
		"## 未使用の名前",
		"",
		...renderDetails(named, "unused"),
		...(otherUnused.length ? renderDetails([{ label: other, unused: otherUnused }], "unused") : []),
		"## 一部使用の名前",
		"",
		...renderDetails(keys, "partial"),
		"## 使用中の名前",
		"",
		...renderDetails(named, "used"),
	].join("\n");
}
