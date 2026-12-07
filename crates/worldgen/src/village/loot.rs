use super::{
    buildings::Kind, coordinate_hash, find_villages, roll, Bounds, Generator, TerrainGenerator,
    EXTENTS,
};

type Entry = (&'static str, u8, u8, u64);
const SLOTS: usize = 27;
const MAX_DRAWS: u64 = 6;

pub(super) fn table(kind: Kind) -> &'static [Entry] {
    match kind {
        Kind::Cottage => &[
            ("bread", 1, 4, 6),
            ("apple", 1, 3, 5),
            ("torch", 2, 5, 4),
            ("stick", 2, 6, 3),
            ("wheat_seeds", 2, 5, 2),
        ],
        Kind::LargeHouse => &[
            ("bread", 2, 5, 6),
            ("apple", 1, 4, 5),
            ("coal", 2, 5, 4),
            ("lantern", 1, 2, 2),
            ("string", 1, 4, 3),
            ("wheat", 2, 6, 4),
        ],
        Kind::MediumHouse => &[
            ("bread", 2, 6, 6),
            ("apple", 1, 3, 4),
            ("leather", 1, 4, 3),
            ("coal", 2, 6, 4),
            ("stick", 3, 8, 4),
        ],
        Kind::Church => &[
            ("torch", 4, 12, 8),
            ("bread", 2, 6, 7),
            ("lantern", 1, 2, 2),
            ("apple", 1, 4, 4),
            ("gold_ingot", 1, 2, 1),
        ],
        Kind::Toolsmith => &[
            ("iron_ingot", 2, 6, 8),
            ("iron_pickaxe", 1, 1, 2),
            ("iron_axe", 1, 1, 2),
            ("stone_pickaxe", 1, 1, 4),
            ("coal", 3, 9, 6),
            ("stick", 2, 8, 4),
        ],
        Kind::Hall => &[
            ("bookshelf", 1, 2, 2),
            ("bread", 2, 6, 6),
            ("lantern", 1, 2, 3),
            ("apple", 1, 4, 5),
            ("leather", 1, 3, 4),
        ],
        Kind::Farmhouse => &[
            ("wheat", 3, 12, 7),
            ("wheat_seeds", 2, 8, 6),
            ("carrot", 2, 7, 5),
            ("potato", 2, 7, 5),
            ("beetroot_seeds", 2, 7, 4),
            ("beetroot", 2, 7, 4),
        ],
        Kind::Pen | Kind::Stable => &[
            ("wheat", 3, 10, 7),
            ("leather", 1, 4, 5),
            ("feather", 1, 5, 4),
            ("wheat_seeds", 2, 6, 4),
            ("string", 1, 5, 3),
        ],
        Kind::Warehouse => &[
            ("coal", 3, 10, 6),
            ("stick", 4, 12, 6),
            ("bread", 2, 6, 5),
            ("string", 2, 6, 4),
            ("iron_ingot", 1, 4, 2),
            ("leather", 2, 5, 3),
        ],
        Kind::Stall => &[
            ("bread", 1, 5, 6),
            ("apple", 2, 6, 5),
            ("carrot", 2, 6, 5),
            ("string", 1, 4, 4),
            ("lantern", 1, 1, 2),
        ],
        Kind::Armorer => &[
            ("iron_ingot", 1, 5, 6),
            ("coal", 2, 6, 5),
            ("iron_helmet", 1, 1, 1),
        ],
        Kind::Weaponsmith => &[
            ("iron_ingot", 1, 4, 5),
            ("stick", 2, 8, 4),
            ("iron_sword", 1, 1, 1),
        ],
        Kind::Butcher => &[
            ("raw_porkchop", 2, 6, 6),
            ("cooked_chicken", 1, 3, 4),
            ("coal", 1, 4, 3),
        ],
        Kind::Cartographer => &[
            ("glass", 2, 5, 5),
            ("blue_wool", 1, 3, 3),
            ("torch", 2, 5, 4),
        ],
        Kind::Fletcher => &[
            ("arrow", 3, 12, 6),
            ("stick", 3, 9, 5),
            ("feather", 1, 4, 4),
        ],
        Kind::Library => &[
            ("bookshelf", 1, 2, 3),
            ("feather", 1, 4, 5),
            ("lantern", 1, 2, 4),
        ],
        Kind::Mason => &[
            ("stone_bricks", 2, 8, 5),
            ("smooth_stone", 2, 6, 4),
            ("chiseled_stone_bricks", 1, 2, 2),
        ],
        Kind::Tannery => &[
            ("leather", 2, 7, 6),
            ("leather_boots", 1, 1, 2),
            ("brown_wool", 1, 3, 3),
        ],
        Kind::FishingHut => &[
            ("string", 2, 8, 5),
            ("ink_sac", 1, 4, 4),
            ("water_bucket", 1, 1, 2),
        ],
        Kind::Shepherd => &[
            ("white_wool", 2, 6, 6),
            ("blue_wool", 1, 3, 3),
            ("wheat", 2, 6, 5),
        ],
        Kind::SmallField
        | Kind::LargeField
        | Kind::FlowerBed
        | Kind::Fountain
        | Kind::Watchtower => &[],
    }
}

