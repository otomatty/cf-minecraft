use world::blocks::*;
use world::recipes::Ingredient::{Empty, Group, Item};

// Captured from the handwritten registry before introducing code generation.
#[test]
fn registry_matches_pre_generation_snapshot() {
    // Preserve the historical snapshot except for intentional render changes.
    let expected = include_str!("registry-v1.txt").replacen(
        "12: oak_leaves Cube Cutout false true false 1 0",
        "12: oak_leaves Cube Cutout false true true 1 0",
        1,
    ).replacen(
        "2: grass_block Cube Opaque true true false 15 0 [3, 1, 2, 2, 2, 2] [false, true, false, false, false, false]",
        "2: grass_block Cube Opaque true true false 15 0 [3, 1, 2, 2, 2, 2] [false, true, true, true, true, true]",
        1,
    ).replacen(
        "13: water Cube Translucent false false true 1 0 [14, 14, 14, 14, 14, 14]",
        "13: water Cube Translucent false false true 1 0 [14, 14, 35, 35, 35, 35]",
        1,
    );
    assert_eq!(snapshot(), expected);
    assert_eq!(
        [
            AIR,
            STONE,
            GRASS_BLOCK,
            DIRT,
            COBBLESTONE,
            OAK_PLANKS,
            BEDROCK,
            SAND,
            OAK_LOG,
            BRICKS,
            LAMP_BLOCK,
            GLASS,
            OAK_LEAVES,
            WATER,
            OAK_SLAB,
            COBBLESTONE_SLAB,
            RED_FLOWER,
            YELLOW_FLOWER,
            SHORT_GRASS,
            OAK_STAIRS,
            COBBLESTONE_STAIRS,
            OAK_FENCE,
            PLACED_OAK_LEAVES,
            FARMLAND,
            WHEAT,
            FLOWING_WATER,
            FALLING_WATER,
            LAVA,
            FLOWING_LAVA,
            FALLING_LAVA,
            OBSIDIAN,
            WHITE_WOOL,
            TORCH,
            WALL_TORCH,
            GRAY_WOOL,
            BROWN_WOOL,
            BLACK_WOOL,
            CHEST,
            BED,
            DIAMOND_ORE,
            CARROTS,
            POTATOES,
            BEETROOTS,
            MELON_VINE,
            PUMPKIN_VINE,
            MELON,
            PUMPKIN,
            SPRUCE_LOG,
            SPRUCE_PLANKS,
            SPRUCE_LEAVES,
            SPRUCE_SAPLING,
            BIRCH_LOG,
            BIRCH_PLANKS,
            BIRCH_LEAVES,
            BIRCH_SAPLING,
            JUNGLE_LOG,
            JUNGLE_PLANKS,
            JUNGLE_LEAVES,
            JUNGLE_SAPLING,
            ACACIA_LOG,
            ACACIA_PLANKS,
            ACACIA_LEAVES,
            ACACIA_SAPLING,
            DARK_OAK_LOG,
            DARK_OAK_PLANKS,
            DARK_OAK_LEAVES,
            DARK_OAK_SAPLING,
            CHERRY_LOG,
            CHERRY_PLANKS,
            CHERRY_LEAVES,
            CHERRY_SAPLING,
            MANGROVE_LOG,
            MANGROVE_PLANKS,
            MANGROVE_LEAVES,
            MANGROVE_PROPAGULE,
            PALE_OAK_LOG,
            PALE_OAK_PLANKS,
            PALE_OAK_LEAVES,
            PALE_OAK_SAPLING,
            OAK_SAPLING,
            ALLIUM,
            AZURE_BLUET,
            BLUE_ORCHID,
            CORNFLOWER,
            LILY_OF_THE_VALLEY,
            OXEYE_DAISY,
            ORANGE_TULIP,
            PINK_TULIP,
            RED_TULIP,
            WHITE_TULIP,
            STONE_BRICKS,
            MOSSY_STONE_BRICKS,
            CRACKED_STONE_BRICKS,
            CHISELED_STONE_BRICKS,
            SMOOTH_STONE,
            ANDESITE,
            POLISHED_ANDESITE,
            DIORITE,
            POLISHED_DIORITE,
            GRANITE,
            POLISHED_GRANITE,
            MOSSY_COBBLESTONE,
            COAL_BLOCK,
            COPPER_BLOCK,
            IRON_BLOCK,
            GOLD_BLOCK,
            DIAMOND_BLOCK,
            PODZOL,
            RED_SAND,
            RED_SANDSTONE,
            MUD,
            CLAY,
            PACKED_ICE,
            MOSS_BLOCK,
            CALCITE,
            TUFF,
            FERN,
            DEAD_BUSH,
            SHORT_DRY_GRASS,
            BROWN_MUSHROOM,
            RED_MUSHROOM,
            BLUE_ICE,
            EMERALD_ORE,
            SUNFLOWER,
            TALL_GRASS,
            LARGE_FERN,
            ROSE_BUSH,
            MYCELIUM,
            RED_MUSHROOM_BLOCK,
            BROWN_MUSHROOM_BLOCK,
            MUSHROOM_STEM,
            SPRUCE_STAIRS,
            BIRCH_STAIRS,
            JUNGLE_STAIRS,
            ACACIA_STAIRS,
            DARK_OAK_STAIRS,
            CHERRY_STAIRS,
            MANGROVE_STAIRS,
            SPRUCE_SLAB,
            BIRCH_SLAB,
            JUNGLE_SLAB,
            ACACIA_SLAB,
            DARK_OAK_SLAB,
            CHERRY_SLAB,
            MANGROVE_SLAB,
            DIRT_PATH,
            BOOKSHELF,
            COUNT,
            LEGACY_COUNT
        ],
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 17, 20, 21, 22, 23, 31, 39, 51, 52,
            54, 62, 69, 70, 71, 74, 75, 76, 77, 78, 82, 83, 84, 85, 86, 94, 95, 99, 103, 107, 111,
            115, 116, 117, 118, 119, 121, 123, 124, 125, 127, 129, 130, 131, 133, 135, 136, 137,
            139, 141, 142, 143, 145, 147, 148, 149, 151, 153, 154, 155, 157, 159, 160, 161, 163,
            165, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182,
            183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 271, 272, 273, 274, 275, 276,
            277, 278, 279, 280, 281, 282, 283, 284, 285, 286, 287, 289, 291, 293, 295, 296, 297,
            298, 299, 307, 315, 323, 331, 339, 347, 355, 358, 361, 364, 367, 370, 373, 376, 377,
            704, 14
        ]
    );
    for state in 0..COUNT {
        assert_eq!(parse_state(&state_name(state)), Some(state));
    }
}

