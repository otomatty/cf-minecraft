use serde::{de::DeserializeOwned, Deserialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Items {
    items: Vec<Item>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    name: String,
    id: u16,
    #[serde(default = "max_stack")]
    max_stack: u8,
    block: Option<String>,
    texture: Option<String>,
    spawn: Option<String>,
    tool: Option<Tool>,
    armor: Option<Armor>,
    durability: Option<u16>,
    fuel: Option<u32>,
    food: Option<u8>,
    food_healing: Option<u8>,
    remainder: Option<String>,
    compost_chance: Option<u8>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tool {
    kind: String,
    tier: u8,
    speed: Option<u8>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Armor {
    slot: String,
    defense: u8,
}

fn armor_definition(item: &Item, armor: &Armor) -> String {
    let slot = match armor.slot.as_str() {
        "head" => "Head",
        "chest" => "Chest",
        "legs" => "Legs",
        "feet" => "Feet",
        slot => panic!("items.toml: unknown armor slot {slot}"),
    };
    assert!(
        (1..=20).contains(&armor.defense),
        "items.toml: armor defense must be 1..=20"
    );
    assert!(
        item.max_stack == 1,
        "items.toml: armor requires max_stack = 1"
    );
    assert!(
        item.durability.is_some(),
        "items.toml: armor requires durability"
    );
    assert!(
        item.tool.is_none(),
        "items.toml: armor and tool cannot be combined"
    );
    format!(
        "Some(Armor {{ slot: ArmorSlot::{slot}, defense: {} }})",
        armor.defense
    )
}

fn tool_kind(s: &str) -> &'static str {
    match s {
        "pickaxe" => "Pickaxe",
        "axe" => "Axe",
        "shovel" => "Shovel",
        "hoe" => "Hoe",
        "sword" => "Sword",
        _ => panic!("registry: unknown tool kind {s}"),
    }
}
fn max_stack() -> u8 {
    64
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    legacy_count: u16,
    textures: Vec<String>,
    blocks: Vec<Block>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Block {
    drop: Option<String>,
    dig_ticks: Option<u16>,
    tool: Option<String>,
    #[serde(default)]
    min_tier: u8,
    #[serde(default)]
    unbreakable: bool,
    name: String,
    id: u16,
    #[serde(default = "cube")]
    model: String,
    #[serde(default = "opaque")]
    layer: String,
    occludes: Option<bool>,
    solid: Option<bool>,
    #[serde(default)]
    falls: bool,
    #[serde(default)]
    washes_away: bool,
    #[serde(default)]
    waterlogged: bool,
    cull_same: Option<bool>,
    opacity: Option<u8>,
    #[serde(default)]
    emission: u8,
    texture: Option<String>,
    backed_leaf_texture: Option<String>,
    detail: Option<String>,
    #[serde(alias = "up")]
    top: Option<String>,
    #[serde(alias = "down")]
    bottom: Option<String>,
    side: Option<String>,
    north: Option<String>,
    south: Option<String>,
    west: Option<String>,
    east: Option<String>,
    #[serde(default)]
    tint: Tint,
    #[serde(default)]
    states: Vec<State>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Tint {
    All(bool),
    Faces(Vec<String>),
}
impl Default for Tint {
    fn default() -> Self {
        Self::All(false)
    }
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    #[serde(default)]
    properties: Vec<(String, String)>,
    model: Option<String>,
    occludes: Option<bool>,
    opacity: Option<u8>,
    emission: Option<u8>,
    texture: Option<String>,
    surface: Option<String>,
    flower_textures: Option<[String; 2]>,
    #[serde(alias = "up")]
    top: Option<String>,
    #[serde(alias = "down")]
    bottom: Option<String>,
    north: Option<String>,
    south: Option<String>,
    west: Option<String>,
    east: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Biomes {
    biomes: Vec<Biome>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Biome {
    #[serde(default = "default_biome_generator")]
    generator: u8,
    #[serde(default = "default_climate_select")]
    climate_select: bool,
    precipitation: String,
    tree_density: f64,
    tree_shape: String,
    tree_height: [u8; 2],
    terrain: String,
    depth: u8,
    underwater: String,
    #[serde(default = "stone")]
    slope: String,
    #[serde(default)]
    freeze: bool,
    name: String,
    surface: String,
    subsurface: String,
    #[serde(deserialize_with = "rgb")]
    grass_color: [u8; 3],
    #[serde(deserialize_with = "rgb")]
    leaves_color: [u8; 3],
    #[serde(deserialize_with = "rgb")]
    water_color: [u8; 3],
    temperature: [f64; 2],
    humidity: [f64; 2],
    #[serde(default)]
    patches: Vec<BiomePatch>,
    #[serde(default)]
    bands: Vec<String>,
    #[serde(default)]
    ice_floes: bool,
    #[serde(default)]
    trees: Vec<BiomeTree>,
    #[serde(default)]
    plants: Vec<BiomePlant>,
    #[serde(default)]
    flora_plants: Vec<BiomePlant>,
    #[serde(default)]
    ground_cover: Vec<BiomeGroundCover>,
    #[serde(default)]
    cactus: Option<BiomeCactus>,
    #[serde(default)]
    coral_fans: Option<f64>,
    #[serde(default)]
    water_plants: Vec<BiomePlant>,
    /// Underwater top-layer patches used only by generator 6 (coral reefs).
    #[serde(default)]
    reef: Vec<BiomePatch>,
    #[serde(default)]
    kelp: Option<BiomeKelp>,
    lily_pads: Option<f64>,
    /// Bamboo stalks per column (generator 6): chance and height range.
    #[serde(default)]
    bamboo: Option<BiomeKelp>,
    vines: Option<f64>,
    #[serde(default)]
    pillars: Option<BiomePillars>,
    #[serde(default)]
    huge_mushrooms: Option<BiomeHugeMushrooms>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BiomeHugeMushrooms {
    chance: f64,
    height: [u8; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BiomePillars {
    /// Omitted: each block follows the biome's bands at its height.
    block: Option<String>,
    accent: Option<String>,
    #[serde(default)]
    accent_chance: f64,
    chance: f64,
    height: [u8; 2],
    radius: [u8; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BiomePatch {
    block: String,
    min: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BiomeTree {
    wood: String,
    shape: String,
    height: [u8; 2],
    weight: u16,
    #[serde(default)]
    big: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BiomePlant {
    block: Option<String>,
    flowers: Option<Vec<String>>,
    chance: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BiomeGroundCover {
    block: String,
    chance: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BiomeCactus {
    chance: f64,
    height: [u8; 2],
    flower: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BiomeKelp {
    chance: f64,
    height: [u8; 2],
}

fn default_biome_generator() -> u8 {
    2
}

fn default_climate_select() -> bool {
    true
}

fn tree_shape(name: &str) -> Option<&'static str> {
    match name {
        "round" => Some("Round"),
        "cone" => Some("Cone"),
        "broad" => Some("Broad"),
        _ => None,
    }
}

fn valid_tree_height([min, max]: [u8; 2]) -> bool {
    3 <= min && min <= max && max <= 12
}

fn rgb<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<[u8; 3], D::Error> {
    let channels = Vec::<u8>::deserialize(deserializer)?;
    channels
        .try_into()
        .map_err(|_| serde::de::Error::custom("expected exactly 3 RGB bytes"))
}

fn stone() -> String {
    "stone".into()
}
fn cube() -> String {
    "cube".into()
}
fn opaque() -> String {
    "opaque".into()
}
fn read<T: DeserializeOwned>(path: &Path) -> T {
    println!("cargo:rerun-if-changed={}", path.display());
    let data = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    toml::from_str(&data).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}
impl Block {
    fn texture_index(&self, name: &str, atlas: &[String]) -> u16 {
        atlas
            .iter()
            .position(|t| t == name)
            .unwrap_or_else(|| panic!("blocks.toml: {}: unknown texture {name}", self.name))
            as u16
    }

    fn textures(&self, state: &State, atlas: &[String]) -> [u16; 6] {
        // Validate even an overridden value, so a typo cannot hide behind a more specific face.
        for name in [
            &self.texture,
            &self.top,
            &self.bottom,
            &self.side,
            &self.north,
            &self.south,
            &self.west,
            &self.east,
            &state.texture,
            &state.top,
            &state.bottom,
            &state.north,
            &state.south,
            &state.west,
            &state.east,
        ]
        .into_iter()
        .flatten()
        {
            self.texture_index(name, atlas);
        }
        [
            state.bottom.as_ref().or(self.bottom.as_ref()),
            state.top.as_ref().or(self.top.as_ref()),
            state.north.as_ref().or(self.north.as_ref()),
            state.south.as_ref().or(self.south.as_ref()),
            state.west.as_ref().or(self.west.as_ref()),
            state.east.as_ref().or(self.east.as_ref()),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, face)| {
            let name = face
                .or(if i >= 2 { self.side.as_ref() } else { None })
                .or(state.texture.as_ref())
                .or(self.texture.as_ref())
                .unwrap_or_else(|| {
                    panic!(
                        "blocks.toml: {}: missing texture for {}",
                        self.name,
                        ["bottom", "top", "north", "south", "west", "east"][i]
                    )
                });
            self.texture_index(name, atlas)
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
    }
    fn tint(&self) -> [bool; 6] {
        match &self.tint {
            Tint::All(all) => [*all; 6],
            Tint::Faces(faces) => {
                let mut result = [false; 6];
                for face in faces {
                    let indices: &[usize] = match face.as_str() {
                        "bottom" | "down" => &[0],
                        "top" | "up" => &[1],
                        "north" => &[2],
                        "south" => &[3],
                        "west" => &[4],
                        "east" => &[5],
                        "side" => &[2, 3, 4, 5],
                        _ => panic!("blocks.toml: {}: unknown tint face {face}", self.name),
                    };
                    for &i in indices {
                        result[i] = true;
                    }
                }
                result
            }
        }
    }
}
fn identifier(s: &str) {
    assert!(
        s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
            && s.bytes()
                .enumerate()
                .all(|(i, c)| c.is_ascii_lowercase() || c == b'_' || (i > 0 && c.is_ascii_digit())),
        "registry: invalid name {s:?}; expected lowercase snake_case"
    );
}
fn model(s: &str) -> &'static str {
    match s {
        "cube" => "Model::Cube",
        "bottom_slab" => "Model::Boxes(&BOTTOM)",
        "top_slab" => "Model::Boxes(&TOP)",
        "cross" => "Model::Cross",
        "sunflower_top" => "Model::SunflowerTop",
        "stairs" => "Model::Stairs",
        "fence" => "Model::Fence",
        "torch" => "Model::Torch",
        "lily_pad" => "Model::LilyPad",
        "vine" => "Model::Vine",
        "bed" => "Model::Boxes(&BED_BOX)",
        "bamboo" => "Model::Boxes(&BAMBOO_BOX)",
        "cactus" => "Model::Boxes(&[CACTUS_BOX])",
        "carpet" => "Model::Boxes(&CARPET_BOX)",
        "bamboo_leaves" => "Model::BambooLeaves",
        "door" => "Model::Door",
        "lantern" => "Model::Lantern",
        "anvil" => "Model::Anvil",
        "bell" => "Model::Bell",
        "ladder" => "Model::Ladder",
        "grindstone" => "Model::Grindstone",
        "stonecutter" => "Model::Stonecutter",
        "lectern" => "Model::Lectern",
        "cauldron" => "Model::Cauldron",
        "brewing_stand" => "Model::BrewingStand",
        "composter" => "Model::Composter",
        _ => panic!("blocks.toml: unknown model {s:?}"),
    }
}
fn main() {
    // Integration tests run this same executable, keeping serde/toml build-only.
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() == 4 && args[1] == "--registry-fixture" {
        generate(Path::new(&args[2]), Path::new(&args[3]));
        return;
    }
    println!(
        "cargo:rustc-env=REGISTRY_BUILD_SCRIPT={}",
        std::env::current_exe().unwrap().display()
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/registry");
    let dest = std::env::var_os("OUT_DIR").unwrap();
    generate(&root, Path::new(&dest));
}

fn generate(root: &Path, dest: &Path) {
    let registry: Registry = read(&root.join("blocks.toml"));
    let mut names = BTreeSet::new();
    let textures = &registry.textures;
    let mut texture_names = BTreeSet::new();
    for t in textures {
        identifier(t);
        assert!(
            texture_names.insert(t),
            "blocks.toml: duplicate texture {t}"
        );
    }
    for b in &registry.blocks {
        assert!(
            b.unbreakable != b.dig_ticks.is_some(),
            "blocks.toml: {}: specify dig_ticks or unbreakable",
            b.name
        );
        assert!(b.min_tier <= 5, "blocks.toml: min_tier must be 0..=5");
        assert!(
            b.min_tier == 0 || b.tool.is_some(),
            "blocks.toml: min_tier requires tool"
        );
        if let Some(kind) = &b.tool {
            tool_kind(kind);
        }
        identifier(&b.name);
        model(&b.model);
        assert!(
            b.opacity.is_none_or(|v| v <= 15) && b.emission <= 15,
            "blocks.toml: {}: opacity/emission must be 0..=15",
            b.name
        );
        assert!(
            names.insert(b.name.as_str()),
            "blocks.toml: duplicate block {}",
            b.name
        );
        assert!(
            ![
                "count",
                "legacy_count",
                "textures",
                "info",
                "blocks",
                "properties",
                "bottom",
                "top",
                "plant",
                "full_box",
                "cardinal"
            ]
            .contains(&b.name.as_str()),
            "blocks.toml: reserved block name {}",
            b.name
        );
    }
    assert!(
        textures.len() <= u16::MAX as usize,
        "blocks.toml: too many textures"
    );
    let mut out = format!(
        "pub const LEGACY_COUNT: BlockState = {};\npub const TEXTURES: &[&str] = &{:?};\n",
        registry.legacy_count, textures
    );
    let mut infos = String::new();
    let mut props = String::new();
    let mut blocks = String::new();
    let mut backed_leaf_textures = String::new();
    let mut model_details = String::new();
    let mut contained_surfaces = String::new();
    let mut count = 0usize;
    let mut state_names = BTreeSet::new();
    for b in &registry.blocks {
        assert_eq!(
            b.id as usize, count,
            "blocks.toml: {}: state ID collision or gap (expected {count})",
            b.name
        );
        let default = [State::default()];
        let states = if b.states.is_empty() {
            &default[..]
        } else {
            &b.states
        };
        let tint = b.tint();
        let backed_leaf_tex = b
            .backed_leaf_texture
            .as_deref()
            .map(|name| b.texture_index(name, textures));
        let detail = b
            .detail
            .as_deref()
            .map(|name| b.texture_index(name, textures));
        let layer = match b.layer.as_str() {
            "opaque" => "Opaque",
            "cutout" => "Cutout",
            "translucent" => "Translucent",
            other => panic!("blocks.toml: {}: unknown layer {other}", b.name),
        };
        writeln!(
            out,
            "pub const {}: BlockState = {};",
            b.name.to_ascii_uppercase(),
            b.id
        )
        .unwrap();
        writeln!(
            blocks,
            "Block {{ name: {:?}, first: {}, count: {} }},",
            b.name,
            b.id,
            states.len()
        )
        .unwrap();
        for s in states {
            let tex = b.textures(s, textures);
            let m = s.model.as_deref().unwrap_or(&b.model);
            let sunflower_top = m == "sunflower_top";
            assert_eq!(
                sunflower_top,
                s.flower_textures.is_some(),
                "blocks.toml: {}: flower_textures are required exactly for sunflower_top",
                b.name
            );
            assert!(
                !sunflower_top || b.layer == "cutout",
                "blocks.toml: {}: sunflower_top requires the cutout layer",
                b.name
            );
            let model = if let Some([front, back]) = &s.flower_textures {
                let front = b.texture_index(front, textures);
                let back = b.texture_index(back, textures);
                format!("Model::SunflowerTop {{ front: {front}, back: {back} }}")
            } else {
                model(m).to_owned()
            };
            let occludes = s
                .occludes
                .or(b.occludes)
                .unwrap_or(m == "cube" && b.layer == "opaque");
            let solid = b.solid.unwrap_or(m != "cross" && !sunflower_top);
            assert!(
                !b.waterlogged || (b.model == "cross" && m == "cross" && !sunflower_top),
                "blocks.toml: {}: waterlogged requires the cross model",
                b.name
            );
            assert!(
                !b.waterlogged || (!b.washes_away && !solid && !occludes),
                "blocks.toml: {}: waterlogged blocks cannot be solid, occlude, or wash away",
                b.name
            );
            assert!(
                !b.falls || (m == "cube" && solid),
                "blocks.toml: {}: falls requires a solid cube",
                b.name
            );
            assert!(
                !b.washes_away || !solid,
                "blocks.toml: {}: washes_away requires a block without collision",
                b.name
            );
            let cull_same = b
                .cull_same
                .unwrap_or(m == "cube" && b.layer == "translucent");
            let opacity = if b.waterlogged {
                registry
                    .blocks
                    .iter()
                    .find(|block| block.name == "water")
                    .and_then(|water| water.opacity)
                    .expect("blocks.toml: waterlogged blocks require water opacity")
            } else {
                s.opacity
                    .or(b.opacity)
                    .unwrap_or(if occludes { 15 } else { 0 })
            };
            let emission = s.emission.unwrap_or(b.emission);
            assert!(
                opacity <= 15 && emission <= 15 && b.emission <= 15,
                "blocks.toml: {}: opacity/emission must be 0..=15",
                b.name
            );
            let mut keys = BTreeSet::new();
            for (key, value) in &s.properties {
                identifier(key);
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    identifier(value);
                }
                assert!(
                    keys.insert(key),
                    "blocks.toml: {}: duplicate property {key}",
                    b.name
                );
            }
            assert!(
                state_names.insert((b.name.clone(), s.properties.clone())),
                "blocks.toml: {}: duplicate state properties",
                b.name
            );
            // The shape algorithm's facing/half ordering is part of the model contract.
            if m == "stairs" {
                assert!(
                    states
                        .iter()
                        .all(|s| s.model.as_deref().unwrap_or(&b.model) == "stairs"),
                    "blocks.toml: {}: stairs cannot mix models",
                    b.name
                );
                let i = count - b.id as usize;
                assert!(
                    states.len() == 8
                        && s.properties
                            == [
                                (
                                    "facing".into(),
                                    ["north", "south", "west", "east"][i / 2].into()
                                ),
                                ("half".into(), ["bottom", "top"][i % 2].into())
                            ],
                    "blocks.toml: {}: stairs require 8 ordered facing/half states",
                    b.name
                );
            }
            if b.model == "vine" {
                let i = count - b.id as usize;
                assert!(
                    m == "vine"
                        && states.len() == 4
                        && s.properties
                            == [(
                                "facing".into(),
                                ["north", "south", "west", "east"][i].into()
                            )],
                    "blocks.toml: {}: vine requires 4 ordered facing states",
                    b.name
                );
            }
            let tool = b.tool.as_ref().map_or("None".into(), |kind| {
                format!("Some(crate::items::ToolKind::{})", tool_kind(kind))
            });
            writeln!(infos, "BlockInfo {{ tool: {tool}, min_tier: {}, dig_ticks: {:?}, model: {model}, layer: RenderLayer::{layer}, occludes: {}, solid: {}, falls: {}, washes_away: {}, waterlogged: {}, cull_same: {}, opacity: {opacity}, emission: {emission}, name: {:?}, tex: {tex:?}, tint: {:?} }},", b.min_tier, b.dig_ticks, occludes, solid, b.falls, b.washes_away, b.waterlogged, cull_same, b.name, tint).unwrap();
            if let Some(tex) = backed_leaf_tex {
                writeln!(backed_leaf_textures, "{count} => Some({tex}),").unwrap();
            }
            if let Some(tex) = detail {
                writeln!(model_details, "{count} => Some({tex}),").unwrap();
            }
            if let Some(surface) = &s.surface {
                let tex = b.texture_index(surface, textures);
                writeln!(contained_surfaces, "{count} => Some({tex}),").unwrap();
            }
            let pairs: Vec<_> = s
                .properties
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            writeln!(props, "&{pairs:?},").unwrap();
            count += 1;
        }
    }
    assert!(count <= u16::MAX as usize, "blocks.toml: too many states");
    assert!(
        registry.legacy_count as usize <= count,
        "blocks.toml: legacy_count exceeds COUNT"
    );
    assert!(
        registry
            .blocks
            .first()
            .is_some_and(|b| b.name == "air" && b.id == 0),
        "blocks.toml: first block must be air at ID 0"
    );
    writeln!(out, "pub const COUNT: BlockState = {count};\nstatic INFO: [BlockInfo; {count}] = [{infos}];\nstatic BLOCKS: &[Block] = &[{blocks}];\nstatic PROPERTIES: &[&[(&str, &str)]] = &[{props}];").unwrap();
    writeln!(
        out,
        "/// Alternate texture for a leaf face with another leaf directly behind it.
#[inline]
pub fn backed_leaf_texture(state: BlockState) -> Option<u16> {{
    match state {{
        {backed_leaf_textures}
        _ => None,
    }}
}}"
    )
    .unwrap();
    writeln!(
        out,
        "/// Material for an interior wall, blade, or cross.
pub fn model_detail(state: BlockState) -> Option<u16> {{
    match state {{ {model_details} _ => None }}
}}
/// Material for a state-dependent surface inside a container.
pub fn contained_surface_texture(state: BlockState) -> Option<u16> {{
    match state {{ {contained_surfaces} _ => None }}
}}"
    )
    .unwrap();
    fs::write(dest.join("blocks.rs"), out).unwrap();

    let items: Items = read(&root.join("items.toml"));
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut out = format!(
        "pub const COUNT: usize = {};\npub static ITEMS: &[ItemInfo] = &[\n",
        items.items.len()
    );
    let mut spawn_kinds = BTreeSet::new();
    for item in &items.items {
        identifier(&item.name);
        assert!(
            item.fuel.is_none_or(|v| v > 0),
            "items.toml: fuel must be positive"
        );
        assert!(
            item.food_healing
                .is_none_or(|value| item.food.is_some() && (1..=20).contains(&value)),
            "items.toml: food healing requires food and must be 1..=20"
        );
        assert!(
            item.food.is_none_or(|value| (1..=20).contains(&value)),
            "items.toml: food must be 1..=20"
        );
        let remainder = item.remainder.as_ref().map(|name| {
            assert!(item.food.is_some(), "items.toml: remainder requires food");
            assert!(
                item.max_stack == 1,
                "items.toml: remainder requires max_stack = 1"
            );
            items
                .items
                .iter()
                .find(|item| &item.name == name)
                .unwrap_or_else(|| panic!("items.toml: unknown remainder item {name}"))
                .id
        });
        assert!(
            item.compost_chance
                .is_none_or(|value| (1..=100).contains(&value)),
            "items.toml: compost_chance must be 1..=100"
        );
        assert!(
            names.insert(item.name.clone()),
            "items.toml: duplicate item {}",
            item.name
        );
        assert!(item.id != 0, "items.toml: item id must not be 0");
        assert!(ids.insert(item.id), "items.toml: duplicate id {}", item.id);
        assert!(
            (1..=64).contains(&item.max_stack),
            "items.toml: max_stack must be 1..=64"
        );
        assert!(
            item.block.is_some() || item.texture.is_some(),
            "items.toml: block or texture required"
        );
        if let Some(texture) = &item.texture {
            identifier(texture);
        }
        let tool = item.tool.as_ref().map_or("None".into(), |tool| {
            assert!(item.max_stack == 1, "items.toml: tool max_stack must be 1");
            assert!(
                (1..=5).contains(&tool.tier),
                "items.toml: tool tier must be 1..=5"
            );
            assert!(
                tool.speed != Some(0),
                "items.toml: tool speed must be 1..=255"
            );
            format!(
                "Some(Tool {{ kind: ToolKind::{}, tier: {}, speed_override: {:?} }})",
                tool_kind(&tool.kind),
                tool.tier,
                tool.speed
            )
        });
        let armor = item
            .armor
            .as_ref()
            .map_or("None".into(), |armor| armor_definition(item, armor));
        if let Some(durability) = item.durability {
            assert!(durability != 0, "items.toml: durability must be 1..=65535");
            assert!(
                item.max_stack == 1,
                "items.toml: durability requires max_stack = 1"
            );
        }
        let texture = item
            .texture
            .as_ref()
            .map_or("None".into(), |t| format!("Some({t:?})"));
        let spawn_mob = item.spawn.as_ref().map(|name| {
            let kind = MOB_NAMES
                .iter()
                .position(|&mob| mob == name)
                .unwrap_or_else(|| panic!("items.toml: unknown mob {name}"));
            assert!(
                spawn_kinds.insert(kind),
                "items.toml: duplicate spawn mob {name}"
            );
            assert!(
                item.block.is_none() && item.texture.is_some(),
                "items.toml: spawn eggs require a texture and cannot place a block"
            );
            u8::try_from(kind).unwrap()
        });
        let block = item.block.as_ref().map(|name| {
            let base = name.split_once('[').map_or(name.as_str(), |(base, _)| base);
            let block = registry
                .blocks
                .iter()
                .find(|b| b.name == base)
                .unwrap_or_else(|| panic!("items.toml: unknown block {name}"));
            if base == name {
                return block.id;
            }
            let offset = block
                .states
                .iter()
                .position(|state| {
                    let properties = state
                        .properties
                        .iter()
                        .map(|(key, value)| format!("{key}={value}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    *name == format!("{base}[{properties}]")
                })
                .unwrap_or_else(|| panic!("items.toml: unknown block state {name}"));
            block.id + u16::try_from(offset).unwrap()
        });
        writeln!(
            out,
            "ItemInfo {{ id: {}, name: {:?}, max_stack: {}, block: {:?}, texture: {texture}, spawn_mob: {spawn_mob:?}, tool: {tool}, armor: {armor}, fuel: {:?}, food: {:?}, food_healing: {:?}, remainder: {remainder:?}, compost_chance: {:?}, durability: {:?} }},",
            item.id, item.name, item.max_stack, block, item.fuel, item.food, item.food_healing, item.compost_chance, item.durability
        )
        .unwrap();
    }
    out.push_str("];\n");
    out.push_str("static MINING_DROPS: &[(&str, u16)] = &[\n");
    for block in &registry.blocks {
        if let Some(name) = &block.drop {
            let item = items
                .items
                .iter()
                .find(|item| &item.name == name)
                .unwrap_or_else(|| panic!("blocks.toml: {}: unknown drop item {name}", block.name));
            writeln!(out, "({:?}, {}),", block.name, item.id).unwrap();
        }
    }
    out.push_str("];\n");
    generate_loot(root, &mut out, &items.items, &registry.blocks);
    fs::write(dest.join("items.rs"), out).unwrap();

    generate_recipes(root, dest, &items.items);
    generate_smelting(root, dest, &items.items);
    generate_trades(root, dest, &items.items);

    let biomes: Biomes = read(&root.join("biomes.toml"));
    let mut names = BTreeSet::new();
    let mut out = String::from("pub const BIOMES: &[Biome] = &[\n");
    let kinds = [
        "Sea", "Shallows", "Beach", "Land", "Mountain", "DeepSea", "River", "Highland",
    ];
    // Generator 6 selects from the generator 3 biomes plus those added for 6.
    let mut ids_by_generator = [Vec::new(), Vec::new(), Vec::new()];
    for (id, b) in biomes.biomes.iter().enumerate() {
        let allowed_kinds = match b.generator {
            2 => &kinds[..5],
            3 | 6 => &kinds[..],
            _ => panic!("biomes.toml: {}: generator must be 2, 3 or 6", b.name),
        };
        assert!(
            allowed_kinds.contains(&b.terrain.as_str()),
            "biomes.toml: {}: unknown terrain kind {} for generator {}",
            b.name,
            b.terrain,
            b.generator
        );
        let id = u16::try_from(id).expect("biomes.toml: too many biomes");
        match b.generator {
            2 => ids_by_generator[0].push(id),
            3 => {
                ids_by_generator[1].push(id);
                ids_by_generator[2].push(id);
            }
            _ => ids_by_generator[2].push(id),
        }
        assert!(b.depth <= 8, "biomes.toml: depth must be <= 8");
        assert!(
            (0.0..=1.0).contains(&b.tree_density),
            "biomes.toml: tree_density must be in 0..=1"
        );
        let precipitation = match b.precipitation.as_str() {
            "none" => "None",
            "rain" => "Rain",
            "snow" => "Snow",
            _ => panic!("biomes.toml: {}: unknown precipitation", b.name),
        };
        let tree_shape = match b.tree_shape.as_str() {
            "none" => "None",
            name => tree_shape(name).expect("biomes.toml: unknown tree_shape"),
        };
        if tree_shape == "None" {
            assert!(
                b.tree_density == 0.0 && b.tree_height == [0, 0],
                "biomes.toml: none requires zero tree_density and tree_height"
            );
        } else {
            assert!(
                valid_tree_height(b.tree_height),
                "biomes.toml: tree_height must satisfy 3 <= min <= max <= 12"
            );
        }
        identifier(&b.name);
        assert!(
            names.insert(&b.name),
            "biomes.toml: duplicate biome {}",
            b.name
        );
        let find_block = |name: &str| {
            registry
                .blocks
                .iter()
                .find(|b| b.name == name)
                .unwrap_or_else(|| panic!("biomes.toml: {}: unknown block {name}", b.name))
        };
        let resolve = |name: &str| find_block(name).id;
        for range in [b.temperature, b.humidity] {
            assert!(
                range[0].is_finite()
                    && range[1].is_finite()
                    && range[0] >= 0.0
                    && range[1] <= 1.0
                    && range[0] <= range[1],
                "biomes.toml: {}: expected ordered range in 0..=1",
                b.name
            );
        }
        writeln!(out, "Biome {{ generator: {}, precipitation: Precipitation::{precipitation}, tree_density: {:?}, tree_shape: TreeShape::{tree_shape}, tree_height: {:?}, terrain: TerrainKind::{}, depth: {}, underwater: {}, slope: {}, freeze: {}, name: {:?}, surface: {}, subsurface: {}, grass_color: {:?}, leaves_color: {:?}, water_color: {:?}, temperature: {:?}, humidity: {:?},", b.generator, b.tree_density, b.tree_height, b.terrain, b.depth, resolve(&b.underwater), resolve(&b.slope), b.freeze, b.name, resolve(&b.surface), resolve(&b.subsurface), b.grass_color, b.leaves_color, b.water_color, b.temperature, b.humidity).unwrap();
        writeln!(out, "climate_select: {},", b.climate_select).unwrap();
        generate_biome_recipes(&mut out, b, find_block);
        out.push_str("},\n");
    }
    out.push_str("];\n");
    let mushroom_isle = biomes
        .biomes
        .iter()
        .position(|b| b.name == "mushroom_isle" && b.generator == 3 && !b.climate_select)
        .expect("biomes.toml: generator 3 requires mushroom_isle with climate_select = false");
    writeln!(out, "pub const MUSHROOM_ISLE: BiomeId = {mushroom_isle};").unwrap();
    for (generator, required_kinds, ids) in [
        (2, &kinds[..5], &ids_by_generator[0]),
        (3, &kinds[..], &ids_by_generator[1]),
        (6, &kinds[..], &ids_by_generator[2]),
    ] {
        for kind in required_kinds {
            assert!(
                ids.iter().any(|&id| {
                    let b = &biomes.biomes[usize::from(id)];
                    b.climate_select && b.terrain == *kind
                }),
                "biomes.toml: missing terrain kind {kind} for generator {generator}"
            );
        }
    }
    let [original, v2, wild] = ids_by_generator;
    writeln!(
        out,
        "const BIOME_IDS_BY_GENERATOR: [&[BiomeId]; 3] = [&{original:?}, &{v2:?}, &{wild:?}];"
    )
    .unwrap();
    fs::write(dest.join("biomes.rs"), out).unwrap();
    generate_village_professions(root, dest, &biomes.biomes);
}

fn generate_biome_recipes<'a>(out: &mut String, b: &Biome, find_block: impl Fn(&str) -> &'a Block) {
    let resolve = |name: &str| find_block(name).id;
    assert!(
        b.generator != 2
            || (b.patches.is_empty()
                && b.bands.is_empty()
                && !b.ice_floes
                && b.trees.is_empty()
                && b.plants.is_empty()
                && b.flora_plants.is_empty()
                && b.ground_cover.is_empty()
                && b.cactus.is_none()
                && b.coral_fans.is_none()
                && b.water_plants.is_empty()
                && b.reef.is_empty()
                && b.kelp.is_none()
                && b.lily_pads.is_none()
                && b.bamboo.is_none()
                && b.vines.is_none()
                && b.pillars.is_none()
                && b.huge_mushrooms.is_none()
                && b.climate_select),
        "biomes.toml: {}: extended surface recipes require generator 3 or 6",
        b.name
    );
    assert!(
        !b.ice_floes || b.freeze,
        "biomes.toml: {}: ice_floes requires freeze",
        b.name
    );
    assert!(
        b.trees.is_empty() || b.tree_density > 0.0,
        "biomes.toml: {}: trees requires positive tree_density",
        b.name
    );

    for (field, list) in [("patches", &b.patches), ("reef", &b.reef)] {
        writeln!(out, "{field}: &[").unwrap();
        let mut previous_min = 0.0;
        for patch in list {
            assert!(
                (0.0..=1.0).contains(&patch.min),
                "biomes.toml: {}: patch min must be in 0..=1",
                b.name
            );
            assert!(
                previous_min <= patch.min,
                "biomes.toml: {}: patches must be sorted by min",
                b.name
            );
            writeln!(
                out,
                "Patch {{ block: {}, min: {:?} }},",
                resolve(&patch.block),
                patch.min
            )
            .unwrap();
            previous_min = patch.min;
        }
        out.push_str("],\n");
    }

    let bands: Vec<_> = b.bands.iter().map(|name| resolve(name)).collect();
    writeln!(out, "bands: &{bands:?}, ice_floes: {},", b.ice_floes).unwrap();

    out.push_str("trees: &[\n");
    for tree in &b.trees {
        let shape = tree_shape(&tree.shape).unwrap_or_else(|| {
            panic!("biomes.toml: {}: unknown tree shape {}", b.name, tree.shape)
        });
        assert!(
            valid_tree_height(tree.height),
            "biomes.toml: {}: tree height must satisfy 3 <= min <= max <= 12",
            b.name
        );
        assert!(
            tree.weight >= 1,
            "biomes.toml: {}: tree weight must be >= 1",
            b.name
        );
        assert!(
            (0.0..=1.0).contains(&tree.big),
            "biomes.toml: {}: tree big must be in 0..=1",
            b.name
        );
        let log = resolve(&format!("{}_log", tree.wood));
        let leaves = resolve(&format!("{}_leaves", tree.wood));
        writeln!(
            out,
            "TreeKind {{ log: {log}, leaves: {leaves}, shape: TreeShape::{shape}, height: {:?}, weight: {}, big: {:?} }},",
            tree.height, tree.weight, tree.big
        )
        .unwrap();
    }
    out.push_str("],\n");

    generate_biome_plants(out, &b.name, "plants", &b.plants, resolve);
    generate_biome_plants(out, &b.name, "water_plants", &b.water_plants, |name| {
        let block = find_block(name);
        assert!(
            block.waterlogged,
            "biomes.toml: {}: water_plants block {name} must be waterlogged",
            b.name
        );
        block.id
    });

    generate_biome_plants(out, &b.name, "flora_plants", &b.flora_plants, resolve);
    out.push_str("ground_cover: &[\n");
    let mut total_chance = 0.0;
    for cover in &b.ground_cover {
        let block = resolve(&cover.block);
        assert!(
            matches!(
                cover.block.as_str(),
                "pink_petals" | "wildflowers" | "leaf_litter"
            ),
            "biomes.toml: {}: invalid ground_cover block {}",
            b.name,
            cover.block
        );
        assert!(
            (0.0..=1.0).contains(&cover.chance),
            "biomes.toml: {}: ground_cover chance must be in 0..=1",
            b.name
        );
        total_chance += cover.chance;
        writeln!(
            out,
            "GroundCover {{ block: {block}, chance: {:?} }},",
            cover.chance
        )
        .unwrap();
    }
    assert!(
        total_chance <= 1.0,
        "biomes.toml: {}: total ground_cover chance must be <= 1",
        b.name
    );
    out.push_str("],\n");
    if let Some(cactus) = &b.cactus {
        let [min, max] = cactus.height;
        assert!(
            (0.0..=1.0).contains(&cactus.chance) && (0.0..=1.0).contains(&cactus.flower),
            "biomes.toml: {}: cactus chances must be in 0..=1",
            b.name
        );
        assert!(
            1 <= min && min <= max && max <= 3,
            "biomes.toml: {}: cactus height must satisfy 1 <= min <= max <= 3",
            b.name
        );
        writeln!(
            out,
            "cactus: Some(Cactus {{ chance: {:?}, height: {:?}, flower: {:?} }}),",
            cactus.chance, cactus.height, cactus.flower
        )
        .unwrap();
    } else {
        out.push_str("cactus: None,\n");
    }

    for (field, chance) in [
        ("lily_pads", b.lily_pads),
        ("vines", b.vines),
        ("coral_fans", b.coral_fans),
    ] {
        let chance = chance.unwrap_or(0.0);
        assert!(
            (0.0..=1.0).contains(&chance),
            "biomes.toml: {}: {field} chance must be in 0..=1",
            b.name
        );
        writeln!(out, "{field}: {chance:?},").unwrap();
    }
    if let Some(kelp) = &b.kelp {
        let name = &b.name;
        let [min, max] = kelp.height;
        assert!(
            (0.0..=1.0).contains(&kelp.chance),
            "biomes.toml: {name}: kelp chance must be in 0..=1"
        );
        assert!(
            3 <= min && min <= max && max <= 24,
            "biomes.toml: {name}: kelp height must satisfy 3 <= min <= max <= 24"
        );
        writeln!(
            out,
            "kelp: Some(Kelp {{ chance: {:?}, height: {:?} }}),",
            kelp.chance, kelp.height
        )
        .unwrap();
    } else {
        out.push_str("kelp: None,\n");
    }
    if let Some(bamboo) = &b.bamboo {
        let name = &b.name;
        let [min, max] = bamboo.height;
        assert!(
            (0.0..=1.0).contains(&bamboo.chance),
            "biomes.toml: {name}: bamboo chance must be in 0..=1"
        );
        assert!(
            3 <= min && min <= max && max <= 20,
            "biomes.toml: {name}: bamboo height must satisfy 3 <= min <= max <= 20"
        );
        writeln!(
            out,
            "bamboo: Some(Kelp {{ chance: {:?}, height: {:?} }}),",
            bamboo.chance, bamboo.height
        )
        .unwrap();
    } else {
        out.push_str("bamboo: None,\n");
    }

    match &b.pillars {
        None => out.push_str("pillars: None,\n"),
        Some(p) => {
            let name = &b.name;
            assert!(
                (0.0..=1.0).contains(&p.chance) && (0.0..=1.0).contains(&p.accent_chance),
                "biomes.toml: {name}: pillar chances must be in 0..=1"
            );
            assert!(
                3 <= p.height[0] && p.height[0] <= p.height[1] && p.height[1] <= 24,
                "biomes.toml: {name}: pillar height must satisfy 3 <= min <= max <= 24"
            );
            assert!(
                p.radius[0] <= p.radius[1] && p.radius[1] <= 2,
                "biomes.toml: {name}: pillar radius must satisfy min <= max <= 2"
            );
            assert!(
                p.block.is_some() || !b.bands.is_empty(),
                "biomes.toml: {name}: pillars without block require bands"
            );
            assert!(
                p.accent.is_some() || p.accent_chance == 0.0,
                "biomes.toml: {name}: accent_chance requires accent"
            );
            let block = p.block.as_deref().map(resolve);
            let accent = p.accent.as_deref().map(resolve).unwrap_or(0);
            writeln!(
                out,
                "pillars: Some(Pillars {{ block: {block:?}, accent: {accent}, accent_chance: {:?}, chance: {:?}, height: {:?}, radius: {:?} }}),",
                p.accent_chance, p.chance, p.height, p.radius
            )
            .unwrap();
        }
    }
    match &b.huge_mushrooms {
        None => out.push_str("huge_mushrooms: None,\n"),
        Some(m) => {
            let name = &b.name;
            assert!(
                (0.0..=1.0).contains(&m.chance),
                "biomes.toml: {name}: huge mushroom chance must be in 0..=1"
            );
            assert!(
                3 <= m.height[0] && m.height[0] <= m.height[1] && m.height[1] <= 10,
                "biomes.toml: {name}: huge mushroom height must satisfy 3 <= min <= max <= 10"
            );
            writeln!(
                out,
                "huge_mushrooms: Some(HugeMushrooms {{ chance: {:?}, height: {:?} }}),",
                m.chance, m.height
            )
            .unwrap();
        }
    }
}

fn generate_biome_plants(
    out: &mut String,
    biome: &str,
    field: &str,
    plants: &[BiomePlant],
    resolve: impl Fn(&str) -> u16,
) {
    writeln!(out, "{field}: &[").unwrap();
    let mut total_chance = 0.0;
    for plant in plants {
        let blocks = match (&plant.block, &plant.flowers) {
            (Some(name), None) => vec![resolve(name)],
            (None, Some(names)) if !names.is_empty() => {
                names.iter().map(|name| resolve(name)).collect()
            }
            _ => panic!(
                "biomes.toml: {biome}: {field}: plant requires either block or nonempty flowers"
            ),
        };
        assert!(
            (0.0..=1.0).contains(&plant.chance),
            "biomes.toml: {biome}: {field}: plant chance must be in 0..=1"
        );
        total_chance += plant.chance;
        writeln!(
            out,
            "Plant {{ blocks: &{blocks:?}, chance: {:?} }},",
            plant.chance
        )
        .unwrap();
    }
    assert!(
        total_chance <= 1.0,
        "biomes.toml: {biome}: {field}: total plant chance must be <= 1"
    );
    out.push_str("],\n");
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipes {
    #[serde(default)]
    groups: BTreeMap<String, Vec<String>>,
    recipes: Vec<Recipe>,
    #[serde(default)]
    stonecutting: Vec<StonecuttingRecipe>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    pattern: Option<Vec<String>>,
    key: Option<BTreeMap<String, String>>,
    ingredients: Option<Vec<String>>,
    #[serde(default)]
    table_only: bool,
    result: RecipeResult,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeResult {
    item: String,
    count: u8,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StonecuttingRecipe {
    input: String,
    results: Vec<RecipeResult>,
}
fn generate_recipes(root: &Path, dest: &Path, items: &[Item]) {
    let recipes: Recipes = read(&root.join("recipes.toml"));
    let resolve = |name: &str| {
        items
            .iter()
            .find(|i| i.name == name)
            .unwrap_or_else(|| panic!("recipes.toml: unknown item {name}"))
    };
    let groups: BTreeMap<_, _> = recipes
        .groups
        .into_iter()
        .map(|(name, members)| {
            identifier(&name);
            assert!(!members.is_empty(), "recipes.toml: empty group {name}");
            let mut ids: Vec<_> = members.iter().map(|item| resolve(item).id).collect();
            ids.sort_unstable();
            ids.dedup();
            (name, ids)
        })
        .collect();
    // Canonicalize each ingredient by the set of items it accepts. The empty
    // set represents a blank square in a shaped recipe.
    let ingredient = |name: &str| match name.strip_prefix('#') {
        Some(group) => groups
            .get(group)
            .unwrap_or_else(|| panic!("recipes.toml: unknown group {group}"))
            .clone(),
        None => vec![resolve(name).id],
    };
    let mut seen = BTreeSet::new();
    let mut out = String::from("pub static RECIPES: &[Recipe] = &[\n");
    for recipe in recipes.recipes {
        let result = resolve(&recipe.result.item);
        assert!(
            (1..=result.max_stack).contains(&recipe.result.count),
            "recipes.toml: invalid result count"
        );
        let (width, height, mut cells) = if let Some(pattern) = recipe.pattern {
            assert!(
                recipe.ingredients.is_none(),
                "recipes.toml: mixed recipe kinds"
            );
            assert!(
                (1..=3).contains(&pattern.len()),
                "recipes.toml: pattern height"
            );
            let width = pattern[0].chars().count();
            assert!((1..=3).contains(&width), "recipes.toml: pattern width");
            let key = recipe.key.expect("recipes.toml: missing key");
            for ch in key.keys() {
                assert!(
                    ch.chars().count() == 1 && ch != " ",
                    "recipes.toml: invalid key"
                );
            }
            let mut used = BTreeSet::new();
            let mut cells = Vec::new();
            for row in &pattern {
                assert_eq!(
                    row.chars().count(),
                    width,
                    "recipes.toml: unequal row lengths"
                );
                for ch in row.chars() {
                    cells.push(if ch == ' ' {
                        Vec::new()
                    } else {
                        let ch = ch.to_string();
                        used.insert(ch.clone());
                        ingredient(
                            key.get(&ch)
                                .expect("recipes.toml: character missing from key"),
                        )
                    });
                }
            }
            assert_eq!(used.len(), key.len(), "recipes.toml: unused key");
            assert!(
                cells.iter().any(|cell| !cell.is_empty()),
                "recipes.toml: empty pattern"
            );
            // Canonical bounding rectangle also detects duplicates with outer padding.
            let xs: Vec<_> = (0..width)
                .filter(|&x| (0..pattern.len()).any(|y| !cells[y * width + x].is_empty()))
                .collect();
            let ys: Vec<_> = (0..pattern.len())
                .filter(|&y| (0..width).any(|x| !cells[y * width + x].is_empty()))
                .collect();
            let (left, right, top, bottom) = (xs[0], xs[xs.len() - 1], ys[0], ys[ys.len() - 1]);
            let cropped = (top..=bottom)
                .flat_map(|y| (left..=right).map(move |x| (y, x)))
                .map(|(y, x)| cells[y * width + x].clone())
                .collect();
            (right - left + 1, bottom - top + 1, cropped)
        } else {
            assert!(recipe.key.is_none(), "recipes.toml: shapeless key");
            let ingredients = recipe
                .ingredients
                .expect("recipes.toml: missing ingredients");
            assert!(
                (1..=9).contains(&ingredients.len()),
                "recipes.toml: ingredients length"
            );
            (
                0,
                0,
                ingredients
                    .iter()
                    .map(|i| ingredient(i))
                    .collect::<Vec<_>>(),
            )
        };
        if width == 0 {
            cells.sort_unstable();
        }
        assert!(
            seen.insert((width, height, cells.clone())),
            "recipes.toml: duplicate recipe"
        );
        let ingredients = cells
            .iter()
            .map(|cell| match cell.as_slice() {
                [] => "Ingredient::Empty".to_owned(),
                [item] => format!("Ingredient::Item({item})"),
                group => format!("Ingredient::Group(&{group:?})"),
            })
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(out,"Recipe {{ width: {width}, height: {height}, ingredients: &[{ingredients}], table_only: {}, item: {}, count: {} }},", recipe.table_only, result.id, recipe.result.count).unwrap();
    }
    out.push_str("];\n");
    out.push_str("pub const STONECUTTING: &[(u16, &[(u16, u8)])] = &[\n");
    let mut stone_inputs = BTreeSet::new();
    for recipe in recipes.stonecutting {
        let input = resolve(&recipe.input);
        assert!(
            stone_inputs.insert(input.id),
            "recipes.toml: duplicate stonecutting input"
        );
        assert!(
            (1..=7).contains(&recipe.results.len()),
            "recipes.toml: stonecutting allows up to seven options"
        );
        let mut outputs = BTreeSet::new();
        let results: Vec<_> = recipe
            .results
            .into_iter()
            .map(|result| {
                let output = resolve(&result.item);
                assert!(
                    output.id != input.id && outputs.insert(output.id),
                    "recipes.toml: duplicate or unchanged stonecutting result"
                );
                assert!(
                    (1..=output.max_stack).contains(&result.count),
                    "recipes.toml: invalid stonecutting result count"
                );
                (output.id, result.count)
            })
            .collect();
        writeln!(out, "({}, &{results:?}),", input.id).unwrap();
    }
    out.push_str("];\n");
    fs::write(dest.join("recipes.rs"), out).unwrap();
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Smelting {
    smelting: Vec<Smelt>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Smelt {
    input: String,
    output: String,
    #[serde(default)]
    blast_furnace: bool,
}
fn generate_smelting(root: &Path, dest: &Path, items: &[Item]) {
    let data: Smelting = read(&root.join("smelting.toml"));
    let mut seen = BTreeSet::new();
    let mut out = String::from("const RECIPES: &[(u16,u16,bool)] = &[\n");
    for r in data.smelting {
        let resolve = |name: &str| {
            items
                .iter()
                .find(|i| i.name == name)
                .unwrap_or_else(|| panic!("smelting.toml: unknown item {name}"))
                .id
        };
        let input = resolve(&r.input);
        let output = resolve(&r.output);
        assert!(seen.insert(input), "smelting.toml: duplicate input");
        writeln!(out, "({input}, {output}, {}),", r.blast_furnace).unwrap();
    }
    out.push_str("];\n");
    fs::write(dest.join("smelting.rs"), out).unwrap();
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LootTable {
    loot: Vec<LootEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LootEntry {
    mob: Option<String>,
    block: Option<String>,
    item: String,
    min: u8,
    max: u8,
}

const MOB_NAMES: &[&str] = &[
    "cow",
    "pig",
    "chicken",
    "sheep",
    "zombie",
    "skeleton",
    "creeper",
    "spider",
    "squid",
    "bat",
    "villager",
    "husk",
    "stray",
    "drowned",
    "cave_spider",
    "mooshroom",
    "glow_squid",
    "zombie_villager",
    "cod",
    "salmon",
    "pufferfish",
];

fn generate_loot(root: &Path, out: &mut String, items: &[Item], blocks: &[Block]) {
    let data: LootTable = read(&root.join("loot.toml"));
    let mut loot = vec![Vec::new(); MOB_NAMES.len()];
    let mut block_loot = BTreeMap::<_, Vec<_>>::new();
    for entry in data.loot {
        let item = items
            .iter()
            .find(|item| item.name == entry.item)
            .unwrap_or_else(|| panic!("loot.toml: unknown item {}", entry.item));
        assert!(entry.min <= entry.max, "loot.toml: min must be <= max");
        let drop = (item.id, entry.min, entry.max);
        match (entry.mob, entry.block) {
            (Some(mob), None) => {
                let kind = MOB_NAMES
                    .iter()
                    .position(|&name| name == mob)
                    .unwrap_or_else(|| panic!("loot.toml: unknown mob {mob}"));
                loot[kind].push(drop);
            }
            (None, Some(name)) => {
                assert!(
                    blocks.iter().any(|block| block.name == name),
                    "loot.toml: unknown block {name}"
                );
                assert!(
                    entry.max <= item.max_stack,
                    "loot.toml: block loot must fit in a stack"
                );
                block_loot.entry(name).or_default().push(drop);
            }
            _ => panic!("loot.toml: specify exactly one of mob or block"),
        }
    }
    for (name, entries) in MOB_NAMES.iter().zip(loot) {
        let name = name.to_ascii_uppercase();
        writeln!(
            out,
            "pub const {name}_LOOT: &[(u16, u8, u8)] = &{entries:?};"
        )
        .unwrap();
    }
    out.push_str("fn block_loot_by_name(name: &str) -> &'static [(u16, u8, u8)] { match name {\n");
    for (name, entries) in block_loot {
        writeln!(out, "{name:?} => &{entries:?},").unwrap();
    }
    out.push_str("_ => &[],\n}}\n");
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TradeRow {
    stage: u8,
    payment: Vec<RecipeResult>,
    result: RecipeResult,
    max_uses: u8,
}

const PROFESSIONS: [&str; 13] = [
    "armorer",
    "weaponsmith",
    "toolsmith",
    "butcher",
    "cartographer",
    "fletcher",
    "librarian",
    "stonemason",
    "leatherworker",
    "fisherman",
    "shepherd",
    "farmer",
    "cleric",
];

fn generate_trades(root: &Path, dest: &Path, items: &[Item]) {
    let mut data: BTreeMap<String, Vec<TradeRow>> = read(&root.join("trades.toml"));
    let mut out = String::new();
    for profession in PROFESSIONS {
        let rows = data
            .remove(profession)
            .unwrap_or_else(|| panic!("trades.toml: missing profession {profession}"));
        assert!(
            matches!(rows.iter().map(|row| row.stage).collect::<Vec<_>>().as_slice(),
                [1, 1, 2, 3] | [1, 1, 2, 2, 3]),
            "trades.toml: {profession}: expected two stage 1 rows, one or two stage 2 rows, and one stage 3 row"
        );
        writeln!(
            out,
            "pub const {}: &[Trade] = &[",
            profession.to_uppercase()
        )
        .unwrap();
        let resolve = |stack: &RecipeResult| {
            let item = items
                .iter()
                .find(|item| item.name == stack.item)
                .unwrap_or_else(|| {
                    panic!("trades.toml: {profession}: unknown item {}", stack.item)
                });
            assert!(
                (1..=item.max_stack).contains(&stack.count),
                "trades.toml: {profession}: invalid stack count for {}",
                stack.item
            );
            (item.id, stack.count)
        };
        for row in rows {
            assert!(
                (1..=2).contains(&row.payment.len()) && row.max_uses > 0,
                "trades.toml: {profession}: expected one or two payments and a positive use limit"
            );
            assert!(
                row.result.item == "emerald"
                    || row.payment.iter().any(|stack| stack.item == "emerald"),
                "trades.toml: {profession}: trade must use emeralds"
            );
            let first = resolve(&row.payment[0]);
            let second = row.payment.get(1).map_or_else(
                || "None".to_owned(),
                |stack| format!("Some({:?})", resolve(stack)),
            );
            let result = resolve(&row.result);
            writeln!(out, "Trade {{ stage: {}, payment: [Some({first:?}), {second}], result: {result:?}, max_uses: {} }},",
                row.stage, row.max_uses).unwrap();
        }
        out.push_str("];\n");
    }
    assert!(
        data.is_empty(),
        "trades.toml: unknown professions {:?}",
        data.keys()
    );
    fs::write(dest.join("trades.rs"), out).unwrap();
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VillageProfessions {
    default: BTreeMap<String, u8>,
    #[serde(default)]
    groups: Vec<VillageProfessionGroup>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VillageProfessionGroup {
    name: String,
    biomes: Vec<String>,
    weights: BTreeMap<String, u8>,
}

fn generate_village_professions(root: &Path, dest: &Path, biomes: &[Biome]) {
    let path = root.join("village_professions.toml");
    println!("cargo:rerun-if-changed={}", path.display());
    let source =
        fs::read_to_string(path).unwrap_or_else(|e| panic!("village_professions.toml: {e}"));
    let data: VillageProfessions =
        toml::from_str(&source).unwrap_or_else(|e| panic!("village_professions.toml: {e}"));
    let weights = |name: &str, mut map: BTreeMap<String, u8>| {
        let weights = PROFESSIONS.map(|profession| {
            let weight = map.remove(profession).unwrap_or_else(|| {
                panic!("village_professions.toml: {name}: missing profession {profession}")
            });
            assert!(
                (1..=10).contains(&weight),
                "village_professions.toml: {name}: {profession} weight must be in 1..=10"
            );
            weight
        });
        assert!(
            map.is_empty(),
            "village_professions.toml: {name}: unknown professions {:?}",
            map.keys()
        );
        weights
    };
    let defaults = weights("default", data.default);
    let mut out = String::from(
        "fn profile(biome: u16) -> (&'static str, &'static [u8; PROFESSIONS]) { match biome {\n",
    );
    let mut names = BTreeSet::new();
    let mut assigned_biomes = BTreeSet::new();
    for group in data.groups {
        let name = group.name;
        assert!(
            names.insert(name.clone()),
            "village_professions.toml: duplicate group name {name}"
        );
        let weights = weights(&name, group.weights);
        let mut ids = Vec::new();
        for biome in group.biomes {
            let (id, entry) = biomes
                .iter()
                .enumerate()
                .find(|(_, entry)| entry.name == biome)
                .unwrap_or_else(|| panic!("village_professions.toml: unknown biome {biome}"));
            assert!(
                entry.generator == 3 && matches!(entry.terrain.as_str(), "Land" | "Highland" | "Mountain"),
                "village_professions.toml: {biome} must be a generator 3 Land, Highland or Mountain biome"
            );
            assert!(
                assigned_biomes.insert(id),
                "village_professions.toml: duplicate biome {biome}"
            );
            ids.push(id.to_string());
        }
        if !ids.is_empty() {
            writeln!(out, "{} => ({name:?}, &{weights:?}),", ids.join(" | ")).unwrap();
        }
    }
    writeln!(out, "_ => (\"default\", &{defaults:?}),\n}}}}").unwrap();
    fs::write(dest.join("village_professions.rs"), out)
        .unwrap_or_else(|e| panic!("village_professions.toml: {e}"));
}
