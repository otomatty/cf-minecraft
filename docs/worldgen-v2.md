# 地形生成 v2 (Generator 3) の設計

新しく作るワールドの既定にする予定の生成方式。番号 0〜2(Flat、DebugHills、Terrain)の生成結果は変えない。
分類、名前、式、数値はすべて独自に決めたもので、他のゲームのバイオームの名前・分布・数値・地形の再現は目標にしない。
見た目はプレイヤーが入れた公式 Bedrock Samples パックの画像を使う。

地形の形、気候、バイオーム、地表、木の種類、草花は実装済み。構造物の段階には配置関数を用意した。「仕様(実装)」に分布と性能の実測値を示す。

## 方針

- `Terrain`(番号 2)の仕組み(4×8×4 の密度格子、三重線形補間、洞窟・坑道・鉱石・溶岩、区画ごとの木)はそのまま使い、**地形の形、気候、バイオームの選び方、地表、木の種類、草花**を v2 用に差し替える。
- `TerrainGenerator` に版(v1 / v2)を持たせる。`TerrainGenerator::new(seed)` は従来どおり v1。v2 は `TerrainGenerator::for_generator(Generator::Terrain2, seed)` で作る。呼び出し側(サーバー、生成ワーカー、色の地図)は型を変えずに版だけ選ぶ。
- v1 の出力は 1 ビットも変えない。`terrain_fingerprint(2026) = d8a5af4b4cc23828` など既存の指紋とテストはそのまま通す。v2 用の指紋 `terrain2_fingerprint` を新しく足す。
- 海面は v1 と同じ `SEA_LEVEL = 56`(水・天気の処理が参照する公開定数のため)。
- 乱数・ノイズは v1 と同じく f64 の加減乗除・floor・比較だけで計算し、native と WASM で同じ結果にする。v2 のノイズは v1 と別の salt を使う。

## 生成の段階

```text
1. 形      2D の基準高度(大陸・起伏・尾根・台地・川)と 3D の密度 → 固体/空気/水
2. 地表    バイオームのレシピ(地表、下層、急斜面、水底、地層の帯、まだら模様)と、凍る海の氷・流氷
3. 地下    洞窟・坑道・溶岩(v1 と共通)、鉱石(v1 と共通)
4. 木      4×4 の区画ごとに tree_density で抽選し、trees の重みで種類を決める
5. 草花    列ごとに地表の上に草・シダ・花・枯れ木・キノコを置く(花は 8×8 の区画ごとに種類をそろえる)
6. 構造物  配置関数を呼ぶ。村などの配置は今後追加する
```

## 1. 地形の形

座標の単位はブロック。N は用途ごとに独立した正規化 fBm(lacunarity 2、persistence 0.5)。各ノイズは `mix_stafford13(seed as u64 ^ salt)` で初期化する。S(t) は [0,1] に clamp した後の `t*t*(3-2*t)`。

```text
c      = 3 * N_continent(x/1400, z/1400)          大陸性(負で海)
e      = 3 * N_erosion(x/620, z/620)             荒さ(正でなだらか)
ridge  = 1 - |N_ridge(x/300, z/300)|               尾根(0〜1、1 が稜線)
roll   = N_roll(x/140, z/140)                      丘のうねり
d      = N_detail(x/80, z/80)                      細部
river  = |N_river(x/760, z/760)|                   川(0 付近が川筋)
terr   = N_terrace(x/500, z/500)                  台地

land   = S((c + 0.08) / 0.42)                      0 海 … 1 内陸
rough  = S(0.55 - 0.5 * e)                         0 平ら … 1 険しい
valley = S((0.16 - river) / 0.16) * S(c / 0.2)     川の谷(陸だけ)
chan   = S((0.055 - river) / 0.055) * S(c / 0.2)   川の水路
hills  = land * rough * (1 - valley)
peaks  = land * S((c - 0.15) / 0.5) * S((ridge - 0.55) / 0.35) * rough * (1 - valley)

sea    = 58 + 75 * min(c, 0)                       海底(c=-0.5 で約 20)
raw    = sea + 9 * land + 4 * d + 40 * hills * (0.6 + 0.4 * roll) + 115 * peaks
base0  = raw > 150 なら 205 - 55*55/(raw - 150 + 55)
         raw < 40 なら 18 + 22*22/(40 - raw + 22)
         それ以外は raw
t      = S((terr - 0.25) / 0.15)
base1  = base0 >= 90 なら base0 + t * (stepped - base0)
         q = (base0 - 90)/12、f = q - floor(q)
         stepped = 90 + (floor(q) + S((f - 0.7)/0.3)) * 12
         90 未満は base0
base   = base1 + chan * ((SEA_LEVEL - 4) - base1)
strength = 2 + 10 * hills + 30 * peaks             3D の変形の強さ(谷では弱い)
density  = base - y + strength * N_density(x/40, y/20, z/40)
```

