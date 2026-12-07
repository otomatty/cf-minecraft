# 公式パックのアセット棚卸し

対象は Bedrock Samples v1.26.60.5。
このファイルはツールが生成する。手で直さない。

```sh
pnpm build:wasm
pnpm inventory:assets /path/to/bedrock-samples-v1.26.60.5-full.zip --out docs/asset-inventory.md
```

## 全体

取り込み時に読み出した ZIP 項目を使用と数える。モデルには探索のために読み出した定義も含む。
仕様は独自に設計するため、`behavior_pack/`、`metadata/`、`documentation/` は棚卸しの対象外とする。件数を示し、未使用候補から除く。

| 区分（ファイル単位） | 総数 | 使用 | 未使用 |
| --- | ---: | ---: | ---: |
| エンティティ定義 | 177 | 12 | 165 |
| パーティクル定義 | 192 | 10 | 182 |
| テクスチャ画像 / blocks | 1299 | 370 | 929 |
| テクスチャ画像 / colormap | 8 | 0 | 8 |
| テクスチャ画像 / entity | 850 | 42 | 808 |
| テクスチャ画像 / environment | 18 | 13 | 5 |
| テクスチャ画像 / gui | 193 | 1 | 192 |
| テクスチャ画像 / items | 917 | 124 | 793 |
| テクスチャ画像 / map | 16 | 2 | 14 |
| テクスチャ画像 / misc | 5 | 0 | 5 |
| テクスチャ画像 / models | 26 | 10 | 16 |
| テクスチャ画像 / painting | 22 | 0 | 22 |
| テクスチャ画像 / particle | 31 | 1 | 30 |
| テクスチャ画像 / particles | 2 | 0 | 2 |
| テクスチャ画像 / persona_thumbnails | 4 | 0 | 4 |
| テクスチャ画像 / trims | 57 | 0 | 57 |
| テクスチャ画像 / ui | 1661 | 37 | 1624 |
| テクスチャ画像 / 直下 | 2 | 0 | 2 |
| テクスチャの定義ファイル | 4 | 2 | 2 |
| テクスチャの定義ファイル / ui | 383 | 0 | 383 |
| PBR 用の補助ファイル / テクスチャセット定義 | 3130 | 0 | 3130 |
| PBR 用の補助ファイル / 補助画像 | 3134 | 0 | 3134 |
| resource_pack 直下 | 5 | 1 | 4 |
| モデル | 198 | 198 | 0 |
| アニメーション | 143 | 0 | 143 |
| アニメーションコントローラー | 73 | 0 | 73 |
| レンダーコントローラー | 173 | 0 | 173 |
| アタッチャブル | 55 | 0 | 55 |
| 音 / ambient | 59 | 4 | 55 |
| 音 / armor | 64 | 36 | 28 |
| 音 / block | 1571 | 11 | 1560 |
| 音 / bottle | 11 | 0 | 11 |
| 音 / bubbles | 16 | 1 | 15 |
| 音 / bucket | 22 | 12 | 10 |
| 音 / camera | 3 | 0 | 3 |
| 音 / cave | 23 | 8 | 15 |
| 音 / component | 2 | 0 | 2 |
| 音 / crossbow | 18 | 0 | 18 |
| 音 / damage | 5 | 5 | 0 |
| 音 / dig | 139 | 28 | 111 |
| 音 / elytra | 1 | 0 | 1 |
| 音 / enchant | 7 | 0 | 7 |
| 音 / entity | 15 | 0 | 15 |
| 音 / event | 7 | 0 | 7 |
| 音 / fire | 2 | 1 | 1 |
| 音 / fireworks | 4 | 0 | 4 |
| 音 / item | 127 | 3 | 124 |
| 音 / jump | 28 | 28 | 0 |
| 音 / lead | 1 | 0 | 1 |
| 音 / leashknot | 6 | 0 | 6 |
| 音 / liquid | 5 | 3 | 2 |
| 音 / minecart | 2 | 0 | 2 |
| 音 / mob | 2358 | 82 | 2276 |
| 音 / note | 21 | 0 | 21 |
| 音 / particle | 13 | 0 | 13 |
| 音 / portal | 3 | 0 | 3 |
| 音 / random | 50 | 27 | 23 |
| 音 / sniffer_egg | 7 | 0 | 7 |
| 音 / step | 151 | 35 | 116 |
| 音 / tile | 2 | 0 | 2 |
| 音 / ui | 16 | 2 | 14 |
| 音 / vr | 5 | 0 | 5 |
| 音 / 直下 | 2 | 1 | 1 |
| UI 定義 | 206 | 0 | 206 |
| 文言 | 269 | 0 | 269 |
| 霧 | 80 | 0 | 80 |
| 大気 | 17 | 0 | 17 |
| ライティング | 15 | 0 | 15 |
| カラーグレーディング | 14 | 0 | 14 |
| バイオーム | 89 | 0 | 89 |
| behavior_pack / biomes | 89 | — | — |
| behavior_pack / blocks | 98 | — | — |
| behavior_pack / entities | 128 | — | — |
| behavior_pack / items | 79 | — | — |
| behavior_pack / loot_tables | 309 | — | — |
| behavior_pack / recipes | 1892 | — | — |
| behavior_pack / shapes | 218 | — | — |
| behavior_pack / spawn_rules | 60 | — | — |
| behavior_pack / trading | 27 | — | — |
| behavior_pack / 直下 | 2 | — | — |
| metadata / command_modules | 1 | — | — |
| metadata / doc_modules | 20 | — | — |
| metadata / engine_modules | 1 | — | — |
| metadata / json_schemas | 1029 | — | — |
| metadata / molang_modules | 1 | — | — |
| metadata / script_modules | 95 | — | — |
| metadata / vanilladata_modules | 12 | — | — |
| documentation / 直下 | 21 | — | — |
| その他 | 7 | 0 | 7 |
| **合計** | **22323** | **1110** | **17131** |

合計の総数はディレクトリを除く ZIP の全項目数。使用・未使用の合計に対象外の 4082 件を足すと総数になる。

| 音の形式（拡張子） | 件数 |
| --- | ---: |
| fsb | 4761 |
| json | 2 |
| ogg | 3 |

`.fsb` は FMOD のサウンドバンク形式で、ゲームは FSB5 の FADPCM と PCM16 を復号して効果音に使う。音楽のファイルはパックに無いため、BGM は合成した音を使う。

| 区分（画像キー単位） | 総数 | 使用 | 一部使用 | 未使用 |
| --- | ---: | ---: | ---: | ---: |
| ブロックの画像キー | 1367 | 496 | 50 | 821 |
| アイテムの画像キー | 504 | 50 | 12 | 442 |

画像キーが参照する画像をすべて読み出した場合は使用、一部を読み出した場合は一部使用と数える。どの画像も読み出していないキーや画像パスのないキーは未使用とする。
同じ画像パスへの参照は 1 枚と数え、PNG と TGA は同じパスの代替形式として扱う。画像キーの件数は ZIP の合計に足さない。

## 未使用の名前

<details>
<summary>ブロックの画像キー（821 件）</summary>

