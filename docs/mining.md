# 採掘と道具

数値とブロック定義はこのプロジェクト独自の仕様。20 tick = 1 秒。`data/registry/blocks.toml` の各ブロックは `dig_ticks`（u16）か `unbreakable = true` のどちらか一方を必須とする。欠落、両方指定、負数、65535超はビルドエラー。`blocks::info(state).dig_ticks` は壊せない場合 `None`。スラブ・階段を含む同じブロックの全状態で値を共有する。現在の全ブロックは指定の材質表に含まれ、追加の値はない。

| ブロック | 基本の dig_ticks |
| --- | --- |
| air | 壊せない |
| stone | 70 |
| grass_block | 14 |
| dirt | 12 |
| cobblestone | 70 |
| oak_planks | 40 |
| bedrock | 壊せない |
| sand | 12 |
| 原木と皮をはいだ原木（各 9 種） | 40 |
| bricks | 70 |
| lamp_block | 10 |
| glass | 8 |
| oak_leaves | 6 |
| water | 壊せない |
| oak_slab | 40 |
| cobblestone_slab | 70 |
| red_flower | 0 |
| yellow_flower | 0 |
| short_grass | 0 |
| oak_stairs | 40 |
| cobblestone_stairs | 70 |
| oak_fence | 40 |
| snow_block | 8 |
| sandstone | 50 |
| gravel | 14 |
| ice | 12 |
| coarse_dirt | 12 |
| podzol, red_sand, mud, clay, packed_ice, mycelium | 12 |
| blue_ice | 14 |
| moss_block | 8 |
| red_sandstone, calcite | 50 |
| tuff | 70 |
| fern, dead_bush, short_dry_grass, brown_mushroom, red_mushroom | 0 |
| sunflower, tall_grass, large_fern, rose_bush | 0 |
| red_mushroom_block, brown_mushroom_block, mushroom_stem | 12 |
| seagrass, kelp, kelp_plant, 各色の coral | 0 |
| lily_pad, vine | 0 |
| deepslate | 105 |
| cobbled_deepslate, dripstone_block | 70 |
| deepslate_coal_ore, deepslate_copper_ore, deepslate_iron_ore, deepslate_gold_ore | 135 |
| deepslate_diamond_ore, deepslate_emerald_ore | 150 |
| pointed_dripstone | 20 |
| moss_carpet, cave_vines | 0 |
| sculk | 4 |
| 各色の coral_block | 16 |
| coal_ore | 90 |
| copper_ore | 90 |
| iron_ore | 90 |
| gold_ore | 90 |
| diamond_ore, emerald_ore | 100 |
| stone_bricks, mossy_stone_bricks, cracked_stone_bricks, chiseled_stone_bricks | 70 |
| andesite, polished_andesite, diorite, polished_diorite, granite, polished_granite, mossy_cobblestone | 70 |
| smooth_stone | 80 |
| coal_block, copper_block, iron_block, gold_block | 100 |
| diamond_block | 120 |
| 深層岩・凝灰岩の加工品、プリズマリン 3 種 | 70 |
| packed_mud | 30 |
| mud_bricks、彩釉テラコッタ 16 色 | 60 |
| 砂岩・赤い砂岩の加工品、クォーツ 5 種 | 50 |
| cut_copper, chiseled_copper, emerald_block | 100 |
| bone_block | 40 |
| glowstone, sea_lantern, hay_block | 10 |
| crafting_table | 40 |
| furnace | 70 |
| placed_oak_leaves | 6 |
| farmland | 12 |
| wheat | 0 |
| flowing_water | 壊せない |
| lava | 壊せない |
| flowing_lava | 壊せない |
| obsidian | 400（鉄のつるはし未満では採掘不可） |

## コアの流れ

Survival の `SetBlock { state: AIR }` は拒否し、既存の `correct_block` と同じ条件で本人へ訂正する。配置は従来のアイテム・置換条件を使う。Creative は従来どおり SetBlock で即座に破壊し、ドロップしない。Creative の DigStart / DigAbort は `packets_rejected` を増やして拒否する。