- 大陸性は 3 オクターブ。荒さ、尾根、うねり、細部、川、台地、3D 密度は 2 オクターブ。
- **川**: `river` の 0 付近の細い帯が陸を横切る。水路は海面の下まで削るので水が入り、海とつながる。谷の幅で丘と山を弱めるので、川は谷底を流れ、山を横切るところは峡谷になる。
- **台地**: 別の 2D ノイズ `N_terrace(x/500, z/500)` が 0.25 を超える範囲で、高さ 90 以上を 12 ブロックの段に寄せる。段の中の位置 f(0〜1)を `f' = S((f - 0.7) / 0.3)` に置き換え、段の縁に崖、上に平らな面を作る。暑く乾いた気候の台地は赤い砂の台地(red_mesa)になる。
- **山**は尾根ノイズの稜線に沿って高くなる。3D の変形が強く、崖と張り出しができる。基準高度は 205 未満、密度変形は最大 42。地表の走査は上側の格子点 y=248 から始める。
- 補間格子、外周セル、石の一括充填、斜面の判定は v1 と同じ作り。石の一括充填は generator 3 の最大の地表深さを使う。y=8 より下は全格子点で密度が正、y=248 より上は負になるので、外側のセルでノイズを省ける。

## 2. 気候とバイオーム

### 気候

温度(基本波長 2600、2 オクターブ)と湿度(基本波長 1000、3 オクターブ)の 2 軸。参照座標に振幅 20、波長 50、2 オクターブの揺らぎを加える。x は `(x, z)`、z は `(x + 791, z - 313)` を参照する。生の温度と湿度は v1 の `temperature_map` と `climate_map` でそれぞれ [0,1] に広げる。温度から `max(top - 90, 0) * 0.0025` を引き、[0,1] に clamp する。

### 地形の種類

列の地質の高さ `top` と、川の水路の強さで決める。v1 の 5 種類に 3 種類(DeepSea、River、Highland)を足す。

| 種類 | 条件(上から順に判定) |
| --- | --- |
| River | `chan >= 0.5` かつ `top <= SEA_LEVEL + 1` |
| DeepSea | `top < 36` |
| Shallows | `top < 56` かつ `top >= 49` かつ温度 `>= 0.38`(v1 と同じ) |
| Sea | `top < 56` |
| Beach | `top <= 58` |
| Land | `top <= 99` |
| Highland | `top <= 139` |
| Mountain | `top >= 140` |

### バイオームの選び方

v1 と同じく、同じ地形の種類の中で、温度・湿度の代表点(範囲の中点)に一番近いものを選ぶ(同じ距離なら TOML の定義順)。
`biomes.toml` の各バイオームに `generator`(既定 2)を足し、v2 は `generator = 3` のものだけから選ぶ。v1 は `generator = 2` のものだけから選ぶので、v2 のバイオームを足しても v1 の選び方は変わらない。