- <code>acacia_leaves_carried</code>, <code>acacia_shelf</code>, <code>acacia_trapdoor</code>, <code>amethyst_block</code>, <code>amethyst_cluster</code>, <code>ancient_debris_side</code>
- <code>ancient_debris_top</code>, <code>azalea_leaves</code>, <code>azalea_leaves_flowered</code>, <code>azalea_plant</code>, <code>azalea_side</code>, <code>azalea_top</code>
- <code>bamboo_block</code>, <code>bamboo_block_top</code>, <code>bamboo_carried</code>, <code>bamboo_door_bottom</code>, <code>bamboo_door_top</code>, <code>bamboo_fence</code>
- <code>bamboo_fence_gate</code>, <code>bamboo_mosaic</code>, <code>bamboo_planks</code>, <code>bamboo_sapling</code>, <code>bamboo_shelf</code>, <code>bamboo_sign</code>
- <code>bamboo_singleleaf</code>, <code>bamboo_small_leaf</code>, <code>bamboo_trapdoor</code>, <code>barrier</code>, <code>basalt_side</code>, <code>basalt_top</code>
- <code>beacon</code>, <code>beacon_core</code>, <code>bee_nest_bottom</code>, <code>bee_nest_front</code>, <code>bee_nest_side</code>, <code>bee_nest_top</code>
- <code>beehive_front</code>, <code>beehive_side</code>, <code>beehive_top</code>, <code>big_dripleaf_side1</code>, <code>big_dripleaf_side2</code>, <code>big_dripleaf_stem</code>
- <code>big_dripleaf_top</code>, <code>big_oak_leaves_carried</code>, <code>birch_leaves_carried</code>, <code>birch_shelf</code>, <code>birch_trapdoor</code>, <code>black_candle</code>
- <code>black_candle_cake</code>, <code>black_candle_carried</code>, <code>black_glazed_terracotta</code>, <code>black_shulker_box</code>, <code>black_stained_glass_pane_top</code>, <code>blackstone</code>
- <code>blackstone_top</code>, <code>blue_candle</code>, <code>blue_candle_cake</code>, <code>blue_candle_carried</code>, <code>blue_glazed_terracotta</code>, <code>blue_shulker_box</code>
- <code>blue_stained_glass_pane_top</code>, <code>bone_block_side</code>, <code>bone_block_top</code>, <code>border_block</code>, <code>brain_coral_fan</code>, <code>brain_coral_wall_fan</code>
- <code>brown_candle</code>, <code>brown_candle_cake</code>, <code>brown_candle_carried</code>, <code>brown_glazed_terracotta</code>, <code>brown_shulker_box</code>, <code>brown_stained_glass_pane_top</code>
- <code>bubble_column_down_top</code>, <code>bubble_column_mid</code>, <code>bubble_column_outer</code>, <code>bubble_column_up_top</code>, <code>bubble_coral_fan</code>, <code>bubble_coral_wall_fan</code>
- <code>budding_amethyst</code>, <code>build_allow</code>, <code>build_deny</code>, <code>bush</code>, <code>bush_carried</code>, <code>cactus_bottom</code>
- <code>cactus_flower</code>, <code>cactus_side</code>, <code>cactus_top</code>, <code>cake_bottom</code>, <code>cake_side</code>, <code>cake_top</code>
- <code>cake_west</code>, <code>calibrated_sculk_sensor_amethyst</code>, <code>calibrated_sculk_sensor_input_side</code>, <code>calibrated_sculk_sensor_top</code>, <code>camera_back</code>, <code>camera_front</code>
- <code>camera_side</code>, <code>camera_top</code>, <code>campfire_fire</code>, <code>campfire_log</code>, <code>campfire_log_lit</code>, <code>candle</code>
- <code>candle_cake</code>, <code>candle_carried</code>, <code>chain1</code>, <code>chain2</code>, <code>chain_carried</code>, <code>cherry_shelf</code>
- <code>cherry_trapdoor</code>, <code>chipped_anvil_top</code>, <code>chiseled_bookshelf_front</code>, <code>chiseled_bookshelf_side</code>, <code>chiseled_bookshelf_top</code>, <code>chiseled_cinnabar</code>
- <code>chiseled_copper</code>, <code>chiseled_deepslate</code>, <code>chiseled_nether_bricks</code>, <code>chiseled_polished_blackstone</code>, <code>chiseled_quartz_block_side</code>, <code>chiseled_quartz_block_top</code>
- <code>chiseled_red_sandstone</code>, <code>chiseled_resin_bricks</code>, <code>chiseled_sandstone</code>, <code>chiseled_sulfur</code>, <code>chiseled_tuff</code>, <code>chiseled_tuff_bricks</code>
- <code>chiseled_tuff_bricks_top</code>, <code>chiseled_tuff_top</code>, <code>chorus_flower</code>, <code>chorus_plant</code>, <code>cinnabar</code>, <code>cinnabar_bricks</code>
- <code>closed_eyeblossom</code>, <code>cocoa</code>, <code>command_block</code>, <code>command_block_back</code>, <code>command_block_chain_back</code>, <code>command_block_chain_conditional_side</code>
- <code>command_block_chain_front</code>, <code>command_block_chain_side</code>, <code>command_block_conditional_side</code>, <code>command_block_front</code>, <code>command_block_repeating_back</code>, <code>command_block_repeating_conditional_side</code>
- <code>command_block_repeating_front</code>, <code>command_block_repeating_side</code>, <code>command_block_side</code>, <code>comparator_torch</code>, <code>comparator_up</code>, <code>conduit</code>
- <code>copper_bars</code>, <code>copper_bulb</code>, <code>copper_chain1</code>, <code>copper_chain2</code>, <code>copper_chain_carried</code>, <code>copper_chest_inventory_front</code>
- <code>copper_chest_inventory_side</code>, <code>copper_chest_inventory_top</code>, <code>copper_door_bottom</code>, <code>copper_door_top</code>, <code>copper_grate</code>, <code>copper_lantern</code>
- <code>copper_lantern_carried</code>, <code>copper_torch</code>, <code>copper_trapdoor</code>, <code>coral_fan</code>, <code>coral_fan_dead</code>, <code>coral_fan_hang_a</code>
- <code>coral_fan_hang_b</code>, <code>coral_fan_hang_c</code>, <code>cracked_deepslate_bricks</code>, <code>cracked_deepslate_tiles</code>, <code>cracked_nether_bricks</code>, <code>cracked_polished_blackstone_bricks</code>
- <code>crafter_bottom</code>, <code>crafter_east</code>, <code>crafter_north</code>, <code>crafter_south</code>, <code>crafter_top</code>, <code>crafter_west</code>
- <code>crafting_table_front</code>, <code>creaking_heart_side</code>, <code>creaking_heart_top</code>, <code>crimson_door_lower</code>, <code>crimson_door_top</code>, <code>crimson_log_side</code>
- <code>crimson_log_top</code>, <code>crimson_nylium_side</code>, <code>crimson_nylium_top</code>, <code>crimson_planks</code>, <code>crimson_roots</code>, <code>crimson_roots_pot</code>
- <code>crimson_shelf</code>, <code>crimson_sign</code>, <code>crimson_trapdoor</code>, <code>crying_obsidian</code>, <code>cut_copper</code>, <code>cut_red_sandstone</code>
- <code>cut_red_sandstone_slab_side</code>, <code>cut_sandstone</code>, <code>cut_sandstone_slab_side</code>, <code>cyan_candle</code>, <code>cyan_candle_cake</code>, <code>cyan_candle_carried</code>
- <code>cyan_glazed_terracotta</code>, <code>cyan_shulker_box</code>, <code>cyan_stained_glass_pane_top</code>, <code>damaged_anvil_top</code>, <code>dark_oak_shelf</code>, <code>dark_oak_trapdoor</code>
- <code>dark_prismarine</code>, <code>dark_prismarine_slab</code>, <code>daylight_detector_side</code>, <code>daylight_detector_top</code>, <code>dead_brain_coral</code>, <code>dead_brain_coral_block</code>
- <code>dead_brain_coral_fan</code>, <code>dead_brain_coral_wall_fan</code>, <code>dead_bubble_coral</code>, <code>dead_bubble_coral_block</code>, <code>dead_bubble_coral_fan</code>, <code>dead_bubble_coral_wall_fan</code>
- <code>dead_fire_coral</code>, <code>dead_fire_coral_block</code>, <code>dead_fire_coral_fan</code>, <code>dead_fire_coral_wall_fan</code>, <code>dead_horn_coral</code>, <code>dead_horn_coral_block</code>
- <code>dead_horn_coral_fan</code>, <code>dead_horn_coral_wall_fan</code>, <code>dead_tube_coral</code>, <code>dead_tube_coral_block</code>, <code>dead_tube_coral_fan</code>, <code>dead_tube_coral_wall_fan</code>
- <code>decorated_pot</code>, <code>deepslate_bricks</code>, <code>deepslate_lapis_ore</code>, <code>deepslate_redstone_ore</code>, <code>deepslate_tiles</code>, <code>dirt_with_roots</code>
- <code>dispenser_front_horizontal</code>, <code>dispenser_front_vertical</code>, <code>dragon_egg</code>, <code>dried_ghast_back</code>, <code>dried_ghast_bottom</code>, <code>dried_ghast_front</code>
- <code>dried_ghast_left</code>, <code>dried_ghast_right</code>, <code>dried_ghast_tentacles</code>, <code>dried_ghast_top</code>, <code>dried_kelp_block_side_a</code>, <code>dried_kelp_block_side_b</code>
- <code>dried_kelp_block_top</code>, <code>dropper_front_horizontal</code>, <code>dropper_front_vertical</code>, <code>emerald_block</code>, <code>enchanting_table_bottom</code>, <code>enchanting_table_side</code>
- <code>enchanting_table_top</code>, <code>end_bricks</code>, <code>end_gateway</code>, <code>end_portal</code>, <code>end_rod</code>, <code>end_stone</code>
- <code>end_stone_brick_slab</code>, <code>end_stone_brick_wall</code>, <code>ender_chest_inventory_front</code>, <code>ender_chest_inventory_side</code>, <code>ender_chest_inventory_top</code>, <code>endframe_bottom</code>
- <code>endframe_eye</code>, <code>endframe_side</code>, <code>endframe_top</code>, <code>exposed_chiseled_copper</code>, <code>exposed_copper</code>, <code>exposed_copper_bars</code>
- <code>exposed_copper_bulb</code>, <code>exposed_copper_chain1</code>, <code>exposed_copper_chain2</code>, <code>exposed_copper_chain_carried</code>, <code>exposed_copper_chest_inventory_front</code>, <code>exposed_copper_chest_inventory_side</code>
- <code>exposed_copper_chest_inventory_top</code>, <code>exposed_copper_door_bottom</code>, <code>exposed_copper_door_top</code>, <code>exposed_copper_grate</code>, <code>exposed_copper_lantern</code>, <code>exposed_copper_lantern_carried</code>
- <code>exposed_copper_trapdoor</code>, <code>exposed_cut_copper</code>, <code>exposed_lightning_rod</code>, <code>fern_carried</code>, <code>fire_1</code>, <code>fire_coral_fan</code>
- <code>fire_coral_wall_fan</code>, <code>firefly_bush</code>, <code>firefly_bush_carried</code>, <code>flattened_prismarine</code>, <code>flattened_purpur_block</code>, <code>flattened_quartz_block_side</code>
- <code>flattened_quartz_block_top</code>, <code>flattened_sponge</code>, <code>flattened_structure_void</code>, <code>flattened_tnt_bottom</code>, <code>flattened_tnt_side</code>, <code>flattened_tnt_top</code>
- <code>flower_pot</code>, <code>flowering_azalea_side</code>, <code>flowering_azalea_top</code>, <code>flowing_lava</code>, <code>flowing_water</code>, <code>frog_spawn</code>
- <code>frosted_ice</code>, <code>furnace_front_on</code>, <code>gilded_blackstone</code>, <code>glass_pane_top</code>, <code>glow_item_frame</code>, <code>glow_lichen</code>
- <code>glowing_obsidian</code>, <code>glowstone</code>, <code>golden_dandelion</code>, <code>grass_carried_top</code>, <code>gray_candle</code>, <code>gray_candle_cake</code>
- <code>gray_candle_carried</code>, <code>gray_glazed_terracotta</code>, <code>gray_shulker_box</code>, <code>gray_stained_glass_pane_top</code>, <code>green_candle</code>, <code>green_candle_cake</code>
- <code>green_candle_carried</code>, <code>green_glazed_terracotta</code>, <code>green_shulker_box</code>, <code>green_stained_glass_pane_top</code>, <code>hanging_pale_moss</code>, <code>hanging_roots</code>
- <code>hayblock_side</code>, <code>hayblock_top</code>, <code>heavy_core</code>, <code>honey_bottom</code>, <code>honey_side</code>, <code>honey_top</code>
- <code>honeycomb_block</code>, <code>hopper_inside</code>, <code>hopper_outside</code>, <code>hopper_top</code>, <code>horn_coral_fan</code>, <code>horn_coral_wall_fan</code>
- <code>iron_bars</code>, <code>iron_bars_edge</code>, <code>iron_trapdoor</code>, <code>itemframe_background</code>, <code>jigsaw_back</code>, <code>jigsaw_front</code>
- <code>jigsaw_lock</code>, <code>jigsaw_side</code>, <code>jukebox_side</code>, <code>jukebox_top</code>, <code>jungle_leaves_carried</code>, <code>jungle_shelf</code>
- <code>jungle_trapdoor</code>, <code>kelp_b</code>, <code>kelp_c</code>, <code>kelp_d</code>, <code>kelp_top_bulb</code>, <code>lapis_block</code>
- <code>lapis_ore</code>, <code>large_amethyst_bud</code>, <code>large_fern_carried</code>, <code>leaf_litter</code>, <code>leaf_litter_carried</code>, <code>leaves_carried</code>
- <code>leaves_carried2</code>, <code>lever</code>, <code>light_block_0</code>, <code>light_block_1</code>, <code>light_block_10</code>, <code>light_block_11</code>
- <code>light_block_12</code>, <code>light_block_13</code>, <code>light_block_14</code>, <code>light_block_15</code>, <code>light_block_2</code>, <code>light_block_3</code>
- <code>light_block_4</code>, <code>light_block_5</code>, <code>light_block_6</code>, <code>light_block_7</code>, <code>light_block_8</code>, <code>light_block_9</code>
- <code>light_block_carried</code>, <code>light_blue_candle</code>, <code>light_blue_candle_carried</code>, <code>light_blue_glazed_terracotta</code>, <code>light_blue_shulker_box</code>, <code>light_blue_stained_glass_pane_top</code>
- <code>light_gray_candle</code>, <code>light_gray_candle_cake</code>, <code>light_gray_candle_carried</code>, <code>light_gray_shulker_box</code>, <code>light_gray_stained_glass_pane_top</code>, <code>lightning_rod</code>
- <code>lilac_bottom</code>, <code>lilac_carried</code>, <code>lilac_top</code>, <code>lime_candle</code>, <code>lime_candle_cake</code>, <code>lime_candle_carried</code>
- <code>lime_glazed_terracotta</code>, <code>lime_shulker_box</code>, <code>lime_stained_glass_pane_top</code>, <code>lodestone_side</code>, <code>lodestone_top</code>, <code>magenta_candle</code>
- <code>magenta_candle_carried</code>, <code>magenta_glazed_terracotta</code>, <code>magenta_shulker_box</code>, <code>magenta_stained_glass_pane_top</code>, <code>magma</code>, <code>mangrove_leaves_carried</code>
- <code>mangrove_propagule_item</code>, <code>mangrove_roots_side</code>, <code>mangrove_roots_top</code>, <code>mangrove_shelf</code>, <code>mangrove_trapdoor</code>, <code>medium_amethyst_bud</code>
- <code>missing</code>, <code>missing_tile</code>, <code>mob_spawner</code>, <code>mud_bricks</code>, <code>muddy_mangrove_roots_side</code>, <code>muddy_mangrove_roots_top</code>
- <code>nether_brick</code>, <code>nether_brick_slab</code>, <code>nether_brick_wall</code>, <code>nether_gold_ore</code>, <code>nether_shroom_blue</code>, <code>nether_shroom_red</code>
- <code>nether_sprouts</code>, <code>nether_wart</code>, <code>nether_wart_block</code>, <code>netherite_block</code>, <code>netherrack</code>, <code>noteblock</code>
- <code>oak_leaves_carried</code>, <code>oak_shelf</code>, <code>observer_bottom</code>, <code>observer_east</code>, <code>observer_north</code>, <code>observer_south</code>
- <code>observer_top</code>, <code>observer_west</code>, <code>ochre_froglight_side</code>, <code>ochre_froglight_top</code>, <code>open_eyeblossom</code>, <code>open_eyeblossom_carried</code>
- <code>orange_candle</code>, <code>orange_candle_carried</code>, <code>orange_glazed_terracotta</code>, <code>orange_poplar_leaves</code>, <code>orange_shulker_box</code>, <code>orange_stained_glass_pane_top</code>
- <code>oxidized_chiseled_copper</code>, <code>oxidized_copper</code>, <code>oxidized_copper_bars</code>, <code>oxidized_copper_bulb</code>, <code>oxidized_copper_chain1</code>, <code>oxidized_copper_chain2</code>
- <code>oxidized_copper_chain_carried</code>, <code>oxidized_copper_chest_inventory_front</code>, <code>oxidized_copper_chest_inventory_side</code>, <code>oxidized_copper_chest_inventory_top</code>, <code>oxidized_copper_door_bottom</code>, <code>oxidized_copper_door_top</code>
- <code>oxidized_copper_grate</code>, <code>oxidized_copper_lantern</code>, <code>oxidized_copper_lantern_carried</code>, <code>oxidized_copper_trapdoor</code>, <code>oxidized_cut_copper</code>, <code>oxidized_lightning_rod</code>
- <code>packed_mud</code>, <code>pale_hanging_moss</code>, <code>pale_moss_block</code>, <code>pale_moss_carpet_side</code>, <code>pale_oak_door_bottom</code>, <code>pale_oak_door_top</code>
- <code>pale_oak_shelf</code>, <code>pale_oak_trapdoor</code>, <code>pearlescent_froglight_side</code>, <code>pearlescent_froglight_top</code>, <code>peony_bottom</code>, <code>peony_carried</code>
- <code>peony_top</code>, <code>pink_candle</code>, <code>pink_candle_cake</code>, <code>pink_candle_carried</code>, <code>pink_glazed_terracotta</code>, <code>pink_petals</code>
- <code>pink_petals_carried</code>, <code>pink_shulker_box</code>, <code>pink_stained_glass_pane_top</code>, <code>piston_bottom</code>, <code>piston_side</code>, <code>piston_top</code>
- <code>piston_top_normal</code>, <code>piston_top_sticky</code>, <code>pitcher_crop_bottom</code>, <code>pitcher_crop_lower_flower</code>, <code>pitcher_crop_side</code>, <code>pitcher_crop_top</code>
- <code>pitcher_crop_upper_flower</code>, <code>pitcher_plant_bottom</code>, <code>pitcher_plant_carried</code>, <code>pitcher_plant_top</code>, <code>pointed_dripstone_base</code>, <code>pointed_dripstone_frustum</code>
- <code>pointed_dripstone_merge</code>, <code>pointed_dripstone_middle</code>, <code>polished_basalt_side</code>, <code>polished_basalt_top</code>, <code>polished_blackstone</code>, <code>polished_blackstone_bricks</code>
- <code>polished_cinnabar</code>, <code>polished_deepslate</code>, <code>polished_sulfur</code>, <code>polished_tuff</code>, <code>poplar_door_bottom</code>, <code>poplar_door_top</code>
- <code>poplar_log_side</code>, <code>poplar_log_top</code>, <code>poplar_planks</code>, <code>poplar_sapling</code>, <code>poplar_shelf</code>, <code>poplar_trapdoor</code>
- <code>portal</code>, <code>potent_sulfur</code>, <code>potted_azalea_bush_plant</code>, <code>potted_azalea_bush_side</code>, <code>potted_azalea_bush_top</code>, <code>potted_flowering_azalea_bush_plant</code>
- <code>potted_flowering_azalea_bush_side</code>, <code>potted_flowering_azalea_bush_top</code>, <code>powder_snow</code>, <code>prismarine</code>, <code>prismarine_brick_slab</code>, <code>prismarine_bricks</code>
- <code>prismarine_slab</code>, <code>prismarine_wall</code>, <code>purple_candle</code>, <code>purple_candle_cake</code>, <code>purple_candle_carried</code>, <code>purple_glazed_terracotta</code>
- <code>purple_shulker_box</code>, <code>purple_stained_glass_pane_top</code>, <code>purpur_block_bottom</code>, <code>purpur_block_side</code>, <code>purpur_block_top</code>, <code>purpur_pillar_side</code>
- <code>purpur_pillar_top</code>, <code>purpur_slab</code>, <code>quartz_block_bottom</code>, <code>quartz_block_side</code>, <code>quartz_block_top</code>, <code>quartz_bricks</code>
- <code>quartz_ore</code>, <code>quartz_pillar_side</code>, <code>quartz_pillar_top</code>, <code>quartz_slab_bottom</code>, <code>quartz_slab_side</code>, <code>quartz_slab_top</code>
- <code>rail_activator</code>, <code>rail_activator_powered</code>, <code>rail_detector</code>, <code>rail_detector_powered</code>, <code>rail_golden</code>, <code>rail_golden_powered</code>
- <code>rail_normal</code>, <code>rail_normal_turned</code>, <code>raw_copper_block</code>, <code>raw_gold_block</code>, <code>raw_iron_block</code>, <code>reactor_core</code>
- <code>red_candle</code>, <code>red_candle_cake</code>, <code>red_candle_carried</code>, <code>red_glazed_terracotta</code>, <code>red_nether_brick</code>, <code>red_nether_brick_slab</code>
- <code>red_nether_brick_wall</code>, <code>red_poplar_leaves</code>, <code>red_shrub</code>, <code>red_shulker_box</code>, <code>red_stained_glass_pane_top</code>, <code>redstone_block</code>
- <code>redstone_dust_cross</code>, <code>redstone_dust_line</code>, <code>redstone_lamp_off</code>, <code>redstone_ore</code>, <code>redstone_torch_off</code>, <code>redstone_torch_on</code>
- <code>reeds</code>, <code>reinforced_deepslate_bottom</code>, <code>reinforced_deepslate_side</code>, <code>reinforced_deepslate_top</code>, <code>repeater_torch</code>, <code>repeater_up</code>
- <code>resin_block</code>, <code>resin_bricks</code>, <code>resin_clump</code>, <code>resin_clump_carried</code>, <code>respawn_anchor_bottom</code>, <code>respawn_anchor_side</code>
- <code>respawn_anchor_top</code>, <code>scaffolding_bottom</code>, <code>scaffolding_side</code>, <code>scaffolding_top</code>, <code>sculk_catalyst_bottom</code>, <code>sculk_catalyst_side</code>
- <code>sculk_catalyst_top</code>, <code>sculk_sensor_bottom</code>, <code>sculk_sensor_side</code>, <code>sculk_sensor_tendril_active</code>, <code>sculk_sensor_tendril_inactive</code>, <code>sculk_sensor_top</code>
- <code>sculk_shrieker_bottom</code>, <code>sculk_shrieker_inner_top</code>, <code>sculk_shrieker_side</code>, <code>sculk_shrieker_top</code>, <code>sculk_vein</code>, <code>sea_lantern</code>
- <code>sea_pickle</code>, <code>sea_pickle_carried</code>, <code>seagrass_carried</code>, <code>seagrass_tall_bot_a</code>, <code>seagrass_tall_bot_b</code>, <code>seagrass_tall_top_a</code>
- <code>seagrass_tall_top_b</code>, <code>shelf_mushroom_large</code>, <code>shelf_mushroom_particle</code>, <code>shelf_mushroom_small</code>, <code>short_grass_carried</code>, <code>shroomlight</code>
- <code>shulker_box_top</code>, <code>silver_glazed_terracotta</code>, <code>skull</code>, <code>slime_block</code>, <code>small_amethyst_bud</code>, <code>small_dripleaf_side</code>
- <code>small_dripleaf_stem_bottom</code>, <code>small_dripleaf_stem_top</code>, <code>small_dripleaf_top</code>, <code>smooth_basalt</code>, <code>smooth_quartz</code>, <code>smooth_quartz_slab</code>
- <code>smooth_stone_slab_side</code>, <code>sniffer_egg_bottom</code>, <code>sniffer_egg_carried</code>, <code>sniffer_egg_east</code>, <code>sniffer_egg_north</code>, <code>sniffer_egg_south</code>
- <code>sniffer_egg_top</code>, <code>sniffer_egg_west</code>, <code>soul_campfire_fire</code>, <code>soul_campfire_log_lit</code>, <code>soul_fire_0</code>, <code>soul_fire_1</code>
- <code>soul_lantern</code>, <code>soul_lantern_carried</code>, <code>soul_sand</code>, <code>soul_soil</code>, <code>soul_torch</code>, <code>sponge</code>
- <code>spore_blossom</code>, <code>spore_blossom_base</code>, <code>spruce_leaves_carried</code>, <code>spruce_shelf</code>, <code>spruce_trapdoor</code>, <code>stained_glass_pane_top</code>
- <code>stair_purpur_block</code>, <code>stair_quartz_block_bottom</code>, <code>stair_quartz_block_side</code>, <code>stair_quartz_block_top</code>, <code>stair_smooth_quartz_block</code>, <code>still_water</code>
- <code>stonecutter_bottom</code>, <code>stonecutter_other_side</code>, <code>stonecutter_side</code>, <code>stonecutter_top</code>, <code>straw_bed</code>, <code>straw_bed_particle</code>
- <code>stripped_acacia_log_side</code>, <code>stripped_acacia_log_top</code>, <code>stripped_acacia_wood</code>, <code>stripped_bamboo_block</code>, <code>stripped_bamboo_block_top</code>, <code>stripped_birch_log_side</code>
- <code>stripped_birch_log_top</code>, <code>stripped_birch_wood</code>, <code>stripped_cherry_log_side</code>, <code>stripped_cherry_log_top</code>, <code>stripped_crimson_stem_side</code>, <code>stripped_crimson_stem_top</code>
- <code>stripped_dark_oak_log_side</code>, <code>stripped_dark_oak_log_top</code>, <code>stripped_dark_oak_wood</code>, <code>stripped_jungle_log_side</code>, <code>stripped_jungle_log_top</code>, <code>stripped_jungle_wood</code>
- <code>stripped_mangrove_log_side</code>, <code>stripped_mangrove_log_top</code>, <code>stripped_oak_log_side</code>, <code>stripped_oak_log_top</code>, <code>stripped_oak_wood</code>, <code>stripped_pale_oak_log_side</code>
- <code>stripped_pale_oak_log_top</code>, <code>stripped_poplar_log_side</code>, <code>stripped_poplar_log_top</code>, <code>stripped_spruce_log_side</code>, <code>stripped_spruce_log_top</code>, <code>stripped_spruce_wood</code>
- <code>stripped_warped_stem_side</code>, <code>stripped_warped_stem_top</code>, <code>structure_block</code>, <code>structure_void</code>, <code>sulfur</code>, <code>sulfur_bricks</code>
- <code>sulfur_spike_base</code>, <code>sulfur_spike_frustum</code>, <code>sulfur_spike_merge</code>, <code>sulfur_spike_middle</code>, <code>sulfur_spike_tip</code>, <code>suspicious_gravel</code>
- <code>suspicious_sand</code>, <code>sweet_berry_bush_0</code>, <code>sweet_berry_bush_1</code>, <code>sweet_berry_bush_2</code>, <code>sweet_berry_bush_3</code>, <code>sweet_berry_bush_carried</code>
- <code>tall_dry_grass</code>, <code>tall_grass_carried</code>, <code>tallgrass_carried</code>, <code>target_side</code>, <code>target_top</code>, <code>tinted_glass</code>
- <code>tnt_bottom</code>, <code>tnt_side</code>, <code>tnt_top</code>, <code>torchflower</code>, <code>torchflower_crop</code>, <code>trapdoor</code>
- <code>trapped_chest_inventory_front</code>, <code>trial_spawner_bottom</code>, <code>trial_spawner_side</code>, <code>trial_spawner_top</code>, <code>trip_wire</code>, <code>trip_wire_source</code>
- <code>tube_coral_fan</code>, <code>tube_coral_wall_fan</code>, <code>tuff_bricks</code>, <code>turtle_egg</code>, <code>turtle_egg_carried</code>, <code>twisting_vines_base</code>
- <code>twisting_vines_bottom</code>, <code>undyed_shulker_box_top</code>, <code>vault_bottom</code>, <code>vault_front</code>, <code>vault_side</code>, <code>vault_top</code>
- <code>verdant_froglight_side</code>, <code>verdant_froglight_top</code>, <code>warped_door_lower</code>, <code>warped_door_top</code>, <code>warped_nylium_side</code>, <code>warped_nylium_top</code>
- <code>warped_planks</code>, <code>warped_roots</code>, <code>warped_roots_pot</code>, <code>warped_shelf</code>, <code>warped_sign</code>, <code>warped_stem_side</code>
- <code>warped_stem_top</code>, <code>warped_trapdoor</code>, <code>warped_wart_block</code>, <code>weathered_chiseled_copper</code>, <code>weathered_copper</code>, <code>weathered_copper_bars</code>
- <code>weathered_copper_bulb</code>, <code>weathered_copper_chain1</code>, <code>weathered_copper_chain2</code>, <code>weathered_copper_chain_carried</code>, <code>weathered_copper_chest_inventory_front</code>, <code>weathered_copper_chest_inventory_side</code>
- <code>weathered_copper_chest_inventory_top</code>, <code>weathered_copper_door_bottom</code>, <code>weathered_copper_door_top</code>, <code>weathered_copper_grate</code>, <code>weathered_copper_lantern</code>, <code>weathered_copper_lantern_carried</code>
- <code>weathered_copper_trapdoor</code>, <code>weathered_cut_copper</code>, <code>weathered_lightning_rod</code>, <code>web</code>, <code>weeping_vines_base</code>, <code>weeping_vines_bottom</code>
- <code>wet_sponge</code>, <code>white_candle</code>, <code>white_candle_cake</code>, <code>white_candle_carried</code>, <code>white_glazed_terracotta</code>, <code>white_shulker_box</code>
- <code>white_stained_glass_pane_top</code>, <code>wildflowers</code>, <code>wildflowers_carried</code>, <code>wither_rose</code>, <code>yellow_candle</code>, <code>yellow_candle_cake</code>
- <code>yellow_candle_carried</code>, <code>yellow_glazed_terracotta</code>, <code>yellow_poplar_leaves</code>, <code>yellow_shulker_box</code>, <code>yellow_stained_glass_pane_top</code>