DigStart は前の採掘を中断し、参加済み、送信済みチャンク、高さ `MIN_Y..MIN_Y+HEIGHT`、既存の `MAX_REACH`（プレイヤーの足元とブロック中心の距離）、壊せるブロックの各条件を確認する。判定は既存の破壊の `can_edit` を共有する。不正な開始は拒否数を増やし、訂正可能なブロックなら本人へ実際の状態を送る。未参加、未送信チャンク、高さ範囲外、サーバーにないチャンクには訂正しない。

クライアントID順の状態に対象位置、開始時のブロック状態、開始tick、必要tick、ドロップ可否、最後の通知段階を保存する。パケット処理後に毎tick確認する。対象状態が変化した場合、届かなくなった場合、チャンクが対象外になった場合は中断する。DigAbort、新しいDigStart、切断でも中断する。

開始tickでは経過0。`経過 = 現在tick - 開始tick` が必要tick以上になるtickで破壊する。必要0なら開始を処理したtickで破壊する。ブロック変更、アイテム1個の生成、BlockUpdate、統計は従来の Survival の破壊処理を共有する。移動・拾得待ち・拾得は [entities.md](entities.md) の規則に従う。ドロップ可否は開始時の道具で決め、下記の段階条件に従う。

スイレンの葉とツタは素手で即座に壊れる。サバイバルではスイレンの葉だけが自身を落とす。直下の水源が消えるとスイレンの葉も壊れる。ツタは貼り付く先の遮蔽ブロック・葉と、真上の同じ向きのツタのいずれからも支えられなくなると壊れる。下に続くツタも同じ条件で順に壊れる。

## プロトコル5

既存のパケット番号は変更しない。複数バイト整数はビッグエンディアン。

| 方向 | 番号 | パケットとフィールド |
| --- | --- | --- |
| C2S | 0x07 | DigStart: x / y / z i32 |
| C2S | 0x08 | DigAbort: フィールドなし |
| S2C | 0x0b | DigProgress: player u32, x / y / z i32, stage u8 |

player は採掘している接続ID（0は拒否）。stage は0〜9または255のみ受理し、短いデータや末尾バイトも拒否する。座標i32の全域はワイヤ形式として有効で、採掘の高さ・距離・チャンク条件はサーバーで判定する。

`stage = min(9, floor(経過tick × 10 / 必要tick))`。必要0は段階を計算せず完了する。開始時の段階0と、その後の段階変化時に通知し、完了・中断時は255で消す。本人を除く、対象チャンクを送信済みの参加者だけに送る。通知は `(player, 位置)` をキーにBTreeMapへ集約し、同じtick・同じ対象では最後の段階だけを送る。置き換えでは旧対象の255と新対象の段階を送る。クライアントは255の位置も確認し、新しい対象のひびを古い対象の消去で消さない。

## クライアント

Survival の左ボタンは押している状態を毎フレーム調べ、Creative の連打用 heldButtons から分離する。壊せる狙いにDigStartを送り、狙いが変われば旧採掘を中断して新しいDigStartを送る。離す、ポインターロック解除、フォーカス喪失などでDigAbortを送る。必要 tick は状態と選択中のアイテムを WASM に渡して Rust の共通関数から取得する。経過msを50で割って整数tickにし、手元の段階を計算する。

手元の時間が満了してもブロックを予測消去せず、段階9のままBlockUpdateを待つ。対象がAIRになったことを確認した時点から250 ms（5 tick）待ち、押し続けていれば次の狙いを掘る。掘る速さの予測には道具の種類・段階・速度の上書きを反映した共通の採掘計算を使う。耐久値と破損後の空き枠は、ほかの持ち物の変更と同じくサーバーが確定した `Inventory` で反映する。状態変化と送信コマンドは `apps/web/src/client/dig.ts` の関数でテストする。

自分の進行と他人のDigProgressは、ブロックより少し大きい立方体に10段階のひびを半透明で重ねる。スラブ・階段も今回は立方体。各段階の模様には公式パックの `destroy_stage_0` から `destroy_stage_9` を使い、画像のない段階は重ね描きを省く。専用の描画パイプラインは深度を検査し、深度を書き換えずに合成する。他人の表示は255、チャンクUnload、再接続で消す。F3 の Dig 行と `window.__mc.stats().dig` に自分の位置・段階を出す（採掘中でなければnull）。