温度は波長 2600 の滑らかな場で決まる。暑い組(dune_waste、amber_savanna、amber_plateau、red_mesa、verdant_tangle、warm_lagoon)と寒い組(tundra_flat、snowy_spruce、frost_tops、snow_peaks、floe_sea、ice_basin、ice_river、pebble_shore)が直接隣り合う割合を、3 シードで 0.5% 以下にする(テストで確かめる)。

### 一覧(全 29 種)

温度 / 湿度は代表点。木の密度は 4×4 区画あたりの確率。

| 名前 | 種類 | 温度 / 湿度 | 地表 / 下層 | 特徴 |
| --- | --- | --- | --- | --- |
| `deep_basin` | DeepSea | 0.60 / 0.50 | 砂利 / 粘土 | 深い海。底に粘土のまだら |
| `ice_basin` | DeepSea | 0.12 / 0.50 | 砂利 / 砂利 | 凍る深い海 |
| `blue_reach` | Sea | 0.55 / 0.50 | 砂 / 砂 | 温かくも寒くもない海。底に砂利・粘土 |
| `floe_sea` | Sea | 0.12 / 0.50 | 砂利 / 砂利 | 海面が凍り、流氷(固めた氷)が浮く |
| `warm_lagoon` | Sea | 0.88 / 0.50 | 砂 / 砂 | 暖かい海 |
| `sunlit_shoal` | Shallows | 0.70 / 0.50 | 砂 / 砂 | 浅瀬 |
| `golden_shore` | Beach | 0.70 / 0.50 | 砂 / 砂 | 砂浜 |
| `pebble_shore` | Beach | 0.15 / 0.50 | 砂利 / 砂利 | 小石の浜 |
| `river_run` | River | 0.55 / 0.50 | 砂 / 砂 | 川。底に粘土・砂利 |
| `ice_river` | River | 0.10 / 0.50 | 砂利 / 砂利 | 凍る川 |
| `tundra_flat` | Land | 0.08 / 0.30 | 雪 / 土 | 雪の平原。トウヒがまばら |
| `snowy_spruce` | Land | 0.10 / 0.75 | 雪 / 土 | 雪の針葉樹林 |
| `spruce_reach` | Land | 0.27 / 0.55 | 草 / 土 | 針葉樹林。ポドゾルのまだら、シダ、キノコ |
| `birch_glade` | Land | 0.45 / 0.55 | 草 / 土 | シラカバ林と白い花 |
| `flower_lea` | Land | 0.50 / 0.30 | 草 / 土 | 花の野。木はほとんどない |
| `broadleaf_wood` | Land | 0.55 / 0.75 | 草 / 土 | オーク・ダークオーク・シラカバの森。キノコ |
| `pale_thicket` | Land | 0.35 / 0.92 | 草 / 土 | ペールオークの林。苔のまだら |
| `blossom_vale` | Land | 0.62 / 0.50 | 草 / 土 | サクラの谷。桃色の花 |
| `mire_flats` | Land | 0.70 / 0.92 | 草 / 泥 | 湿地。泥のまだら、マングローブ、青い花 |
| `amber_savanna` | Land | 0.78 / 0.30 | 草 / 土 | 乾いた草原。粗い土のまだら、アカシア、乾いた草 |
| `verdant_tangle` | Land | 0.88 / 0.85 | 草 / 土 | 密林。高いジャングルの木、シダ |
| `dune_waste` | Land | 0.92 / 0.10 | 砂 / 砂岩 | 砂の荒れ地。枯れ木 |
| `frost_tops` | Highland | 0.10 / 0.50 | 雪 / 石 | 雪の高地 |
| `windy_downs` | Highland | 0.42 / 0.30 | 草 / 土 | 風の丘。急斜面は石 |
| `high_meadow` | Highland | 0.50 / 0.75 | 草 / 土 | 高原の花畑。トウヒがまばら |
| `amber_plateau` | Highland | 0.80 / 0.55 | 草 / 土 | アカシアの台地 |
| `red_mesa` | Highland | 0.92 / 0.15 | 赤い砂 / テラコッタの帯 | 赤い台地。崖に色の帯 |
| `snow_peaks` | Mountain | 0.20 / 0.50 | 雪 / 石 | 雪の峰。固めた氷のまだら |
| `stone_spires` | Mountain | 0.70 / 0.50 | 石 / 石 | 岩の峰。方解石・凝灰岩・安山岩のまだら |