</details>

<details>
<summary>アイテムの画像キー（442 件）</summary>

- <code>amethyst_shard</code>, <code>angler_pottery_sherd</code>, <code>apple_golden</code>, <code>archer_pottery_sherd</code>, <code>armadillo_scute</code>, <code>armor_stand</code>
- <code>arms_up_pottery_sherd</code>, <code>bamboo_door</code>, <code>bamboo_sign</code>, <code>banner_pattern</code>, <code>bed</code>, <code>beetroot_soup</code>
- <code>blade_pottery_sherd</code>, <code>blaze_powder</code>, <code>blaze_rod</code>, <code>blue_egg</code>, <code>boat</code>, <code>bolt_armor_trim_smithing_template</code>
- <code>book_enchanted</code>, <code>book_normal</code>, <code>book_portfolio</code>, <code>book_writable</code>, <code>book_written</code>, <code>bordure_indented_banner_pattern</code>
- <code>bow_pulling</code>, <code>bowl</code>, <code>breeze_rod</code>, <code>brewer_pottery_sherd</code>, <code>brick</code>, <code>brown_egg</code>
- <code>brush</code>, <code>bundle</code>, <code>bundle_black</code>, <code>bundle_black_open_back</code>, <code>bundle_black_open_front</code>, <code>bundle_blue</code>
- <code>bundle_blue_open_back</code>, <code>bundle_blue_open_front</code>, <code>bundle_brown</code>, <code>bundle_brown_open_back</code>, <code>bundle_brown_open_front</code>, <code>bundle_cyan</code>
- <code>bundle_cyan_open_back</code>, <code>bundle_cyan_open_front</code>, <code>bundle_gray</code>, <code>bundle_gray_open_back</code>, <code>bundle_gray_open_front</code>, <code>bundle_green</code>
- <code>bundle_green_open_back</code>, <code>bundle_green_open_front</code>, <code>bundle_light_blue</code>, <code>bundle_light_blue_open_back</code>, <code>bundle_light_blue_open_front</code>, <code>bundle_light_gray</code>
- <code>bundle_light_gray_open_back</code>, <code>bundle_light_gray_open_front</code>, <code>bundle_lime</code>, <code>bundle_lime_open_back</code>, <code>bundle_lime_open_front</code>, <code>bundle_magenta</code>
- <code>bundle_magenta_open_back</code>, <code>bundle_magenta_open_front</code>, <code>bundle_open_back</code>, <code>bundle_open_front</code>, <code>bundle_orange</code>, <code>bundle_orange_open_back</code>
- <code>bundle_orange_open_front</code>, <code>bundle_pink</code>, <code>bundle_pink_open_back</code>, <code>bundle_pink_open_front</code>, <code>bundle_purple</code>, <code>bundle_purple_open_back</code>
- <code>bundle_purple_open_front</code>, <code>bundle_red</code>, <code>bundle_red_open_back</code>, <code>bundle_red_open_front</code>, <code>bundle_white</code>, <code>bundle_white_open_back</code>
- <code>bundle_white_open_front</code>, <code>bundle_yellow</code>, <code>bundle_yellow_open_back</code>, <code>bundle_yellow_open_front</code>, <code>burn_pottery_sherd</code>, <code>cake</code>
- <code>camera</code>, <code>campfire</code>, <code>carrot_golden</code>, <code>carrot_on_a_stick</code>, <code>chain</code>, <code>chalkboard</code>
- <code>charcoal</code>, <code>cherry_sign</code>, <code>chest_boat</code>, <code>chorus_fruit</code>, <code>chorus_fruit_popped</code>, <code>clay_ball</code>
- <code>clock_item</code>, <code>clownfish</code>, <code>coast_armor_trim_smithing_template</code>, <code>comparator</code>, <code>compass_item</code>, <code>cooked_fish</code>
- <code>cooked_salmon</code>, <code>cookie</code>, <code>copper_door</code>, <code>copper_horse_armor</code>, <code>copper_nautilus_armor</code>, <code>copper_nugget</code>
- <code>copper_spear</code>, <code>creeper_banner_pattern</code>, <code>crimson_door</code>, <code>crimson_sign_item</code>, <code>crossbow_pulling</code>, <code>crossbow_standby</code>
- <code>cushion</code>, <code>danger_pottery_sherd</code>, <code>diamond_horse_armor</code>, <code>diamond_nautilus_armor</code>, <code>diamond_spear</code>, <code>disc_fragment_5</code>
- <code>dragon_breath</code>, <code>dried_kelp</code>, <code>dune_armor_trim_smithing_template</code>, <code>echo_shard</code>, <code>egg_bee</code>, <code>elytra</code>
- <code>empty_armor_slot_boots</code>, <code>empty_armor_slot_chestplate</code>, <code>empty_armor_slot_helmet</code>, <code>empty_armor_slot_leggings</code>, <code>empty_armor_slot_shield</code>, <code>end_crystal</code>
- <code>ender_eye</code>, <code>ender_pearl</code>, <code>experience_bottle</code>, <code>explorer_pottery_sherd</code>, <code>exposed_copper_door</code>, <code>eye_armor_trim_smithing_template</code>
- <code>field_masoned_banner_pattern</code>, <code>fireball</code>, <code>fireworks</code>, <code>fireworks_charge</code>, <code>fish</code>, <code>fishing_rod</code>
- <code>flint</code>, <code>flint_and_steel</code>, <code>flow_armor_trim_smithing_template</code>, <code>flow_banner_pattern</code>, <code>flow_pottery_sherd</code>, <code>flower_banner_pattern</code>
- <code>flower_pot</code>, <code>friend_pottery_sherd</code>, <code>ghast_tear</code>, <code>globe_banner_pattern</code>, <code>glow_berries</code>, <code>glow_item_frame</code>
- <code>glowstone_dust</code>, <code>goat_horn</code>, <code>gold_horse_armor</code>, <code>gold_nautilus_armor</code>, <code>gold_nugget</code>, <code>gold_spear</code>
- <code>guster_banner_pattern</code>, <code>guster_pottery_sherd</code>, <code>hanging_roots</code>, <code>harness_black</code>, <code>harness_blue</code>, <code>harness_brown</code>
- <code>harness_cyan</code>, <code>harness_gray</code>, <code>harness_green</code>, <code>harness_light_blue</code>, <code>harness_light_gray</code>, <code>harness_lime</code>
- <code>harness_magenta</code>, <code>harness_orange</code>, <code>harness_pink</code>, <code>harness_purple</code>, <code>harness_red</code>, <code>harness_white</code>
- <code>harness_yellow</code>, <code>heart_of_the_sea</code>, <code>heart_pottery_sherd</code>, <code>heartbreak_pottery_sherd</code>, <code>honeycomb</code>, <code>hopper</code>
- <code>host_armor_trim_smithing_template</code>, <code>howl_pottery_sherd</code>, <code>iron_door</code>, <code>iron_horse_armor</code>, <code>iron_nautilus_armor</code>, <code>iron_nugget</code>
- <code>iron_spear</code>, <code>item_frame</code>, <code>kelp</code>, <code>lead</code>, <code>leather_horse_armor</code>, <code>lever</code>
- <code>lodestonecompass_item</code>, <code>mace</code>, <code>magma_cream</code>, <code>mangrove_sign</code>, <code>melon_speckled</code>, <code>minecart_chest</code>
- <code>minecart_command_block</code>, <code>minecart_furnace</code>, <code>minecart_hopper</code>, <code>minecart_normal</code>, <code>minecart_tnt</code>, <code>miner_pottery_sherd</code>
- <code>mojang_banner_pattern</code>, <code>mourner_pottery_sherd</code>, <code>mushroom_stew</code>, <code>name_tag</code>, <code>nautilus_shell</code>, <code>nether_sprouts</code>
- <code>nether_star</code>, <code>nether_wart</code>, <code>netherbrick</code>, <code>netherite_horse_armor</code>, <code>netherite_ingot</code>, <code>netherite_nautilus_armor</code>
- <code>netherite_scrap</code>, <code>netherite_spear</code>, <code>netherite_upgrade_smithing_template</code>, <code>ominous_bottle</code>, <code>ominous_trial_key</code>, <code>oxidized_copper_door</code>
- <code>painting</code>, <code>pale_oak_door</code>, <code>pale_oak_sign</code>, <code>paper</code>, <code>phantom_membrane</code>, <code>piglin_banner_pattern</code>
- <code>pitcher_pod</code>, <code>plenty_pottery_sherd</code>, <code>poplar_door</code>, <code>poplar_sign</code>, <code>potato_poisonous</code>, <code>potion_bottle_drinkable</code>
- <code>potion_bottle_empty</code>, <code>potion_bottle_lingering</code>, <code>potion_bottle_splash</code>, <code>potion_overlay</code>, <code>prismarine_crystals</code>, <code>prismarine_shard</code>
- <code>prize_pottery_sherd</code>, <code>pufferfish</code>, <code>quartz</code>, <code>quiver</code>, <code>rabbit</code>, <code>rabbit_cooked</code>
- <code>rabbit_foot</code>, <code>rabbit_hide</code>, <code>rabbit_stew</code>, <code>raiser_armor_trim_smithing_template</code>, <code>raw_copper</code>, <code>raw_gold</code>
- <code>raw_iron</code>, <code>record_11</code>, <code>record_13</code>, <code>record_5</code>, <code>record_blocks</code>, <code>record_bounce</code>
- <code>record_cat</code>, <code>record_chirp</code>, <code>record_creator</code>, <code>record_creator_music_box</code>, <code>record_far</code>, <code>record_lava_chicken</code>
- <code>record_mall</code>, <code>record_mellohi</code>, <code>record_otherside</code>, <code>record_pigstep</code>, <code>record_precipice</code>, <code>record_relic</code>
- <code>record_stal</code>, <code>record_strad</code>, <code>record_tears</code>, <code>record_wait</code>, <code>record_ward</code>, <code>recovery_compass</code>
- <code>red_shrub</code>, <code>redstone_dust</code>, <code>reeds</code>, <code>repeater</code>, <code>resin_brick</code>, <code>rib_armor_trim_smithing_template</code>
- <code>saddle</code>, <code>salmon</code>, <code>scrape_pottery_sherd</code>, <code>sentry_armor_trim_smithing_template</code>, <code>shaper_armor_trim_smithing_template</code>, <code>sheaf_pottery_sherd</code>
- <code>shelter_pottery_sherd</code>, <code>shield</code>, <code>shulker_shell</code>, <code>sign</code>, <code>sign_acacia</code>, <code>sign_acacia_hanging</code>
- <code>sign_bamboo_hanging</code>, <code>sign_birch</code>, <code>sign_birch_hanging</code>, <code>sign_cherry_hanging</code>, <code>sign_crimson_hanging</code>, <code>sign_darkoak</code>
- <code>sign_darkoak_hanging</code>, <code>sign_jungle</code>, <code>sign_jungle_hanging</code>, <code>sign_mangrove_hanging</code>, <code>sign_oak_hanging</code>, <code>sign_pale_oak_hanging</code>
- <code>sign_poplar_hanging</code>, <code>sign_spruce</code>, <code>sign_spruce_hanging</code>, <code>sign_warped_hanging</code>, <code>silence_armor_trim_smithing_template</code>, <code>skull_banner_pattern</code>
- <code>skull_pottery_sherd</code>, <code>slimeball</code>, <code>snort_pottery_sherd</code>, <code>snout_armor_trim_smithing_template</code>, <code>snowball</code>, <code>soul_campfire</code>
- <code>spawn_egg</code>, <code>spawn_egg_agent</code>, <code>spawn_egg_allay</code>, <code>spawn_egg_armadillo</code>, <code>spawn_egg_axolotl</code>, <code>spawn_egg_bat</code>
- <code>spawn_egg_bee</code>, <code>spawn_egg_blaze</code>, <code>spawn_egg_bogged</code>, <code>spawn_egg_breeze</code>, <code>spawn_egg_camel</code>, <code>spawn_egg_camel_husk</code>
- <code>spawn_egg_cat</code>, <code>spawn_egg_cave_spider</code>, <code>spawn_egg_chicken</code>, <code>spawn_egg_cod</code>, <code>spawn_egg_copper_golem</code>, <code>spawn_egg_cow</code>
- <code>spawn_egg_creaking</code>, <code>spawn_egg_creeper</code>, <code>spawn_egg_dolphin</code>, <code>spawn_egg_donkey</code>, <code>spawn_egg_drowned</code>, <code>spawn_egg_elder_guardian</code>
- <code>spawn_egg_ender_dragon</code>, <code>spawn_egg_enderman</code>, <code>spawn_egg_endermite</code>, <code>spawn_egg_evoker</code>, <code>spawn_egg_fox</code>, <code>spawn_egg_frog</code>
- <code>spawn_egg_ghast</code>, <code>spawn_egg_glow_squid</code>, <code>spawn_egg_goat</code>, <code>spawn_egg_guardian</code>, <code>spawn_egg_happy_ghast</code>, <code>spawn_egg_hoglin</code>
- <code>spawn_egg_horse</code>, <code>spawn_egg_husk</code>, <code>spawn_egg_iron_golem</code>, <code>spawn_egg_llama</code>, <code>spawn_egg_magma_cube</code>, <code>spawn_egg_mooshroom</code>
- <code>spawn_egg_mule</code>, <code>spawn_egg_nautilus</code>, <code>spawn_egg_ocelot</code>, <code>spawn_egg_panda</code>, <code>spawn_egg_parched</code>, <code>spawn_egg_parrot</code>
- <code>spawn_egg_phantom</code>, <code>spawn_egg_pig</code>, <code>spawn_egg_piglin</code>, <code>spawn_egg_piglin_brute</code>, <code>spawn_egg_pillager</code>, <code>spawn_egg_polar_bear</code>
- <code>spawn_egg_pufferfish</code>, <code>spawn_egg_rabbit</code>, <code>spawn_egg_ravager</code>, <code>spawn_egg_salmon</code>, <code>spawn_egg_sheep</code>, <code>spawn_egg_shulker</code>
- <code>spawn_egg_silverfish</code>, <code>spawn_egg_skeleton</code>, <code>spawn_egg_skeleton_horse</code>, <code>spawn_egg_slime</code>, <code>spawn_egg_sniffer</code>, <code>spawn_egg_snow_golem</code>
- <code>spawn_egg_spider</code>, <code>spawn_egg_squid</code>, <code>spawn_egg_stray</code>, <code>spawn_egg_strider</code>, <code>spawn_egg_sulfur_cube</code>, <code>spawn_egg_tadpole</code>
- <code>spawn_egg_trader_llama</code>, <code>spawn_egg_tropicalfish</code>, <code>spawn_egg_turtle</code>, <code>spawn_egg_vex</code>, <code>spawn_egg_villager</code>, <code>spawn_egg_vindicator</code>
- <code>spawn_egg_wandering_trader</code>, <code>spawn_egg_warden</code>, <code>spawn_egg_witch</code>, <code>spawn_egg_wither</code>, <code>spawn_egg_wither_skeleton</code>, <code>spawn_egg_wolf</code>
- <code>spawn_egg_zoglin</code>, <code>spawn_egg_zombie</code>, <code>spawn_egg_zombie_horse</code>, <code>spawn_egg_zombie_nautilus</code>, <code>spawn_egg_zombie_villager</code>, <code>spawn_egg_zombified_piglin</code>
- <code>spider_eye</code>, <code>spider_eye_fermented</code>, <code>spire_armor_trim_smithing_template</code>, <code>spyglass</code>, <code>stone_spear</code>, <code>straw_bed</code>
- <code>sugar</code>, <code>suspicious_stew</code>, <code>sweet_berries</code>, <code>tide_armor_trim_smithing_template</code>, <code>tipped_arrow</code>, <code>torchflower_seeds</code>
- <code>totem</code>, <code>trial_key</code>, <code>trident</code>, <code>turtle_helmet</code>, <code>turtle_shell_piece</code>, <code>vex_armor_trim_smithing_template</code>
- <code>ward_armor_trim_smithing_template</code>, <code>warped_door</code>, <code>warped_fungus_on_a_stick</code>, <code>warped_sign_item</code>, <code>wayfinder_armor_trim_smithing_template</code>, <code>weathered_copper_door</code>
- <code>wild_armor_trim_smithing_template</code>, <code>wind_charge</code>, <code>wolf_armor</code>, <code>wood_spear</code>