/// Finds the generating building from the same terrain and layout used by
/// chunk generation. Unknown positions and watchtowers have no loot.
pub fn chest_loot(seed: i64, [x, y, z]: [i32; 3]) -> Vec<(usize, &'static str, u8)> {
    let terrain = TerrainGenerator::for_generator(Generator::Terrain2VillagesV2, seed).unwrap();
    terrain.chest_loot([x, y, z])
}

impl TerrainGenerator {
    /// Initial contents for the generated village chest at this position.
    pub fn chest_loot(&self, [x, y, z]: [i32; 3]) -> Vec<(usize, &'static str, u8)> {
        match self.generator() {
            Generator::Terrain2Villages => {
                return crate::village_v1::chest_loot(self.seed, [x, y, z])
            }
            Generator::Terrain2VillagesV2 | Generator::Terrain2Wild => {}
            _ => return Vec::new(),
        }
        let mut surface = self.surface_sampler();
        for village in find_villages(self, Bounds::square([x, z], EXTENTS[2]), None, &mut surface) {
            let [vx, _, vz] = village.center;
            let relative = [x - vx, z - vz];
            if !Bounds::square([0, 0], village.extent()).contains(relative) {
                continue;
            }
            let layout = village.layout(self, &mut surface);
            if !layout.viable {
                continue;
            }
            for lot in &layout.lots {
                if lot.chests().iter().any(|&p| lot.column(p) == relative)
                    && village.floor(lot, &mut surface) == Some(y - 1)
                {
                    return draw(self.seed, [x, y, z], lot.kind);
                }
            }
        }
        Vec::new()
    }
}

pub(super) fn draw(seed: i64, [x, y, z]: [i32; 3], kind: Kind) -> Vec<(usize, &'static str, u8)> {
    let mut entries = table(kind).to_vec();
    if entries.is_empty() {
        return Vec::new();
    }
    let key = roll(coordinate_hash(seed, x, z), u64::from(y as u32) + (1 << 32));
    let limit = MAX_DRAWS.min(entries.len() as u64);
    let draws = 3 + roll(key, 0) % (limit - 2);
    let mut slots = std::array::from_fn::<_, SLOTS, _>(|slot| slot);
    let mut result = Vec::with_capacity(draws as usize);
    for draw in 0..draws {
        let total: u64 = entries.iter().map(|entry| entry.3).sum();
        let mut ticket = roll(key, 1 + draw) % total;
        let item = entries
            .iter()
            .position(|entry| {
                if ticket < entry.3 {
                    true
                } else {
                    ticket -= entry.3;
                    false
                }
            })
            .unwrap();
        let (name, min, max, _) = entries.remove(item);
        let count = min + (roll(key, 1 + 2 * MAX_DRAWS + draw) % u64::from(max - min + 1)) as u8;
        let index = draw as usize;
        let slot = index + (roll(key, 1 + MAX_DRAWS + draw) % (SLOTS - index) as u64) as usize;
        slots.swap(index, slot);
        result.push((slots[index], name, count));
    }
    result.sort_unstable_by_key(|&(slot, _, _)| slot);
    result
}