色(草・葉・水)と降水(雨・雪・なし)は実装時に自作の値を決める。寒い組は雪、`dune_waste` と `red_mesa` は降水なし、ほかは雨。

### 地表のレシピ(v2 で足す項目)

`biomes.toml` に次の任意項目を足す(v1 のバイオームは使わない)。

- `patches = [{ block = "podzol", min = 0.62 }, ...]` で地表のまだらを指定する。列ごとのまだらノイズ(波長 24、2 オクターブ)を `climate_map` で [0,1] に広げた値 v について、`min <= v` を満たす一番大きい `min` のブロックで地表(水底なら水底の最上段)を置き換える。陸の急斜面は帯または `slope` を使う。
- `bands = ["terracotta", "orange_terracotta", ...]` で地層の帯を指定する。陸の下層と急斜面のブロックは、高さ y と帯のずれ `floor(3 * N_band(x/64, z/64))`(2 オクターブ)から `bands[(y + ずれ).rem_euclid(長さ)]` で選ぶ。red_mesa の崖が縞模様になる。
- `ice_floes = true` で流氷を有効にする。`freeze` は海面 y=56 の水を氷にする。`ice_floes` の水面では v > 0.70 で固めた氷に置き換え、v > 0.82 で y=57、v > 0.90 で y=58 の空気にも固めた氷を置く。
- `trees = [{ wood = "spruce", shape = "cone", height = [6, 9], weight = 3 }, ...]`: 木の種類。区画ごとに密度の抽選とは別のハッシュを使い、重みで 1 種類を選ぶ。リストが空のバイオームには木を生やさない。原木は `<wood>_log`、葉は `<wood>_leaves` の自然の状態(persistent=false)。形は v1 の `round`、`cone`、`broad` で、種類ごとの `height` を使う。`round` では `big` の確率で枝のある大きな樹形を選ぶ。原木は空気または種類を問わず葉を置き換え、葉は空気にだけ置く。
- `plants = [{ block = "short_grass", chance = 0.30 }, { block = "fern", chance = 0.06 }, { flowers = ["allium", "pink_tulip"], chance = 0.04 }]`: 草花。列ごとのハッシュ u を `chance` の累積と比べ、最初に u を超えた項目を選ぶ。`flowers` は別のハッシュを使い、ワールド座標で 8×8 に区切った区画ごとにその項目の花を 1 種類選ぶ。同じ区画の同じリストからは同じ花が選ばれる。

地表から `depth` より深い固体は石にする。水底は最上段にまだらを適用し、その下は `underwater` を使う。陸の急斜面は帯か `slope`、緩斜面は `surface` にまだらを適用し、その下は帯か `subsurface` を使う。木は草ブロック、粗い土、雪ブロック、ポドゾル、苔ブロック、泥の上に根付く。

レジストリでは `generator` を `u8` で保持し、2 (既定) と 3 を受け付ける。ビルド時に 2 は従来の 5 地形、3 は全 8 地形それぞれに定義があることを検査する。次の任意項目は省略時に空のスライスまたは `false` になり、有効なレシピは `generator = 3` に定義する。

- `patches: &'static [Patch]` の各要素は `block: BlockState` と `min: f64`。しきい値は 0〜1 で、配列を `min` の昇順にする。
- `bands: &'static [BlockState]` は定義順のまま保持する。`ice_floes: bool` を有効にするには `freeze = true` が必要。
- `trees: &'static [TreeKind]` は `wood` から原木・葉の先頭状態 (`log: BlockState`、`leaves: BlockState`) を引く。`shape: TreeShape` は round/cone/broad、`height: [u8; 2]` は `3 <= min <= max <= 12`、`weight: u16` は 1 以上、`big: f64` は 0〜1 (既定 0)。木の定義がある場合は `tree_density > 0` が必要。
- `plants: &'static [Plant]` の各要素は `blocks: &'static [BlockState]` と `chance: f64`。`block` か空でない `flowers` の一方を指定し、確率は個別・合計ともに 0〜1 に収める。