#[test]
fn door_registry_order_pairs_and_items() {
    use world::items;

    for (wood_index, (name, first, textures, sprite)) in [
        (
            "oak_door",
            OAK_DOOR,
            ["door_wood_lower", "door_wood_upper"],
            "door_wood",
        ),
        (
            "spruce_door",
            SPRUCE_DOOR,
            ["door_spruce_lower", "door_spruce_upper"],
            "door_spruce",
        ),
        (
            "birch_door",
            BIRCH_DOOR,
            ["door_birch_lower", "door_birch_upper"],
            "door_birch",
        ),
        (
            "jungle_door",
            JUNGLE_DOOR,
            ["door_jungle_lower", "door_jungle_upper"],
            "door_jungle",
        ),
        (
            "acacia_door",
            ACACIA_DOOR,
            ["door_acacia_lower", "door_acacia_upper"],
            "door_acacia",
        ),
        (
            "dark_oak_door",
            DARK_OAK_DOOR,
            ["door_dark_oak_lower", "door_dark_oak_upper"],
            "door_dark_oak",
        ),
        (
            "cherry_door",
            CHERRY_DOOR,
            ["cherry_door_bottom", "cherry_door_top"],
            "cherry_door",
        ),
        (
            "mangrove_door",
            MANGROVE_DOOR,
            ["mangrove_door_bottom", "mangrove_door_top"],
            "mangrove_door",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(first, 378 + wood_index as u16 * 16);
        assert_eq!(
            &TEXTURES[274 + wood_index * 2..276 + wood_index * 2],
            &textures
        );
        let item = 566 + wood_index as u16;
        assert_eq!(items::by_name(name), Some(item));
        assert_eq!(items::info(item).unwrap().block, Some(first));
        assert_eq!(items::info(item).unwrap().texture, Some(sprite));
        assert_eq!(block(first).unwrap().count, 16);
        let planks = info(OAK_PLANKS);
        for (facing, direction) in ["north", "south", "west", "east"].into_iter().enumerate() {
            for (half, half_name) in ["lower", "upper"].into_iter().enumerate() {
                for (open, open_name) in ["false", "true"].into_iter().enumerate() {
                    let state = first + (4 * facing + 2 * half + open) as u16;
                    assert_eq!(door_state(first, facing, half == 1, open == 1), state);
                    assert_eq!(
                        door_facing_half_open(state),
                        Some((facing, half == 1, open == 1))
                    );
                    assert_eq!(
                        properties(state),
                        [
                            ("facing", direction),
                            ("half", half_name),
                            ("open", open_name)
                        ]
                    );
                    assert_eq!(
                        door_partner([1, 2, 3], state),
                        Some((
                            [1, if half == 0 { 3 } else { 1 }, 3],
                            first + ((state - first) ^ 2)
                        ))
                    );
                    let door = info(state);
                    assert_eq!(
                        (door.model, door.layer, door.opacity),
                        (Model::Door, RenderLayer::Cutout, 0)
                    );
                    assert!(door.solid && !door.occludes);
                    assert_eq!(
                        door.tex.map(|layer| TEXTURES[layer as usize]),
                        [textures[half]; 6]
                    );
                    assert_eq!(
                        (door.tool, door.min_tier, door.dig_ticks),
                        (planks.tool, planks.min_tier, planks.dig_ticks)
                    );
                    assert_eq!(items::for_block(state), Some(item));
                    assert_eq!(items::mining_drop(state), Some(item));
                }
            }
        }
    }
    assert_eq!(door_partner([1, 2, 3], BED), None);
}

#[test]
fn village_decorations_keep_state_order_items_and_materials() {
    use world::items;

    let entries: [(u16, u16, Model, u16, &[&str]); 4] = [
        (
            506,
            574,
            Model::Lantern,
            IRON_BLOCK,
            &["lantern[hanging=false]", "lantern[hanging=true]"],
        ),
        (
            508,
            575,
            Model::Anvil,
            IRON_BLOCK,
            &["anvil[axis=x]", "anvil[axis=z]"],
        ),
        (
            510,
            576,
            Model::Bell,
            GOLD_BLOCK,
            &["bell[axis=x]", "bell[axis=z]"],
        ),
        (
            512,
            577,
            Model::Ladder,
            OAK_PLANKS,
            &[
                "ladder[facing=north]",
                "ladder[facing=south]",
                "ladder[facing=west]",
                "ladder[facing=east]",
            ],
        ),
    ];
    for (first, item, model, material, names) in entries {
        assert_eq!(items::info(item).unwrap().block, Some(first));
        for (state, name) in (first..).zip(names) {
            assert_eq!(state_name(state), *name);
            assert_eq!(items::for_block(state), Some(item));
            assert_eq!(items::mining_drop(state), Some(item));
            let b = info(state);
            let m = info(material);
            let cutout = matches!(model, Model::Lantern | Model::Ladder);
            assert_eq!(b.model, model);
            assert_eq!(
                b.layer,
                if cutout {
                    RenderLayer::Cutout
                } else {
                    RenderLayer::Opaque
                }
            );
            assert_eq!(b.opacity, 0);
            assert_eq!(b.emission, if model == Model::Lantern { 15 } else { 0 });
            assert_eq!(
                (b.tool, b.min_tier, b.dig_ticks),
                (m.tool, m.min_tier, m.dig_ticks)
            );
        }
    }
    for (state, min, max) in [
        (ANVIL, [1, 0, 3], [15, 15, 13]),
        (ANVIL + 1, [3, 0, 1], [13, 15, 15]),
    ] {
        assert_eq!(collision_boxes(state, |_, _, _| AIR), [Box16 { min, max }]);
    }
    let next_layer = TEXTURES
        .iter()
        .position(|name| *name == "blast_furnace_front_off")
        .unwrap();
    assert_eq!(
        &TEXTURES[next_layer - 8..next_layer],
        &[
            "mangrove_door_top",
            "lantern",
            "anvil_base",
            "anvil_top_damaged_0",
            "bell_top",
            "bell_side",
            "bell_bottom",
            "ladder",
        ]
    );
}

#[test]
fn workstation_state_order_items_and_mining() {
    use world::items::{self, ToolKind};

    let horizontal = ["north", "south", "west", "east"];
    for (item_offset, (first, name, states, tool, tier, ticks)) in [
        (516, "blast_furnace", 8, ToolKind::Pickaxe, 1, 70),
        (524, "smoker", 8, ToolKind::Pickaxe, 1, 70),
        (532, "grindstone", 4, ToolKind::Pickaxe, 1, 70),
        (536, "smithing_table", 1, ToolKind::Axe, 0, 50),
        (537, "stonecutter", 4, ToolKind::Pickaxe, 1, 70),
        (541, "loom", 4, ToolKind::Axe, 0, 50),
        (545, "fletching_table", 1, ToolKind::Axe, 0, 50),
        (546, "cartography_table", 1, ToolKind::Axe, 0, 50),
        (547, "lectern", 4, ToolKind::Axe, 0, 50),
        (551, "cauldron", 4, ToolKind::Pickaxe, 1, 70),
        (555, "brewing_stand", 1, ToolKind::Pickaxe, 1, 40),
        (556, "composter", 9, ToolKind::Axe, 0, 40),
        (565, "barrel", 12, ToolKind::Axe, 0, 50),
    ]
    .into_iter()
    .enumerate()
    {
        let id = 578 + item_offset as u16;
        let item = items::info(id).unwrap();
        assert_eq!((item.name, item.block), (name, Some(first)));
        let pick = items::by_name("wooden_pickaxe").unwrap();
        let axe = items::by_name("wooden_axe").unwrap();
        for offset in 0..states {
            let state = first + offset;
            let index = offset as usize;
            let on = index % 2 == 1;
            let suffix = match name {
                "blast_furnace" | "smoker" => {
                    format!("[facing={},lit={on}]", horizontal[index / 2])
                }
                "grindstone" | "stonecutter" | "loom" | "lectern" => {
                    format!("[facing={}]", horizontal[index])
                }
                "cauldron" | "composter" => format!("[level={index}]"),
                "barrel" => format!(
                    "[facing={},open={on}]",
                    ["up", "down", "north", "south", "west", "east"][index / 2]
                ),
                _ => String::new(),
            };
            assert_eq!(state_name(state), format!("{name}{suffix}"));
            assert_eq!(block(state).unwrap().count, states);
            assert_eq!(items::for_block(state), Some(id));
            assert_eq!(items::mining_drop(state), Some(id));
            let info = info(state);
            assert_eq!(
                (info.tool, info.min_tier, info.dig_ticks),
                (Some(tool), tier, Some(ticks))
            );
            let (with_tool, drops) = items::mining(
                state,
                Some(if tool == ToolKind::Pickaxe { pick } else { axe }),
            )
            .unwrap();
            let (by_hand, hand_drops) = items::mining(state, None).unwrap();
            assert!(drops && with_tool < by_hand);
            assert_eq!(hand_drops, tier == 0);
            assert_eq!(info.emission, if states == 8 && on { 13 } else { 0 });
            assert_eq!(collision_boxes(state, |_, _, _| AIR).len(), 1);
        }
    }
    let item = items::info(592).unwrap();
    assert_eq!(
        (
            item.name,
            item.block,
            item.texture,
            item.food,
            item.food_healing
        ),
        ("drink", None, Some("honey_bottle"), Some(6), Some(2))
    );
}

#[test]
fn village_v2_items_place_the_appended_states() {
    use world::items;

    for (offset, wood) in [
        "spruce", "birch", "jungle", "acacia", "dark_oak", "cherry", "mangrove",
    ]
    .into_iter()
    .enumerate()
    {
        let offset = offset as u16;
        let texture = format!("{wood}_planks");
        for (shape, first, id, oak, count) in [
            ("stairs", 299 + offset * 8, 550 + offset, OAK_STAIRS, 8),
            ("slab", 355 + offset * 3, 557 + offset, OAK_SLAB, 3),
        ] {
            let name = format!("{wood}_{shape}");
            assert_eq!(items::by_name(&name), Some(id));
            assert_eq!(items::info(id).unwrap().block, Some(first));
            assert_eq!(block(first).unwrap().count, count);
            for index in 0..count {
                let state = first + index;
                let block = info(state);
                let expected = info(oak + index);
                assert_eq!(block.name, name);
                assert_eq!(properties(state), properties(oak + index));
                assert_eq!(block.model, expected.model);
                assert_eq!(
                    (block.tool, block.min_tier, block.dig_ticks),
                    (expected.tool, expected.min_tier, expected.dig_ticks)
                );
                assert_eq!(
                    block.tex.map(|layer| TEXTURES[layer as usize]),
                    [texture.as_str(); 6]
                );
                assert_eq!(items::for_block(state), Some(id));
                assert_eq!(items::mining_drop(state), Some(id));
            }
        }
    }

    assert_eq!(
        &TEXTURES[271..274],
        ["grass_path_top", "grass_path_side", "bookshelf"]
    );
    for (state, name, id, material, bottom, top, side, drop) in [
        (
            DIRT_PATH,
            "dirt_path",
            564,
            DIRT,
            "dirt",
            "grass_path_top",
            "grass_path_side",
            items::by_name("dirt"),
        ),
        (
            BOOKSHELF,
            "bookshelf",
            565,
            OAK_PLANKS,
            "oak_planks",
            "oak_planks",
            "bookshelf",
            Some(565),
        ),
    ] {
        let block = info(state);
        let expected = info(material);
        assert_eq!(state_name(state), name);
        assert!(is_full_opaque_cube(state));
        assert_eq!(
            (block.tool, block.min_tier, block.dig_ticks),
            (expected.tool, expected.min_tier, expected.dig_ticks)
        );
        assert_eq!(
            block.tex.map(|layer| TEXTURES[layer as usize]),
            [bottom, top, side, side, side, side]
        );
        assert_eq!(items::by_name(name), Some(id));
        assert_eq!(items::info(id).unwrap().block, Some(state));
        assert_eq!(items::for_block(state), Some(id));
        assert_eq!(items::mining_drop(state), drop);
    }
}

#[test]
fn terrain_v2_items_place_the_appended_states() {
    use world::items;

    for (offset, (name, texture)) in [
        ("podzol", "dirt_podzol_side"),
        ("red_sand", "red_sand"),
        ("red_sandstone", "redsandstone_side"),
        ("mud", "mud"),
        ("clay", "clay"),
        ("packed_ice", "ice_packed"),
        ("moss_block", "moss_block"),
        ("calcite", "calcite"),
        ("tuff", "tuff"),
        ("fern", "fern"),
        ("dead_bush", "deadbush"),
        ("short_dry_grass", "short_dry_grass"),
        ("brown_mushroom", "mushroom_brown"),
        ("red_mushroom", "mushroom_red"),
    ]
    .into_iter()
    .enumerate()
    {
        let state = 271 + offset as u16;
        let id = 500 + offset as u16;
        let block = info(state);
        let (bottom, top) = match state {
            PODZOL => ("dirt", "dirt_podzol_top"),
            RED_SANDSTONE => ("redsandstone_bottom", "redsandstone_top"),
            _ => (texture, texture),
        };
        assert_eq!(block.name, name);
        assert!(properties(state).is_empty());
        assert_eq!(
            block.tex.map(|layer| TEXTURES[layer as usize]),
            [bottom, top, texture, texture, texture, texture]
        );
        let plant = state >= FERN;
        assert_eq!(block.model, if plant { Model::Cross } else { Model::Cube });
        assert_eq!(
            block.layer,
            if plant {
                RenderLayer::Cutout
            } else {
                RenderLayer::Opaque
            }
        );
        assert_eq!(block.washes_away, plant);
        assert_eq!(block.falls, state == RED_SAND);
        assert_eq!(block.tint, [state == FERN; 6]);
        assert_eq!(items::by_name(name), Some(id));
        assert_eq!(items::info(id).unwrap().block, Some(state));
        assert_eq!(items::for_block(state), Some(id));
        let drop = match state {
            PODZOL => items::by_name("dirt"),
            CLAY | FERN | DEAD_BUSH | SHORT_DRY_GRASS => None,
            _ => Some(id),
        };
        assert_eq!(items::mining_drop(state), drop);
    }
    assert!(is_full_opaque_cube(PACKED_ICE));
    assert_eq!(info(PACKED_ICE).opacity, 15);
    assert_eq!(
        items::block_loot(CLAY),
        &[(items::by_name("clay_ball").unwrap(), 4, 4)]
    );
    assert_eq!(
        items::block_loot(DEAD_BUSH),
        &[(items::by_name("stick").unwrap(), 0, 1)]
    );

    let recipe = world::recipes::RECIPES
        .iter()
        .find(|recipe| recipe.item == 502)
        .unwrap();
    assert_eq!(
        (recipe.width, recipe.height, recipe.table_only, recipe.count),
        (2, 2, false, 1)
    );
    assert_eq!(recipe.ingredients, &[Item(501); 4]);
}

#[test]
fn terrain_v2_ice_and_emerald_blocks_are_appended() {
    use world::items;

    for (state, name, texture, id) in [
        (BLUE_ICE, "blue_ice", "blue_ice", 514),
        (EMERALD_ORE, "emerald_ore", "emerald_ore", 515),
    ] {
        let block = info(state);
        assert_eq!(block.name, name);
        assert!(properties(state).is_empty());
        assert_eq!(
            block.tex.map(|layer| TEXTURES[layer as usize]),
            [texture; 6]
        );
        assert_eq!(
            (block.model, block.layer),
            (Model::Cube, RenderLayer::Opaque)
        );
        assert!(is_full_opaque_cube(state));
        assert_eq!(items::by_name(name), Some(id));
        assert_eq!(items::for_block(state), Some(id));
    }
    assert_eq!((BLUE_ICE, EMERALD_ORE), (285, 286));
    assert_eq!(items::mining_drop(BLUE_ICE), Some(514));
    let emerald = items::by_name("emerald").unwrap();
    assert_eq!(emerald, 516);
    assert!(items::info(591).is_none());
    let item = items::info(emerald).unwrap();
    assert_eq!(
        (
            item.name,
            item.block,
            item.texture,
            item.food,
            item.food_healing
        ),
        ("emerald", None, Some("emerald"), None, None)
    );
    assert_eq!(items::mining_drop(EMERALD_ORE), Some(emerald));
}

#[test]
fn tall_plants_and_mushroom_island_states_are_appended() {
    use world::items::{self, ToolKind};

    for (lower, name, item, tinted) in [
        (287, "sunflower", 517, false),
        (289, "tall_grass", 518, true),
        (291, "large_fern", 519, true),
        (293, "rose_bush", 520, false),
    ] {
        let top = format!("{name}_top");
        for (offset, half, texture) in [
            (0, "lower", format!("{name}_bottom")),
            (1, "upper", top.clone()),
        ] {
            let state = lower + offset;
            let info = info(state);
            assert_eq!(info.name, name);
            assert_eq!(block(state).unwrap().count, 2);
            assert_eq!(properties(state), [("half", half)]);
            assert_eq!(
                info.tex.map(|layer| TEXTURES[layer as usize]),
                [texture.as_str(); 6]
            );
            if name == "sunflower" && half == "upper" {
                let Model::SunflowerTop { front, back } = info.model else {
                    panic!("expected sunflower_top model");
                };
                assert_eq!(TEXTURES[front as usize], "sunflower_front");
                assert_eq!(TEXTURES[back as usize], "sunflower_back");
            } else {
                assert_eq!(info.model, Model::Cross);
            }
            assert_eq!(info.layer, RenderLayer::Cutout);
            assert!(!info.solid && !info.occludes && info.washes_away);
            assert_eq!((info.opacity, info.emission), (0, 0));
            assert_eq!(info.dig_ticks, Some(0));
            assert_eq!(info.tint, [tinted; 6]);
            assert_eq!(has_grass_seed_drops(state), tinted);
            assert_eq!(items::for_block(state), Some(item));
            assert_eq!(items::mining_drop(state), (!tinted).then_some(item));
        }
        let item = items::info(item).unwrap();
        assert_eq!(item.name, name);
        assert_eq!(item.block, Some(lower));
        assert_eq!(
            item.texture,
            Some(if name == "sunflower" {
                "sunflower_front"
            } else {
                top.as_str()
            })
        );
    }

    for (state, name, item, faces, tool) in [
        (
            295,
            "mycelium",
            521,
            [
                "dirt",
                "mycelium_top",
                "mycelium_side",
                "mycelium_side",
                "mycelium_side",
                "mycelium_side",
            ],
            ToolKind::Shovel,
        ),
        (
            296,
            "red_mushroom_block",
            522,
            ["mushroom_block_skin_red"; 6],
            ToolKind::Axe,
        ),
        (
            297,
            "brown_mushroom_block",
            523,
            ["mushroom_block_skin_brown"; 6],
            ToolKind::Axe,
        ),
        (
            298,
            "mushroom_stem",
            524,
            ["mushroom_block_skin_stem"; 6],
            ToolKind::Axe,
        ),
    ] {
        let info = info(state);
        assert_eq!(info.name, name);
        assert!(properties(state).is_empty());
        assert!(is_full_opaque_cube(state));
        assert_eq!(info.tex.map(|layer| TEXTURES[layer as usize]), faces);
        assert_eq!(info.tool, Some(tool));
        assert_eq!(items::by_name(name), Some(item));
        assert_eq!(items::info(item).unwrap().block, Some(state));
    }
    assert_eq!(items::mining_drop(MYCELIUM), items::by_name("dirt"));
    assert_eq!(items::block_loot(RED_MUSHROOM_BLOCK), &[(513, 0, 2)]);
    assert_eq!(items::block_loot(BROWN_MUSHROOM_BLOCK), &[(512, 0, 2)]);
    assert_eq!(items::mining_drop(MUSHROOM_STEM), Some(524));
}

#[test]
fn aquatic_blocks_and_items_are_appended() {
    use world::items::{self, ToolKind};

    for (name, texture, item) in [
        ("seagrass", "seagrass_short", Some(525)),
        ("kelp", "kelp_top", Some(526)),
        ("kelp_plant", "kelp_a", None),
        ("tube_coral_block", "tube_coral_block", Some(527)),
        ("brain_coral_block", "brain_coral_block", Some(528)),
        ("bubble_coral_block", "bubble_coral_block", Some(529)),
        ("fire_coral_block", "fire_coral_block", Some(530)),
        ("horn_coral_block", "horn_coral_block", Some(531)),
        ("tube_coral", "tube_coral", Some(532)),
        ("brain_coral", "brain_coral", Some(533)),
        ("bubble_coral", "bubble_coral", Some(534)),
        ("fire_coral", "fire_coral", Some(535)),
        ("horn_coral", "horn_coral", Some(536)),
    ] {
        let state = parse_state(name).unwrap();
        assert!(state >= LEGACY_COUNT);
        let block = block(state).unwrap();
        assert_eq!((block.name, block.first, block.count), (name, state, 1));
        assert_eq!(state_name(state), name);
        let info = info(state);
        let waterlogged = !name.ends_with("_block");
        assert_eq!(info.waterlogged, waterlogged);
        assert_eq!(contains_water(state), waterlogged);
        assert!(!is_water(state) && !info.washes_away);
        assert_eq!(info.tex.map(|layer| TEXTURES[layer as usize]), [texture; 6]);
        assert_eq!(info.tint, [false; 6]);
        assert_eq!(info.min_tier, 0);
        if waterlogged {
            assert_eq!(info.model, Model::Cross);
            assert_eq!(info.layer, RenderLayer::Cutout);
            assert!(!info.occludes && !info.solid);
            assert_eq!(info.opacity, self::info(WATER).opacity);
            assert_eq!(info.dig_ticks, Some(0));
            assert_eq!(info.tool, None);
        } else {
            assert!(is_full_opaque_cube(state));
            assert_eq!(info.layer, RenderLayer::Opaque);
            assert_eq!(info.dig_ticks, Some(16));
            assert_eq!(info.tool, Some(ToolKind::Pickaxe));
        }
        assert_eq!(items::by_name(name), item);
        if let Some(item) = item {
            assert_eq!(items::info(item).unwrap().block, Some(state));
        }
        let drop = match state {
            SEAGRASS => None,
            KELP_PLANT => Some(526),
            _ => item,
        };
        assert_eq!(items::mining_drop(state), drop);
    }
    assert_eq!(items::block_loot(SEAGRASS), &[(525, 0, 0)]);
}

#[test]
fn terrain_v2_plants_follow_placement_support_rules() {
    for support in [SAND, RED_SAND, COARSE_DIRT, TERRACOTTA, ORANGE_TERRACOTTA] {
        assert!(can_place(AIR, DEAD_BUSH, support));
        assert!(can_place(AIR, SHORT_DRY_GRASS, support));
    }
    for support in [AIR, STONE, DIRT] {
        assert!(!can_place(AIR, DEAD_BUSH, support));
    }
    for state in [FERN, SHORT_DRY_GRASS, BROWN_MUSHROOM, RED_MUSHROOM] {
        for support in [AIR, GLASS, STONE, PODZOL, MOSS_BLOCK] {
            assert_eq!(
                can_place(AIR, state, support),
                can_place(AIR, SHORT_GRASS, support)
            );
        }
    }
}

#[test]
fn stone_and_resource_items_place_the_appended_states() {
    use world::items;

    for (offset, (name, texture, tier, ticks)) in [
        ("stone_bricks", "stone_bricks", 1, 70),
        ("mossy_stone_bricks", "mossy_stone_bricks", 1, 70),
        ("cracked_stone_bricks", "cracked_stone_bricks", 1, 70),
        ("chiseled_stone_bricks", "chiseled_stone_bricks", 1, 70),
        ("smooth_stone", "smooth_stone", 1, 80),
        ("andesite", "andesite", 1, 70),
        ("polished_andesite", "polished_andesite", 1, 70),
        ("diorite", "diorite", 1, 70),
        ("polished_diorite", "polished_diorite", 1, 70),
        ("granite", "granite", 1, 70),
        ("polished_granite", "polished_granite", 1, 70),
        ("mossy_cobblestone", "cobblestone_mossy", 1, 70),
        ("coal_block", "coal_block", info(COAL_ORE).min_tier, 100),
        (
            "copper_block",
            "copper_block",
            info(COPPER_ORE).min_tier,
            100,
        ),
        ("iron_block", "iron_block", info(IRON_ORE).min_tier, 100),
        ("gold_block", "gold_block", info(GOLD_ORE).min_tier, 100),
        (
            "diamond_block",
            "diamond_block",
            info(DIAMOND_ORE).min_tier,
            120,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let state = 177 + offset as u16;
        let id = 164 + offset as u16;
        let block = info(state);
        assert_eq!(block.name, name);
        assert!(properties(state).is_empty());
        assert_eq!(block.model, Model::Cube);
        assert_eq!(block.tool, Some(world::items::ToolKind::Pickaxe));
        assert_eq!((block.min_tier, block.dig_ticks), (tier, Some(ticks)));
        assert_eq!(
            block.tex.map(|layer| TEXTURES[layer as usize]),
            [texture; 6]
        );
        assert_eq!(items::by_name(name), Some(id));
        assert_eq!(items::info(id).unwrap().block, Some(state));
        assert_eq!(items::mining_drop(state), Some(id));
    }
}

#[test]
fn color_items_keep_sparse_ids_and_place_the_expected_cube_states() {
    use world::items::{self, ToolKind};

    let colors = [
        "white",
        "orange",
        "magenta",
        "light_blue",
        "yellow",
        "lime",
        "pink",
        "gray",
        "light_gray",
        "cyan",
        "purple",
        "blue",
        "brown",
        "green",
        "red",
        "black",
    ];
    for (offset, color) in colors.iter().enumerate() {
        let name = format!("{color}_dye");
        let item = items::info(181 + offset as u16).unwrap();
        assert_eq!(item.name, name);
        assert_eq!(item.texture, Some(name.as_str()));
        assert_eq!(item.block, None);
    }
    for gap in [108..120, 197..200] {
        assert!(gap.into_iter().all(|id| items::info(id).is_none()));
    }

    let check = |state, name: &str, texture: &str, tool, tier, ticks, falls, layer| {
        let expected_item = 400 + (state - 194);
        assert_eq!(state_name(state), name);
        assert!(properties(state).is_empty());
        let block = info(state);
        assert_eq!(block.model, Model::Cube);
        assert_eq!(
            block.tex.map(|index| TEXTURES[index as usize]),
            [texture; 6]
        );
        assert_eq!(
            (block.tool, block.min_tier, block.dig_ticks),
            (tool, tier, Some(ticks))
        );
        assert_eq!(
            (block.solid, block.falls, block.layer),
            (true, falls, layer)
        );
        assert_eq!(items::by_name(name), Some(expected_item));
        assert_eq!(items::info(expected_item).unwrap().block, Some(state));
        assert_eq!(items::mining_drop(state), Some(expected_item));
    };
    let mut wool = 194;
    for (offset, color) in colors.into_iter().enumerate() {
        let offset = offset as u16;
        if !matches!(color, "white" | "gray" | "brown" | "black") {
            let texture_color = if color == "light_gray" {
                "silver"
            } else {
                color
            };
            check(
                wool,
                &format!("{color}_wool"),
                &format!("wool_colored_{texture_color}"),
                None,
                0,
                16,
                false,
                RenderLayer::Opaque,
            );
            wool += 1;
        }
        let glass = 206 + offset;
        let name = format!("{color}_stained_glass");
        check(glass, &name, &name, None, 0, 8, false, RenderLayer::Cutout);
        let glass = info(glass);
        assert!(glass.cull_same);
        assert!(!glass.occludes);
        assert_eq!(glass.opacity, 0);
        for (first, material, tool, tier, ticks, falls) in [
            (223, "terracotta", ToolKind::Pickaxe, 1, 60, false),
            (239, "concrete", ToolKind::Pickaxe, 1, 70, false),
            (255, "concrete_powder", ToolKind::Shovel, 0, 12, true),
        ] {
            let name = format!("{color}_{material}");
            check(
                first + offset,
                &name,
                &name,
                Some(tool),
                tier,
                ticks,
                falls,
                RenderLayer::Opaque,
            );
        }
    }
    assert_eq!(wool, 206);
    check(
        222,
        "terracotta",
        "hardened_clay",
        Some(ToolKind::Pickaxe),
        1,
        60,
        false,
        RenderLayer::Opaque,
    );
}

#[test]
fn wood_items_stay_above_the_id_gap_and_place_the_expected_states() {
    use world::items;
    assert!((108..120).all(|id| items::info(id).is_none()));
    for (i, wood) in [
        "spruce", "birch", "jungle", "acacia", "dark_oak", "cherry", "mangrove", "pale_oak",
    ]
    .into_iter()
    .enumerate()
    {
        let start = 117 + i as u16 * 6;
        let item = 120 + i as u16 * 4;
        for (index, (name, offset, fuel)) in [
            (format!("{wood}_log"), 0, Some(320)),
            (format!("{wood}_planks"), 1, Some(320)),
            (format!("{wood}_leaves"), 3, None),
            (
                if wood == "mangrove" {
                    "mangrove_propagule".to_owned()
                } else {
                    format!("{wood}_sapling")
                },
                4,
                Some(80),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let id = item + index as u16;
            assert_eq!(items::by_name(&name), Some(id));
            let definition = items::info(id).unwrap();
            assert_eq!(definition.block, Some(start + offset));
            assert_eq!(definition.fuel, fuel);
        }
        for (offset, property) in [(2, "false"), (3, "true")] {
            assert_eq!(properties(start + offset), &[("persistent", property)]);
            assert_eq!(items::for_block(start + offset), Some(item + 2));
            assert_eq!(items::mining_drop(start + offset), Some(item + 2));
        }
        assert_eq!(properties(start + 4), &[("stage", "0")]);
        assert_eq!(properties(start + 5), &[("stage", "1")]);
    }
    assert_eq!(items::info(152).unwrap().block, Some(OAK_SAPLING));
    for offset in 0..10 {
        let state = ALLIUM + offset;
        assert!(is_flower(state));
        assert_eq!(items::info(153 + offset).unwrap().block, Some(state));
    }
}

#[test]
fn flowing_water_appends_eight_states_with_the_water_properties() {
    let water = info(WATER);
    for (i, level) in ["1", "2", "3", "4", "5", "6", "7", "falling"]
        .into_iter()
        .enumerate()
    {
        let state = FLOWING_WATER + i as u16;
        assert_eq!(state_name(state), format!("flowing_water[level={level}]"));
        assert_eq!(properties(state), &[("level", level)]);
        assert!(is_water(state));
        let flow = info(state);
        assert_eq!(
            (flow.solid, flow.layer, flow.cull_same),
            (water.solid, water.layer, water.cull_same)
        );
        assert_eq!(
            (flow.dig_ticks, flow.opacity, flow.emission),
            (water.dig_ticks, water.opacity, water.emission)
        );
        assert_eq!((flow.tex, flow.tint), (water.tex, water.tint));
        assert_eq!(world::items::for_block(state), None);
    }
    for (name, id, max_stack) in [("bucket", 57, 16), ("water_bucket", 58, 1)] {
        assert_eq!(world::items::by_name(name), Some(id));
        let item = world::items::info(id).unwrap();
        assert_eq!(item.max_stack, max_stack);
        assert_eq!(item.block, None);
    }
}

#[test]
fn lava_and_obsidian_are_appended_with_their_render_mining_and_item_properties() {
    let states = ["1", "2", "3", "falling"];
    for (i, level) in states.into_iter().enumerate() {
        let state = FLOWING_LAVA + i as u16;
        assert_eq!(properties(state), &[("level", level)]);
        assert_eq!(world::items::for_block(state), None);
    }
    assert_eq!(block(LAVA).unwrap().count, 1);
    assert_eq!(block(FLOWING_LAVA).unwrap().count, 4);
    for state in LAVA..=FALLING_LAVA {
        let lava = info(state);
        assert!(is_fluid(state) && is_lava(state) && !is_water(state));
        assert!(!lava.solid && !lava.occludes && lava.cull_same);
        assert_eq!(lava.layer, RenderLayer::Opaque);
        assert_eq!(lava.emission, info(LAMP_BLOCK).emission);
        assert_eq!(lava.dig_ticks, None);
        assert_eq!(lava.tint, [false; 6]);
        assert!(lava.tex.iter().all(|&tex| TEXTURES[tex as usize] == "lava"));
    }
    let obsidian = info(OBSIDIAN);
    assert!(is_full_opaque_cube(OBSIDIAN));
    assert!(!is_fluid(OBSIDIAN));
    assert_eq!(obsidian.tool, Some(world::items::ToolKind::Pickaxe));
    assert_eq!((obsidian.min_tier, obsidian.dig_ticks), (4, Some(400)));
    for (name, id, max_stack, block) in [
        ("lava", 59, 64, Some(LAVA)),
        ("lava_bucket", 60, 1, None),
        ("obsidian", 61, 64, Some(OBSIDIAN)),
    ] {
        assert_eq!(world::items::by_name(name), Some(id));
        let item = world::items::info(id).unwrap();
        assert_eq!((item.max_stack, item.block), (max_stack, block));
    }
}

fn snapshot() -> String {
    use std::fmt::Write;
    let old_textures = &TEXTURES[..18];
    let mut out = format!(
        "textures={old_textures:?}\nregistry={:?}\n",
        registry().filter(|b| b.first < 40).collect::<Vec<_>>()
    );
    for state in 0..40 {
        let b = info(state);
        writeln!(
            out,
            "{state}: {} {:?} {:?} {} {} {} {} {} {:?} {:?} {:?}",
            state_name(state),
            b.model,
            b.layer,
            b.occludes,
            b.solid,
            b.cull_same,
            b.opacity,
            b.emission,
            b.tex,
            b.tint,
            properties(state)
        )
        .unwrap();
        for purpose in [
            ShapePurpose::Collision,
            ShapePurpose::Selection,
            ShapePurpose::Render,
        ] {
            for neighbor in [AIR, STONE, OAK_STAIRS, OAK_STAIRS + 5, OAK_FENCE] {
                let mut boxes = Vec::new();
                shape_boxes(state, |_, _, _| neighbor, purpose, |b| boxes.push(b));
                writeln!(out, "  {purpose:?}/{neighbor}: {boxes:?}").unwrap();
            }
        }
    }
    out
}

#[test]
fn biome_ids_and_original_tint_palette_match() {
    use world::biomes::iter_for;

    let expected = [
        ("mild_meadow", [124, 184, 84], [88, 152, 70], [62, 128, 200]),
        ("dry_sands", [190, 182, 100], [158, 160, 78], [60, 150, 190]),
        ("rain_grove", [72, 170, 74], [48, 140, 58], [56, 132, 170]),
        ("sun_steppe", [176, 178, 88], [140, 150, 70], [66, 140, 190]),
        ("quiet_snow", [128, 176, 140], [96, 148, 120], [58, 96, 170]),
        ("reed_mire", [98, 138, 72], [90, 124, 60], [76, 112, 96]),
        ("open_tide", [118, 178, 86], [86, 150, 72], [52, 104, 196]),
        (
            "silent_floe",
            [128, 176, 140],
            [96, 148, 120],
            [56, 84, 150],
        ),
        ("clear_shoal", [126, 186, 90], [90, 154, 74], [64, 170, 200]),
        (
            "pale_strand",
            [150, 186, 96],
            [110, 156, 78],
            [64, 150, 200],
        ),
        (
            "shingle_edge",
            [122, 160, 104],
            [96, 136, 88],
            [60, 110, 160],
        ),
        (
            "bare_ridge",
            [134, 170, 112],
            [100, 140, 92],
            [60, 120, 190],
        ),
        (
            "white_crest",
            [128, 176, 150],
            [96, 148, 124],
            [58, 100, 176],
        ),
    ];
    assert_eq!(iter_for(2).len(), expected.len());
    for ((_, biome), (name, grass, leaves, water)) in iter_for(2).zip(expected) {
        assert_eq!(biome.name, name);
        assert_eq!(biome.grass_color, grass);
        assert_eq!(biome.leaves_color, leaves);
        assert_eq!(biome.water_color, water);
    }
}

#[test]
fn biome_tree_recipes_match_original_specification() {
    use world::biomes::{iter_for, TreeShape::*};
    let expected = [
        (0.03, Round, [4, 6]),
        (0.0, None, [0, 0]),
        (0.32, Round, [6, 9]),
        (0.008, Broad, [4, 5]),
        (0.08, Cone, [6, 9]),
        (0.12, Round, [4, 6]),
        (0.0, None, [0, 0]),
        (0.0, None, [0, 0]),
        (0.0, None, [0, 0]),
        (0.0, None, [0, 0]),
        (0.0, None, [0, 0]),
        (0.01, Cone, [5, 7]),
        (0.0, None, [0, 0]),
    ];
    assert_eq!(iter_for(2).len(), expected.len());
    for ((_, b), recipe) in iter_for(2).zip(expected) {
        assert_eq!(
            (b.tree_density, b.tree_shape, b.tree_height),
            recipe,
            "{}",
            b.name
        );
    }
}

#[test]
fn original_ore_ids_textures_and_stone_properties() {
    let stone = info(STONE);
    for (id, name, texture) in [
        (COAL_ORE, "coal_ore", 23),
        (COPPER_ORE, "copper_ore", 24),
        (IRON_ORE, "iron_ore", 25),
        (GOLD_ORE, "gold_ore", 26),
    ] {
        assert_eq!(id, 45 + texture - 23);
        assert_eq!(parse_state(name), Some(id));
        assert_eq!(TEXTURES[texture as usize], name);
        let ore = info(id);
        assert_eq!(ore.model, stone.model);
        assert_eq!(ore.layer, stone.layer);
        assert_eq!(ore.occludes, stone.occludes);
        assert_eq!(ore.solid, stone.solid);
        assert_eq!(ore.opacity, 15);
        assert_eq!(ore.emission, 0);
        assert_eq!(ore.tex, [texture; 6]);
    }
}

#[test]
fn raw_metal_blocks_and_small_items_occupy_the_appended_ids() {
    use world::items::{self, ToolKind};
    let names = [
        "raw_iron",
        "raw_copper",
        "raw_gold",
        "iron_nugget",
        "copper_nugget",
        "gold_nugget",
        "charcoal",
        "flint",
        "clay_ball",
        "brick",
        "paper",
        "book",
        "bowl",
        "cookie",
        "mushroom_stew",
        "beetroot_soup",
        "golden_apple",
        "golden_carrot",
    ];
    for (id, name) in (705..=722).zip(names) {
        let item = items::info(id).unwrap();
        assert_eq!(item.name, name);
        assert_eq!(item.texture, Some(name));
        assert_eq!(item.block, None);
        let stew = matches!(name, "mushroom_stew" | "beetroot_soup");
        assert_eq!(item.max_stack, if stew { 1 } else { 64 });
        assert_eq!(
            item.remainder,
            if stew { items::by_name("bowl") } else { None }
        );
    }
    let blocks = ["raw_iron_block", "raw_copper_block", "raw_gold_block"];
    assert_eq!(&TEXTURES[453..456], &blocks);
    for (state, (item, (name, ore))) in
        (668..=670).zip((723..=725).zip(blocks.into_iter().zip([IRON_ORE, COPPER_ORE, GOLD_ORE])))
    {
        assert_eq!(parse_state(name), Some(state));
        let block = info(state);
        assert_eq!(block.model, Model::Cube);
        assert_eq!(block.layer, RenderLayer::Opaque);
        assert!(block.solid && block.occludes);
        assert_eq!(
            block.tex.map(|layer| TEXTURES[usize::from(layer)]),
            [name; 6]
        );
        assert_eq!(
            (block.tool, block.min_tier, block.dig_ticks),
            (Some(ToolKind::Pickaxe), info(ore).min_tier, Some(100))
        );
        assert_eq!(items::by_name(name), Some(item));
        assert_eq!(items::info(item).unwrap().block, Some(state));
        assert_eq!(items::mining_drop(state), Some(item));
    }
}

#[test]
fn new_wool_and_shears_are_appended_to_the_registries() {
    use world::items;

    assert_eq!(
        &TEXTURES[44..50],
        [
            "white_wool",
            "torch",
            "oak_leaves_dense",
            "gray_wool",
            "brown_wool",
            "black_wool"
        ]
    );
    let white = info(WHITE_WOOL);
    for (name, state, item, texture) in [
        ("gray_wool", 82, 79, 47),
        ("brown_wool", 83, 80, 48),
        ("black_wool", 84, 81, 49),
    ] {
        assert_eq!(parse_state(name), Some(state));
        assert_eq!(info(state).tex, [texture; 6]);
        assert!(is_full_opaque_cube(state));
        assert_eq!(info(state).dig_ticks, white.dig_ticks);
        assert_eq!(info(state).tool, white.tool);
        assert_eq!(info(state).min_tier, white.min_tier);
        assert_eq!(items::by_name(name), Some(item));
        assert_eq!(items::mining_drop(state), Some(item));
        assert_eq!(items::info(item).unwrap().block, Some(state));
        assert_eq!(items::info(item).unwrap().max_stack, 64);
    }
    assert_eq!(items::by_name("torch"), Some(78));
    let shears = items::info(82).unwrap();
    assert_eq!(
        (shears.name, shears.id, shears.max_stack, shears.durability),
        ("shears", 82, 1, Some(120))
    );
    assert_eq!((shears.texture, shears.tool), (Some("shears"), None));
    let recipe = world::recipes::RECIPES
        .iter()
        .find(|recipe| recipe.item == shears.id)
        .unwrap();
    let iron = items::by_name("iron_ingot").unwrap();
    let stick = items::by_name("stick").unwrap();
    assert_eq!(
        (
            recipe.width,
            recipe.height,
            recipe.table_only,
            recipe.item,
            recipe.count
        ),
        (3, 2, true, 82, 1)
    );
    assert_eq!(
        recipe.ingredients,
        [Item(iron), Empty, Item(iron), Empty, Item(stick), Empty]
    );
}

#[test]
fn chest_is_appended_with_its_mining_fuel_and_face_metadata() {
    use world::items;

    assert!(is_full_opaque_cube(CHEST));
    assert_eq!(properties(CHEST), []);
    let chest = info(CHEST);
    assert_eq!(chest.tool, Some(items::ToolKind::Axe));
    assert_eq!((chest.min_tier, chest.dig_ticks), (0, Some(50)));
    assert_eq!(
        chest.tex.map(|index| TEXTURES[index as usize]),
        [
            "chest_top",
            "chest_top",
            "chest_front",
            "chest_side",
            "chest_side",
            "chest_side",
        ]
    );
    assert_eq!(
        &TEXTURES[50..53],
        ["chest_top", "chest_side", "chest_front"]
    );
    assert_eq!(items::by_name("chest"), Some(83));
    assert_eq!(items::mining_drop(CHEST), Some(83));
    let item = items::info(83).unwrap();
    assert_eq!((item.block, item.fuel), (Some(CHEST), Some(320)));
}

#[test]
fn bed_is_appended_with_mining_stack_and_table_recipe() {
    use world::items;

    assert_eq!(BED, 86);
    assert_eq!(block(BED).unwrap().count, 8);
    let bed = info(BED);
    assert_eq!(bed.tool, Some(items::ToolKind::Axe));
    assert_eq!((bed.min_tier, bed.dig_ticks), (0, Some(10)));
    assert!(!bed.occludes && bed.solid && !bed.washes_away);
    assert_eq!(bed.opacity, 0);
    assert_eq!(
        bed.tex.map(|index| TEXTURES[index as usize]),
        [
            "oak_planks",
            "bed_feet_top",
            "bed_feet_side",
            "bed_feet_end",
            "bed_feet_side",
            "bed_feet_side",
        ]
    );
    assert_eq!(items::by_name("bed"), Some(84));
    let item = items::info(84).unwrap();
    assert_eq!(
        (item.block, item.max_stack, item.fuel),
        (Some(BED), 1, None)
    );
    for state in BED..BED + 8 {
        assert_eq!(items::mining_drop(state), Some(84));
        assert_eq!(items::for_block(state), Some(84));
    }
    let recipe = world::recipes::RECIPES
        .iter()
        .find(|recipe| recipe.item == 84)
        .unwrap();
    let wool = items::by_name("white_wool").unwrap();
    let planks = items::by_name("oak_planks").unwrap();
    assert_eq!(
        (recipe.width, recipe.height, recipe.table_only, recipe.count),
        (3, 2, true, 1)
    );
    assert_eq!(&recipe.ingredients[..3], &[Item(wool); 3]);
    for ingredient in &recipe.ingredients[3..] {
        let Group(members) = ingredient else {
            panic!("expected a plank group");
        };
        assert_eq!(*members, [planks, 121, 125, 129, 133, 137, 141, 145, 149]);
    }
}

#[test]
fn wetland_plants_resolve_states_and_items_by_name() {
    use world::items;

    let pad = parse_state("lily_pad").unwrap();
    let lily_item = items::by_name("lily_pad").unwrap();
    assert_eq!(block(pad).unwrap().count, 1);
    assert_eq!(info(pad).model, Model::LilyPad);
    assert!(is_solid(pad));
    assert!(!info(pad).washes_away);
    assert_eq!(
        items::info(lily_item).unwrap().texture,
        Some("waterlily_carried")
    );
    assert_eq!(items::mining_drop(pad), Some(lily_item));

    let vine_item = items::by_name("vine").unwrap();
    assert_eq!(
        items::info(vine_item).unwrap().texture,
        Some("vine_carried")
    );
    for (offset, facing) in ["north", "south", "west", "east"].into_iter().enumerate() {
        let name = format!("vine[facing={facing}]");
        let vine = parse_state(&name).unwrap();
        assert_eq!(state_name(vine), name);
        assert_eq!(block(vine).unwrap().count, 4);
        assert_eq!(info(vine).model, Model::Vine);
        assert_eq!(vine_face(vine), Some(offset + 2));
        assert_eq!(items::for_block(vine), Some(vine_item));
        assert_eq!(items::mining_drop(vine), None);
        assert!(!is_solid(vine));
    }
}

#[test]
fn cave_blocks_resolve_states_and_items_by_name() {
    use world::items::{self, ToolKind};

    for (stone_name, drop) in [
        ("coal_ore", "coal"),
        ("copper_ore", "raw_copper"),
        ("iron_ore", "raw_iron"),
        ("gold_ore", "raw_gold"),
        ("diamond_ore", "diamond"),
        ("emerald_ore", "emerald"),
    ] {
        let stone = parse_state(stone_name).unwrap();
        let deep = parse_state(&format!("deepslate_{stone_name}")).unwrap();
        let stone_info = info(stone);
        let deep_info = info(deep);
        assert_eq!(stone_info.tool, deep_info.tool);
        assert_eq!(stone_info.min_tier, deep_info.min_tier);
        assert_eq!(
            u32::from(deep_info.dig_ticks.unwrap()) * 2,
            u32::from(stone_info.dig_ticks.unwrap()) * 3
        );
        let drop = items::by_name(drop).unwrap();
        assert_eq!(items::mining_drop(stone), Some(drop));
        assert_eq!(items::mining_drop(deep), Some(drop));
    }

    let deepslate = parse_state("deepslate").unwrap();
    let cobbled = parse_state("cobbled_deepslate").unwrap();
    assert_eq!(
        u32::from(info(deepslate).dig_ticks.unwrap()) * 2,
        u32::from(info(STONE).dig_ticks.unwrap()) * 3
    );
    assert_eq!(info(deepslate).min_tier, info(STONE).min_tier);
    assert_eq!(info(deepslate).tool, Some(ToolKind::Pickaxe));
    assert_eq!(
        items::mining_drop(deepslate),
        items::by_name("cobbled_deepslate")
    );
    assert_eq!(
        items::mining_drop(cobbled),
        items::by_name("cobbled_deepslate")
    );
    assert_eq!(
        info(deepslate).tex[1],
        TEXTURES.iter().position(|n| *n == "deepslate_top").unwrap() as u16
    );
    assert!(info(deepslate).tex[2..]
        .iter()
        .all(|t| *t == info(deepslate).tex[0]));

    let dripstone = parse_state("dripstone_block").unwrap();
    let down = parse_state("pointed_dripstone[direction=down]").unwrap();
    let up = parse_state("pointed_dripstone[direction=up]").unwrap();
    let tip = items::by_name("pointed_dripstone").unwrap();
    assert_eq!(block(down).unwrap().count, 2);
    assert_eq!(info(down).model, Model::Cross);
    assert_eq!(info(up).model, Model::Cross);
    assert!(!is_solid(down) && !is_solid(up));
    assert!(collision_boxes(down, |_, _, _| AIR).is_empty());
    assert!(collision_boxes(up, |_, _, _| AIR).is_empty());
    assert!(info(down).dig_ticks < info(dripstone).dig_ticks);
    assert_eq!(info(down).tool, Some(ToolKind::Pickaxe));
    assert_eq!(info(down).min_tier, 0);
    assert_eq!(items::for_block(down), Some(tip));
    assert_eq!(items::for_block(up), Some(tip));
    assert_eq!(
        items::mining_drop(dripstone),
        items::by_name("dripstone_block")
    );

    let carpet = parse_state("moss_carpet").unwrap();
    let pad = parse_state("lily_pad").unwrap();
    assert!(matches!(info(carpet).model, Model::Boxes(_)));
    assert!(is_solid(carpet) && !occludes(carpet));
    assert_eq!(
        collision_boxes(carpet, |_, _, _| AIR),
        collision_boxes(pad, |_, _, _| AIR)
    );
    assert_eq!(items::mining_drop(carpet), items::by_name("moss_carpet"));

    let vine_body = parse_state("cave_vines[part=body]").unwrap();
    let vine_head = parse_state("cave_vines[part=head]").unwrap();
    assert_eq!(block(vine_body).unwrap().count, 2);
    assert_eq!(info(vine_body).model, Model::Cross);
    assert!(!is_solid(vine_body) && !is_solid(vine_head));
    assert!(collision_boxes(vine_head, |_, _, _| AIR).is_empty());
    assert_eq!(items::for_block(vine_body), None);
    assert_eq!(items::for_block(vine_head), None);
    assert_eq!(items::by_name("cave_vines"), None);
    assert_eq!(items::mining_drop(vine_body), None);
    assert_eq!(items::mining_drop(vine_head), None);

    let sculk = parse_state("sculk").unwrap();
    assert_eq!(info(sculk).tool, Some(ToolKind::Hoe));
    assert_eq!(info(sculk).min_tier, 0);
    assert_eq!(items::mining_drop(sculk), None);
    assert_eq!(items::for_block(sculk), None);
    let (hands, hand_drops) = items::mining(sculk, None).unwrap();
    let (hoe, hoe_drops) = items::mining(sculk, items::by_name("wooden_hoe")).unwrap();
    assert!(hand_drops && hoe_drops);
    assert!(hoe < hands);
}

#[test]
fn stripped_logs_append_vertical_cubes_with_matching_log_properties() {
    use world::items;

    let woods = [
        "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "cherry", "mangrove", "pale_oak",
    ];
    let texture_start = 435;
    assert_eq!(TEXTURES[texture_start - 1], "black_glazed_terracotta");
    for (offset, wood) in (0_u16..).zip(woods) {
        let state = 659 + offset;
        let item = 678 + offset;
        let original = parse_state(&format!("{wood}_log")).unwrap();
        let name = format!("stripped_{wood}_log");
        let stripped = info(state);
        assert_eq!(stripped.name, name);
        assert_eq!(block(state).unwrap().count, 1);
        assert!(properties(state).is_empty());
        assert_eq!(stripped.model, Model::Cube);
        assert_eq!(stripped.layer, RenderLayer::Opaque);
        assert!(stripped.solid && stripped.occludes && !stripped.falls);
        let log = info(original);
        assert_eq!(
            (stripped.tool, stripped.min_tier, stripped.dig_ticks),
            (log.tool, log.min_tier, log.dig_ticks)
        );
        let side = format!("{name}_side");
        let top = format!("{name}_top");
        let index = texture_start + 2 * usize::from(offset);
        assert_eq!(TEXTURES[index..index + 2], [side.as_str(), top.as_str()]);
        assert_eq!(
            stripped.tex.map(|layer| TEXTURES[usize::from(layer)]),
            [top.as_str(), &top, &side, &side, &side, &side]
        );
        assert_eq!(items::by_name(&name), Some(item));
        assert_eq!(items::for_block(state), Some(item));
        assert_eq!(items::mining_drop(state), Some(item));
        let log_item = *items::info(items::for_block(original).unwrap()).unwrap();
        let stripped_item = items::info(item).unwrap();
        assert_eq!(
            *stripped_item,
            items::ItemInfo {
                id: item,
                name: stripped.name,
                block: Some(state),
                ..log_item
            }
        );
    }
}

#[test]
fn building_materials_are_appended_cubes_with_the_expected_items_and_faces() {
    use world::items::{self, ToolKind};

    let check = |offset: usize, name: &str, faces: [&str; 6], tool, tier, ticks| {
        let state = 612 + offset as u16;
        let item = 631 + offset as u16;
        let block = info(state);
        assert_eq!(block.name, name);
        assert!(properties(state).is_empty(), "{name}");
        assert_eq!(block.model, Model::Cube, "{name}");
        assert_eq!(block.layer, RenderLayer::Opaque, "{name}");
        assert!(block.solid && block.occludes && !block.falls, "{name}");
        assert_eq!(
            (block.tool, block.min_tier, block.dig_ticks),
            (tool, tier, Some(ticks)),
            "{name}"
        );
        assert_eq!(
            block.tex.map(|layer| TEXTURES[usize::from(layer)]),
            faces,
            "{name}"
        );
        assert_eq!(items::by_name(name), Some(item));
        let item_info = items::info(item).unwrap();
        assert_eq!(item_info.block, Some(state));
        assert_eq!(item_info.max_stack, 64);
        assert_eq!(items::mining_drop(state), Some(item));
    };

    for (offset, (name, tier, ticks)) in [
        ("polished_deepslate", 1, 70),
        ("deepslate_bricks", 1, 70),
        ("deepslate_tiles", 1, 70),
        ("cracked_deepslate_bricks", 1, 70),
        ("cracked_deepslate_tiles", 1, 70),
        ("chiseled_deepslate", 1, 70),
        ("polished_tuff", 1, 70),
        ("tuff_bricks", 1, 70),
        ("chiseled_tuff", 1, 70),
        ("chiseled_tuff_bricks", 1, 70),
        ("packed_mud", 0, 30),
        ("mud_bricks", 1, 60),
        ("cut_sandstone", 1, 50),
        ("chiseled_sandstone", 1, 50),
        ("cut_red_sandstone", 1, 50),
        ("chiseled_red_sandstone", 1, 50),
        ("quartz_block", 1, 50),
        ("quartz_bricks", 1, 50),
        ("quartz_pillar", 1, 50),
        ("chiseled_quartz_block", 1, 50),
        ("smooth_quartz", 1, 50),
        ("prismarine", 1, 70),
        ("prismarine_bricks", 1, 70),
        ("dark_prismarine", 1, 70),
        ("glowstone", 0, 10),
        ("sea_lantern", 0, 10),
        ("cut_copper", 2, 100),
        ("chiseled_copper", 2, 100),
        ("emerald_block", 2, 100),
        ("bone_block", 1, 40),
        ("hay_block", 0, 10),
    ]
    .into_iter()
    .enumerate()
    {
        let tool = (!matches!(name, "glowstone" | "sea_lantern" | "hay_block"))
            .then_some(ToolKind::Pickaxe);
        let (bottom, top, side) = match name {
            "chiseled_tuff" => ("chiseled_tuff_top", "chiseled_tuff_top", name),
            "chiseled_tuff_bricks" => {
                ("chiseled_tuff_bricks_top", "chiseled_tuff_bricks_top", name)
            }
            "cut_sandstone" | "chiseled_sandstone" => ("sandstone_top", "sandstone_top", name),
            "cut_red_sandstone" | "chiseled_red_sandstone" => {
                ("redsandstone_top", "redsandstone_top", name)
            }
            "quartz_block" => (
                "quartz_block_bottom",
                "quartz_block_top",
                "quartz_block_side",
            ),
            "quartz_pillar" => (
                "quartz_pillar_top",
                "quartz_pillar_top",
                "quartz_pillar_side",
            ),
            "chiseled_quartz_block" => (
                "chiseled_quartz_block_top",
                "chiseled_quartz_block_top",
                "chiseled_quartz_block_side",
            ),
            "bone_block" => ("bone_block_top", "bone_block_top", "bone_block_side"),
            "hay_block" => ("hayblock_top", "hayblock_top", "hayblock_side"),
            _ => (name, name, name),
        };
        check(
            offset,
            name,
            [bottom, top, side, side, side, side],
            tool,
            tier,
            ticks,
        );
    }

    for (offset, color) in [
        "white",
        "orange",
        "magenta",
        "light_blue",
        "yellow",
        "lime",
        "pink",
        "gray",
        "light_gray",
        "cyan",
        "purple",
        "blue",
        "brown",
        "green",
        "red",
        "black",
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("{color}_glazed_terracotta");
        let texture = if color == "light_gray" {
            "silver_glazed_terracotta"
        } else {
            name.as_str()
        };
        check(
            31 + offset,
            &name,
            [texture; 6],
            Some(ToolKind::Pickaxe),
            1,
            60,
        );
    }
    for state in [GLOWSTONE, SEA_LANTERN] {
        assert_eq!(info(state).emission, 15);
    }
}

#[test]
fn natural_blocks_and_items_append_to_the_existing_registry() {
    use world::{items, smelting};

    for (id, name) in (670..=703).zip([
        "raw_gold_block",
        "cactus",
        "cactus_flower",
        "sugar_cane",
        "sweet_berry_bush[age=0]",
        "sweet_berry_bush[age=1]",
        "sweet_berry_bush[age=2]",
        "sweet_berry_bush[age=3]",
        "lilac[half=lower]",
        "lilac[half=upper]",
        "peony[half=lower]",
        "peony[half=upper]",
        "pink_petals",
        "wildflowers",
        "leaf_litter",
        "bush",
        "firefly_bush",
        "azalea",
        "flowering_azalea",
        "azalea_leaves[persistent=false]",
        "azalea_leaves[persistent=true]",
        "flowering_azalea_leaves[persistent=false]",
        "flowering_azalea_leaves[persistent=true]",
        "tube_coral_fan",
        "brain_coral_fan",
        "bubble_coral_fan",
        "fire_coral_fan",
        "horn_coral_fan",
        "amethyst_block",
        "budding_amethyst",
        "small_amethyst_bud",
        "medium_amethyst_bud",
        "large_amethyst_bud",
        "amethyst_cluster",
    ]) {
        assert_eq!(parse_state(name), Some(id));
        assert_eq!(state_name(id), name);
    }
    assert_eq!(COUNT, 704);

    for (id, name) in (732..=763).zip([
        "pufferfish",
        "cod_spawn_egg",
        "salmon_spawn_egg",
        "pufferfish_spawn_egg",
        "sugar_cane",
        "sugar",
        "sweet_berries",
        "amethyst_shard",
        "cactus",
        "cactus_flower",
        "lilac",
        "peony",
        "pink_petals",
        "wildflowers",
        "leaf_litter",
        "bush",
        "firefly_bush",
        "azalea",
        "flowering_azalea",
        "azalea_leaves",
        "flowering_azalea_leaves",
        "tube_coral_fan",
        "brain_coral_fan",
        "bubble_coral_fan",
        "fire_coral_fan",
        "horn_coral_fan",
        "amethyst_block",
        "budding_amethyst",
        "small_amethyst_bud",
        "medium_amethyst_bud",
        "large_amethyst_bud",
        "amethyst_cluster",
    ]) {
        assert_eq!(items::by_name(name), Some(id));
    }
    assert_eq!(items::ITEMS.last().unwrap().id, 763);
    assert_eq!(items::info(738).unwrap().block, Some(SWEET_BERRY_BUSH));
    assert_eq!(items::info(751).unwrap().block, Some(AZALEA_LEAVES + 1));
    assert_eq!(
        items::info(752).unwrap().block,
        Some(FLOWERING_AZALEA_LEAVES + 1)
    );
    assert_eq!(smelting::output(740), items::by_name("green_dye"));

    assert_eq!(collision_boxes(CACTUS, |_, _, _| AIR), [CACTUS_BOX]);
    assert!(!occludes(CACTUS));
    assert_eq!(info(LEAF_LITTER).tint, [true; 6]);
    assert_eq!(info(BUSH).tint, [true; 6]);
    assert_eq!(
        info(CACTUS).tex.map(|layer| TEXTURES[usize::from(layer)]),
        [
            "cactus_bottom",
            "cactus_top",
            "cactus_side",
            "cactus_side",
            "cactus_side",
            "cactus_side"
        ]
    );
    for (state, emission) in (SMALL_AMETHYST_BUD..=AMETHYST_CLUSTER).zip([1, 2, 4, 5]) {
        assert_eq!(info(state).emission, emission);
        assert_eq!(info(state).layer, RenderLayer::Cutout);
    }
}
