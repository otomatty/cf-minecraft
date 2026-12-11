# 公式テクスチャのインストール

1. タイトル画面で Google アカウントにログインします。シングルプレイにもログインが必要です。開発モード（`DEBUG=1`）ではログインを省略できます。
2. 「テクスチャをインストール」で公式のリリースページを開き、最新版の Assets にある、名前が `-full.zip` で終わるファイルを保存します。ダウンロードすると Minecraft の使用許諾契約（EULA）に同意したことになります。[Bedrock Samples の最新版](https://github.com/Mojang/bedrock-samples/releases/latest)
3. 保存した ZIP をタイトル画面にドロップするか、「ファイルを選ぶ」から開きます。保存が終わるとメニューが表示され、背景にもテクスチャが適用されます。[タイトル背景の描画](title-background.md)

タイトル画面の「入れ直す」、またはプレイ中の「設定」→「テクスチャ」→「別の ZIP に入れ替える」から更新できます。失敗したときは、それまでのパックを使い続けます。

「ゲームの更新で新しい素材が N 件増えました」と表示されたら、同じ ZIP を入れ直すと、ZIP に含まれる追加素材を使えます。「この版のパックに無い素材が N 件あります」は、取り込み時に必要だったものの取得できなかった素材の件数です。両方に該当するときは、案内が続けて表示されます。取り込み時の記録がないパックでは「取り込んだあとに増えた素材が N 件あるかもしれません」と表示されます。

使用する画像・モデル・効果音、パックのバージョン、取り込み時に必要だった素材のキーは、このサイトの IndexedDB に保存します。テクスチャの保存にはサイトデータの保存権限が必要です。パックのデータはブラウザ内で処理し、外部に送信しません。サイトデータを消すと、次に遊ぶときにインストール画面が出ます。音の取り込みに対応する前にインストールしたパックも、そのまま合成音で遊べます。同じ ZIP を入れ直すとパックの効果音を使えます。

ニンジン、ジャガイモ、ビートの各成長段階、スイカとカボチャのつる・実、追加の食料と種の画像が必要になりました。つるは灰色の画像に、成長段階に応じた緑から黄緑の色を掛けて描きます。以前に保存したパックでも遊べます。追加素材が欠けているときは既存の通知が出るので、同じ公式 ZIP を入れ直してください。

追加の木材、葉、苗木、花には terrain atlas の画像を使います。葉の通常面は variant 0、密な面は同じキーの variant 1 を使います。ダークオークの葉のキーは `big_oak_leaves`、マングローブの苗木は `mangrove_propagule` の variant 0 です。灰色の葉にはバイオームの葉の色を掛け、サクラとペールオークの葉には画像の色を使います。

深層岩・凝灰岩・泥・砂岩・クォーツ・プリズマリン・銅の建材と、発光ブロック、エメラルド・骨・干草のブロック、彩釉テラコッタには terrain atlas の画像を使います。砂岩と赤い砂岩の加工品の上下は、元の砂岩の上面を使います。薄灰色の彩釉テラコッタの画像キーは `silver_glazed_terracotta` です。画像が欠けているときは同じ公式 ZIP を入れ直してください。

皮をはいだ原木は `terrain_texture.json` の `stripped_<wood>_log_side` を側面に、`stripped_<wood>_log_top` を上下に使います。`<wood>` は `oak`、`spruce`、`birch`、`jungle`、`acacia`、`dark_oak`、`cherry`、`mangrove`、`pale_oak` です。必要な画像キーは計 18 個で、アイテムの表示にも同じ画像を使います。

原石ブロックは `terrain_texture.json` の `raw_iron_block`、`raw_copper_block`、`raw_gold_block` を各 6 面に使います。

`item_texture.json` では `raw_iron`、`raw_copper`、`raw_gold`、`iron_nugget`、`copper_nugget`、`gold_nugget`、`charcoal`、`flint`、`clay_ball`、`brick`、`paper`、`bowl`、`cookie`、`mushroom_stew`、`beetroot_soup` を使います。本は `book_normal`、金のリンゴは `apple_golden`、金のニンジンは `carrot_golden` です。ホットバーで選択中の弓のアイコンには、引いていないときは `bow_standby`、引いている間は `bow_pulling` の添字 0〜2 を引き具合に応じて使います。

釣り竿は `item_texture.json` の `fishing_rod` の添字 0、投げている間のホットバーの絵は添字 1 を使います。タラは `fish`、焼いたタラは `cooked_fish`、サケは `salmon`、焼いたサケは `cooked_salmon`、熱帯魚は `clownfish`、フグは `pufferfish` です。浮きはパックの `textures/entity/fishing_hook` を直接読み込み、スプライトの層に入れます。画像が欠けた浮きはほかのエンティティと同じ市松模様で表示します。

追加の自然物には、次の `terrain_texture.json` の画像を使います。形・成長・設置の仕様はこのゲーム独自のものです。ブロックアイテムは同じ画像を使い、ライラックとボタンのアイコンには上段の画像を使います。

| ブロック | 画像キー |
| --- | --- |
| サボテンと花 | 上 `cactus_top`、側面 `cactus_side`、下 `cactus_bottom`、花 `cactus_flower` |
| サトウキビとスイートベリーの茂み | `reeds`、成長段階順に `sweet_berry_bush_0`〜`sweet_berry_bush_3` |
| ライラックとボタン | `lilac_bottom`、`lilac_top`、`peony_bottom`、`peony_top` |
| 花びら・野の花・落ち葉 | `pink_petals`、`wildflowers`、`leaf_litter` の各 variant 0 |
| 低木とホタルの茂み | `bush`、`firefly_bush` の variant 0 |
| ツツジと花の咲いたツツジ | 上 `azalea_top` と `flowering_azalea_top`、側面と下 `azalea_side` と `flowering_azalea_side` |
| ツツジの葉 | `azalea_leaves` と `azalea_leaves_flowered` の通常面は variant 0、密な面は variant 1 |
| サンゴの扇 | `tube_coral_fan`、`brain_coral_fan`、`bubble_coral_fan`、`fire_coral_fan`、`horn_coral_fan` |
| アメジスト | `amethyst_block`、`budding_amethyst`、`small_amethyst_bud`、`medium_amethyst_bud`、`large_amethyst_bud`、`amethyst_cluster` |

落ち葉には固定の茶色 `[0xA2, 0x6E, 0x3C]` を掛け、低木にはバイオームの草の色を掛けます。ツツジの葉には画像の色を使います。`item_texture.json` からはサトウキビのアイコンに `reeds`、砂糖に `sugar`、スイートベリーに `sweet_berries`、アメジストの欠片に `amethyst_shard` を使います。

WebGPU テクスチャ配列の必要層数は「ブロック面の数 + アイテム画像の数（スポーンエッグと弓・釣り竿の差し替え用を含む）+ 浮き 1 + ひび 10 + 水 2×32 + 欠け 1」で、750 層です。1 枚あたりアダプター上限までを入れ、最大 3 枚に分けます。上限 256 のアダプターでは 256 層、256 層、238 層に分かれます。

1 枚目が既定の上限 256 を超える場合は、その層数を起動時のデバイス作成で要求します。必要層数がアダプター上限の 3 倍を超えると起動を中止し、ゲーム画面に必要数とアダプター上限を表示します。

## 対応する ZIP

- ZIP の直下、または直下の1つのフォルダーに `resource_pack/` が必要です。`manifest.json` の `header` には Bedrock Samples の UUID と、非負の整数3個の `min_engine_version` が必要です。`bedrock-samples-v…-full.zip` の版の先頭3要素が一致すればファイル名の版を表示し、プレビューの接尾辞も引き継ぎます。それ以外では `min_engine_version` を表示します。
- `resource_pack/textures/` の `terrain_texture.json` と `item_texture.json` を使い、ゲームに対応するブロック面とアイテムの画像を取り出します。画像を取得するには `-full.zip` を選びます。
- チェストのブロック面は `chest_inventory` の0番目（`chest_top`）、1番目（`chest_side`）、2番目（`chest_front`）を使います。アイテムのアイコンもブロックの面から描画します。
- 防具の HUD には `textures/ui/armor_full`、`armor_half`、`armor_empty`（各 9 × 9）、所持品の空の防具欄には同じディレクトリの `empty_armor_slot_helmet`、`empty_armor_slot_chestplate`、`empty_armor_slot_leggings`、`empty_armor_slot_boots`（各 16 × 16）を取り込みます。空欄用の画像がなければ枠だけを表示します。
- PNG を優先し、同じパスに PNG がなければカラーマップなしの32ビット TGA（非圧縮・RLE）を使います。ブロックとアイテムは画像の先頭の正方形を最近傍で 16 × 16 に変換します。水の縦並び画像は最大32コマを取り込み、元のコマ数に応じて繰り返します。草の側面はパックの土と草の重ね画像を合成し、バイオームの草色を使います。

- エンティティのクライアント定義から画像のパスとモデルの識別子を取得する。スキンは元の寸法で保存する。モデルは `models/` の旧形式（継承を含む）と現行の `minecraft:geometry` の形式に対応する。[モブの描画アセット](entities.md#モブの描画アセット)
- 装着中の防具には `textures/models/armor/` の `leather_1.tga`、`leather_2.tga` と、`copper`、`iron`、`gold`、`diamond` の `_1.png`、`_2.png` を取り込む（各 64 × 32）。モブと同じスキン配列に載せ、革は描画用の画像に茶色を掛ける。[防具](items.md#防具)
- 燃えているときの炎は `textures/blocks/fire_0` の縦並びのコマを使う。爆発・煙・水しぶき・雨の跳ね・松明の炎・打撃の火花・溶岩の火の粉・Mob の消滅・泡のコマは、パーティクル定義（9 ファイル）の画像パスと UV を使って切り出す。以前に取り込んだパックで追加の絵を使うには、同じ公式 ZIP を入れ直す。[パーティクルの仕様](particles.md)

- 効果音は `sounds/sound_definitions.json` が参照する FSB5 の FADPCM・PCM16 を取り込みます。音の定義は 4 MiB、音ファイルは各 4 MiB で、最大 8 個をイベントごとに選び、画像とは別に合計 24 MiB まで保存します。[効果音と BGM](audio.md)

ZIP は 256 MiB、32,768 項目、宣言された展開サイズの合計は 512 MiB までです。画像・モデル・パーティクルの JSON は各 2 MiB、画像は各 4 MiB までで、読み込む画像とエンティティ・モデル・パーティクルの定義は合計 32 MiB までです。画像の幅は 512 ピクセル、高さは 4,096 ピクセル、面積は 1,048,576 ピクセルまでです。読み出すファイルには無圧縮または Deflate 形式を使用します。

## ベッドのテクスチャ

Bedrock Samples の terrain atlas にはベッドの六つの面に対応するタイルがないため、`bed.entity.json` が参照する `resource_pack/textures/entity/bed/white.png` を読み込み時に切り出します。面別の画像がパックにあれば、その面には通常のブロック画像を優先します。底面はオークの板を使います。インストール済みのパックにベッドの面が含まれていない場合は、ZIP を入れ直すと切り出した面が使われます。[terrain atlas](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/terrain_texture.json)・[ベッドの定義](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/entity/bed.entity.json)・[白いベッドの展開図](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/entity/bed/white.png)

`models/mobs.json` の `geometry.bed` では、64 × 64 の展開図に対し、マットレスの箱は 16 × 32 × 6、box UV は `[0, 0]` です。箱の UV から次の領域を使います。座標は左上からのピクセル数です。[Bedrock Samples のモデル定義](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/models/mobs.json#L1117-L1199)

| 面 | 頭の領域 (x, y, 幅, 高さ) | 足の領域 (x, y, 幅, 高さ) |
| --- | --- | --- |
| 上 | (6, 6, 16, 16) | (6, 22, 16, 16) |
| 長い側面 | (0, 6, 6, 16) | (0, 22, 6, 16) |
| 端 | (6, 0, 16, 6) | (22, 0, 16, 6) |

長い側面は 90° 回し、端は上下を返して木枠を下に置きます。側面と端は 6 行を最近傍で 9 行に伸ばし、高さ 9/16 の面で使うタイルの下 9 行に入れます。残りの行には上端の色を繰り返し、遠くから描画したときに黒が混ざるのを防ぎます。

## HUD と画面の画像

パスは `resource_pack/textures/` からの相対パスです。表の寸法に一致する PNG を原寸で取り込み、表示時はピクセルの輪郭が残るように拡大します。切り出し位置と 9 スライスの幅はゲーム内で指定します。参照するのは PNG のみで、パック内の `ui/*.json`、`textures/ui/*.json`、`texts/` は対象外です。

| 機能 | 画像パスと原寸 | 切り出し・表示倍率・9 スライス | 画像が欠けたとき |
| --- | --- | --- | --- |
| 体力・空腹 | `ui/heart{,_half,_background,_blink}.png`、`ui/hunger_{full,half,background,blink}.png`（各 9 × 9）。[体力](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/heart.png)・[空腹](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/hunger_full.png) | 全体を 2 倍（18 × 18） | 表示に使える画像が無い箇所は単色の四角。点滅画像が無ければ点滅を省略 |
| 空気の泡 | `ui/bubble.png`、`ui/bubble_pop.png`（各 9 × 9）。[通常](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/bubble.png)・[消える泡](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/bubble_pop.png) | 全体を 2 倍（18 × 18）。減った泡は消える絵を 200 ms 表示 | 通常の泡の画像が無ければ単色の四角。消える絵が無ければすぐに隠す |
| 照準 | [`gui/icons.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/gui/icons.png)（256 × 256） | 左上 (0, 0) から 16 × 16 を切り出して 2 倍（32 × 32） | CSS の十字 |
| ホットバー | [`ui/hotbar_start_cap.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/hotbar_start_cap.png)・[`ui/hotbar_end_cap.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/hotbar_end_cap.png)（各 1 × 22）、`ui/hotbar_0.png` 〜 `ui/hotbar_8.png`（各 20 × 22、[先頭の枠](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/hotbar_0.png)）、[`ui/selected_hotbar_slot.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/selected_hotbar_slot.png)（24 × 24） | 左端、9 枠、右端の順に 182 × 22 へ連結。背景と選択印を 2.5 倍（455 × 55、60 × 60） | 1 枚でも欠ければ CSS の半透明背景と選択中の白枠 |
| インベントリ・作業台・かまど・チェストのパネルと枠 | [`ui/dialog_background_opaque.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/dialog_background_opaque.png)・[`ui/item_cell.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/item_cell.png)（各 16 × 16） | 9 スライスで中央を塗り、縁を 3 倍。パネルは slice 4、表示幅 12px。枠は slice 1、表示幅 3px | どちらかが欠ければパネルと枠を従来の CSS で描画 |
| 合成結果への矢印 | [`ui/arrow_large.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/arrow_large.png)（22 × 15） | 全体を 2 倍（44 × 30） | 「→」の文字 |
| かまどの燃焼・精錬ゲージ | [`ui/flame_empty_image.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/flame_empty_image.png)・[`ui/flame_full_image.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/flame_full_image.png)（各 13 × 13）、[`ui/arrow_inactive.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/arrow_inactive.png)・[`ui/arrow_active.png`](https://github.com/Mojang/bedrock-samples/blob/main/resource_pack/textures/ui/arrow_active.png)（各 22 × 15） | 全体を 3 倍（39 × 39、66 × 45）。燃焼は下から上、精錬は左から右に進捗分を重ねる | 1 枚でも欠ければ両方とも従来のプログレスバー |

パックのボタン画像は明るい灰色で、ゲームの白文字と、緑を「進む」、灰色をその他に使う色分けに合わないため、ボタンには従来の CSS を使います。

## HUD と画面の効果音

| 種類 | パックのイベント | 鳴らすとき |
| --- | --- | --- |
| `bubblePop` | `hud.bubble.pop` | 生存中に HUD の空気の泡が減ったとき。複数の泡が減っても、更新 1 回につき 1 回 |
| `screenOpen` | `ui.drawer_open` | インベントリ・作業台・かまどの画面がすべて閉じている状態から、いずれかを開いたとき |
| `screenClose` | `ui.drawer_close` | インベントリ・作業台・かまどの画面のうち、開いていた最後の画面を閉じたとき |
| `pageTurn` | `item.book.page_turn` | 設定画面で選択中のタブから別のタブに切り替えたとき |

パックに対応する音が無い場合は合成音を鳴らします。チェストの開閉には `chestOpen`（`random.chestopen`）と `chestClose`（`random.chestclosed`）を使います。チェストとインベントリ・作業台・かまどの間を切り替えると、閉じる側と開く側の音を順に鳴らします。

`random.toast`、`ui.reject`、`random.screenshot` などは、今のゲームに合う場面が無いため使いません。

## 素材が見つからない場合

ゲームが使うブロックまたはアイテムの画像を1枚以上取り出せた場合は、残りの画像が欠けていてもインストールしてプレイできます。画像を収録していない `-min.zip` など、該当する画像を1枚も取り出せない ZIP はインストールできません。公式のリリースページで `-full.zip` を選び直してください。

タイトルのメニューと設定の「テクスチャ」に、見つからなかった素材の件数が表示されます。件数にはゲームが参照するブロック面・アイテム・ひび・空・HUD と画面の画像キーと、各エンティティ・炎・爆発と効果音イベントの解決結果を含みます。ブロックとアイテムの欠けは紫と黒の市松模様で表示します。採掘のひび、太陽・月・雲は、対応する画像がある場合に描画します。

エンティティの画像かモデルが欠けた場合は、当たり判定に合わせた市松模様の箱を表示します。羊の通常と毛刈り後の姿は、どちらかが欠けると合わせて 1 件に数えます。子羊の素材（`geometry.baby` と `textures.baby`）は別に 1 件として数え、欠けた古いパックでは大人の羊を縮めて描きます。炎の画像が欠けた場合は炎を省略します。爆発や煙の画像が欠けた場合は、該当する粒子を広がる単色の四角で表示します。

## 開発と検証

リポジトリのルートで WASM をビルドし、仮パックを書き出します。仮パックはレジストリの名前から生成した画像と、テスト専用の独自スキン・モデル・エフェクト・合成した効果音を使います。ブロックやアイテムを追加するときは、公式パックの画像への対応付けを取り込み処理に足し、仮パックにも対応する画像を用意します。[取り込み処理](../apps/web/src/client/texture-pack.ts)・[仮パック](../apps/web/test/texture-pack-fixture.mjs)

```sh
pnpm build:wasm
node tools/fixture-pack.mjs /tmp/fixture-full.zip
pnpm --filter web dev
```

タイトル画面で生成した ZIP を選ぶと、開発モードでプレイできます。E2E もタイトル画面から仮パックをインストールします。

WASM のビルド後、手元の公式 ZIP でゲームが使う画像、エンティティの形、効果音がすべて解決できるか確認できます。

```sh
node tools/check-official-pack.mjs /path/to/bedrock-samples-v1.26.60.5-full.zip
```

取り込めるパックは版、解決件数、未解決の名前を表示します。取り込みに失敗した場合や未解決の名前がある場合は終了コード 1 を返します。PNG は取り込み時の構造検査まで行い、TGA は実際にデコードします。公式 ZIP はローカルで指定し、この検査は CI では実行しません。

ブロック、アイテム、モブ、エフェクト、効果音を追加したら、WASM のビルド後に手元の公式 ZIP で棚卸しを再生成します。生成結果の差分で未使用アセットの増減を確認します。[公式パックのアセット棚卸し](asset-inventory.md)

```sh
pnpm inventory:assets /path/to/bedrock-samples-v1.26.60.5-full.zip --out docs/asset-inventory.md
```