未知のブロック名やフィールドはビルドエラーになる。

### 草花の規則

- 地質の地表が海面より高く、その 1 段上が空気の列を調べる。まだらや洞窟を適用した後の地表ブロックを土台として判定し、選んだ草花に合う場合だけ置く。
- 短い草、シダ、花、キノコ、短い乾いた草は、草ブロック、ポドゾル、苔ブロック、土、粗い土に置ける。枯れ木と短い乾いた草は、砂、赤い砂、粗い土、すべてのテラコッタに置ける。
- 木を植えた後に空気を調べるので、幹や葉とは重ならない。洞窟の入口で地表が空気や水になった列には置かない。
- 列の座標と seed だけから決め、チャンクの生成順に依存しない。

## 3. 足すブロック(状態 ID 271〜)とアイテム(500〜)

パックに画像があり、地形で使うもの。立方体と、草花と同じ `cross` だけにする(新しいモデルは作らない)。

| ブロック | 画像 | 主な使い道 | 掘る道具 / 落とすもの |
| --- | --- | --- | --- |
| `podzol` | dirt_podzol_top / side、底は dirt | 針葉樹林のまだら | シャベル / 土 |
| `red_sand` | red_sand | red_mesa の地表(落下する) | シャベル / 自分 |
| `red_sandstone` | redsandstone_top / side / bottom | 赤い砂の下 | つるはし / 自分 |
| `mud` | mud | 湿地 | シャベル / 自分 |
| `clay` | clay | 川・海の底のまだら | シャベル / 自分 |
| `packed_ice` | ice_packed | 流氷、雪の峰 | つるはし / 自分 |
| `moss_block` | moss_block | pale_thicket のまだら | シャベル / 自分 |
| `calcite` | calcite | 岩の峰 | つるはし / 自分 |
| `tuff` | tuff | 岩の峰 | つるはし / 自分 |
| `fern` | fern(草の色で着色) | 森の草 | 素手 / なし(短い草と同じ扱い) |
| `dead_bush` | deadbush | 砂の荒れ地 | 素手 / 棒 0〜1 本 |
| `short_dry_grass` | short_dry_grass | 乾いた草原 | 素手 / なし |
| `brown_mushroom` | mushroom_brown | 森の地面 | 素手 / 自分 |
| `red_mushroom` | mushroom_red | 森の地面 | 素手 / 自分 |

アイテムは各ブロックに 1 つ(アイテム ID 500 から)。草花は水で流れ、置ける土台は上の「草花の規則」と同じ。作り方は赤い砂 4 → 赤い砂岩 1 だけ足す(砂岩と同じ形)。

## 4. 構造物の段階(担当 H 向け)

v2 の生成の最後に `crate::structures::place(terrain, chunk, cx, cz)` を呼ぶ。現時点ではブロックを書き込まず、村などの配置を追加する入口として使う。

- 問い合わせの関数(どれも seed と座標だけで決まり、チャンクの生成順に依存しない):
  - `TerrainGenerator::surface_y(x, z)`: 地質の地表の高さ(木・草花・氷を含まない)
  - `TerrainGenerator::biome_at(x, z)`: 列のバイオーム ID(`world::biomes::BIOMES` の添字)
  - `TerrainGenerator::column_info(x, z) -> ColumnInfo { surface_y, biome, kind, underwater }`: 上の 2 つに加え、バイオームの地形分類と `surface_y < SEA_LEVEL` の判定を返す。v1 でもその版の分類で使える
