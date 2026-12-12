# アイテム、インベントリ、ゲームモード

`data/registry/items.toml` はこのプロジェクト独自のアイテム定義。`world/build.rs` が読み、`world::items` の表を生成する。ID は保存用の安定した `u16` で、1 から割り当て、既存 ID を変更しない。0 は空の枠を表す。ブロックの状態 ID とは別の名前空間。

`oak_leaves` アイテム（ID 12）は `placed_oak_leaves`（状態 ID 51）を置く。どちらの葉も中クリックで同じアイテムを選べる。サバイバルで設置した葉を掘ると葉アイテムを 1 個落とし、地形の葉ではリンゴの抽選がある。[葉の消滅とドロップ](random-ticks.md#葉)

各エントリーは `name`（snake_case）、`id`、`max_stack`（省略時64、1〜64）、任意の `block`、`texture`、`spawn`、`tool = { kind, tier }` を持つ。道具には任意の `speed`（整数1〜255）で採掘速度を指定できる。`block` と `texture` の両方が無い定義はビルドエラー。道具は `max_stack = 1` が必須。重複した名前・ID、ID 0、不明なブロック、不正なスタック上限はビルドエラー。水源のブロックアイテムはクリエイティブ用で、流れる水には対応するアイテムがない。ブロック以外のアイテムも `block` の省略で表現できる。

`items::ITEMS` / `COUNT`、`info(id)`、`by_name(name)`、`for_block(state)` を公開する。置く状態はそのブロックの最初の状態。スラブや階段などのどの状態も同じアイテムに戻る。

| ID | 名前 | 表示名 | 画像キー | 最大個数 |
| ---: | --- | --- | --- | ---: |
| 610 | `empty_map` | 白紙の地図 | `map_empty` | 64 |
| 611 | `filled_map` | 地図 | `map_filled` | 64 |

地図の枠は `damage` に地図番号を保存する。[地図](maps.md)

## インベントリ

プレイヤーごとに36枠。0〜8がホットバー、9〜35が所持品。選択枠は0〜8。各枠は空、または `{ item: u16, count: u8 }` で、数は1〜そのアイテムの `max_stack`。

`add(item, count)` は同じアイテムの既存スタックを小さい枠番号順に埋め、その後で空き枠を0〜35の順に埋める。戻り値は余り。選択枠から1個取り出す操作と、検証付きの枠設定を持つ。不明なアイテムを追加した場合は全数を余りとして返す。

現行のプレイヤーデータは版 8 で、所持品・一時枠・体力や満腹度の状態・ベッドのリスポーン地点・防具 4 枠を書き出す。以下の表は旧版 2 の配置。結果枠は毎回計算するため保存しない。現行形式は [保存形式](storage.md#耐久値の保存) を参照。

| 順序 | 内容 |
| --- | --- |
| 1 | バージョン u8（2） |
| 2 | 選択枠 u8（0〜8） |
| 3 | 所持品36枠 |
| 4 | クラフト4枠（左上から行順） |
| 5 | カーソル1枠 |

各枠は `[item u16 BE, count u8]`、空は `[0, 0, 0]`。バージョン2は計125バイト。旧バージョン1（110バイト、選択枠と所持品36枠のみ）も読み込み、一時枠を空にする。どちらも未知のID、数や選択枠の範囲外、短いデータ、余分なバイト、未知の版はエラー。`connect_at` のホスト提供バイト列が不正ならモードに応じた初期インベントリへ戻す。

接続時は復元したクラフト枠とカーソルを所持品へ戻し、入りきらない分をプレイヤー位置に落とす。閉じた画面から再開し、保存時に満杯でも物の個数を保つ。返却順や初速・拾得待ちは [crafting.md](crafting.md#閉じる切断保存) を参照。

## ゲームモードと編集

`Server::set_game_mode` で接続前にワールドのモードを設定する。既定は `Creative`。

- Creative: 初期ホットバーは stone、dirt、oak_planks、oak_slab、oak_log、glass、oak_leaves、water、lamp_block を各1個。既存と同じ有効な状態を置け、数は減らない。ブロック選択と中クリックはサーバーへ枠設定を送る。
- Survival: 初期インベントリは空。置く状態のアイテムと選択枠のアイテムが一致し、置き換える先が 空気・水（水源と流れる水）・短い草、または置く状態と同じブロック名の場合のみ配置できる。同じブロック名なら状態の変更（下半分のスラブから両方のスラブなど）を許す。変更に成功すると1個消費する。破壊は道具に対応した時間制採掘を使い、段階条件を満たす場合に対応アイテムをドロップする。硬さ、受付・中断条件、クライアントの動きは [mining.md](mining.md) を参照。近づくとインベントリに入る。入りきらない分は地面に残る。両モードで選択枠から Q（キー設定で変更可能）で捨てられる。移動、待ち時間、拾得範囲、寿命、プロトコルの数値は [entities.md](entities.md) を参照。

両モードで従来の距離、チャンク送信済み、状態、植物の支持面などの判定を維持する。拒否された編集は送信者へ実際のブロックを訂正送信する。

サバイバルではブロック選択画面を開けず、中クリックは対応アイテムがあるホットバー枠の選択のみ。空・非ブロックアイテムからの配置、壊せないブロックの採掘は送信しない。採掘ではクライアント予測でブロックを消さず、サーバーの更新を待つ。配置の向きなどは既存の `placementState` を使う。ホットバーの表示・数はサーバーが送る内容を使い、localStorage の旧ホットバー設定は使用しない。F3表示にモードを含める。

## 落とし物の定義

| 対象 | 定義と規則 | 仕様 |
| --- | --- | --- |
| Mob | [`loot.toml`](../data/registry/loot.toml) に全種類のドロップを定義し、項目ごとに最小〜最大（両端を含む）から一様に個数を選ぶ。 | [Mob のルートテーブル](mobs.md#ルートテーブル) |
| ブロック | [`blocks.toml`](../data/registry/blocks.toml) の `drop` が落とすアイテムを指定し、採掘時は道具の種類と段階の条件を適用する。 | [道具とドロップ条件](mining.md#道具とドロップ条件) |
| 個別の規則 | 地形の葉はリンゴを抽選し、作物は成長段階に応じて落とす。爆発で壊れたブロックは 1/3 の確率で落とし物を出す。溶岩で死んだ Mob の肉は焼いた肉になる。 | [葉](random-ticks.md#葉)、[作物](farming.md#収穫と支え)、[爆発](mobs.md#クリーパーと爆発⑦-3c)、[溶岩](mobs.md#環境からのダメージ) |

`loot.toml` で `block` を指定すると、ブロックのドロップ個数を最小〜最大（両端を含む）から一様に選ぶ。枯れ木はこの定義で棒を 0〜1 本落とす。

## プロトコルとABI

所持品導入時のプロトコルは4。既存のパケット番号は変更しない。Welcome末尾に `game_mode u8`（0=Creative、1=Survival）を追加する。

| 方向 | 番号 | 内容 |
| --- | --- | --- |
| C2S | 0x04 | SelectSlot: slot u8 |
| C2S | 0x05 | CreativeSetSlot: slot u8, item u16 BE, count u8。item 0 は空 |
| S2C | 0x06 | Inventory: selected u8, 枠数 u8（必ず36）、36個の item u16 BE / count u8。空は0 / 0 |

InventoryはWelcome直後、および選択枠を含む変更があったtickに1回送る。同一tickの複数操作は集約する。CreativeSetSlotの権限・内容が不正なら拒否数を増やし、正しいInventoryを再送する。SelectSlotの範囲外も拒否する。受信デコード時に選択枠、枠数、ID、個数、末尾バイトを検証する。

サーバーABIは6。モード設定、接続時の任意インベントリ、`inventory_data` をWASMとTypeScriptへ公開する。クライアントWASMはモード、選択枠、全36枠、アイテム表を公開し、新しい操作をエンコードする。クライアントABIには既存のバージョン番号がない。

決定性ハッシュにはモードと全接続クライアントのID・インベントリをID順に含める。前のインベントリPRでCreativeのseed=2026 / 600 ticksのシナリオのハッシュが `88d6e0e1abd58ec4` から `39573e99c270f551` に変わった。理由はWelcomeへの `game_mode` の追加、Inventoryパケットの送信、状態ハッシュへのゲームモードとインベントリの追加。この変更では地形とノイズのフィンガープリントは変わらなかった。当時の参照値は地形 `306de3457a481f24`、ノイズ `d5166400c68a1c45`。

## ホストの保存

シングルプレイは `meta.json` の `gameMode`（`creative` / `survival`）を保存する。項目がない旧ワールドはcreative、不正な値はメタデータ検証エラー。URLの `mode=survival` は新規作成時だけ適用する。プレイヤーのデータはOPFSの `player.dat` に自動保存・明示保存で書き、起動時に復元する。アーカイブでは `player.dat` は任意のファイルとして入出力する。中身の意味はRustコアが検証する。

マルチプレイはSQLiteの `meta.gamemode` にモードを保存し、欠落時はcreative。変更UIは今回提供しない。ユーザーごとのプレイヤーデータは位置と一緒にメモリ上で記録して再接続へ渡す。Durable Object再起動を越える永続化はM4。

エンティティ追加後の現在のシナリオ値と旧値からの変更理由は [entities.md](entities.md#決定性の現在値) を参照。

## 道具アイテム

ホットバー、インベントリ、地面に落ちた非ブロックアイテムは、`items.toml` の `texture` で、公式パックから取り出した同じ16×16の画像を参照する。アイテム画像用レイヤーの開始位置はクライアントの WASM が返す。[画像の対応付けと仮パックの追加手順](texture-packs.md#開発と検証)

温帯の家畜のドロップと産卵には以下のキーを使う。今後アイテムを追加するときは、用意済みのキーを `items.toml` の `texture` に指定する。

| モブ | 用意したアイテムのキー |
| --- | --- |
| ニワトリ | `raw_chicken`（生の鶏肉）、`feather`（羽根）、`egg`（卵） |
| ウシ | `raw_beef`（生の牛肉）、`leather`（革） |
| ブタ | `raw_porkchop`（生の豚肉） |
| ゾンビ | `rotten_flesh`（腐った肉） |
| スケルトン | `bone`（骨）、`arrow`（矢） |
| クリーパー | `gunpowder`（火薬） |

| ID | 名前（texture も同名） | 種類 | tier |
| --- | --- | --- | --- |
| 31 | wooden_pickaxe | pickaxe | 1 |
| 32 | wooden_axe | axe | 1 |
| 33 | wooden_shovel | shovel | 1 |
| 34 | stone_pickaxe | pickaxe | 2 |
| 35 | stone_axe | axe | 2 |
| 36 | stone_shovel | shovel | 2 |
| 37 | copper_pickaxe | pickaxe | 3 |
| 38 | copper_axe | axe | 3 |
| 39 | copper_shovel | shovel | 3 |
| 40 | iron_pickaxe | pickaxe | 4 |
| 41 | iron_axe | axe | 4 |
| 42 | iron_shovel | shovel | 4 |
| 50 | wooden_hoe | hoe | 1 |
| 51 | stone_hoe | hoe | 2 |
| 52 | copper_hoe | hoe | 3 |
| 53 | iron_hoe | hoe | 4 |
| 88 | golden_pickaxe | pickaxe | 3 |
| 89 | golden_axe | axe | 3 |
| 90 | golden_shovel | shovel | 3 |
| 91 | golden_hoe | hoe | 3 |
| 92 | diamond_pickaxe | pickaxe | 5 |
| 93 | diamond_axe | axe | 5 |
| 94 | diamond_shovel | shovel | 5 |
| 95 | diamond_hoe | hoe | 5 |
| 200 | wooden_sword | sword | 1 |
| 201 | stone_sword | sword | 2 |
| 202 | copper_sword | sword | 3 |
| 203 | iron_sword | sword | 4 |
| 204 | golden_sword | sword | 3 |
| 205 | diamond_sword | sword | 5 |

道具はすべて `block = None`、`max_stack = 1`。`items::info` から `tool.kind`、`tool.tier`、`tool.speed()` と `texture` を取得できる。Creative の選択画面で選んでホットバーへ入れ、Qで捨てられる。採掘速度とドロップ条件は [mining.md](mining.md#道具とドロップ条件) を参照。最大使用回数と消費条件は [耐久値](#耐久値) を参照。鍬の使い方とレシピは [farming.md](farming.md) を参照。

金インゴット（`gold_ingot`、ID 86）とダイヤモンド（`diamond`、ID 87）は64個まで積める素材。ダイヤモンド鉱石のブロックアイテム（ID 96）はクリエイティブで取得できる。

剣での採掘は、素手と同じ時間とドロップ条件で処理する。サバイバルでは掘り終えるたびに耐久値を 1 消費する。

## 革

革（`leather`、ID 206）は 64 個まで積める素材。アイテム画像のキーも `leather`。ウシを倒すと 0〜2 個落とし、革の防具の材料に使う。

## 防具

サバイバルでは E で開く所持品画面に、頭・胴・脚・足の順で防具欄が縦に並ぶ。装着中の防具には残り耐久値が表示され、空の枠はパックに対応する絵があればそれを表示する。防具を着けると体力の上に防御値が表示される。装着・交換では素材ごとの音、取り外しでは共通の音が鳴る。[防具の HUD](health.md#防具による軽減) [効果音](audio.md)

`items.toml` の任意キー `armor = { slot, defense }` で部位と防御値を指定する。部位は `head`、`chest`、`legs`、`feet` のいずれかで、防御値は 1〜20。`max_stack = 1` と `durability` が必須で、`tool` との併用はビルド時に拒否する。各アイテムの `texture` は名前と同じ。Rust の `ItemInfo.armor` は部位と防御値を返す。

| ID | 名前 | 部位 | 防御値 | 最大耐久値 |
| --- | --- | --- | ---: | ---: |
| 210 | leather_helmet | head | 1 | 60 |
| 211 | leather_chestplate | chest | 3 | 80 |
| 212 | leather_leggings | legs | 2 | 70 |
| 213 | leather_boots | feet | 1 | 60 |
| 214 | copper_helmet | head | 2 | 110 |
| 215 | copper_chestplate | chest | 4 | 150 |
| 216 | copper_leggings | legs | 3 | 140 |
| 217 | copper_boots | feet | 1 | 120 |
| 218 | iron_helmet | head | 2 | 170 |
| 219 | iron_chestplate | chest | 6 | 240 |
| 220 | iron_leggings | legs | 4 | 220 |
| 221 | iron_boots | feet | 2 | 190 |
| 222 | golden_helmet | head | 2 | 50 |
| 223 | golden_chestplate | chest | 5 | 70 |
| 224 | golden_leggings | legs | 3 | 65 |
| 225 | golden_boots | feet | 1 | 55 |
| 226 | diamond_helmet | head | 3 | 380 |
| 227 | diamond_chestplate | chest | 8 | 540 |
| 228 | diamond_leggings | legs | 6 | 500 |
| 229 | diamond_boots | feet | 3 | 440 |

全身の防御値は革 7、銅 10、鉄 14、金 11、ダイヤモンド 20。頭・胴・脚・足に 1 枠ずつあり、その部位の防具を 1 個ずつ着けられる。両ゲームモードで、選択中の防具を右クリック（`UseItem`）すると対応する部位に着ける。装着済みなら選択枠と入れ替える。所持品のクリック操作でも装着と取り外しができる。死亡時は装着中の防具も消耗値を保って落とす。[枠と操作](crafting.md#枠と操作) [ダメージ軽減](health.md#防具による軽減)

### プロトコル 37

`ClickSlot` は 0〜84 を受け付ける。防具枠 81〜84 を操作できるのは `screen = 0` のとき。`Inventory` は画面にかかわらずチェストの後ろに防具 4 枠を載せる。`PlayerArmor`（S2C `0x21`）は接続 ID（u32）と頭・胴・脚・足のアイテム ID（各 u16、空は 0）をビッグエンディアンで送る。他プレイヤーの防具は、そのプレイヤーが見えている相手にだけ同期する。新しく見えた相手には `PlayerSpawn` の直後に送り、引き続き見えている相手には防具欄のアイテム ID が変わった tick にだけ送る（耐久値だけの変化では送らない）。本人の防具は `Inventory` から取得する。

クライアント WASM の `client_slot_item`、`client_slot_count`、`client_slot_damage` では 81〜84 が防具。アイテムレジストリの `armor` は `{ slot, defense }` または `null` で、部位は頭から足の順に 0〜3。他プレイヤーは `client_player_armor(id, slot)` でアイテム ID を取得する。サーバー WASM の ABI は 11。

他プレイヤーの装備は、標準・カスタムスキンの上に、頭・胴・腕・脚の箱を少し膨らませて重ねる。本体と同じ回転中心を使い、頭の向きや歩行時の腕・脚の振りに追従する。素材ごとの 64 × 32 の画像は兜・胴当て・靴に `_1`、脚当てに `_2` を使い、革は茶色を掛ける。透明部分からは下のスキンが見え、画像がない部位は防具を表示しない。[テクスチャパック](texture-packs.md)

## 2×2 クラフトで追加したアイテム

| アイテムID | 名前 | ブロック状態ID | texture | max_stack |
| --- | --- | --- | --- | --- |
| 43 | stick | なし | stick | 64 |
| 44 | crafting_table | 49 | 上・横・下の専用テクスチャ | 64 |

作業台の各面には公式パックで対応する画像を使う。作業台は `dig_ticks = 40`、`tool = "axe"`、`min_tier = 0`。サバイバルの E はインベントリ画面を開く。2×2導入時のプロトコル6でクラフト枠・結果・カーソルを追加した。操作、追加レシピ、保存形式と接続時の返却、現在の決定性ハッシュは [crafting.md](crafting.md) を参照。

## 作物

| アイテムID | 名前 | ブロック状態 ID | texture | max_stack |
| --- | --- | --- | --- | --- |
| 54 | wheat_seeds（小麦の種） | 54（小麦の段階 0） | wheat_seeds | 64 |
| 55 | wheat（小麦） | なし | wheat | 64 |
| 97 | carrot（ニンジン） | 95（段階 0） | carrot | 64 |
| 98 | potato（ジャガイモ） | 99（段階 0） | potato | 64 |
| 101 | beetroot_seeds（ビートの種） | 103（段階 0） | beetroot_seeds | 64 |
| 103 | melon_seeds（スイカの種） | 107（つるの段階 0） | melon_seeds | 64 |
| 104 | pumpkin_seeds（カボチャの種） | 111（つるの段階 0） | pumpkin_seeds | 64 |
| 106 | melon（スイカの実） | 115 | ブロックの面 | 64 |
| 107 | pumpkin（カボチャの実） | 116 | ブロックの面 | 64 |

## 木材・葉・苗木・花

追加の8種（スプルース、シラカバ、ジャングル、アカシア、ダークオーク、サクラ、マングローブ、ペールオーク）は、それぞれ原木・板・葉・苗木の順にアイテム ID 120〜151 を使う。152 は `oak_sapling`、153〜162 は `allium`、`azure_bluet`、`blue_orchid`、`cornflower`、`lily_of_the_valley`、`oxeye_daisy`、`orange_tulip`、`pink_tulip`、`red_tulip`、`white_tulip`。108〜119 は空き。

`items.toml` の `block` は、ブロック名で先頭の状態を選び、`spruce_leaves[persistent=true]` のように状態名を書くとその状態を選ぶ。追加の葉はどちらの状態を手で掘っても同じ葉アイテムを1個落とし、中クリックでもそのアイテムを選べる。原木と板の燃料は各320 tick、苗木は各80 tick。

苗木（マングローブは `mangrove_propagule`）は草ブロック、土、粗い土、乾いた耕地、湿った耕地の上に段階0で置ける。支えを失って壊れたときはサバイバルでのみ苗木1個を落とす。水で流されたときは苗木1個を落とす。花は既存の花と同じく、遮蔽するブロックの上に置ける。花は支えを失っても残り、水に流されると同じ花を1個落とす。[木材と苗木のレシピ](crafting.md#木材と苗木のレシピ)

骨粉（`bone_meal`、ID 163）は 64 個まで積める。画像はアイテム atlas の `dye_powder` の variant 15（`textures/items/dye_powder_white`）。苗木の成長を進めたり、草地に短い草や花を生やしたりできる。[骨粉の使い方](farming.md#骨粉)

## 石材と資源ブロック

すべて 64 個まで積める。設置すると表のブロック状態になり、アイテムの表示にはブロック面のテクスチャを使う。`coal_block` の燃料値は 12800 tick（石炭 8 個分）。石炭 9 個を固めると、燃料としては石炭 1 個分を失う。

| アイテム ID | 名前 | ブロック状態 ID |
| --- | --- | --- |
| 164 | `stone_bricks` | 177 |
| 165 | `mossy_stone_bricks` | 178 |
| 166 | `cracked_stone_bricks` | 179 |
| 167 | `chiseled_stone_bricks` | 180 |
| 168 | `smooth_stone` | 181 |
| 169 | `andesite` | 182 |
| 170 | `polished_andesite` | 183 |
| 171 | `diorite` | 184 |
| 172 | `polished_diorite` | 185 |
| 173 | `granite` | 186 |
| 174 | `polished_granite` | 187 |
| 175 | `mossy_cobblestone` | 188 |
| 176 | `coal_block` | 189 |
| 177 | `copper_block` | 190 |
| 178 | `iron_block` | 191 |
| 179 | `gold_block` | 192 |
| 180 | `diamond_block` | 193 |

## 染料と色ブロック

表の列名と色を `<color>_<列名>` の形でつなぐとアイテム名になる。羊毛の「—」は[既存の羊毛](#羊毛)を参照。素焼きのテラコッタ（`terracotta`）はアイテム ID 428、状態 ID 222。アイテム ID 197〜399 は空き。

染料は羊を右クリックすると、その羊の毛をその色に染める（サバイバルでは 1 個減る）。[羊の毛の色](mobs.md#羊の毛の色と刈り取り)

| 色 | `dye` | `wool` | `stained_glass` | `terracotta` | `concrete` | `concrete_powder` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `white` | 181 | — | 412 | 429 | 445 | 461 |
| `orange` | 182 | 400 | 413 | 430 | 446 | 462 |
| `magenta` | 183 | 401 | 414 | 431 | 447 | 463 |
| `light_blue` | 184 | 402 | 415 | 432 | 448 | 464 |
| `yellow` | 185 | 403 | 416 | 433 | 449 | 465 |
| `lime` | 186 | 404 | 417 | 434 | 450 | 466 |
| `pink` | 187 | 405 | 418 | 435 | 451 | 467 |
| `gray` | 188 | — | 419 | 436 | 452 | 468 |
| `light_gray` | 189 | 406 | 420 | 437 | 453 | 469 |
| `cyan` | 190 | 407 | 421 | 438 | 454 | 470 |
| `purple` | 191 | 408 | 422 | 439 | 455 | 471 |
| `blue` | 192 | 409 | 423 | 440 | 456 | 472 |
| `brown` | 193 | — | 424 | 441 | 457 | 473 |
| `green` | 194 | 410 | 425 | 442 | 458 | 474 |
| `red` | 195 | 411 | 426 | 443 | 459 | 475 |
| `black` | 196 | — | 427 | 444 | 460 | 476 |

## 地形生成 v2 用のブロック

すべて 64 個まで積める。設置すると表のブロック状態になり、アイテムの表示にはブロック面のテクスチャを使う。

| アイテム ID | 名前 | ブロック状態 ID |
| --- | --- | --- |
| 500 | `podzol` | 271 |
| 501 | `red_sand` | 272 |
| 502 | `red_sandstone` | 273 |
| 503 | `mud` | 274 |
| 504 | `clay` | 275 |
| 505 | `packed_ice` | 276 |
| 506 | `moss_block` | 277 |
| 507 | `calcite` | 278 |
| 508 | `tuff` | 279 |
| 509 | `fern` | 280 |
| 510 | `dead_bush` | 281 |
| 511 | `short_dry_grass` | 282 |
| 512 | `brown_mushroom` | 283 |
| 513 | `red_mushroom` | 284 |
| 514 | `blue_ice` | 285 |
| 515 | `emerald_ore` | 286 |
| 517 | `sunflower` | 287（下）と 288（上） |
| 518 | `tall_grass` | 289（下）と 290（上） |
| 519 | `large_fern` | 291（下）と 292（上） |
| 520 | `rose_bush` | 293（下）と 294（上） |
| 521 | `mycelium` | 295 |
| 522 | `red_mushroom_block` | 296 |
| 523 | `brown_mushroom_block` | 297 |
| 524 | `mushroom_stem` | 298 |
| 525 | `seagrass` | 577 |
| 526 | `kelp` | 578 |
| 527 | `tube_coral_block` | 580 |
| 528 | `brain_coral_block` | 581 |
| 529 | `bubble_coral_block` | 582 |
| 530 | `fire_coral_block` | 583 |
| 531 | `horn_coral_block` | 584 |
| 532 | `tube_coral` | 585 |
| 533 | `brain_coral` | 586 |
| 534 | `bubble_coral` | 587 |
| 535 | `fire_coral` | 588 |
| 536 | `horn_coral` | 589 |

アイテム ID 516 の `emerald` はブロックを置かない素材で、エメラルド鉱石を掘ると 1 個落ちる。[村人との取引](mobs.md#村人)に使える。

シダ・乾いた草・キノコは花や短い草と同じく、遮蔽するブロックの上に置ける。枯れ木は砂、赤い砂、粗い土、テラコッタ（色付きも含む）の上に置ける。これらの草花は水に流される。

2 ブロックの植物は遮蔽するブロックの上に、空気または短い草が縦に 2 マス並んでいるときに設置できる。1 個のアイテムで上下を置き、アイテムの絵には上半分のテクスチャを使う。
ヒマワリのアイテムの絵には花の表のテクスチャ（`sunflower_front`）を使う。

昆布アイテムは先端（578）を置く。茎（579）を壊しても昆布アイテムを落とす。海草はアイテムから置けるが、壊してもアイテムを落とさない。[水中での設置条件](water.md#水を含むブロック)

`lily_pad` と `vine` はブロックを置くアイテムで、絵には公式パックの `waterlily_carried` と `vine_carried` を使う。スイレンの葉は水源の上の空気に置け、壊すと自身を落とす。ツタは支持面の向きに合わせて置くか、真上のツタと同じ向きで垂らせる。サバイバルでツタを壊してもアイテムは落ちない。

深層岩、丸石深層岩、深層岩の石炭・銅・鉄・金・ダイヤモンド・エメラルド鉱石、鍾乳石ブロック、鍾乳石の先端、苔の床には、それぞれ対応する設置用アイテムがある。絵は対応するブロックの面を使う。鍾乳石の先端はアイテム 1 つで、天井の下面に置くと下向き、床の上面に置くと上向きになる。洞窟のつる（`cave_vines`）とスカルク（`sculk`）にはアイテムが無い。スカルクは掘っても何も落ちない。

## 食べ物

| アイテムID | 名前 | texture | max_stack | food |
| --- | --- | --- | --- | --- |
| 49 | apple（リンゴ） | apple | 64 | 4 |
| 56 | bread（パン） | bread | 64 | 5 |
| 62 | raw_beef（生の牛肉） | raw_beef | 64 | 3 |
| 63 | cooked_beef（焼いた牛肉） | cooked_beef | 64 | 8 |
| 64 | raw_porkchop（生の豚肉） | raw_porkchop | 64 | 3 |
| 65 | cooked_porkchop（焼いた豚肉） | cooked_porkchop | 64 | 8 |
| 67 | raw_chicken（生の鶏肉） | raw_chicken | 64 | 2 |
| 68 | cooked_chicken（焼いた鶏肉） | cooked_chicken | 64 | 6 |
| 71 | raw_mutton（生の羊肉） | raw_mutton | 64 | 2 |
| 72 | cooked_mutton（焼いた羊肉） | cooked_mutton | 64 | 6 |
| 97 | carrot（ニンジン） | carrot | 64 | 3 |
| 98 | potato（ジャガイモ） | potato | 64 | 1 |
| 99 | baked_potato（焼いたジャガイモ） | baked_potato | 64 | 5 |
| 100 | beetroot（ビート） | beetroot | 64 | 2 |
| 102 | melon_slice（スイカの切り身） | melon_slice | 64 | 2 |
| 105 | pumpkin_pie（カボチャパイ） | pumpkin_pie | 64 | 8 |
| 718 | cookie（クッキー） | cookie | 64 | 2 |
| 719 | mushroom_stew（きのこシチュー） | mushroom_stew | 1 | 6 |
| 720 | beetroot_soup（ビートのスープ） | beetroot_soup | 1 | 6 |
| 721 | golden_apple（金のリンゴ） | golden_apple | 64 | 4 |
| 722 | golden_carrot（金のニンジン） | golden_carrot | 64 | 6 |
| 727 | cod（タラ） | cod | 64 | 2 |
| 728 | cooked_cod（焼いたタラ） | cooked_cod | 64 | 5 |
| 729 | salmon（サケ） | salmon | 64 | 2 |
| 730 | cooked_salmon（焼いたサケ） | cooked_salmon | 64 | 6 |
| 731 | tropical_fish（熱帯魚） | tropical_fish | 64 | 1 |
| 732 | pufferfish（フグ） | pufferfish | 64 | 1 |

`items.toml` の任意キー `food` は、1個を食べたときに回復する満腹度を1〜20の整数で指定する。`items::food(id)` で取得できる。リンゴに対応するブロックはなく、採掘したオークの葉の代わりに落ちることがある。入手と食事の規則は [health.md](health.md#空腹と食べ物) を参照。

`food_healing` は食べたときに回復する体力を 1〜20 の整数で指定する。金のリンゴは体力も 4 回復する。

任意キー `remainder` は食べ終えたあとに残るアイテムの名前を指定する。定義済みのアイテム名、`food`、`max_stack = 1` が必要。きのこシチューとビートのスープを食べると、選択枠にボウルが 1 個残る。

生の鶏肉はかまどで焼いた鶏肉に精錬できる。

生の羊肉はかまどで焼いた羊肉に精錬できる。

サバイバルでフグを食べると満腹度が 1 回復し、体力が最大 2 減る。体力は 1 を下限とする。

## 卵と羽根

| アイテム ID | 名前 | texture | max_stack |
| --- | --- | --- | --- |
| 66 | egg（卵） | egg | 16 |
| 69 | feather（羽根） | feather | 64 |

卵と羽根は食べられない。卵は鶏が産み、羽根は鶏が死んだときに落とすことがある。[鶏の仕様](mobs.md#種類)

## バケツ

| アイテム ID | 名前 | texture | max_stack |
| --- | --- | --- | --- |
| 57 | bucket（空のバケツ） | bucket | 16 |
| 58 | water_bucket（水入りバケツ） | water_bucket | 1 |

どちらも公式パックのアイテム画像を参照する。空のバケツは鉄インゴット 3 個から作る。[バケツの操作とレシピ](water.md#バケツ)

## 溶岩と黒曜石

| アイテム ID | 名前 | ブロック状態 ID | texture | max_stack |
| --- | --- | --- | --- | --- |
| 59 | lava（溶岩源） | 70 | lava | 64 |
| 60 | lava_bucket（溶岩入りバケツ） | なし | lava_bucket | 1 |
| 61 | obsidian（黒曜石） | 75 | obsidian | 64 |

⑥-4 を導入した時点の決定性シナリオの指紋は `7c46257055d8c652`。状態ハッシュに加えた溶岩ダメージの間隔カウンターを比較実行で除くと、従来の `ff3103752025dd92` に戻る。[比較結果](health.md#決定性シナリオ)

⑦-1a のプロトコル13では、落ちているアイテムと牛が ID 空間と削除パケットを共有する。[Mob の仕様と決定性の確認](mobs.md)

## 羊毛

| アイテム ID | 名前 | ブロック状態 ID | texture | max_stack |
| --- | --- | --- | --- | --- |
| 70 | white_wool（白い羊毛） | 76 | ブロックの絵 | 64 |
| 79 | gray_wool（灰色の羊毛） | 82 | ブロックの絵 | 64 |
| 80 | brown_wool（茶色の羊毛） | 83 | ブロックの絵 | 64 |
| 81 | black_wool（黒い羊毛） | 84 | ブロックの絵 | 64 |

羊毛はどの色も 1 マス全体の不透明なブロックで、道具がなくても掘れる。`dig_ticks` は 16 で、板（40）より短い。掘ると同じ色の羊毛を 1 個落とす。毛のある羊からは刈り取りか死亡で同じ色の羊毛を得られる。アイテムの絵はブロックのアイコンを使う。白い羊毛は糸 4 個からも作れる。

## 糸

| アイテム ID | 名前 | texture | max_stack |
| --- | --- | --- | --- |
| 85 | string（糸） | `string` | 64 |

クモから 0〜2 個得られる。弓に 3 個、白い羊毛に 4 個使う。[弓と矢](crafting.md#弓と矢⑦-3d)、[白い羊毛](crafting.md#白い羊毛)

## 墨袋

| アイテム ID | 名前 | texture | max_stack |
| --- | --- | --- | --- |
| 240 | ink_sac（墨袋） | `ink_sac` | 64 |

イカから 1〜3 個得られる。墨袋 1 個から形のないレシピで黒の染料（`black_dye`）1 個を作れる。黒の染料は羊毛などの色付けや染料の混色に使える。[染料のレシピ](crafting.md#染料のレシピ)・[イカの仕様](mobs.md#イカ)

## はさみ

はさみ（`shears`、アイテム ID 82）は 1 枠に 1 個入る。鉄インゴット 2 個と棒 1 本を [作業台](crafting.md#はさみ) に並べて作る。耐久値は 120。持って右クリックすると [羊の毛を刈れる](mobs.md#羊の毛の色と刈り取り)。採掘速度と打撃のダメージは素手と同じで、耐久値は以下の共通の規則で消耗する。

プロトコル 24 では、発言・参加・退出をチャットパケットで同期する。詳細は [チャット](chat.md) を参照。

プロトコル 25 では、ゾンビの近接攻撃による押し返しと Mob の燃焼状態を同期する。詳細は [押し返しと燃えている見た目](mobs.md#プロトコル-25) を参照。

プロトコル 26 では、爆心を `Explosion` で同期する。詳細は [爆発の仕上げ](mobs.md#プロトコル-26) を参照。

プロトコル 27 では、ほかのプレイヤーの名前と姿勢を `PlayerSpawn`、`PlayerMove`、`PlayerRemove` で同期する。詳細は [ほかのプレイヤー](entities.md#ほかのプレイヤープロトコル-27) を参照。

プロトコル 28 では、チャットに通知・動作・ささやきの種類を足し、コマンドを処理する。詳細は [コマンド](chat.md#コマンドプロトコル-28) を参照。

## 耐久値

`items.toml` の `durability` は使える回数で、上限が 1 個のアイテムに 1〜65535 を指定できる。道具の最大耐久値は次のとおり。バケツなどには耐久値を設定しない。

| アイテム | 最大耐久値 |
| --- | ---: |
| 木のつるはし・斧・シャベル・鍬 | 48 |
| 石のつるはし・斧・シャベル・鍬 | 96 |
| 銅のつるはし・斧・シャベル・鍬 | 160 |
| 鉄のつるはし・斧・シャベル・鍬 | 256 |
| 金のつるはし・斧・シャベル・鍬 | 32 |
| ダイヤモンドのつるはし・斧・シャベル・鍬 | 1024 |
| 剣 | 木 60、石 120、銅 200、鉄 320、金 40、ダイヤモンド 1280 |
| 弓 | 128 |
| はさみ | 120 |

各スタックの `damage` は消費した耐久値を表す。新品は 0 で、残りは最大耐久値から `damage` を引いた値。捨てたときや死亡時に落としたとき、拾ったとき、カーソル、クラフト枠、作業台、かまど、チェスト、防具欄の間で動かしたときも引き継ぐ。修理は無い。

サバイバルでは次の操作が成立するたびに、持っている道具を 1 回分消耗する。クリエイティブでは耐久値を消費しない。

- 1 tick 以上かかるブロックを掘り終える。道具の種類がブロックに合わない場合も消耗する。0 tick のブロックでは消耗しない。
- Mob を叩いてダメージを与える。無敵時間中に弾かれた攻撃では消耗しない。
- 鍬で土や草ブロックを耕す。
- [斧で原木の皮をはぐ](mining.md#斧で原木の皮をはぐ)。
- 弓から矢を実際に放つ。
- はさみで羊の毛を刈る。

最後の 1 回も行動は成立する。その後に道具が枠から消え、使ったプレイヤーに破損音が鳴る。消耗した道具はホットバー、インベントリ、作業台、かまど、カーソルのアイコン下に残りの割合を緑から赤の横棒で表示する。アイコンの `title` はアイテム名のみ。耐久値を持つアイテムのアイコンには、新品も含めて `data-durability` に `残り/最大` を入れる。

プレイヤーデータの保存は版 8。版 1〜7 の防具欄は空として読み込む。版 1〜5 の持ち物は新品として読み込み、落ちているアイテムの旧レコードも `damage = 0` で読み込む。版 1〜6 はリスポーン地点なしとして読む。[保存形式](storage.md#耐久値の保存) [ベッド](sleep.md)

### プロトコル 29

プロトコル 29 では `Inventory` の各枠と `EntitySpawn` のアイテム個数の直後に `damage`（ビッグエンディアンの u16）を追加する。`ToolBreak`（S2C、タグ `0x1a`、ペイロードなし）で使ったプレイヤーに破損を通知する。クライアント WASM では枠の消耗を `client_slot_damage`、アイテムの最大耐久値をレジストリの `durability` で取得する。`client_entities` の各レコード末尾にも `damage` が入る。サーバー WASM の ABI は 9。

状態ハッシュには、所持品・一時枠・かまど・チェスト・落ちているアイテムの `damage` を含める。耐久値を加えた時点で、seed 2026・600 tick の台本の指紋は `7c46257055d8c652` から `3452cbe46d067e47` に変わった。台本で置いた砂が落ちるようになった時点の値は `c24992e95973fe13`。[落下ブロック](falling-blocks.md)

チェスト追加後の参照値は `fb44177a49e57629`。読み込まれたチェストの件数（0件を含む）と、座標順の位置・全枠の内容をstate_hashに追加したことで変わった。ベッドのリスポーン地点、寝ている状態、朝までの数えをstate_hashに加えた時点の参照値は `22f20ce1258b182d`。この台本ではいずれも 0 だが、ハッシュに含めたことで変わった。現在の指紋は `292e2f46e2eb1c86`。全プレイヤーの防具 4 枠を状態ハッシュに加え、台本で記録する `Inventory` にも同じ 4 枠を加えた。native と Node（WASM）で一致する。ノイズは `d5166400c68a1c45`、地形は `d8a5af4b4cc23828`。

プロトコル 30 では、羊の毛の状態を同期し、Mob への右クリック操作を追加する。詳細は [羊の毛の色と刈り取り](mobs.md#プロトコル-30) を参照。

## 竹

アイテム `bamboo`(ID 630)で竹を置く。竹・土・砂・砂利などの上に置け、竹の上に積める。葉つきの竹を掘っても同じアイテムを落とす。

## 立方体の建材

すべて 64 個まで積める。設置すると表のブロック状態になり、アイテムの表示にはブロック面の画像を使う。クォーツの柱は縦向きで、彩釉テラコッタの模様は置く向きにかかわらず一定。グロウストーンとシーランタンの明るさは 15。

| アイテム ID | 名前 | 状態 ID |
|---:|---|---:|
| 631 | `polished_deepslate` | 612 |
| 632 | `deepslate_bricks` | 613 |
| 633 | `deepslate_tiles` | 614 |
| 634 | `cracked_deepslate_bricks` | 615 |
| 635 | `cracked_deepslate_tiles` | 616 |
| 636 | `chiseled_deepslate` | 617 |
| 637 | `polished_tuff` | 618 |
| 638 | `tuff_bricks` | 619 |
| 639 | `chiseled_tuff` | 620 |
| 640 | `chiseled_tuff_bricks` | 621 |
| 641 | `packed_mud` | 622 |
| 642 | `mud_bricks` | 623 |
| 643 | `cut_sandstone` | 624 |
| 644 | `chiseled_sandstone` | 625 |
| 645 | `cut_red_sandstone` | 626 |
| 646 | `chiseled_red_sandstone` | 627 |
| 647 | `quartz_block` | 628 |
| 648 | `quartz_bricks` | 629 |
| 649 | `quartz_pillar` | 630 |
| 650 | `chiseled_quartz_block` | 631 |
| 651 | `smooth_quartz` | 632 |
| 652 | `prismarine` | 633 |
| 653 | `prismarine_bricks` | 634 |
| 654 | `dark_prismarine` | 635 |
| 655 | `glowstone` | 636 |
| 656 | `sea_lantern` | 637 |
| 657 | `cut_copper` | 638 |
| 658 | `chiseled_copper` | 639 |
| 659 | `emerald_block` | 640 |
| 660 | `bone_block` | 641 |
| 661 | `hay_block` | 642 |
| 662 | `white_glazed_terracotta` | 643 |
| 663 | `orange_glazed_terracotta` | 644 |
| 664 | `magenta_glazed_terracotta` | 645 |
| 665 | `light_blue_glazed_terracotta` | 646 |
| 666 | `yellow_glazed_terracotta` | 647 |
| 667 | `lime_glazed_terracotta` | 648 |
| 668 | `pink_glazed_terracotta` | 649 |
| 669 | `gray_glazed_terracotta` | 650 |
| 670 | `light_gray_glazed_terracotta` | 651 |
| 671 | `cyan_glazed_terracotta` | 652 |
| 672 | `purple_glazed_terracotta` | 653 |
| 673 | `blue_glazed_terracotta` | 654 |
| 674 | `brown_glazed_terracotta` | 655 |
| 675 | `green_glazed_terracotta` | 656 |
| 676 | `red_glazed_terracotta` | 657 |
| 677 | `black_glazed_terracotta` | 658 |

## 皮をはいだ原木

原木と同じく 64 個まで積める。かまどの燃料に使うと 1 個で 320 tick 燃える。設置すると縦向きの立方体になる。

| アイテム ID | アイテム名 | 状態 ID |
| ---: | --- | ---: |
| 678 | `stripped_oak_log` | 659 |
| 679 | `stripped_spruce_log` | 660 |
| 680 | `stripped_birch_log` | 661 |
| 681 | `stripped_jungle_log` | 662 |
| 682 | `stripped_acacia_log` | 663 |
| 683 | `stripped_dark_oak_log` | 664 |
| 684 | `stripped_cherry_log` | 665 |
| 685 | `stripped_mangrove_log` | 666 |
| 686 | `stripped_pale_oak_log` | 667 |

## スポーンエッグ

| アイテム ID | 名前 | 最大個数 |
| ---: | --- | ---: |
| 687〜704 | `<モブ名>_spawn_egg`（ウシからゾンビ村人まで） | 64 |
| 733〜735 | `cod_spawn_egg`、`salmon_spawn_egg`、`pufferfish_spawn_egg` | 64 |

クリエイティブのアイテム選択画面に表示する。`spawn` に指定したモブ名はビルド時に種類 ID へ変換する。個別の ID・画像キーと使い方は [スポーンエッグ](mobs.md#スポーンエッグ) を参照。

## 原石・小物

表のアイテムはすべて 64 個まで積める。木炭の燃料値は 1600 tick。原石ブロックのアイコンはブロックの面から描画する。[入手と作り方](crafting.md#原石塊と小物)

| アイテム ID | 名前 | 状態 ID |
| --- | --- | --- |
| 705 | `raw_iron` | — |
| 706 | `raw_copper` | — |
| 707 | `raw_gold` | — |
| 708 | `iron_nugget` | — |
| 709 | `copper_nugget` | — |
| 710 | `gold_nugget` | — |
| 711 | `charcoal` | — |
| 712 | `flint` | — |
| 713 | `clay_ball` | — |
| 714 | `brick` | — |
| 715 | `paper` | — |
| 716 | `book` | — |
| 717 | `bowl` | — |
| 723 | `raw_iron_block` | 668 |
| 724 | `raw_copper_block` | 669 |
| 725 | `raw_gold_block` | 670 |

## 釣り竿

釣り竿（`fishing_rod`）のアイテム ID は 726。最大スタック数は 1、耐久値は 64。選択して右クリックすると浮きを投げ、もう一度右クリックすると引き戻す。浮きが出ている間は、選択中のホットバーの竿に投げた状態のアイコンを表示する。釣果と耐久の条件は [釣り](entities.md#釣り) を参照。

## 草花・サンゴの扇・アメジスト

以下はこのゲーム独自の仕様で、各アイテムは 64 個まで積める。スイートベリーは空腹度を 2 回復し、植えると茂みになる。サトウキビとサボテンはランダムティックで 3 段まで育つ。サボテンに触れたプレイヤーはサバイバルで 10 tick ごとに 1 ダメージを受ける。ベリーの茂みは骨粉かランダムティックで育ち、実のある茂みを右クリックで収穫すると成長段階 1 に戻る。芽吹いたアメジストの上で育つ芽は、小・中・大・塊の順に光が強くなる。

| アイテム ID | 名前 | 設置する状態 ID |
| ---: | --- | ---: |
| 736 | `sugar_cane` | 673 |
| 737 | `sugar` | — |
| 738 | `sweet_berries` | 674 |
| 739 | `amethyst_shard` | — |
| 740 | `cactus` | 671 |
| 741 | `cactus_flower` | 672 |
| 742 | `lilac` | 678 |
| 743 | `peony` | 680 |
| 744 | `pink_petals` | 682 |
| 745 | `wildflowers` | 683 |
| 746 | `leaf_litter` | 684 |
| 747 | `bush` | 685 |
| 748 | `firefly_bush` | 686 |
| 749 | `azalea` | 687 |
| 750 | `flowering_azalea` | 688 |
| 751 | `azalea_leaves` | 690 |
| 752 | `flowering_azalea_leaves` | 692 |
| 753 | `tube_coral_fan` | 693 |
| 754 | `brain_coral_fan` | 694 |
| 755 | `bubble_coral_fan` | 695 |
| 756 | `fire_coral_fan` | 696 |
| 757 | `horn_coral_fan` | 697 |
| 758 | `amethyst_block` | 698 |
| 759 | `budding_amethyst` | 699 |
| 760 | `small_amethyst_bud` | 700 |
| 761 | `medium_amethyst_bud` | 701 |
| 762 | `large_amethyst_bud` | 702 |
| 763 | `amethyst_cluster` | 703 |

紙は作業台専用で、サトウキビか竹を 3 個、横一列に並べる。表のほかのレシピは手持ちのクラフトでも作れる。

| 材料 | 出来上がり |
| --- | --- |
| サボテンの花 1 個 | ピンクの染料 1 個 |
| ライラック 1 個 | 赤紫の染料 2 個 |
| ボタン 1 個 | ピンクの染料 2 個 |
| サトウキビ 1 個 | 砂糖 1 個 |
| サトウキビ 3 個（作業台で横一列） | 紙 3 個 |
| アメジストの欠片 4 個（2×2） | アメジストブロック 1 個 |

かまどでサボテン 1 個を精錬すると緑の染料が 1 個できる。
