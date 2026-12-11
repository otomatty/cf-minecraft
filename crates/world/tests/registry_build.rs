use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

const BLOCKS: &str = include_str!("../../../data/registry/blocks.toml");
const BIOMES: &str = include_str!("../../../data/registry/biomes.toml");
const LOOT: &str = include_str!("../../../data/registry/loot.toml");
const TRADES: &str = include_str!("../../../data/registry/trades.toml");
const VILLAGE_PROFESSIONS: &str = include_str!("../../../data/registry/village_professions.toml");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn default_village_professions() -> &'static str {
    VILLAGE_PROFESSIONS.split_once("[[groups]]").unwrap().0
}

// Exercise the exact build pipeline without changing checked-in data.
fn generate_fixture(blocks: &str, biomes: &str) -> Result<String, String> {
    generate_items_fixture(
        blocks,
        biomes,
        include_str!("../../../data/registry/items.toml"),
    )
}

fn generate_items_fixture(blocks: &str, biomes: &str, items: &str) -> Result<String, String> {
    generate_recipes_fixture(
        blocks,
        biomes,
        items,
        include_str!("../../../data/registry/recipes.toml"),
    )
}
fn generate_recipes_fixture(
    blocks: &str,
    biomes: &str,
    items: &str,
    recipes: &str,
) -> Result<String, String> {
    generate_smelting_fixture(
        blocks,
        biomes,
        items,
        recipes,
        include_str!("../../../data/registry/smelting.toml"),
    )
}
fn generate_smelting_fixture(
    blocks: &str,
    biomes: &str,
    items: &str,
    recipes: &str,
    smelting: &str,
) -> Result<String, String> {
    generate_loot_fixture(blocks, biomes, items, recipes, smelting, LOOT)
}

fn generate_loot_fixture(
    blocks: &str,
    biomes: &str,
    items: &str,
    recipes: &str,
    smelting: &str,
    loot: &str,
) -> Result<String, String> {
    generate_trades_fixture(
        blocks,
        biomes,
        items,
        recipes,
        smelting,
        loot,
        (TRADES, default_village_professions()),
    )
}

fn generate_trades_fixture(
    blocks: &str,
    biomes: &str,
    items: &str,
    recipes: &str,
    smelting: &str,
    loot: &str,
    (trades, village_professions): (&str, &str),
) -> Result<String, String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../target/registry-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("blocks.toml"), blocks).unwrap();
    fs::write(dir.join("biomes.toml"), biomes).unwrap();
    fs::write(dir.join("items.toml"), items).unwrap();
    fs::write(dir.join("recipes.toml"), recipes).unwrap();
    fs::write(dir.join("smelting.toml"), smelting).unwrap();
    fs::write(dir.join("loot.toml"), loot).unwrap();
    fs::write(dir.join("trades.toml"), trades).unwrap();
    fs::write(dir.join("village_professions.toml"), village_professions).unwrap();
    let output = std::process::Command::new(env!("REGISTRY_BUILD_SCRIPT"))
        .arg("--registry-fixture")
        .arg(&dir)
        .arg(&dir)
        .output()
        .unwrap();
    let result = if output.status.success() {
        Ok(fs::read_to_string(dir.join("blocks.rs")).unwrap())
    } else {
        Err(String::from_utf8(output.stderr).unwrap())
    };
    fs::remove_dir_all(dir).unwrap();
    result
}

