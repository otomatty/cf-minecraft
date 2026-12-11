//! Generated stable item definitions; block state IDs are a separate namespace.
use crate::{blocks, BlockState};

pub const EMPTY_MAP: u16 = 610;
pub const FILLED_MAP: u16 = 611;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Sword,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tool {
    pub kind: ToolKind,
    pub tier: u8,
    pub speed_override: Option<u8>,
}
impl Tool {
    pub fn speed(self) -> u32 {
        self.speed_override
            .map_or_else(|| [2, 4, 5, 6, 8][usize::from(self.tier - 1)], u32::from)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ArmorSlot {
    Head,
    Chest,
    Legs,
    Feet,
}

impl ArmorSlot {
    pub const ALL: [Self; 4] = [Self::Head, Self::Chest, Self::Legs, Self::Feet];

    pub fn accepts(self, item: u16) -> bool {
        armor(item).is_some_and(|armor| armor.slot == self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Armor {
    pub slot: ArmorSlot,
    pub defense: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemInfo {
    pub fuel: Option<u32>,
    pub food: Option<u8>,
    pub food_healing: Option<u8>,
    pub remainder: Option<u16>,
    pub compost_chance: Option<u8>,
    pub texture: Option<&'static str>,
    /// Wire ID of the mob created by a spawn egg.
    pub spawn_mob: Option<u8>,
    pub tool: Option<Tool>,
    pub armor: Option<Armor>,
    pub id: u16,
    pub name: &'static str,
    pub max_stack: u8,
    pub durability: Option<u16>,
    pub block: Option<BlockState>,
}

impl ItemInfo {
    pub fn accepts_damage(&self, damage: u16) -> bool {
        self.id == FILLED_MAP || self.durability.map_or(damage == 0, |max| damage < max)
    }
}

include!(concat!(env!("OUT_DIR"), "/items.rs"));
pub fn info(id: u16) -> Option<&'static ItemInfo> {
    ITEMS.iter().find(|item| item.id == id)
}
pub fn armor(id: u16) -> Option<Armor> {
    info(id).and_then(|item| item.armor)
}
pub fn food(item: u16) -> Option<u8> {
    info(item).and_then(|item| item.food)
}
pub fn by_name(name: &str) -> Option<u16> {
    ITEMS
        .iter()
        .find(|item| item.name == name)
        .map(|item| item.id)
}
pub fn for_block(state: BlockState) -> Option<u16> {
    if state >= blocks::COUNT {
        return None;
    }
    placed_item(state).or_else(|| explicit_mining_drop(state))
}

fn placed_item(state: BlockState) -> Option<u16> {
    ITEMS
        .iter()
        .find(|item| {
            item.block
                .is_some_and(|first| blocks::info(first).name == blocks::info(state).name)
        })
        .map(|item| item.id)
}
/// Default item produced by mining. The simulation handles random drops.
pub fn mining_drop(state: BlockState) -> Option<u16> {
    if state == blocks::AIR
        || !blocks::is_valid(state)
        || blocks::has_grass_seed_drops(state)
        || matches!(
            state,
            blocks::BUDDING_AMETHYST | blocks::SMALL_AMETHYST_BUD..=blocks::LARGE_AMETHYST_BUD
        )
        || (blocks::is_sweet_berry_bush(state) && state < blocks::SWEET_BERRY_BUSH + 2)
        || !block_loot(state).is_empty()
    {
        return None;
    }
    explicit_mining_drop(state).or_else(|| placed_item(state))
}

pub fn block_loot(state: BlockState) -> &'static [(u16, u8, u8)] {
    block_loot_by_name(blocks::info(state).name)
}

fn explicit_mining_drop(state: BlockState) -> Option<u16> {
    MINING_DROPS
        .iter()
        .find(|(name, _)| *name == blocks::info(state).name)
        .map(|(_, item)| *item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_ids_match_the_registry() {
        assert_eq!(by_name("empty_map"), Some(EMPTY_MAP));
        assert_eq!(by_name("filled_map"), Some(FILLED_MAP));
        for (id, texture) in [(EMPTY_MAP, "map_empty"), (FILLED_MAP, "map_filled")] {
            let item = info(id).unwrap();
            assert_eq!(
                (item.max_stack, item.block, item.durability),
                (64, None, None)
            );
            assert_eq!(item.texture, Some(texture));
        }
    }

    #[test]
    fn armor_has_stable_ids_parts_and_stats() {
        assert_eq!(by_name("leather"), Some(206));
        assert_eq!(info(206).unwrap().max_stack, 64);
        let mut id = 210;
        for (material, defenses, durabilities) in [
            ("leather", [1, 3, 2, 1], [60, 80, 70, 60]),
            ("copper", [2, 4, 3, 1], [110, 150, 140, 120]),
            ("iron", [2, 6, 4, 2], [170, 240, 220, 190]),
            ("golden", [2, 5, 3, 1], [50, 70, 65, 55]),
            ("diamond", [3, 8, 6, 3], [380, 540, 500, 440]),
        ] {
            for (index, kind) in ["helmet", "chestplate", "leggings", "boots"]
                .into_iter()
                .enumerate()
            {
                let name = format!("{material}_{kind}");
                let item = info(id).unwrap();
                assert_eq!(by_name(&name), Some(id));
                assert_eq!(item.texture, Some(name.as_str()));
                assert_eq!(item.max_stack, 1);
                assert_eq!(item.durability, Some(durabilities[index]));
                assert_eq!(item.tool, None);
                assert_eq!(
                    item.armor,
                    Some(Armor {
                        slot: ArmorSlot::ALL[index],
                        defense: defenses[index]
                    })
                );
                id += 1;
            }
        }
    }

    #[test]
    fn food_items_restore_their_configured_amounts() {
        assert_eq!(by_name("apple"), Some(49));
        assert_eq!(by_name("bread"), Some(56));
        assert_eq!(by_name("raw_beef"), Some(62));
        assert_eq!(by_name("cooked_beef"), Some(63));
        assert_eq!(by_name("raw_porkchop"), Some(64));
        assert_eq!(by_name("cooked_porkchop"), Some(65));
        assert_eq!(by_name("egg"), Some(66));
        assert_eq!(by_name("raw_chicken"), Some(67));
        assert_eq!(by_name("cooked_chicken"), Some(68));
        assert_eq!(by_name("feather"), Some(69));
        assert_eq!(by_name("white_wool"), Some(70));
        assert_eq!(by_name("raw_mutton"), Some(71));
        assert_eq!(by_name("cooked_mutton"), Some(72));
        assert_eq!(by_name("rotten_flesh"), Some(73));
        assert_eq!(by_name("gunpowder"), Some(76));
        assert_eq!(info(66).unwrap().max_stack, 16);
        assert_eq!(info(70).unwrap().block, Some(blocks::WHITE_WOOL));
        for (id, name) in (726..=732).zip([
            "fishing_rod",
            "cod",
            "cooked_cod",
            "salmon",
            "cooked_salmon",
            "tropical_fish",
            "pufferfish",
        ]) {
            assert_eq!(by_name(name), Some(id));
        }
        let rod = info(726).unwrap();
        assert_eq!((rod.max_stack, rod.durability), (1, Some(64)));
        for item in ITEMS {
            let expected = match item.id {
                49 | 73 | 721 => Some(4),
                56 | 99 | 728 => Some(5),
                62 | 64 | 97 => Some(3),
                63 | 65 | 105 => Some(8),
                67 | 71 | 100 | 102 | 718 | 727 | 729 | 735 => Some(2),
                68 | 72 | 592 | 719 | 720 | 722 | 730 => Some(6),
                98 | 731 | 732 => Some(1),
                _ => None,
            };
            assert_eq!(food(item.id), expected);
            assert_eq!(
                item.food_healing,
                match item.id {
                    592 => Some(2),
                    721 => Some(4),
                    _ => None,
                }
            );
        }
        assert_eq!(food(0), None);
    }

    #[test]
    fn mining_drop_overrides_only_the_harvested_item() {
        for (state, name) in [
            (blocks::STONE, "cobblestone"),
            (blocks::COBBLESTONE, "cobblestone"),
            (blocks::OAK_LOG, "oak_log"),
            (blocks::OAK_SLAB + 1, "oak_slab"),
            (blocks::FARMLAND, "dirt"),
            (blocks::MOIST_FARMLAND, "dirt"),
            (blocks::RIPE_WHEAT, "wheat_seeds"),
        ] {
            assert_eq!(mining_drop(state), by_name(name));
        }
        assert_eq!(mining_drop(blocks::AIR), None);
        assert_eq!(mining_drop(blocks::SHORT_GRASS), None);
        assert_eq!(mining_drop(blocks::COUNT), None);
        let stone = for_block(blocks::STONE).unwrap();
        assert_eq!(Some(stone), by_name("stone"));
        assert_eq!(info(stone).unwrap().block, Some(blocks::STONE));
    }

    #[test]
    fn every_non_air_state_has_the_expected_item() {
        assert_eq!(for_block(blocks::AIR), None);
        assert_eq!(for_block(blocks::COUNT), None);
        for state in 1..blocks::COUNT {
            if blocks::is_flowing_water(state) || blocks::is_flowing_lava(state) {
                assert_eq!(for_block(state), None);
                assert_eq!(mining_drop(state), None);
                continue;
            }
            if blocks::is_cave_vine(state) || state == blocks::SCULK {
                assert_eq!(for_block(state), None);
                assert_eq!(mining_drop(state), None);
                continue;
            }
            let id = for_block(state).unwrap();
            let name = match state {
                blocks::OAK_LEAVES | blocks::PLACED_OAK_LEAVES => "oak_leaves",
                state if blocks::is_farmland(state) => "dirt",
                state if blocks::is_wheat(state) => "wheat_seeds",
                state if blocks::is_sweet_berry_bush(state) => "sweet_berries",
                state if blocks::is_crop(state) => match blocks::crop_base(state).unwrap() {
                    blocks::CARROTS => "carrot",
                    blocks::POTATOES => "potato",
                    blocks::BEETROOTS => "beetroot_seeds",
                    blocks::MELON_VINE => "melon_seeds",
                    blocks::PUMPKIN_VINE => "pumpkin_seeds",
                    _ => unreachable!(),
                },
                blocks::KELP_PLANT => "kelp",
                state if blocks::torch_face(state).is_some() => "torch",
                _ => blocks::info(state).name,
            };
            assert_eq!(info(id).unwrap().name, name);
            assert_eq!(by_name(name), Some(id));
        }
        let leaves = by_name("oak_leaves").unwrap();
        assert_eq!(info(leaves).unwrap().block, Some(blocks::PLACED_OAK_LEAVES));
        assert_eq!(mining_drop(blocks::OAK_LEAVES), Some(leaves));
        assert_eq!(mining_drop(blocks::PLACED_OAK_LEAVES), Some(leaves));
    }
}

/// Shared integer mining rules. None means an invalid or unbreakable state.
/// u32 accommodates twice the largest registry u16 duration.
pub fn mining(state: BlockState, held: Option<u16>) -> Option<(u32, bool)> {
    if state >= blocks::COUNT {
        return None;
    }
    let block = blocks::info(state);
    let base = u32::from(block.dig_ticks?);
    let matching = held
        .and_then(info)
        .and_then(|item| item.tool)
        .filter(|tool| Some(tool.kind) == block.tool);
    let drops = block.min_tier == 0 || matching.is_some_and(|tool| tool.tier >= block.min_tier);
    if state == blocks::OBSIDIAN && !drops {
        return None;
    }
    let ticks = matching.map_or(base, |tool| base.div_ceil(tool.speed()));
    Some((if drops { ticks } else { ticks * 2 }, drops))
}

#[cfg(test)]
mod mining_tests {
    use super::*;

    #[test]
    fn tool_speed_defaults_and_gold_overrides() {
        for (material, tier, speed, durability) in [
            ("copper", 3, 5, 160),
            ("golden", 3, 9, 32),
            ("diamond", 5, 8, 1024),
        ] {
            for kind in ["pickaxe", "axe", "shovel", "hoe"] {
                let item = info(by_name(&format!("{material}_{kind}")).unwrap()).unwrap();
                let tool = item.tool.unwrap();
                assert_eq!(
                    (tool.tier, tool.speed(), item.durability),
                    (tier, speed, Some(durability))
                );
            }
        }
    }

    #[test]
    fn integer_mining_rules() {
        for (block, held, expected) in [
            (blocks::DIRT, None, Some((12, true))),
            (blocks::DIRT, Some("wooden_shovel"), Some((6, true))),
            (blocks::DIRT, Some("iron_axe"), Some((12, true))),
            (blocks::DIRT, Some("iron_hoe"), Some((12, true))),
            (blocks::FARMLAND, Some("wooden_shovel"), Some((6, true))),
            (blocks::STONE, None, Some((140, false))),
            (blocks::STONE, Some("wooden_axe"), Some((140, false))),
            (blocks::STONE, Some("wooden_pickaxe"), Some((35, true))),
            (blocks::IRON_ORE, Some("wooden_pickaxe"), Some((90, false))),
            (blocks::IRON_ORE, Some("stone_pickaxe"), Some((23, true))),
            (blocks::GOLD_ORE, Some("stone_pickaxe"), Some((46, false))),
            (blocks::GOLD_ORE, Some("copper_pickaxe"), Some((18, true))),
            (blocks::GRASS_BLOCK, Some("iron_shovel"), Some((3, true))),
            (blocks::RED_FLOWER, Some("iron_pickaxe"), Some((0, true))),
            (blocks::RED_FLOWER, None, Some((0, true))),
            (blocks::BEDROCK, None, None),
        ] {
            assert_eq!(mining(block, held.and_then(by_name)), expected);
        }
    }
}