</details>

<details>
<summary>エンティティ定義（165 件）</summary>

- <code>agent.entity.json</code>, <code>allay.entity.json</code>, <code>armadillo.entity.json</code>, <code>armor_stand.entity.json</code>, <code>armor_stand.v1.0.entity.json</code>, <code>arrow.entity.json</code>
- <code>axolotl.entity.json</code>, <code>bed.entity.json</code>, <code>bee.entity.json</code>, <code>blaze.entity.json</code>, <code>blaze.v1.0.entity.json</code>, <code>boat.entity.json</code>
- <code>bogged.entity.json</code>, <code>breeze.entity.json</code>, <code>breeze_wind_charge_projectile.entity.json</code>, <code>camel.entity.json</code>, <code>camel_husk.entity.json</code>, <code>cat.entity.json</code>
- <code>cave_spider.entity.json</code>, <code>cave_spider.v1.0.entity.json</code>, <code>chest_boat.entity.json</code>, <code>chest_minecart.entity.json</code>, <code>chest_minecart.v1.0.entity.json</code>, <code>chicken.v1.0.entity.json</code>
- <code>cod.entity.json</code>, <code>command_block_minecart.entity.json</code>, <code>command_block_minecart.v1.0.entity.json</code>, <code>copper_golem.entity.json</code>, <code>cow.v1.0.entity.json</code>, <code>creaking.entity.json</code>
- <code>creeper.v1.0.entity.json</code>, <code>cushion.entity.json</code>, <code>decorated_pot.entity.json</code>, <code>dolphin.entity.json</code>, <code>donkey_v1.entity.json</code>, <code>donkey_v2.entity.json</code>
- <code>donkey_v3.entity.json</code>, <code>dragon_fireball.entity.json</code>, <code>drowned.entity.json</code>, <code>drowned.v1.0.entity.json</code>, <code>egg.entity.json</code>, <code>elder_guardian.entity.json</code>
- <code>ender_crystal.entity.json</code>, <code>ender_dragon.entity.json</code>, <code>ender_eye.entity.json</code>, <code>ender_pearl.entity.json</code>, <code>enderman.entity.json</code>, <code>enderman.v1.0.entity.json</code>
- <code>endermite.entity.json</code>, <code>evocation_fang.entity.json</code>, <code>evocation_illager.entity.json</code>, <code>evocation_illager.v1.0.entity.json</code>, <code>experience_bottle.entity.json</code>, <code>experience_orb.entity.json</code>
- <code>fireball.entity.json</code>, <code>fireworks_rocket.entity.json</code>, <code>fishing_hook.entity.json</code>, <code>fox.entity.json</code>, <code>frog.entity.json</code>, <code>ghast.entity.json</code>
- <code>glow_squid.entity.json</code>, <code>goat.entity.json</code>, <code>guardian.entity.json</code>, <code>happy_ghast.entity.json</code>, <code>hoglin.entity.json</code>, <code>hopper_minecart.entity.json</code>
- <code>hopper_minecart.v1.0.entity.json</code>, <code>horse_v1.entity.json</code>, <code>horse_v2.entity.json</code>, <code>horse_v3.entity.json</code>, <code>husk.entity.json</code>, <code>husk.v1.0.entity.json</code>
- <code>iron_golem.entity.json</code>, <code>leash_knot.entity.json</code>, <code>lingering_potion.entity.json</code>, <code>llama.entity.json</code>, <code>llama.v1.0.entity.json</code>, <code>llama_spit.entity.json</code>
- <code>magma_cube.entity.json</code>, <code>minecart.entity.json</code>, <code>minecart.v1.0.entity.json</code>, <code>mooshroom.entity.json</code>, <code>mooshroom.v1.0.entity.json</code>, <code>mule_v1.entity.json</code>
- <code>mule_v2.entity.json</code>, <code>mule_v3.entity.json</code>, <code>nautilus.entity.json</code>, <code>npc.entity.json</code>, <code>ocelot.entity.json</code>, <code>ocelot.v1.0.entity.json</code>
- <code>panda.entity.json</code>, <code>parched.entity.json</code>, <code>parrot.entity.json</code>, <code>phantom.entity.json</code>, <code>pig.v1.0.entity.json</code>, <code>piglin.entity.json</code>
- <code>piglin_brute.entity.json</code>, <code>pillager.entity.json</code>, <code>polar_bear.entity.json</code>, <code>pufferfish.entity.json</code>, <code>pufferfish.v1.0.entity.json</code>, <code>rabbit.entity.json</code>
- <code>rabbit.v1.0.entity.json</code>, <code>ravager.entity.json</code>, <code>salmon.entity.json</code>, <code>sheep.v1.0.entity.json</code>, <code>shulker.entity.json</code>, <code>shulker.v1.0.entity.json</code>
- <code>shulker_bullet.entity.json</code>, <code>silverfish.entity.json</code>, <code>skeleton.v1.0.entity.json</code>, <code>skeleton_horse_v1.entity.json</code>, <code>skeleton_horse_v2.entity.json</code>, <code>skeleton_horse_v3.entity.json</code>
- <code>skull.entity.json</code>, <code>slime.entity.json</code>, <code>small_fireball.entity.json</code>, <code>sniffer.entity.json</code>, <code>snow_golem.entity.json</code>, <code>snow_golem.v1.0.entity.json</code>
- <code>snowball.entity.json</code>, <code>spider.v1.0.entity.json</code>, <code>splash_potion.entity.json</code>, <code>stray.entity.json</code>, <code>stray.v1.0.entity.json</code>, <code>strider.entity.json</code>
- <code>sulfur_cube.entity.json</code>, <code>tadpole.entity.json</code>, <code>thrown_trident.entity.json</code>, <code>tnt_minecart.entity.json</code>, <code>tnt_minecart.v1.0.entity.json</code>, <code>trader_llama.entity.json</code>
- <code>trial_spawner.entity.json</code>, <code>tripod_camera.entity.json</code>, <code>tropicalfish.entity.json</code>, <code>turtle.entity.json</code>, <code>vex.entity.json</code>, <code>vex.v1.0.entity.json</code>
- <code>villager.entity.json</code>, <code>villager.v1.0.entity.json</code>, <code>vindicator.entity.json</code>, <code>vindicator.v1.0.entity.json</code>, <code>wandering_trader.entity.json</code>, <code>warden.entity.json</code>
- <code>wind_charge_projectile.entity.json</code>, <code>witch.entity.json</code>, <code>witch.v1.0.entity.json</code>, <code>wither.entity.json</code>, <code>wither.v1.0.entity.json</code>, <code>wither_skeleton.entity.json</code>
- <code>wither_skeleton.v1.0.entity.json</code>, <code>wither_skull.entity.json</code>, <code>wither_skull_dangerous.entity.json</code>, <code>wolf.entity.json</code>, <code>zoglin.entity.json</code>, <code>zombie.v1.0.entity.json</code>
- <code>zombie_horse_v1.entity.json</code>, <code>zombie_horse_v2.entity.json</code>, <code>zombie_horse_v3.entity.json</code>, <code>zombie_nautilus.entity.json</code>, <code>zombie_pigman.entity.json</code>, <code>zombie_pigman.v1.0.entity.json</code>
- <code>zombie_villager.entity.json</code>, <code>zombie_villager.v1.0.entity.json</code>, <code>zombie_villager_v2.entity.json</code>