#[test]
fn data_errors_identify_the_problem() {
    for (from, to, message) in [
        ("name = \"stone\"", "name = \"air\"", "duplicate block air"),
        ("id = 1\n", "id = 0\n", "state ID collision or gap"),
        ("model = \"cross\"", "model = \"unknown\"", "unknown model"),
        ("opacity = 1\n", "opacity = 16\n", "opacity/emission"),
        (
            "name = \"stone\"",
            "name = \"stone\"\nwaterlogged = true",
            "waterlogged requires the cross model",
        ),
        (
            "texture = \"stone\"",
            "texture = \"missing\"",
            "unknown texture missing",
        ),
        (
            "texture = \"sunflower_top\"",
            "texture = \"missing\"",
            "sunflower: unknown texture missing",
        ),
        ("solid = false", "typo = false", "unknown field `typo`"),
        (
            "name = \"oak_slab\"",
            "name = \"oak_slab\"\nwashes_away = true",
            "oak_slab: washes_away requires a block without collision",
        ),
        (
            "name = \"oak_slab\"",
            "name = \"oak_slab\"\nfalls = true",
            "oak_slab: falls requires a solid cube",
        ),
        (
            "name = \"air\"",
            "name = \"air\"\nfalls = true",
            "air: falls requires a solid cube",
        ),
        (
            "textures = [",
            "textures = [\"stone\",",
            "duplicate texture stone",
        ),
        (
            "tint = [\"top\", \"side\"]",
            "tint = [\"typo\"]",
            "unknown tint face typo",
        ),
        (
            "texture = \"stone\"",
            "top = \"stone\"",
            "missing texture for bottom",
        ),
        (
            "type\", \"top",
            "type\", \"bottom",
            "duplicate state properties",
        ),
    ] {
        assert!(BLOCKS.contains(from), "fixture pattern not found: {from}");
        let error = generate_fixture(&BLOCKS.replacen(from, to, 1), BIOMES).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
    let error = generate_fixture(BLOCKS, &BIOMES.replace("grass_block", "missing")).unwrap_err();
    assert!(error.contains("unknown block missing"));
    let error = generate_fixture(BLOCKS, &BIOMES.replace("0.25", "1.25")).unwrap_err();
    assert!(error.contains("expected ordered range"));
}

#[test]
fn biome_recipes_validate_all_block_references_and_terrain_kinds() {
    for field in ["subsurface", "underwater", "slope"] {
        let from = format!(
            "{field} = \"{}\"",
            if field == "subsurface" {
                "dirt"
            } else if field == "underwater" {
                "sand"
            } else {
                "stone"
            }
        );
        let to = format!("{field} = \"missing\"");
        assert!(BIOMES.contains(&from));
        assert!(generate_fixture(BLOCKS, &BIOMES.replacen(&from, &to, 1))
            .unwrap_err()
            .contains("unknown block missing"));
    }
    assert!(
        generate_fixture(BLOCKS, &BIOMES.replace("depth = 3", "depth = 9"))
            .unwrap_err()
            .contains("depth must be <= 8")
    );
    assert!(generate_fixture(
        BLOCKS,
        &BIOMES.replacen("terrain = \"Land\"", "terrain = \"Unknown\"", 1)
    )
    .unwrap_err()
    .contains("unknown terrain kind"));
    assert!(generate_fixture(
        BLOCKS,
        &BIOMES.replace("terrain = \"Mountain\"", "terrain = \"Land\"")
    )
    .unwrap_err()
    .contains("missing terrain kind Mountain"));
    assert!(generate_fixture(BLOCKS, &BIOMES.replace("slope = \"stone\"\n", "")).is_ok());
}

#[test]
fn biome_generators_and_surface_recipes_are_validated() {
    for (from, to, message) in [
        (
            "generator = 3",
            "generator = 4",
            "generator must be 2, 3 or 6",
        ),
        ("min = 0.70", "min = 1.01", "patch min must be in 0..=1"),
        ("min = 0.62", "min = 0.81", "patches must be sorted by min"),
        ("weight = 1", "weight = 0", "tree weight must be >= 1"),
        (
            "shape = \"cone\", height",
            "shape = \"none\", height",
            "unknown tree shape",
        ),
        (
            "height = [5, 7], weight",
            "height = [5, 13], weight",
            "tree height must satisfy",
        ),
        (
            "wood = \"spruce\"",
            "wood = \"missing\"",
            "unknown block missing_log",
        ),
        ("big = 0.35", "big = -0.1", "tree big must be in 0..=1"),
        (
            "block = \"short_grass\", chance",
            "block = \"short_grass\", flowers = [\"allium\"], chance",
            "plant requires either block or nonempty flowers",
        ),
        (
            "chance = 0.18",
            "chance = 0.95",
            "total plant chance must be <= 1",
        ),
        (
            "chance = 0.18",
            "chance = -0.1",
            "plant chance must be in 0..=1",
        ),
        ("chance = 0.18", "chances = 0.18", "unknown field `chances`"),
        (
            "lily_pads = 0.12",
            "lily_pads = 1.01",
            "lily_pads chance must be in 0..=1",
        ),
        (
            "vines = 0.30",
            "vines = -0.1",
            "vines chance must be in 0..=1",
        ),
        (
            "water_plants = [{ block = \"seagrass\", chance = 0.15 }]",
            "water_plants = [{ flowers = [\"tube_coral\", \"short_grass\"], chance = 0.15 }]",
            "water_plants block short_grass must be waterlogged",
        ),
    ] {
        assert!(BIOMES.contains(from));
        let error = generate_fixture(BLOCKS, &BIOMES.replacen(from, to, 1)).unwrap_err();
        assert!(error.contains(message), "{from}: {error}");
    }
    for (from, to, message) in [
        (
            "terrain = \"Highland\"",
            "terrain = \"Land\"",
            "missing terrain kind Highland for generator 3",
        ),
        (
            "freeze = true",
            "freeze = false",
            "ice_floes requires freeze",
        ),
    ] {
        assert!(BIOMES.contains(from));
        let error = generate_fixture(BLOCKS, &BIOMES.replace(from, to)).unwrap_err();
        assert!(error.contains(message), "{from}: {error}");
    }
}

#[test]
fn biome_precipitation_is_required_and_validated() {
    assert!(generate_fixture(
        BLOCKS,
        &BIOMES.replacen("precipitation = \"rain\"\n", "", 1)
    )
    .unwrap_err()
    .contains("missing field `precipitation`"));
    assert!(generate_fixture(
        BLOCKS,
        &BIOMES.replacen("precipitation = \"rain\"", "precipitation = \"hail\"", 1)
    )
    .unwrap_err()
    .contains("unknown precipitation"));
    for (_, biome) in world::biomes::iter_for(2) {
        use world::biomes::Precipitation;
        let expected = match biome.name {
            "dry_sands" => Precipitation::None,
            "quiet_snow" | "silent_floe" | "shingle_edge" | "white_crest" => Precipitation::Snow,
            _ => Precipitation::Rain,
        };
        assert_eq!(biome.precipitation, expected, "{}", biome.name);
    }
}

#[test]
fn one_new_entry_adds_a_block_and_texture() {
    // Append to the atlas rather than inserting, keeping previous layer indices stable.
    let data = BLOCKS.replacen("\n]", "\n  \"test_clay\",\n]", 1);
    assert_ne!(data, BLOCKS);
    let id = world::blocks::COUNT;
    let data =
        format!("{data}\n[[blocks]]\nname = \"test_clay\"\nid = {id}\ndig_ticks = 12\ntexture = \"test_clay\"\n");
    let output = generate_fixture(&data, BIOMES).unwrap();
    assert!(output.contains(&format!("pub const TEST_CLAY: BlockState = {id};")));
    assert!(output.contains(&format!("pub const COUNT: BlockState = {};", id + 1)));
    let new_layer = world::blocks::TEXTURES.len();
    assert!(output.contains(&format!("tex: {:?}", [new_layer; 6])));
}

#[test]
fn toml_syntax_and_unicode_are_checked() {
    let escaped = BLOCKS.replacen("texture = \"stone\"", r#"texture = "\u0073tone""#, 1);
    assert_ne!(escaped, BLOCKS);
    assert_eq!(
        generate_fixture(&escaped, BIOMES).unwrap(),
        generate_fixture(BLOCKS, BIOMES).unwrap()
    );
    for data in [
        "legacy_count = 14\nlegacy_count = 14",
        "textures = [",
        "legacy_count = 01",
        "legacy_count = 1e",
        r#"textures = ["\uD800"]"#,
        r#"textures = ["\あ"]"#,
    ] {
        assert!(generate_fixture(data, BIOMES)
            .unwrap_err()
            .contains("blocks.toml"));
    }
}

#[test]
fn texture_and_tint_shorthands_resolve_in_face_order() {
    let id = world::blocks::COUNT;
    let data = format!(
        r#"{BLOCKS}
        [[blocks]]
        name = "test"
        id = {id}
        dig_ticks = 12
        texture = "stone"
        top = "grass_block_top"
        side = "grass_block_side"
        north = "dirt"
        east = "oak_log"
        tint = ["top", "side"]
    "#
    );
    let output = generate_fixture(&data, BIOMES).unwrap();
    assert!(output.contains(
        "name: \"test\", tex: [0, 1, 3, 2, 2, 8], tint: [false, true, true, true, true, true]"
    ));
    let data = format!("{BLOCKS}\n[[blocks]]\nname = 'test'\nid = {id}\ndig_ticks = 12\ntop = 'stone'\nbottom = 'dirt'\nside = 'sand'\ntint = true");
    let output = generate_fixture(&data, BIOMES).unwrap();
    assert!(output.contains(
        "name: \"test\", tex: [3, 0, 7, 7, 7, 7], tint: [true, true, true, true, true, true]"
    ));
}

#[test]
fn crop_states_resolve_their_overrides_and_hoes_build_as_tools() {
    use world::{blocks, items};
    let faces = |state| {
        blocks::info(state)
            .tex
            .map(|i| blocks::TEXTURES[i as usize])
    };
    for (state, top) in [
        (blocks::FARMLAND, "farmland_dry"),
        (blocks::MOIST_FARMLAND, "farmland_moist"),
    ] {
        assert_eq!(faces(state), ["dirt", top, "dirt", "dirt", "dirt", "dirt"]);
    }
    for (age, texture) in [
        "wheat_sprout",
        "wheat_sprout",
        "wheat_shoot",
        "wheat_shoot",
        "wheat_green",
        "wheat_green",
        "wheat_green",
        "wheat_ripe",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(faces(blocks::WHEAT + age as u16), [texture; 6]);
    }
    for (tier, name) in ["wooden_hoe", "stone_hoe", "copper_hoe", "iron_hoe"]
        .into_iter()
        .enumerate()
    {
        let item = items::info(items::by_name(name).unwrap()).unwrap();
        assert_eq!(item.id, 50 + tier as u16);
        assert_eq!(item.max_stack, 1);
        assert_eq!(
            item.tool,
            Some(items::Tool {
                kind: items::ToolKind::Hoe,
                tier: tier as u8 + 1,
                speed_override: None,
            })
        );
    }
    let invalid = BLOCKS.replace("top = \"farmland_moist\"", "top = \"missing\"");
    assert!(generate_fixture(&invalid, BIOMES)
        .unwrap_err()
        .contains("unknown texture missing"));
    let invalid = BLOCKS.replace("texture = \"wheat_ripe\"", "texture = \"missing\"");
    assert!(generate_fixture(&invalid, BIOMES)
        .unwrap_err()
        .contains("unknown texture missing"));
}

#[test]
fn swords_have_stable_item_definitions_and_mine_like_bare_hands() {
    use world::{blocks, items};

    for (id, name, tier, durability) in [
        (200, "wooden_sword", 1, 60),
        (201, "stone_sword", 2, 120),
        (202, "copper_sword", 3, 200),
        (203, "iron_sword", 4, 320),
        (204, "golden_sword", 3, 40),
        (205, "diamond_sword", 5, 1280),
    ] {
        assert_eq!(items::by_name(name), Some(id));
        let item = items::info(id).unwrap();
        assert_eq!(item.texture, Some(name));
        assert_eq!(item.block, None);
        assert_eq!(item.max_stack, 1);
        assert_eq!(item.durability, Some(durability));
        assert_eq!(
            item.tool,
            Some(items::Tool {
                kind: items::ToolKind::Sword,
                tier,
                speed_override: None,
            })
        );
        for state in 0..blocks::COUNT {
            assert_ne!(blocks::info(state).tool, Some(items::ToolKind::Sword));
            assert_eq!(
                items::mining(state, Some(id)),
                items::mining(state, None),
                "{name} on state {state}"
            );
        }
    }
}

#[test]
fn farming_preserves_existing_generated_block_entries() {
    let output = generate_fixture(BLOCKS, BIOMES).unwrap();
    let mut lines = output.lines();
    let mut hash = world::Fnv64::new();
    let mut add = |line: &str| {
        hash.bytes(line.as_bytes());
        hash.bytes(b"\n");
    };
    add(lines.next().unwrap());
    let textures = lines.next().unwrap().split_once(" = &[").unwrap().1;
    add(&textures.split(", ").take(36).collect::<Vec<_>>().join(", "));
    for line in lines.take(34) {
        add(line);
    }
    for (section, opener, count) in [
        ("static INFO: ", " = [", 52),
        ("static BLOCKS: ", " = &[", 34),
        ("static PROPERTIES: ", " = &[", 52),
    ] {
        let entries = output
            .split_once(section)
            .unwrap()
            .1
            .split_once(opener)
            .unwrap()
            .1;
        for line in entries.lines().take(count) {
            if line.starts_with("BlockInfo {") {
                assert!(line.contains("waterlogged: false, "));
                add(&line.replacen("waterlogged: false, ", "", 1));
            } else {
                add(line);
            }
        }
    }
    // Fingerprint of the original atlas prefix, state constants, metadata and
    // properties, including the falls and washes_away fields.
    assert_eq!(hash.finish(), 0xd7b9_19b7_4709_cce3);
}

#[test]
fn omitted_defaults_match_explicit_values() {
    let explicit = BLOCKS.replacen(
        "name = \"stone\"\ndrop = \"cobblestone\"\ntool = \"pickaxe\"\nmin_tier = 1\ndig_ticks = 70\nid = 1\ntexture = \"stone\"",
        "name = \"stone\"\ndrop = \"cobblestone\"\ntool = \"pickaxe\"\nmin_tier = 1\ndig_ticks = 70\nid = 1\ntexture = \"stone\"\nmodel = \"cube\"\nlayer = \"opaque\"\noccludes = true\nsolid = true\nfalls = false\ncull_same = false\nopacity = 15\nemission = 0\ntint = false", 1);
    assert_ne!(explicit, BLOCKS);
    assert_eq!(
        generate_fixture(BLOCKS, BIOMES).unwrap(),
        generate_fixture(&explicit, BIOMES).unwrap()
    );
}

#[test]
fn only_sand_red_sand_gravel_and_concrete_powder_fall() {
    use world::blocks;
    let falling: Vec<_> = (0..blocks::COUNT)
        .filter(|&state| blocks::info(state).falls)
        .collect();
    let mut expected = vec![blocks::SAND, blocks::GRAVEL];
    expected.extend(blocks::WHITE_CONCRETE_POWDER..=blocks::BLACK_CONCRETE_POWDER);
    expected.push(blocks::RED_SAND);
    assert_eq!(falling, expected);
}

#[test]
fn biome_colors_are_required_rgb_bytes_and_unknown_fields_are_rejected() {
    for (field, value) in [
        ("grass_color", "[124, 184, 84]"),
        ("leaves_color", "[88, 152, 70]"),
        ("water_color", "[62, 128, 200]"),
    ] {
        let line = format!("{field} = {value}\n");
        assert!(BIOMES.contains(&line));
        let error = generate_fixture(BLOCKS, &BIOMES.replacen(&line, "", 1)).unwrap_err();
        assert!(
            error.contains(&format!("missing field `{field}`")),
            "{error}"
        );
        for invalid in ["[256, 0, 0]", "[-1, 0, 0]", "[0, 0]", "[0, 0, 0, 0]"] {
            let error = generate_fixture(
                BLOCKS,
                &BIOMES.replacen(&line, &format!("{field} = {invalid}\n"), 1),
            )
            .unwrap_err();
            assert!(error.contains("biomes.toml"), "{error}");
        }
    }
    let error =
        generate_fixture(BLOCKS, &BIOMES.replacen("water_color", "water_colour", 1)).unwrap_err();
    assert!(error.contains("unknown field `water_colour`"), "{error}");
}

#[test]
fn tree_data_is_required_and_validated() {
    for line in [
        "tree_density = 0.03\n",
        "tree_shape = \"round\"\n",
        "tree_height = [4, 6]\n",
    ] {
        assert!(BIOMES.contains(line));
        let field = line.split(" =").next().unwrap();
        let error = generate_fixture(BLOCKS, &BIOMES.replacen(line, "", 1)).unwrap_err();
        assert!(
            error.contains(&format!("missing field `{field}`")),
            "{error}"
        );
    }
    for (from, to, message) in [
        (
            "tree_density = 0.03",
            "tree_density = -0.1",
            "tree_density must be in 0..=1",
        ),
        (
            "tree_density = 0.03",
            "tree_density = 1.1",
            "tree_density must be in 0..=1",
        ),
        (
            "tree_density = 0.03",
            "tree_density = nan",
            "tree_density must be in 0..=1",
        ),
        (
            "tree_shape = \"round\"",
            "tree_shape = \"unknown\"",
            "unknown tree_shape",
        ),
        (
            "tree_shape = \"round\"",
            "tree_shape = \"none\"",
            "none requires zero",
        ),
        (
            "tree_height = [0, 0]",
            "tree_height = [0, 1]",
            "none requires zero",
        ),
        (
            "tree_height = [4, 6]",
            "tree_height = [2, 6]",
            "tree_height must satisfy",
        ),
        (
            "tree_height = [4, 6]",
            "tree_height = [7, 6]",
            "tree_height must satisfy",
        ),
        (
            "tree_height = [4, 6]",
            "tree_height = [4, 13]",
            "tree_height must satisfy",
        ),
        (
            "tree_density = 0.03",
            "tree_densitty = 0.03",
            "unknown field `tree_densitty`",
        ),
    ] {
        let error = generate_fixture(BLOCKS, &BIOMES.replacen(from, to, 1)).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn armor_registry_validates_parts_defense_and_item_constraints() {
    let items = include_str!("../../../data/registry/items.toml");
    for (from, to, expected) in [
        (
            "slot = \"head\"",
            "slot = \"hand\"",
            "unknown armor slot hand",
        ),
        (
            "slot = \"head\", defense = 1",
            "slot = \"head\", defense = 0",
            "armor defense must be 1..=20",
        ),
        (
            "slot = \"head\", defense = 1",
            "slot = \"head\", defense = 21",
            "armor defense must be 1..=20",
        ),
        (
            "id = 210\nmax_stack = 1",
            "id = 210\nmax_stack = 2",
            "armor requires max_stack = 1",
        ),
        (
            "durability = 60\n\n[[items]]\nname = \"leather_chestplate\"",
            "\n[[items]]\nname = \"leather_chestplate\"",
            "armor requires durability",
        ),
        (
            "texture = \"leather_helmet\"",
            "texture = \"leather_helmet\"\ntool = { kind = \"sword\", tier = 1 }",
            "armor and tool cannot be combined",
        ),
        ("id = 211\n", "id = 210\n", "duplicate id 210"),
    ] {
        assert!(items.contains(from), "{from}");
        let error =
            generate_items_fixture(BLOCKS, BIOMES, &items.replacen(from, to, 1)).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn item_validation_and_optional_block() {
    let items = include_str!("../../../data/registry/items.toml");
    for (from, to, message) in [
        (
            "name = \"dirt\"",
            "name = \"stone\"",
            "duplicate item stone",
        ),
        ("id = 1\n", "id = 0\n", "must not be 0"),
        ("id = 2\n", "id = 1\n", "duplicate id 1"),
        (
            "block = \"stone\"",
            "block = \"missing\"",
            "unknown block missing",
        ),
        (
            "id = 1\n",
            "id = 1\nmax_stack = 0\n",
            "max_stack must be 1..=64",
        ),
        (
            "id = 1\n",
            "id = 1\nmax_stack = 65\n",
            "max_stack must be 1..=64",
        ),
    ] {
        let error =
            generate_items_fixture(BLOCKS, BIOMES, &items.replacen(from, to, 1)).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
    assert!(generate_items_fixture(
        BLOCKS,
        BIOMES,
        &items.replacen("block = \"stone\"", "texture = \"stone\"\nmax_stack = 7", 1)
    )
    .is_ok());
}

#[test]
fn mining_metadata_is_required_exclusive_and_bounded() {
    for replacement in [
        "",
        "dig_ticks = -1\n",
        "dig_ticks = 65536\n",
        "dig_ticks = 70\nunbreakable = true\n",
        "unbreakable = false\n",
    ] {
        assert!(
            generate_fixture(&BLOCKS.replacen("dig_ticks = 70\n", replacement, 1), BIOMES).is_err()
        );
    }
}

#[test]
fn tools_and_harvest_requirements_are_validated() {
    let items = include_str!("../../../data/registry/items.toml");
    for (from, to, message) in [
        ("max_stack = 1", "max_stack = 2", "tool max_stack must be 1"),
        ("block = \"stone\"", "", "block or texture required"),
        ("tier = 1", "tier = 0", "tool tier must be 1..=5"),
        ("tier = 1", "tier = 6", "tool tier must be 1..=5"),
        ("speed = 9", "speed = 0", "tool speed must be 1..=255"),
        ("speed = 9", "speed = 256", "invalid value"),
        ("speed = 9", "speed = -1", "invalid value"),
        (
            "kind = \"pickaxe\"",
            "kind = \"hammer\"",
            "unknown tool kind",
        ),
    ] {
        assert!(
            generate_items_fixture(BLOCKS, BIOMES, &items.replacen(from, to, 1))
                .unwrap_err()
                .contains(message)
        );
    }
    for (from, to) in [
        ("tool = \"pickaxe\"\n", ""),
        ("min_tier = 1", "min_tier = 6"),
        ("tool = \"pickaxe\"", "tool = \"hammer\""),
    ] {
        assert!(generate_fixture(&BLOCKS.replacen(from, to, 1), BIOMES).is_err());
    }
}

#[test]
fn crafting_recipe_validation() {
    let recipes = include_str!("../../../data/registry/recipes.toml");
    let items = include_str!("../../../data/registry/items.toml");
    for (from, to, message) in [
        ("oak_log", "missing", "unknown item"),
        ("item = \"stick\"", "item = \"missing\"", "unknown item"),
        ("count = 4", "count = 0", "invalid result count"),
        ("count = 4", "count = 65", "invalid result count"),
        ("[\"#\", \"#\"]", "[\"#\", \"##\"]", "unequal row lengths"),
        ("[\"#\", \"#\"]", "[\"?\", \"#\"]", "character missing"),
        ("key = {", "key = { \"x\" = \"oak_log\",", "unused key"),
        ("[\"oak_log\"]", "[]", "ingredients length"),
        ("\"#planks\"", "\"#missing\"", "unknown group missing"),
        (
            "planks = [\"oak_planks\"",
            "planks = [\"missing\"",
            "unknown item missing",
        ),
        ("[groups]", "[groups]\nunused = []", "empty group unused"),
        ("[\"#\", \"#\"]", "[\"####\"]", "pattern width"),
        (
            "[\"#\", \"#\"]",
            "[\"#\",\"#\",\"#\",\"#\"]",
            "pattern height",
        ),
    ] {
        assert!(recipes.contains(from));
        let error = generate_recipes_fixture(BLOCKS, BIOMES, items, &recipes.replacen(from, to, 1))
            .unwrap_err();
        assert!(error.contains(message), "{error}");
    }
    for duplicate in [
        "[[recipes]]\ningredients = [\"oak_log\"]\nresult = { item = \"stick\", count = 1 }",
        "[[recipes]]\npattern = [\" x\", \" x\"]\nkey = { x = \"#planks\" }\nresult = { item = \"stick\", count = 1 }",
        "[[recipes]]\ningredients = [\"cornflower\", \"oak_sapling\"]\nresult = { item = \"stick\", count = 1 }",
    ] {
        assert!(generate_recipes_fixture(BLOCKS,BIOMES,items,&format!("{recipes}\n{duplicate}")).unwrap_err().contains("duplicate recipe"));
    }
    let mixed = format!(
        "{recipes}\n[[recipes]]\ningredients = [\"#planks\", \"oak_planks\"]\nresult = {{ item = \"stick\", count = 1 }}"
    );
    generate_recipes_fixture(BLOCKS, BIOMES, items, &mixed).unwrap();
}

#[test]
fn mining_drop_references_must_name_an_existing_item() {
    for (replacement, message) in [
        ("drop = \"missing\"", "unknown drop item missing"),
        ("drop = \"\"", "unknown drop item"),
        ("drop = 4", "invalid type"),
    ] {
        let data = BLOCKS.replacen("drop = \"cobblestone\"", replacement, 1);
        assert_ne!(data, BLOCKS);
        let error = generate_fixture(&data, BIOMES).unwrap_err();
        assert!(error.contains("blocks.toml"), "{error}");
        assert!(error.contains(message), "{error}");
    }
    // The override may reference a non-block item as well.
    assert!(generate_fixture(
        &BLOCKS.replacen("drop = \"cobblestone\"", "drop = \"stick\"", 1),
        BIOMES
    )
    .is_ok());
}

#[test]
fn smelting_and_fuel_validation() {
    let items = include_str!("../../../data/registry/items.toml");
    let recipes = include_str!("../../../data/registry/recipes.toml");
    let smelting = include_str!("../../../data/registry/smelting.toml");
    for bad in [
        smelting.replace("copper_ore", "unknown"),
        smelting.replace("copper_ingot", "unknown"),
        format!("{smelting}{smelting}"),
    ] {
        assert!(generate_smelting_fixture(BLOCKS, BIOMES, items, recipes, &bad).is_err());
    }
    for value in ["0", "-1", "1.5", "4294967296"] {
        assert!(generate_items_fixture(
            BLOCKS,
            BIOMES,
            &items.replacen("fuel = 320", &format!("fuel = {value}"), 1)
        )
        .is_err());
    }
}

#[test]
fn loot_requires_known_mobs_blocks_and_items_and_an_ordered_range() {
    for (from, to, message) in [
        ("cow", "unknown", "unknown mob unknown"),
        ("dead_bush", "unknown", "unknown block unknown"),
        ("raw_beef", "unknown", "unknown item unknown"),
        ("max = 3", "max = 0", "min must be <= max"),
    ] {
        let error = generate_loot_fixture(
            BLOCKS,
            BIOMES,
            include_str!("../../../data/registry/items.toml"),
            include_str!("../../../data/registry/recipes.toml"),
            include_str!("../../../data/registry/smelting.toml"),
            &LOOT.replacen(from, to, 1),
        )
        .unwrap_err();
        assert!(error.contains("loot.toml:"), "{error}");
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn food_remainder_requires_a_known_item_food_and_a_single_item_stack() {
    let items = include_str!("../../../data/registry/items.toml");
    for (from, to, reason) in [
        (
            "remainder = \"bowl\"",
            "remainder = \"unknown_container\"",
            "unknown remainder item unknown_container",
        ),
        (
            "food = 6\nmax_stack = 1\nremainder",
            "max_stack = 1\nremainder",
            "remainder requires food",
        ),
        (
            "max_stack = 1\nremainder",
            "max_stack = 2\nremainder",
            "remainder requires max_stack = 1",
        ),
    ] {
        assert!(items.contains(from));
        let error =
            generate_items_fixture(BLOCKS, BIOMES, &items.replacen(from, to, 1)).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn durability_requires_a_single_item_stack_and_a_nonzero_u16() {
    let items = include_str!("../../../data/registry/items.toml");
    let error = generate_items_fixture(
        BLOCKS,
        BIOMES,
        &items.replacen("id = 1\n", "id = 1\ndurability = 48\n", 1),
    )
    .unwrap_err();
    assert!(
        error.contains("durability requires max_stack = 1"),
        "{error}"
    );
    for value in ["0", "65536", "-1", "1.5"] {
        let error = generate_items_fixture(
            BLOCKS,
            BIOMES,
            &items.replacen("durability = 48", &format!("durability = {value}"), 1),
        )
        .unwrap_err();
        assert!(error.contains("items.toml"), "{error}");
    }
    assert!(generate_items_fixture(
        BLOCKS,
        BIOMES,
        &items.replacen("durability = 48", "durability = 65535", 1)
    )
    .is_ok());
    let error = generate_items_fixture(
        BLOCKS,
        BIOMES,
        &items.replacen("durability = 48", "durabilitty = 48", 1),
    )
    .unwrap_err();
    assert!(error.contains("unknown field `durabilitty`"), "{error}");
}

#[test]
fn trades_reject_unknown_items_and_invalid_counts() {
    for (from, to, message) in [
        (
            "item = \"coal\"",
            "item = \"missing\"",
            "unknown item missing",
        ),
        (
            "item = \"iron_helmet\"",
            "item = \"missing\"",
            "unknown item missing",
        ),
        ("count = 15", "count = 65", "invalid stack count"),
        ("max_uses = 12", "max_uses = 0", "positive use limit"),
        ("stage = 3", "stage = 2", "one stage 3 row"),
    ] {
        let error = generate_trades_fixture(
            BLOCKS,
            BIOMES,
            include_str!("../../../data/registry/items.toml"),
            include_str!("../../../data/registry/recipes.toml"),
            include_str!("../../../data/registry/smelting.toml"),
            LOOT,
            (&TRADES.replacen(from, to, 1), default_village_professions()),
        )
        .unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn village_professions_validate_weights_groups_and_biomes() {
    let defaults = default_village_professions();
    let weights = defaults.split_once("[default]").unwrap().1;
    let group = |name, biomes| {
        format!("\n[[groups]]\nname = \"{name}\"\nbiomes = [{biomes}]\n[groups.weights]{weights}")
    };
    let desert = group("desert", "\"dune_waste\"");
    let valid = format!("{defaults}{desert}");
    let generate = |professions: &str| {
        generate_trades_fixture(
            BLOCKS,
            BIOMES,
            include_str!("../../../data/registry/items.toml"),
            include_str!("../../../data/registry/recipes.toml"),
            include_str!("../../../data/registry/smelting.toml"),
            LOOT,
            (TRADES, professions),
        )
    };
    generate(&valid).unwrap();
    for (data, expected) in [
        (
            valid.replacen("armorer = 4", "armorer = 0", 1),
            "weight must be in 1..=10",
        ),
        (
            format!(
                "{defaults}{}",
                desert.replace("armorer = 4", "armorer = 11")
            ),
            "weight must be in 1..=10",
        ),
        (
            valid.replace("dune_waste", "missing"),
            "unknown biome missing",
        ),
        (
            valid.replace("dune_waste", "dry_sands"),
            "must be a generator 3 Land, Highland or Mountain biome",
        ),
        (
            valid.replace("dune_waste", "river_run"),
            "must be a generator 3 Land, Highland or Mountain biome",
        ),
        (
            format!("{valid}{}", group("other", "\"dune_waste\"")),
            "duplicate biome dune_waste",
        ),
        (
            format!("{valid}{}", group("desert", "\"tundra_flat\"")),
            "duplicate group name desert",
        ),
        (
            valid.replacen("armorer = 4\n", "", 1),
            "missing profession armorer",
        ),
        (format!("{valid}unknown = 4\n"), "unknown professions"),
    ] {
        let error = generate(&data).unwrap_err();
        assert!(
            error.contains("village_professions.toml:") && error.contains(expected),
            "{error}"
        );
    }
}

#[test]
fn village_professions_use_trade_order_and_default_for_unlisted_ids() {
    use world::{biomes::BIOMES, village_professions::weights};

    let id = |name| BIOMES.iter().position(|biome| biome.name == name).unwrap() as u16;
    assert_eq!(
        weights(id("dune_waste")),
        &[3, 3, 3, 3, 5, 2, 6, 9, 4, 1, 1, 4, 9]
    );
    assert_eq!(
        weights(id("flower_lea")),
        &[4, 4, 4, 5, 4, 4, 4, 4, 4, 4, 6, 6, 4]
    );
    assert_eq!(weights(u16::MAX), weights(id("flower_lea")));
}

#[test]
fn stonecutting_groups_building_materials_by_input_in_display_order() {
    use world::{items, recipes::STONECUTTING};

    let id = |name| items::by_name(name).unwrap();
    let cases: &[(&str, &[(&str, u8)])] = &[
        (
            "cobbled_deepslate",
            &[
                ("polished_deepslate", 1),
                ("deepslate_bricks", 1),
                ("deepslate_tiles", 1),
                ("chiseled_deepslate", 1),
            ],
        ),
        (
            "polished_deepslate",
            &[
                ("deepslate_bricks", 1),
                ("deepslate_tiles", 1),
                ("chiseled_deepslate", 1),
            ],
        ),
        ("deepslate_bricks", &[("deepslate_tiles", 1)]),
        (
            "tuff",
            &[
                ("polished_tuff", 1),
                ("tuff_bricks", 1),
                ("chiseled_tuff", 1),
                ("chiseled_tuff_bricks", 1),
            ],
        ),
        (
            "polished_tuff",
            &[("tuff_bricks", 1), ("chiseled_tuff_bricks", 1)],
        ),
        ("tuff_bricks", &[("chiseled_tuff_bricks", 1)]),
        (
            "sandstone",
            &[("cut_sandstone", 1), ("chiseled_sandstone", 1)],
        ),
        (
            "red_sandstone",
            &[("cut_red_sandstone", 1), ("chiseled_red_sandstone", 1)],
        ),
        (
            "quartz_block",
            &[
                ("quartz_bricks", 1),
                ("quartz_pillar", 1),
                ("chiseled_quartz_block", 1),
            ],
        ),
        ("prismarine", &[("prismarine_bricks", 1)]),
        ("copper_block", &[("cut_copper", 4), ("chiseled_copper", 4)]),
        ("cut_copper", &[("chiseled_copper", 1)]),
    ];
    for &(input, outputs) in cases {
        let mut entries = STONECUTTING.iter().filter(|&&(item, _)| item == id(input));
        let &(_, actual) = entries.next().unwrap();
        let expected: Vec<_> = outputs
            .iter()
            .map(|&(name, count)| (id(name), count))
            .collect();
        assert_eq!(actual, expected, "{input}");
        assert!(entries.next().is_none(), "{input}");
    }
}