## 決定性と今後

| seed=2026 / 600 ticks | ハッシュ |
| --- | --- |
| 現在のCreativeシナリオ | `92a0baa309d6ad75` |
| 旧値 | `2f8d55d7b5e67801` |
| 地形（現在の参照値） | `d8a5af4b4cc23828` |
| ノイズ（変更なし） | `d5166400c68a1c45` |

前のPRではstate_hashに各接続の採掘の有無と全フィールドを追加したため、採掘しないCreativeシナリオでもハッシュが変わった。BTreeMapのクライアントID順にハッシュ化する。採掘時間・段階は整数だけで計算する。今回の道具追加ではCreativeシナリオの現在値は変わらない。採掘中のみハッシュ化する必要tickをu32へ拡張し、ドロップ可否を加えた。過去の記録に書かれた値は変更しない。

サバイバルでは、1 tick 以上かかる採掘が完了すると手に持った道具の [耐久値](items.md#耐久値) を 1 回分消費する。

## 道具とドロップ条件

道具の名前と数値はこのプロジェクトのレジストリで定める。画像は公式パックから取得する。道具は `max_stack = 1`。各素材につるはし（pickaxe）、斧（axe）、シャベル（shovel）、鍬（hoe）がある。

| tier | 接頭辞 | 速さ |
| --- | --- | --- |
| 1 | wooden | 2倍 |
| 2 | stone | 4倍 |
| 3 | copper | 5倍 |
| 3 | golden | 9倍（上書き） |
| 4 | iron | 6倍 |
| 5 | diamond | 8倍 |

`tool.speed` を省略すると段階ごとの既定値を使う。金の道具は `speed = 9` を指定する。採掘時のドロップ条件と攻撃ダメージには銅と同じ段階3を使う。

| ブロック | 適した tool | min_tier |
| --- | --- | --- |
| stone, cobblestone, cobblestone_slab, cobblestone_stairs, bricks, sandstone, coal_ore, furnace | pickaxe | 1 |
| stone_bricks, mossy_stone_bricks, cracked_stone_bricks, chiseled_stone_bricks, smooth_stone | pickaxe | 1 |
| andesite, polished_andesite, diorite, polished_diorite, granite, polished_granite, mossy_cobblestone, coal_block | pickaxe | 1 |
| copper_ore, iron_ore, copper_block, iron_block | pickaxe | 2 |
| gold_ore, gold_block | pickaxe | 3 |
| diamond_ore, emerald_ore, diamond_block, obsidian | pickaxe | 4 |
| ice | pickaxe | 0 |
| packed_ice, blue_ice | pickaxe | 0 |
| 各色の coral_block | pickaxe | 0 |
| red_sandstone, calcite, tuff | pickaxe | 1 |
| 深層岩・凝灰岩・砂岩・赤い砂岩の加工品、クォーツ 5 種、プリズマリン 3 種、彩釉テラコッタ 16 色、mud_bricks、bone_block | pickaxe | 1 |
| cut_copper, chiseled_copper, emerald_block | pickaxe | 2 |
| packed_mud | pickaxe | 0 |
| glowstone, sea_lantern, hay_block | なし | 0 |
| 原木と皮をはいだ原木（各 9 種）、oak_planks, oak_slab, oak_stairs, oak_fence, crafting_table | axe | 0 |
| red_mushroom_block, brown_mushroom_block, mushroom_stem | axe | 0 |
| dirt, coarse_dirt, grass_block, sand, gravel, snow_block, farmland | shovel | 0 |
| podzol, red_sand, mud, clay, moss_block, mycelium | shovel | 0 |
| fern, dead_bush, short_dry_grass, brown_mushroom, red_mushroom | なし | 0 |
| deepslate, cobbled_deepslate, dripstone_block, deepslate_coal_ore | pickaxe | 1 |
| deepslate_copper_ore, deepslate_iron_ore | pickaxe | 2 |
| deepslate_gold_ore | pickaxe | 3 |
| deepslate_diamond_ore, deepslate_emerald_ore | pickaxe | 4 |
| pointed_dripstone | pickaxe | 0 |
| sculk | hoe | 0 |
| moss_carpet, cave_vines | なし | 0 |
| air, bedrock, water, lamp_block, glass, oak_leaves, red_flower, yellow_flower, short_grass, placed_oak_leaves, wheat, flowing_water, lava, flowing_lava | なし | 0 |

表外の材質への追加割り当てはない。`min_tier` の省略値は0。1以上には `tool` が必須。種類・段階の範囲はビルド時に検証する。

`world::items::mining(state, held)` が必要 tick（u32）とドロップ可否を返す唯一の計算箇所。壊せない状態は `None`。適した種類の道具なら `ceil(dig_ticks / speed)`、それ以外なら `dig_ticks`。`min_tier >= 1` で種類が合わない、または段階不足なら、その tick をさらに2倍にし、ブロックは壊れるがアイテムを生成しない。黒曜石（`obsidian`）だけはこの 2 倍の規則の例外。段階4以上のつるはしが必要で、条件を満たさないと `None` を返し、採掘を開始できない。切り上げ・倍加は整数だけで行い、`dig_ticks = 0` は常に0。素手の石は140 tickでドロップなし、木のつるはしの石は35 tickでドロップあり、石のつるはしの金鉱石は46 tickでドロップなし。

ダイヤモンド鉱石は鉄かダイヤモンドのつるはしで掘るとダイヤモンドを1個落とす。石・銅・金のつるはしではドロップが発生しない。鉄・銅の鉱石は段階 2 以上、金の鉱石は段階 3 以上のつるはしで掘ると、対応する原石（`raw_iron`、`raw_copper`、`raw_gold`）を 1 個落とす。原石ブロックにも対応する鉱石と同じ道具の段階が必要で、基準採掘時間は 100 tick。条件を満たすと原石ブロックを 1 個落とす。

`blocks.toml` の省略可能な `drop = "アイテム名"` で採掘時のドロップを指定できる。未知のアイテム名はビルドエラー。省略時は従来どおり同名のアイテムになり、`world::items::mining_drop(state)` が対応を返す。stone は `drop = "cobblestone"` を指定し、木のつるはしで石を掘ると丸石が落ちる。素手では段階条件を満たさず何も落ちない。配置時の対応は変わらず、stone アイテムを置くと stone ブロックになる。追加の石材と資源ブロックは、表の段階を満たすつるはしで掘ると同名のアイテムを1個落とす。

DigStart 処理時に選択中のアイテムで時間とドロップ可否を確定する。SelectSlot による選択枠の番号の変更、または捨てる・拾得・配置による選択中のアイテム ID の変更（空の枠への変化・空の枠からの変化を含む）は DigAbort と同じ中断。同じアイテムの個数だけの変化では中断しない。1 tick 内で持ち替えて元に戻しても中断する。クライアントも持ち替えで中断し、左ボタンを押し続けていれば新しい道具でやり直す。Creative の即時破壊とドロップなしの挙動は変わらない。

粘土ブロック（`clay`）は粘土玉を 4 個落とす。ポドゾル（`podzol`）は土を1個落とす。シダと乾いた草は短い草と同じく、1/8 の確率で種を1個落とす。枯れ木は `loot.toml` の定義に従って棒を 0〜1 本落とす。エメラルド鉱石（`emerald_ore`）は、段階4以上のつるはしで掘るとエメラルド（`emerald`）を1個落とす。残りの地形生成 v2 用ブロックは、道具の条件を満たすと同名のアイテムを1個落とす。水に流された草花も同じ抽選とドロップを使う。

2 ブロックの植物は、片方を壊すか上書きすると両方が消える。片方が水に流されたときも同じ。サバイバルでは、ひまわりとバラの低木は同名のアイテムを 1 個落とし、背の高い草と大きなシダは短い草と同じ種の抽選を 1 回だけ行う。

菌糸（`mycelium`）はシャベルで速く掘れ、土を 1 個落とす。赤色・茶色のキノコブロックとキノコの柄は斧で速く掘れる。キノコブロックは対応する色のキノコを 0〜2 個、柄は同名のアイテムを 1 個落とす。

海草は何も落とさない。昆布の先端と茎は昆布を 1 個、サンゴの草状ブロックと立方体はそれぞれ同名のアイテムを 1 個落とす。水を含む植物のマスには水源が残る。[水を含むブロックの規則](water.md#水を含むブロック)

深層岩（`deepslate`）はつるはし段階 1 で掘ると丸石深層岩（`cobbled_deepslate`）を 1 個落とす。深層岩の鉱石は、同じ種類の石の鉱石と同じ道具の段階と落とし物を使う。石炭・ダイヤモンド・エメラルドはそれぞれのアイテムを 1 個落とし、銅・鉄・金は対応する原石を 1 個落とす。段階が足りないつるはしでは、石の鉱石と同じくブロックは壊れるが何も落ちない。鍾乳石ブロック、鍾乳石の先端、苔の床は、条件を満たすと自分を 1 個落とす。洞窟のつる（`cave_vines`）とスカルク（`sculk`）は何も落とさない。スカルクは鍬でも素手でも短時間で壊せる。

鍾乳石の先端は、`direction=down` なら真上が遮蔽するブロックか同じ down のときだけ残り、`direction=up` なら真下が遮蔽するブロックか同じ up のときだけ残る。苔の床は真下が遮蔽するブロックのときだけ残る。洞窟のつるは、真上が遮蔽するブロックか胴（`part=body`）のときだけ残る。支えが消えると、連なった先端やつるも順に壊れる。苔の床と鍾乳石の先端は自分を落とし、洞窟のつるは落とさない。

アイコンは16×16の透明背景に柄と種類別の頭をコード生成し、段階で頭の色を変える。ブロック以外のドロップは両面の平たい板で描き、透明画素を破棄し、縦軸まわりに回転する。

## 斧で原木の皮をはぐ

木・石・銅・鉄・金・ダイヤモンドの斧を持ち、手が届く範囲で原木を右クリックすると、その場で同じ木の `stripped_<wood>_log` に変わる。対象はオーク、トウヒ、シラカバ、ジャングル、アカシア、ダークオーク、サクラ、マングローブ、ペールオーク。真上がふさがっていても使える。作業台などの画面を閉じているときに使える。

皮をはぐと、その原木を掘っているプレイヤー全員（斧を使った本人を含む）の採掘を中断する。別のブロックの採掘は続く。木の設置音が鳴り、落とし物は出ない。サバイバルでは斧の耐久値を 1 消費し、クリエイティブでは消費しない。皮をはいだ原木も葉を支え、地図では木の色になる。

## かまど追加時のドロップ更新

`coal_ore` の `drop` は `coal`。木のつるはし（tier 1）以上で採掘すると石炭1個を落とす。鉱石ブロックのアイテム自体は引き続き別IDとして存在する。かまどはpickaxe、min_tier=1、dig_ticks=70。中身の3枠は採掘道具とゲームモードに関わらず、かまどブロックが壊れた位置へ落とす。

プロトコル 24 では、発言・参加・退出をチャットパケットで同期する。詳細は [チャット](chat.md) を参照。

プロトコル 25 では、ゾンビの近接攻撃による押し返しと Mob の燃焼状態を同期する。詳細は [押し返しと燃えている見た目](mobs.md#プロトコル-25) を参照。

プロトコル 26 では、爆心を `Explosion` で同期する。詳細は [爆発の仕上げ](mobs.md#プロトコル-26) を参照。

プロトコル 27 では、ほかのプレイヤーの名前と姿勢を `PlayerSpawn`、`PlayerMove`、`PlayerRemove` で同期する。詳細は [ほかのプレイヤー](entities.md#ほかのプレイヤープロトコル-27) を参照。

プロトコル 28 では、チャットに通知・動作・ささやきの種類を足し、コマンドを処理する。詳細は [コマンド](chat.md#コマンドプロトコル-28) を参照。

プロトコル 29 では、所持品と落ちているアイテムの耐久値の消耗を同期し、道具の破損を通知する。詳細は [耐久値](items.md#プロトコル-29) を参照。

プロトコル 30 では、羊の毛の状態を同期し、Mob への右クリック操作を追加する。詳細は [羊の毛の色と刈り取り](mobs.md#プロトコル-30) を参照。
