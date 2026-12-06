use super::{
    buildings::Kind, coordinate_hash, find_villages, has_entrance, roll, Bounds, Generator, Layout,
    TerrainGenerator, EXTENTS,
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
        Kind::TwoStory => &[
            ("bread", 2, 5, 6),
            ("apple", 1, 4, 5),
            ("coal", 2, 5, 4),
            ("lantern", 1, 2, 2),
            ("string", 1, 4, 3),
            ("wheat", 2, 6, 4),
        ],
        Kind::Longhouse => &[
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
        Kind::Smithy => &[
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
        Kind::Farm => &[
            ("wheat", 3, 12, 7),
            ("wheat_seeds", 2, 8, 6),
            ("carrot", 2, 7, 5),
            ("potato", 2, 7, 5),
            ("beetroot_seeds", 2, 7, 4),
            ("beetroot", 2, 7, 4),
        ],
        Kind::Pen => &[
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
        Kind::Watchtower => &[],
    }
}

/// Finds the generating building from the same terrain and layout used by
/// chunk generation. Unknown positions and watchtowers have no loot.
pub fn chest_loot(seed: i64, [x, y, z]: [i32; 3]) -> Vec<(usize, &'static str, u8)> {
    let terrain = TerrainGenerator::for_generator(Generator::Terrain2, seed).unwrap();
    let mut surface = terrain.surface_sampler();
    for village in find_villages(
        &terrain,
        Bounds::square([x, z], EXTENTS[2]),
        None,
        &mut surface,
    ) {
        let [vx, plaza_y, vz] = village.center;
        let relative = [x - vx, z - vz];
        if !Bounds::square([0, 0], village.extent()).contains(relative) {
            continue;
        }
        for lot in Layout::new(village.size, village.key).lots {
            if lot.chests().iter().any(|&p| lot.column(p) == relative)
                && lot.floor(
                    plaza_y,
                    &mut |[dx, dz]| surface(vx + dx, vz + dz),
                    |[dx, dz]| has_entrance(&terrain, vx + dx, vz + dz),
                ) == Some(y - 1)
            {
                return draw(seed, [x, y, z], lot.kind);
            }
        }
    }
    Vec::new()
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