</details>

<details>
<summary>パーティクル定義（182 件）</summary>

- <code>arrowspell.json</code>, <code>balloon_gas.json</code>, <code>basic_bubble_manual.json</code>, <code>basic_crit.json</code>, <code>basic_portal.json</code>, <code>biome_tinted_leaves_particle.json</code>
- <code>bleach.json</code>, <code>block_destruct.json</code>, <code>block_slide.json</code>, <code>blue_flame.json</code>, <code>breaking_item_icon.json</code>, <code>breaking_item_terrain.json</code>
- <code>breeze_ground_particle.json</code>, <code>breeze_wind_explosion.json</code>, <code>bubble_column_bubble.json</code>, <code>bubble_column_down.json</code>, <code>bubble_column_up.json</code>, <code>camera_shoot_explosion.json</code>
- <code>campfire_smoke.json</code>, <code>campfire_smoke_tall.json</code>, <code>candle_flame.json</code>, <code>cauldron_bubble.json</code>, <code>cauldron_splash.json</code>, <code>cauldronspell.json</code>
- <code>cherry_leaves_particle.json</code>, <code>colored_flame.json</code>, <code>conduit.json</code>, <code>conduit_absorb.json</code>, <code>conduit_attack.json</code>, <code>creaking_crumble_body.json</code>
- <code>creaking_crumble_head.json</code>, <code>creaking_heart_trail.json</code>, <code>crop_growth.json</code>, <code>crop_growth_area.json</code>, <code>dolphin_move_particle.json</code>, <code>dragon_breath_fire.json</code>
- <code>dragon_breath_lingering.json</code>, <code>dragon_breath_trail.json</code>, <code>dragon_death_explosion.json</code>, <code>dragon_destroy_block.json</code>, <code>dragon_dying_explosion.json</code>, <code>dripstone_lava_drip.json</code>
- <code>dripstone_water_drip.json</code>, <code>dust_plume.json</code>, <code>electric_spark.json</code>, <code>enchanting_table_particle.json</code>, <code>end_chest.json</code>, <code>endrod.json</code>
- <code>evaporation_elephant_toothpaste.json</code>, <code>evocation_fang.json</code>, <code>evoker_spell.json</code>, <code>explosion_cauldron.json</code>, <code>explosion_egg_destroy.json</code>, <code>explosion_eyeofender_death.json</code>
- <code>explosion_labtable_fire.json</code>, <code>explosion_level.json</code>, <code>explosion_manual.json</code>, <code>eye_of_ender_bubble.json</code>, <code>eyeblossom_close.json</code>, <code>eyeblossom_open.json</code>
- <code>falling_border_dust.json</code>, <code>falling_dust.json</code>, <code>falling_dust_concrete_powder.json</code>, <code>falling_dust_dragon_egg.json</code>, <code>falling_dust_gravel.json</code>, <code>falling_dust_red_sand.json</code>
- <code>falling_dust_sand.json</code>, <code>falling_dust_scaffolding.json</code>, <code>falling_dust_top_snow.json</code>, <code>firefly_particle.json</code>, <code>fish_hook.json</code>, <code>fish_pos.json</code>
- <code>geyser_base.particle.json</code>, <code>geyser_plume.particle.json</code>, <code>geyser_poof.particle.json</code>, <code>glow.json</code>, <code>green_flame.json</code>, <code>guardian_attack.json</code>
- <code>guardian_water_move.json</code>, <code>honey_drip.json</code>, <code>huge_explosion_lab_misc.json</code>, <code>huge_explosion_level.json</code>, <code>ice_evaporation.json</code>, <code>infested_ambient.json</code>
- <code>infested_emitter.json</code>, <code>ink.json</code>, <code>knockback_roar.json</code>, <code>lab_table_heatblock_dust.json</code>, <code>lab_table_misc_mystical.json</code>, <code>lava_drip.json</code>
- <code>llama_spit.json</code>, <code>magic_critical_hit.json</code>, <code>magnesium_salts.json</code>, <code>mob_block_spawn.json</code>, <code>mob_portal.json</code>, <code>mobflame.json</code>
- <code>mobflame_single.json</code>, <code>mobspell.json</code>, <code>mobspell_ambient.json</code>, <code>mobspell_lingering.json</code>, <code>mycelium_dust.json</code>, <code>nautilus_bubbles.json</code>
- <code>nectar_drip.json</code>, <code>note.json</code>, <code>noxious_gas_particle.json</code>, <code>obsidian_glow_dust.json</code>, <code>obsidian_tear.json</code>, <code>ominous_spawning_particle.json</code>
- <code>oozing_ambient.json</code>, <code>oozing_emitter.json</code>, <code>orange_poplar_leaves_particle.json</code>, <code>pale_oak_leaves_particle.json</code>, <code>pause_mob_growth.json</code>, <code>phantom_trail.json</code>
- <code>portal_directional.json</code>, <code>portal_east_west.json</code>, <code>portal_north_south.json</code>, <code>portal_reverse.json</code>, <code>raid_omen_ambient.json</code>, <code>raid_omen_emitter.json</code>
- <code>red_poplar_leaves_particle.json</code>, <code>redstone_ore_dust.json</code>, <code>redstone_repeater_dust.json</code>, <code>redstone_torch_dust.json</code>, <code>redstone_wire_dust.json</code>, <code>reset_mob_growth.json</code>
- <code>rising_border_dust.json</code>, <code>sculk_charge.json</code>, <code>sculk_charge_pop.json</code>, <code>sculk_sensor_redstone_particle.json</code>, <code>sculk_soul.json</code>, <code>shriek.json</code>
- <code>shulker_bullet.json</code>, <code>silverfish_grief.json</code>, <code>small_flame.json</code>, <code>small_soul_fire_flame.json</code>, <code>smash_ground_particle.json</code>, <code>smash_ground_particle_center.json</code>
- <code>sneeze.json</code>, <code>snowflake.json</code>, <code>sonic_explosion.json</code>, <code>soul.json</code>, <code>sparkler.json</code>, <code>splashpotionspell.json</code>
- <code>sponge_absorb_bubble.json</code>, <code>spore_blossom_ambient_block_actor.json</code>, <code>spore_blossom_shower.json</code>, <code>squid_flee.json</code>, <code>squid_ink_bubble.json</code>, <code>squid_move.json</code>
- <code>stunned.json</code>, <code>sulfur_bubble_particle.json</code>, <code>sulfur_cube_particle.json</code>, <code>totem.json</code>, <code>totem_manual.json</code>, <code>trial_omen_ambient.json</code>
- <code>trial_omen_emitter.json</code>, <code>trial_omen_single.json</code>, <code>trial_spawner_detection.particle.json</code>, <code>trial_spawner_detection_ominous.particle.json</code>, <code>underwater_torch_bubble.json</code>, <code>vault_connection.json</code>
- <code>vibration_signal.json</code>, <code>villager_angry.json</code>, <code>villager_happy.json</code>, <code>warden_dig.particle.json</code>, <code>water_drip.json</code>, <code>water_evaporation_actor.json</code>
- <code>water_evaporation_bucket.json</code>, <code>water_evaporation_manual.json</code>, <code>water_splash_manual.json</code>, <code>water_wake.json</code>, <code>wax.json</code>, <code>weaving_ambient.json</code>
- <code>weaving_emitter.json</code>, <code>white_smoke.json</code>, <code>wind_charged_ambient.json</code>, <code>wind_charged_emitter.json</code>, <code>wind_explosion.json</code>, <code>witchspell.json</code>
- <code>wither_boss_invulnerable.json</code>, <code>yellow_poplar_leaves_particle.json</code>