- 置き方の決まり: 構造物の位置は、木と同じく「ワールド座標の区画ごとに seed から決める」。生成中のチャンクに入るブロックだけを書く。近くの区画の構造物も調べ、はみ出した分を書く。共有の状態を持たない。
- 段階は木と草花の後なので、構造物は木や草を上書きしてよい。洞窟の入口の上は避ける。

## 5. ほかの変更

- `Generator::Terrain2`(番号 3)。`Generator::from_id(3)` で選ぶ。未知の番号は従来どおり DebugHills。
- ローカルと Durable Object で、新規ワールドの既定は 3。既存ワールドは保存された番号を使い、生成方式が欠けている旧メタデータには 1 を補う。ローカルでは `?gen=terrain2` で 3、`?gen=terrain` で 2 を選べる。
- v2 では、海面より上に固体の足場があり、その直上からワールドの最上段まで空気が続く列を出現地点に選ぶ。
  木の葉や幹が頭上にかかる列は候補から外す。
- F3 には生成方式の名前を `Terrain2` と表示する。タイトル画面の背景には 2 を使う。
- サーバーは 2 と 3 で対応する `TerrainGenerator` を保持し、チャンク生成・バイオーム名・降水・水の凍結に使う。外部チャンク生成とバイオーム色の WASM キャッシュはシードと生成方式の組で切り替える。
- 決定性の検査は native、Node の WASM、`--edge` で指定した Durable Object、`--browsers` で指定したブラウザーの `terrain2` 指紋も比較する。
- `server_terrain2_fingerprint` を追加し、`server.wasm` とホスト間の ABI を 11 から 12 に更新した。ゲームのバイナリパケットとワールドの保存形式は従来の版を使う。

## 性能の目安

v1 の `terrain_bench`(seed 2026、625 チャンク)で平均約 1.0 ms/チャンク。v2 はこの 1.3 倍以内を目標にする。増えるのは 2D ノイズ(尾根・うねり・川・台地)と、列ごとのまだら・帯。

## 仕様(実装)

`terrain2_fingerprint(2026) = 1022d9f711d4f85f`。原点付近の 25 チャンクと間隔 32 の 24 チャンクを走査し、各チャンクの 256 列のバイオーム ID に続けて、全ブロックの ID を FNV-1a に入れる。native と Node 上の WASM で同じ値を確認した。

高さと川は x/z が −2048 から 2048 未満の範囲を 64 ブロック間隔で測った。川の割合は高さ 56 以上の列を分母にした。暑い組と寒い組の接触は同じ範囲を 16 ブロック間隔で東・南に数えた。`hot_and_cold_neighbours_are_rare` と同じく山を除き、片側が Land または Beach の組を集計した。括弧内は山を含む全組の集計。

| seed | 海 | 高さの範囲 | 陸の River | 暑い組と寒い組の接触 |
| --- | ---: | ---: | ---: | ---: |
| 0 | 44.4580% | 24〜184 | 2.0659% | 0 / 56,877 = 0.0000% (0 / 130,560) |
| 2026 | 56.4697% | 23〜172 | 1.5704% | 0 / 48,978 = 0.0000% (0 / 130,560) |
| −71 | 49.2676% | 24〜179 | 1.8287% | 0 / 58,156 = 0.0000% (0 / 130,560) |

同じ 3 シードの 512×512 列を 32 ブロック間隔で調べ、generator 3 の全 29 種が出現した。地形のしきい値とバイオームの代表点は設計値を採用した。

`cargo run --release -p worldgen --example terrain_bench` の実測値。seed 2026 の 625 チャンクを同じ実行で生成し、初期化時間を除いた。

| 生成方式 | 平均 (ms/チャンク) | 最大 (ms/チャンク) |
| --- | ---: | ---: |
| Terrain | 0.838 | 2.936 |
| Terrain2 | 0.770 | 2.337 |

地図は `cargo run --release -p worldgen --example terrain_map -- 2026 32 out.ppm terrain2` で出力できる。第 4 引数を省略すると Terrain を使う。