</details>

<details>
<summary>その他（7 件）</summary>

- <code>CONTRIBUTING.md</code>, <code>LICENSE.md</code>, <code>README.md</code>, <code>resource_pack/entity/elder_guardian.entity.v1.0.json</code>, <code>resource_pack/entity/guardian.entity.v1.0.json</code>, <code>resource_pack/entity/vex.v1.0.json</code>
- <code>resource_pack/water/water.json</code>

</details>

## 一部使用の名前

<details>
<summary>ブロックの画像キー（50 件）</summary>

- <code>anvil_top_damaged_x (2/4)</code>, <code>cave_vines_body (1/2)</code>, <code>cave_vines_head (1/2)</code>, <code>cobblestone_wall (10/14)</code>, <code>coral (5/10)</code>, <code>coral_block (5/10)</code>
- <code>door_lower (6/7)</code>, <code>door_upper (6/7)</code>, <code>double_plant_bottom (4/6)</code>, <code>double_plant_carried (2/6)</code>, <code>double_plant_top (4/6)</code>, <code>furnace (3/4)</code>
- <code>furnace_front (1/2)</code>, <code>mangrove_propagule (1/2)</code>, <code>melon_stem (1/2)</code>, <code>mushroom_block (3/4)</code>, <code>mushroom_brown_bottom (2/3)</code>, <code>mushroom_brown_east (2/3)</code>
- <code>mushroom_brown_north (2/3)</code>, <code>mushroom_brown_south (2/3)</code>, <code>mushroom_brown_top (2/3)</code>, <code>mushroom_brown_west (2/3)</code>, <code>mushroom_red_bottom (2/3)</code>, <code>mushroom_red_east (2/3)</code>
- <code>mushroom_red_north (2/3)</code>, <code>mushroom_red_south (2/3)</code>, <code>mushroom_red_top (2/3)</code>, <code>mushroom_red_west (2/3)</code>, <code>mushroom_stem_bottom (1/2)</code>, <code>mushroom_stem_top (1/2)</code>
- <code>mycelium_side (1/2)</code>, <code>pumpkin_face (1/3)</code>, <code>pumpkin_stem (1/2)</code>, <code>redsandstone_side (2/4)</code>, <code>sandstone_side (2/4)</code>, <code>stone_slab (1/2)</code>
- <code>stone_slab_bottom (6/8)</code>, <code>stone_slab_bottom_2 (3/8)</code>, <code>stone_slab_bottom_3 (7/8)</code>, <code>stone_slab_bottom_4 (4/5)</code>, <code>stone_slab_side (5/8)</code>, <code>stone_slab_side_2 (3/8)</code>
- <code>stone_slab_side_3 (7/8)</code>, <code>stone_slab_side_4 (2/5)</code>, <code>stone_slab_top (6/8)</code>, <code>stone_slab_top_2 (3/8)</code>, <code>stone_slab_top_3 (7/8)</code>, <code>stone_slab_top_4 (4/5)</code>
- <code>wheat (4/8)</code>, <code>wood (6/12)</code>

</details>

<details>
<summary>アイテムの画像キー（12 件）</summary>

- <code>axe (6/7)</code>, <code>boots (5/7)</code>, <code>bucket (3/12)</code>, <code>chestplate (5/7)</code>, <code>dye_powder (18/21)</code>, <code>helmet (5/7)</code>
- <code>hoe (6/7)</code>, <code>leggings (5/7)</code>, <code>map_filled (1/18)</code>, <code>pickaxe (6/7)</code>, <code>shovel (6/7)</code>, <code>sword (6/7)</code>

</details>

## 使用中の名前

<details>
<summary>ブロックの画像キー（496 件）</summary>

- <code>acacia_leaves</code>, <code>acacia_log_side</code>, <code>acacia_log_top</code>, <code>acacia_planks</code>, <code>acacia_sapling</code>, <code>acacia_sign</code>
- <code>acacia_wood</code>, <code>allium</code>, <code>andesite</code>, <code>andesite_slab</code>, <code>andesite_wall</code>, <code>anvil_base</code>
- <code>azure_bluet</code>, <code>bamboo_leaf</code>, <code>bamboo_stem</code>, <code>barrel_bottom</code>, <code>barrel_side</code>, <code>barrel_top</code>
- <code>beacon_base</code>, <code>beacon_shell</code>, <code>bed_bottom</code>, <code>bedrock</code>, <code>beetroot</code>, <code>bell_bottom</code>
- <code>bell_carried</code>, <code>bell_side</code>, <code>bell_stone</code>, <code>bell_top</code>, <code>big_oak_leaves</code>, <code>birch_leaves</code>
- <code>birch_log_side</code>, <code>birch_log_top</code>, <code>birch_planks</code>, <code>birch_sapling</code>, <code>birch_sign</code>, <code>birch_wood</code>
- <code>black_concrete</code>, <code>black_concrete_powder</code>, <code>black_stained_glass</code>, <code>black_terracotta</code>, <code>black_wool_double_slab</code>, <code>black_wool_slab</code>
- <code>black_wool_stairs</code>, <code>blast_furnace</code>, <code>blast_furnace_front</code>, <code>blast_furnace_front_off</code>, <code>blast_furnace_front_on</code>, <code>blast_furnace_side</code>
- <code>blast_furnace_top</code>, <code>blue_concrete</code>, <code>blue_concrete_powder</code>, <code>blue_ice</code>, <code>blue_orchid</code>, <code>blue_stained_glass</code>
- <code>blue_terracotta</code>, <code>blue_wool_double_slab</code>, <code>blue_wool_slab</code>, <code>blue_wool_stairs</code>, <code>bookshelf</code>, <code>bookshelf_top</code>
- <code>brain_coral</code>, <code>brain_coral_block</code>, <code>brewing_stand</code>, <code>brewing_stand_base</code>, <code>brick</code>, <code>brick_slab</code>
- <code>brick_wall</code>, <code>brown_concrete</code>, <code>brown_concrete_powder</code>, <code>brown_stained_glass</code>, <code>brown_terracotta</code>, <code>brown_wool_double_slab</code>
- <code>brown_wool_slab</code>, <code>brown_wool_stairs</code>, <code>bubble_coral</code>, <code>bubble_coral_block</code>, <code>calcite</code>, <code>carrots</code>
- <code>cartography_table_bottom</code>, <code>cartography_table_side1</code>, <code>cartography_table_side2</code>, <code>cartography_table_side3</code>, <code>cartography_table_top</code>, <code>cauldron_bottom</code>
- <code>cauldron_inner</code>, <code>cauldron_side</code>, <code>cauldron_top</code>, <code>cauldron_water</code>, <code>cherry_door_bottom</code>, <code>cherry_door_top</code>
- <code>cherry_leaves</code>, <code>cherry_log_side</code>, <code>cherry_log_top</code>, <code>cherry_planks</code>, <code>cherry_sapling</code>, <code>chest_inventory</code>
- <code>chest_inventory_front</code>, <code>chest_inventory_side</code>, <code>chest_inventory_top</code>, <code>chiseled_stone_bricks</code>, <code>clay</code>, <code>coal_block</code>
- <code>coal_ore</code>, <code>coarse_dirt</code>, <code>cobbled_deepslate</code>, <code>cobblestone</code>, <code>cobblestone_mossy</code>, <code>cobblestone_slab</code>
- <code>comparator_stone_slab</code>, <code>composter_bottom</code>, <code>composter_side</code>, <code>composter_top</code>, <code>concrete</code>, <code>concretePowder</code>
- <code>copper_block</code>, <code>copper_ore</code>, <code>cornflower</code>, <code>cracked_stone_bricks</code>, <code>crafting_table_bottom</code>, <code>crafting_table_side</code>
- <code>crafting_table_top</code>, <code>cut_red_sandstone_slab_top</code>, <code>cut_sandstone_slab_top</code>, <code>cyan_concrete</code>, <code>cyan_concrete_powder</code>, <code>cyan_stained_glass</code>
- <code>cyan_terracotta</code>, <code>cyan_wool_double_slab</code>, <code>cyan_wool_slab</code>, <code>cyan_wool_stairs</code>, <code>dandelion</code>, <code>dark_oak_log_side</code>
- <code>dark_oak_log_top</code>, <code>dark_oak_planks</code>, <code>dark_oak_sapling</code>, <code>dark_oak_wood</code>, <code>darkoak_sign</code>, <code>deadbush</code>
- <code>deepslate</code>, <code>deepslate_coal_ore</code>, <code>deepslate_copper_ore</code>, <code>deepslate_diamond_ore</code>, <code>deepslate_emerald_ore</code>, <code>deepslate_gold_ore</code>
- <code>deepslate_iron_ore</code>, <code>deepslate_top</code>, <code>destroy</code>, <code>diamond_block</code>, <code>diamond_ore</code>, <code>diorite</code>
- <code>diorite_slab</code>, <code>diorite_wall</code>, <code>dirt</code>, <code>dirt_podzol_bottom</code>, <code>dirt_podzol_side</code>, <code>dirt_podzol_top</code>
- <code>dispenser_side</code>, <code>dispenser_top</code>, <code>dripstone_block</code>, <code>dropper_side</code>, <code>dropper_top</code>, <code>emerald_ore</code>
- <code>farmland</code>, <code>farmland_side</code>, <code>fern</code>, <code>fire_0</code>, <code>fire_coral</code>, <code>fire_coral_block</code>
- <code>flattened_anvil_base</code>, <code>flattened_anvil_top</code>, <code>flattened_cobblestone_wall</code>, <code>flattened_dirt</code>, <code>flattened_redsandstone</code>, <code>flattened_redsandstone_bottom</code>
- <code>flattened_redsandstone_top</code>, <code>flattened_sand</code>, <code>flattened_sandstone</code>, <code>flattened_sandstone_bottom</code>, <code>flattened_sandstone_top</code>, <code>flattened_stone</code>
- <code>fletching_table_side1</code>, <code>fletching_table_side2</code>, <code>fletching_table_top</code>, <code>flowing_water_grey</code>, <code>furnace_front_off</code>, <code>furnace_side</code>
- <code>furnace_top</code>, <code>glass</code>, <code>gold_block</code>, <code>gold_ore</code>, <code>granite</code>, <code>granite_slab</code>
- <code>granite_wall</code>, <code>grass_bottom</code>, <code>grass_carried</code>, <code>grass_carried_bottom</code>, <code>grass_path_side</code>, <code>grass_path_top</code>
- <code>grass_side</code>, <code>grass_top</code>, <code>gravel</code>, <code>gray_concrete</code>, <code>gray_concrete_powder</code>, <code>gray_stained_glass</code>
- <code>gray_terracotta</code>, <code>gray_wool_double_slab</code>, <code>gray_wool_slab</code>, <code>gray_wool_stairs</code>, <code>green_concrete</code>, <code>green_concrete_powder</code>
- <code>green_stained_glass</code>, <code>green_terracotta</code>, <code>green_wool_double_slab</code>, <code>green_wool_slab</code>, <code>green_wool_stairs</code>, <code>grindstone_leg</code>
- <code>grindstone_pivot</code>, <code>grindstone_round</code>, <code>grindstone_side</code>, <code>hardened_clay</code>, <code>horn_coral</code>, <code>horn_coral_block</code>
- <code>ice</code>, <code>ice_packed</code>, <code>infested_chiseled_stone_bricks</code>, <code>infested_cobblestone</code>, <code>infested_cracked_stone_bricks</code>, <code>infested_mossy_stone_bricks</code>
- <code>infested_stone</code>, <code>infested_stone_bricks</code>, <code>iron_block</code>, <code>iron_ore</code>, <code>jungle_leaves</code>, <code>jungle_log_side</code>
- <code>jungle_log_top</code>, <code>jungle_planks</code>, <code>jungle_sapling</code>, <code>jungle_sign</code>, <code>jungle_wood</code>, <code>kelp_a</code>
- <code>kelp_top</code>, <code>ladder</code>, <code>lantern</code>, <code>lantern_carried</code>, <code>large_fern_bottom</code>, <code>large_fern_top</code>
- <code>leaves</code>, <code>leaves2</code>, <code>lectern_base</code>, <code>lectern_bottom</code>, <code>lectern_front</code>, <code>lectern_sides</code>
- <code>lectern_top</code>, <code>lever_particle</code>, <code>light_blue_concrete</code>, <code>light_blue_concrete_powder</code>, <code>light_blue_stained_glass</code>, <code>light_blue_terracotta</code>
- <code>light_blue_wool_double_slab</code>, <code>light_blue_wool_slab</code>, <code>light_blue_wool_stairs</code>, <code>light_gray_concrete</code>, <code>light_gray_concrete_powder</code>, <code>light_gray_stained_glass</code>
- <code>light_gray_terracotta</code>, <code>light_gray_wool_double_slab</code>, <code>light_gray_wool_slab</code>, <code>light_gray_wool_stairs</code>, <code>lilac_additional</code>, <code>lily_of_the_valley</code>
- <code>lime_concrete</code>, <code>lime_concrete_powder</code>, <code>lime_stained_glass</code>, <code>lime_terracotta</code>, <code>lime_wool_double_slab</code>, <code>lime_wool_slab</code>
- <code>lime_wool_stairs</code>, <code>log2</code>, <code>log_side</code>, <code>log_side2</code>, <code>log_top</code>, <code>log_top2</code>
- <code>loom_bottom</code>, <code>loom_front</code>, <code>loom_side</code>, <code>loom_top</code>, <code>magenta_concrete</code>, <code>magenta_concrete_powder</code>
- <code>magenta_stained_glass</code>, <code>magenta_terracotta</code>, <code>magenta_wool_double_slab</code>, <code>magenta_wool_slab</code>, <code>magenta_wool_stairs</code>, <code>mangrove_door_bottom</code>
- <code>mangrove_door_top</code>, <code>mangrove_leaves</code>, <code>mangrove_log_side</code>, <code>mangrove_log_top</code>, <code>mangrove_planks</code>, <code>mangrove_sign</code>
- <code>melon_side</code>, <code>melon_top</code>, <code>monster_egg</code>, <code>moss_block</code>, <code>mossy_cobblestone_slab</code>, <code>mossy_cobblestone_wall</code>
- <code>mossy_stone_brick</code>, <code>mossy_stone_brick_slab</code>, <code>mossy_stone_brick_wall</code>, <code>mossy_stone_bricks</code>, <code>mud</code>, <code>mushroom_brown</code>
- <code>mushroom_red</code>, <code>mushroom_stem_east</code>, <code>mushroom_stem_north</code>, <code>mushroom_stem_south</code>, <code>mushroom_stem_west</code>, <code>mycelium_bottom</code>
- <code>mycelium_top</code>, <code>normal_stone_slab</code>, <code>oak_leaves</code>, <code>oak_log_side</code>, <code>oak_log_top</code>, <code>oak_planks</code>
- <code>oak_sapling</code>, <code>oak_wood</code>, <code>obsidian</code>, <code>orange_concrete</code>, <code>orange_concrete_powder</code>, <code>orange_stained_glass</code>
- <code>orange_terracotta</code>, <code>orange_tulip</code>, <code>orange_wool_double_slab</code>, <code>orange_wool_slab</code>, <code>orange_wool_stairs</code>, <code>oxeye_daisy</code>
- <code>pale_oak_leaves</code>, <code>pale_oak_log_side</code>, <code>pale_oak_log_top</code>, <code>pale_oak_planks</code>, <code>pale_oak_sapling</code>, <code>pink_concrete</code>
- <code>pink_concrete_powder</code>, <code>pink_stained_glass</code>, <code>pink_terracotta</code>, <code>pink_tulip</code>, <code>pink_wool_double_slab</code>, <code>pink_wool_slab</code>
- <code>pink_wool_stairs</code>, <code>planks</code>, <code>pointed_dripstone_tip</code>, <code>polished_andesite</code>, <code>polished_andesite_slab</code>, <code>polished_diorite</code>
- <code>polished_diorite_slab</code>, <code>polished_granite</code>, <code>polished_granite_slab</code>, <code>poppy</code>, <code>potatoes</code>, <code>pumpkin_side</code>
- <code>pumpkin_top</code>, <code>purple_concrete</code>, <code>purple_concrete_powder</code>, <code>purple_stained_glass</code>, <code>purple_terracotta</code>, <code>purple_wool_double_slab</code>
- <code>purple_wool_slab</code>, <code>purple_wool_stairs</code>, <code>red_concrete</code>, <code>red_concrete_powder</code>, <code>red_flower</code>, <code>red_sand</code>
- <code>red_sandstone_slab_bottom</code>, <code>red_sandstone_slab_side</code>, <code>red_sandstone_slab_top</code>, <code>red_sandstone_wall</code>, <code>red_stained_glass</code>, <code>red_terracotta</code>
- <code>red_tulip</code>, <code>red_wool_double_slab</code>, <code>red_wool_slab</code>, <code>red_wool_stairs</code>, <code>redsandstone</code>, <code>redsandstone_bottom</code>
- <code>redsandstone_top</code>, <code>redstone_lamp_on</code>, <code>repeater_floor</code>, <code>rose_bush_bottom</code>, <code>rose_bush_carried</code>, <code>rose_bush_top</code>
- <code>sand</code>, <code>sandstone_bottom</code>, <code>sandstone_slab_bottom</code>, <code>sandstone_slab_side</code>, <code>sandstone_slab_top</code>, <code>sandstone_top</code>
- <code>sandstone_wall</code>, <code>sapling</code>, <code>sculk</code>, <code>seagrass_short</code>, <code>short_dry_grass</code>, <code>short_grass</code>
- <code>sign</code>, <code>smithing_table_bottom</code>, <code>smithing_table_front</code>, <code>smithing_table_side</code>, <code>smithing_table_top</code>, <code>smoker</code>
- <code>smoker_bottom</code>, <code>smoker_front_off</code>, <code>smoker_front_on</code>, <code>smoker_side</code>, <code>smoker_top</code>, <code>smooth_red_sandstone</code>
- <code>smooth_red_sandstone_slab</code>, <code>smooth_sandstone</code>, <code>smooth_sandstone_slab</code>, <code>smooth_stone</code>, <code>smooth_stone_slab_bottom</code>, <code>smooth_stone_slab_top</code>
- <code>snow</code>, <code>spruce_leaves</code>, <code>spruce_log_side</code>, <code>spruce_log_top</code>, <code>spruce_planks</code>, <code>spruce_sapling</code>
- <code>spruce_sign</code>, <code>spruce_wood</code>, <code>stained_clay</code>, <code>stained_glass</code>, <code>still_lava</code>, <code>still_water_grey</code>
- <code>stone</code>, <code>stone_brick_slab</code>, <code>stone_brick_wall</code>, <code>stone_bricks</code>, <code>stonebrick</code>, <code>stonecutter2_bottom</code>
- <code>stonecutter2_saw</code>, <code>stonecutter2_side</code>, <code>stonecutter2_top</code>, <code>sunflower_additional</code>, <code>sunflower_bottom</code>, <code>sunflower_carried</code>
- <code>sunflower_top</code>, <code>tall_grass_bottom</code>, <code>tall_grass_top</code>, <code>tallgrass</code>, <code>torch_on</code>, <code>trip_wire_base</code>
- <code>tube_coral</code>, <code>tube_coral_block</code>, <code>tuff</code>, <code>vine</code>, <code>vine_carried</code>, <code>waterlily</code>
- <code>waterlily_carried</code>, <code>white_concrete</code>, <code>white_concrete_powder</code>, <code>white_stained_glass</code>, <code>white_terracotta</code>, <code>white_tulip</code>
- <code>white_wool_double_slab</code>, <code>white_wool_slab</code>, <code>white_wool_stairs</code>, <code>wood_acacia</code>, <code>wood_big_oak</code>, <code>wood_birch</code>
- <code>wood_jungle</code>, <code>wood_oak</code>, <code>wood_spruce</code>, <code>wool</code>, <code>wool_colored_black</code>, <code>wool_colored_blue</code>
- <code>wool_colored_brown</code>, <code>wool_colored_cyan</code>, <code>wool_colored_gray</code>, <code>wool_colored_green</code>, <code>wool_colored_light_blue</code>, <code>wool_colored_lime</code>
- <code>wool_colored_magenta</code>, <code>wool_colored_orange</code>, <code>wool_colored_pink</code>, <code>wool_colored_purple</code>, <code>wool_colored_red</code>, <code>wool_colored_silver</code>
- <code>wool_colored_white</code>, <code>wool_colored_yellow</code>, <code>yellow_concrete</code>, <code>yellow_concrete_powder</code>, <code>yellow_flower</code>, <code>yellow_stained_glass</code>
- <code>yellow_terracotta</code>, <code>yellow_wool_double_slab</code>, <code>yellow_wool_slab</code>, <code>yellow_wool_stairs</code>

</details>

<details>
<summary>アイテムの画像キー（50 件）</summary>

- <code>acacia_door</code>, <code>apple</code>, <code>arrow</code>, <code>beef_cooked</code>, <code>beef_raw</code>, <code>beetroot</code>
- <code>birch_door</code>, <code>bone</code>, <code>bow_standby</code>, <code>bread</code>, <code>brewing_stand</code>, <code>carrot</code>
- <code>cauldron</code>, <code>cherry_door</code>, <code>chicken_cooked</code>, <code>chicken_raw</code>, <code>coal</code>, <code>copper_ingot</code>
- <code>dark_oak_door</code>, <code>diamond</code>, <code>egg</code>, <code>emerald</code>, <code>feather</code>, <code>gold_ingot</code>
- <code>gunpowder</code>, <code>honey_bottle</code>, <code>iron_ingot</code>, <code>jungle_door</code>, <code>leather</code>, <code>mangrove_door</code>
- <code>map_empty</code>, <code>melon</code>, <code>mutton_cooked</code>, <code>mutton_raw</code>, <code>porkchop_cooked</code>, <code>porkchop_raw</code>
- <code>potato</code>, <code>potato_baked</code>, <code>pumpkin_pie</code>, <code>rotten_flesh</code>, <code>seeds_beetroot</code>, <code>seeds_melon</code>
- <code>seeds_pumpkin</code>, <code>seeds_wheat</code>, <code>shears</code>, <code>spruce_door</code>, <code>stick</code>, <code>string</code>
- <code>wheat</code>, <code>wooden_door</code>

</details>

<details>
<summary>エンティティ定義（12 件）</summary>

- <code>bat.entity.json</code>, <code>chicken.entity.json</code>, <code>cow.entity.json</code>, <code>creeper.entity.json</code>, <code>pig.entity.json</code>, <code>player.entity.json</code>
- <code>sheep.entity.json</code>, <code>skeleton.entity.json</code>, <code>spider.entity.json</code>, <code>squid.entity.json</code>, <code>villager_v2.entity.json</code>, <code>zombie.entity.json</code>

</details>

<details>
<summary>パーティクル定義（10 件）</summary>

- <code>basic_bubble.json</code>, <code>basic_flame.json</code>, <code>basic_smoke.json</code>, <code>critical_hit.json</code>, <code>explosion_death.json</code>, <code>heart.json</code>
- <code>large_explosion_level.json</code>, <code>lava_particle.json</code>, <code>rain_splash.json</code>, <code>water_splash.json</code>

</details>
