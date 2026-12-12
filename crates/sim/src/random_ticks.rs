use std::collections::{BTreeSet, VecDeque};

use jmath::{mix_stafford13, JavaRandom};
use world::{blocks, items, Fnv64, World, HEIGHT, MIN_Y};

use crate::{players_keep_chunk, saplings, workstations::CAULDRON_FULL, GameMode, Server};

pub const RANDOM_TICKS_PER_SECTION: u32 = 3;
const LEAF_SUPPORT_DISTANCE: u8 = 6;

impl Server {
    fn random_tick_samples(&self) -> impl Iterator<Item = ([i32; 3], u64)> + '_ {
        // World stores loaded chunks in a BTreeMap keyed by (cx, cz).
        self.world
            .chunks
            .iter()
            .filter(move |&(&(cx, cz), _)| players_keep_chunk(&self.clients, cx, cz))
            .flat_map(move |(&(cx, cz), chunk)| {
                chunk
                    .sections
                    .iter()
                    .enumerate()
                    .filter(|(_, section)| !section.is_empty())
                    .flat_map(move |(section, _)| {
                        (0..RANDOM_TICKS_PER_SECTION).map(move |i| {
                            let mut hash = Fnv64::new();
                            hash.bytes(&self.seed.to_be_bytes());
                            hash.bytes(&self.game_time.to_be_bytes());
                            hash.bytes(&cx.to_be_bytes());
                            hash.bytes(&cz.to_be_bytes());
                            hash.bytes(&(section as u32).to_be_bytes());
                            hash.bytes(&i.to_be_bytes());
                            // Mix before using the low bits as spatial coordinates.
                            let h = mix_stafford13(hash.finish());
                            let x = (cx << 4) + (h & 15) as i32;
                            let y = MIN_Y + section as i32 * 16 + ((h >> 8) & 15) as i32;
                            let z = (cz << 4) + ((h >> 4) & 15) as i32;
                            ([x, y, z], h)
                        })
                    })
            })
    }

    pub(super) fn tick_random_blocks(&mut self) {
        let samples: Vec<_> = self.random_tick_samples().collect();
        for (pos, hash) in samples {
            self.random_tick_at(pos, hash);
        }
    }

    pub(super) fn random_tick_at(&mut self, [x, y, z]: [i32; 3], hash: u64) {
        match self.world.get_block(x, y, z) {
            Some(state) if (blocks::CAULDRON..CAULDRON_FULL).contains(&state) => {
                self.tick_cauldron([x, y, z], state, hash);
            }
            Some(blocks::GRASS_BLOCK) => self.tick_grass([x, y, z], hash),
            Some(blocks::OAK_LEAVES) if !leaf_has_support(&self.world, [x, y, z]) => {
                self.change_block_naturally([x, y, z], blocks::AIR);
                if self.game_mode == GameMode::Survival
                    && JavaRandom::new((hash >> 12) as i64).next_int_bound(10) == 0
                {
                    self.spawn_block_drop(items::by_name("apple").unwrap(), 1, [x, y, z], 0.5);
                }
            }
            Some(state) if blocks::is_farmland(state) => self.tick_farmland([x, y, z], state),
            Some(state) if blocks::is_sapling(state) => self.tick_sapling([x, y, z], state, hash),
            Some(state @ blocks::WHITE_CONCRETE_POWDER..=blocks::BLACK_CONCRETE_POWDER) => {
                self.harden_concrete_powder([x, y, z], state);
            }
            Some(state @ (blocks::CACTUS | blocks::SUGAR_CANE)) => {
                self.tick_stalk([x, y, z], state, hash);
            }
            Some(state) if blocks::is_sweet_berry_bush(state) => {
                let below = self.world.get_block(x, y - 1, z).unwrap_or(blocks::AIR);
                if blocks::plant_floor_support(state, below) == Some(false) {
                    self.break_unsupported_block([x, y, z], state, false);
                } else if state < blocks::RIPE_SWEET_BERRY_BUSH
                    && JavaRandom::new((hash >> 12) as i64).next_int_bound(5) == 0
                {
                    self.change_block_naturally([x, y, z], state + 1);
                }
            }
            Some(blocks::BUDDING_AMETHYST) => {
                if JavaRandom::new((hash >> 12) as i64).next_int_bound(5) == 0 {
                    let next = match self.world.get_block(x, y + 1, z) {
                        Some(blocks::AIR | blocks::WATER) => blocks::SMALL_AMETHYST_BUD,
                        Some(bud @ blocks::SMALL_AMETHYST_BUD..=blocks::LARGE_AMETHYST_BUD) => {
                            bud + 1
                        }
                        _ => return,
                    };
                    self.change_block_naturally([x, y + 1, z], next);
                }
            }
            Some(state) => {
                if let Some(base) = blocks::crop_base(state) {
                    self.tick_crop([x, y, z], state, base, hash);
                } else if let Some(drop) = saplings::decaying_leaf_drop(state) {
                    let pos = [x, y, z];
                    if !leaf_path_reaches_log(&self.world, pos, saplings::is_leaf, |state| {
                        matches!(
                            state,
                            blocks::STRIPPED_OAK_LOG..=blocks::STRIPPED_PALE_OAK_LOG
                        ) || saplings::TREES.iter().any(|tree| tree.log == state)
                    }) {
                        self.change_block_naturally(pos, blocks::AIR);
                        if self.game_mode == GameMode::Survival
                            && JavaRandom::new((hash >> 12) as i64).next_int_bound(20) == 0
                        {
                            self.spawn_block_drop(items::for_block(drop).unwrap(), 1, pos, 0.5);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn tick_stalk(&mut self, [x, y, z]: [i32; 3], state: u16, hash: u64) {
        let above = [x, y + 1, z];
        if (hash >> 12) & 7 == 0
            && self.world.get_block(x, y + 1, z) == Some(blocks::AIR)
            && !(self.world.get_block(x, y - 1, z) == Some(state)
                && self.world.get_block(x, y - 2, z) == Some(state))
            && self.plant_neighbors_allow(above, state, state)
        {
            self.change_block_naturally(above, state);
        }
    }

    fn tick_farmland(&mut self, [x, y, z]: [i32; 3], state: u16) {
        let above = self.world.get_block(x, y + 1, z);
        let next = if above.is_some_and(blocks::is_full_opaque_cube) {
            blocks::DIRT
        } else if self.rain_reaches(x, y + 1, z)
            || (-4..=4).any(|dx| {
                (-4..=4).any(|dz| {
                    (0..=1).any(|dy| {
                        self.world
                            .get_block(x + dx, y + dy, z + dz)
                            .is_some_and(blocks::contains_water)
                    })
                })
            })
        {
            blocks::MOIST_FARMLAND
        } else if state == blocks::MOIST_FARMLAND {
            blocks::FARMLAND
        } else if !above
            .is_some_and(|state| blocks::is_crop(state) || blocks::is_sweet_berry_bush(state))
        {
            blocks::DIRT
        } else {
            state
        };
        if next != state {
            self.change_block_naturally([x, y, z], next);
        }
    }

    fn tick_crop(&mut self, [x, y, z]: [i32; 3], state: u16, base: u16, hash: u64) {
        let below = self.world.get_block(x, y - 1, z).unwrap_or(blocks::AIR);
        if !blocks::is_farmland(below) {
            self.break_unsupported_block([x, y, z], state, false);
            return;
        }
        let next = match base {
            blocks::WHEAT if state < blocks::RIPE_WHEAT => state + 1,
            blocks::WHEAT => return,
            _ if state < base + blocks::CROP_STAGES - 1 => state + 1,
            blocks::MELON_VINE => blocks::MELON,
            blocks::PUMPKIN_VINE => blocks::PUMPKIN,
            _ => return,
        };
        let wet_denominator = if base == blocks::WHEAT { 1 } else { 2 };
        let denominator = if below == blocks::MOIST_FARMLAND {
            wet_denominator
        } else {
            wet_denominator * 3
        };
        if denominator == 1 || JavaRandom::new((hash >> 12) as i64).next_int_bound(denominator) == 0
        {
            self.change_block_naturally([x, y, z], next);
        }
    }

    pub(super) fn check_plant_above(&mut self, [x, y, z]: [i32; 3], state: u16, exploded: bool) {
        if let Some(plant) = self.world.get_block(x, y + 1, z).filter(|&plant| {
            (plant == blocks::LILY_PAD && state != blocks::WATER)
                || (blocks::is_crop(plant) && !blocks::is_farmland(state))
                || (blocks::is_sapling(plant) && !blocks::supports_sapling(state))
                || (blocks::info(plant).waterlogged
                    && !blocks::supports_waterlogged_plant(plant, state))
                || (plant == blocks::MOSS_CARPET && !blocks::occludes(state))
                || (blocks::is_bamboo(plant) && !blocks::supports_bamboo(state))
                || (plant == blocks::pointed_dripstone_up()
                    && !blocks::pointed_dripstone_supported(plant, state))
                || blocks::plant_floor_support(plant, state) == Some(false)
                || (plant == blocks::SUGAR_CANE
                    && state != blocks::SUGAR_CANE
                    && self.sugar_cane_water_support([x, y, z]) == Some(false))
        }) {
            self.break_unsupported_block([x, y + 1, z], plant, exploded);
        }
    }

    pub(super) fn break_unsupported_block(&mut self, pos: [i32; 3], state: u16, exploded: bool) {
        self.change_block_naturally_inner(pos, blocks::AIR, exploded);
        if self.game_mode == GameMode::Survival && blocks::tall_plant_is_upper(state).is_none() {
            self.spawn_mining_drops(pos, state, exploded);
        }
    }

    fn tick_grass(&mut self, [x, y, z]: [i32; 3], hash: u64) {
        if self
            .world
            .get_block(x, y + 1, z)
            .is_some_and(blocks::is_full_opaque_cube)
        {
            self.change_block_naturally([x, y, z], blocks::DIRT);
            return;
        }
        let mut random = JavaRandom::new((hash >> 12) as i64);
        for _ in 0..4 {
            let dx = random.next_int_bound(3) - 1;
            let dy = random.next_int_bound(5) - 3;
            let dz = random.next_int_bound(3) - 1;
            let [x, y, z] = [x + dx, y + dy, z + dz];
            if self.world.get_block(x, y, z) == Some(blocks::DIRT)
                && self.world.get_block(x, y + 1, z).is_some_and(|above| {
                    !blocks::contains_water(above) && !blocks::is_full_opaque_cube(above)
                })
            {
                self.change_block_naturally([x, y, z], blocks::GRASS_BLOCK);
            }
        }
    }

    pub(super) fn change_block_naturally(&mut self, pos: [i32; 3], state: u16) {
        self.change_block_naturally_inner(pos, state, false);
    }

    fn change_block_naturally_inner(&mut self, [x, y, z]: [i32; 3], state: u16, exploded: bool) {
        let Some(old) = self.world.get_block(x, y, z) else {
            return;
        };
        let state = blocks::replacement_state(old, state);
        if self.world.set_block(x, y, z, state).is_some() && old != state {
            self.abort_digs_at([x, y, z]);
            let tall_plant = blocks::tall_plant_is_upper(old).is_some();
            let survival = self.game_mode == GameMode::Survival;
            if blocks::is_water(state)
                && blocks::info(old).washes_away
                && (survival || (!tall_plant && blocks::torch_face(old).is_none()))
            {
                self.spawn_mining_drops_at_height([x, y, z], old, false, 0.5);
            } else if tall_plant && survival {
                self.spawn_mining_drops([x, y, z], old, exploded);
            }
            if blocks::is_door(old) {
                self.on_door_removed([x, y, z], old, exploded);
            }
            self.remove_tall_plant_partner([x, y, z], old, exploded);
            self.finish_block_change([x, y, z], state, exploded);
        }
    }
}

fn leaf_has_support(world: &World, start: [i32; 3]) -> bool {
    leaf_path_reaches_log(world, start, blocks::is_oak_leaves, |state| {
        matches!(state, blocks::OAK_LOG | blocks::STRIPPED_OAK_LOG)
    })
}

fn leaf_path_reaches_log(
    world: &World,
    start: [i32; 3],
    is_leaf: impl Fn(u16) -> bool,
    is_log: impl Fn(u16) -> bool,
) -> bool {
    let mut queue = VecDeque::from([(start, 0)]);
    let mut seen = BTreeSet::from([start]);
    while let Some(([x, y, z], distance)) = queue.pop_front() {
        for pos @ [x, y, z] in [
            [x - 1, y, z],
            [x + 1, y, z],
            [x, y - 1, z],
            [x, y + 1, z],
            [x, y, z - 1],
            [x, y, z + 1],
        ] {
            if !(MIN_Y..MIN_Y + HEIGHT).contains(&y) || !seen.insert(pos) {
                continue;
            }
            let Some(state) = world.get_block(x, y, z) else {
                return true;
            };
            if is_log(state) {
                return true;
            }
            if distance + 1 < LEAF_SUPPORT_DISTANCE && is_leaf(state) {
                queue.push_back((pos, distance + 1));
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dig;
    use protocol::S2C;
    use world::Chunk;
    use worldgen::Generator;

    fn empty_world(seed: i64) -> Server {
        let mut server = Server::new(seed, Generator::Flat);
        server.world.insert_chunk(Chunk::empty(0, 0));
        server
    }

    fn put(server: &mut Server, [x, y, z]: [i32; 3], state: u16) {
        server.world.set_block(x, y, z, state).unwrap();
    }

    #[test]
    fn stalks_grow_to_three_and_cacti_break_next_to_solid_blocks() {
        for (stalk, soil) in [
            (blocks::CACTUS, blocks::SAND),
            (blocks::SUGAR_CANE, blocks::MUD),
        ] {
            let mut server = empty_world(1);
            server.set_game_mode(GameMode::Survival);
            put(&mut server, [8, 69, 8], soil);
            put(&mut server, [7, 69, 8], blocks::WATER);
            put(&mut server, [8, 70, 8], stalk);
            server.random_tick_at([8, 70, 8], 1 << 12);
            assert_eq!(server.get_block(8, 71, 8), Some(blocks::AIR));
            put(&mut server, [9, 71, 8], blocks::GLASS);
            server.random_tick_at([8, 70, 8], 0);
            assert_eq!(
                server.get_block(8, 71, 8),
                Some(if stalk == blocks::CACTUS {
                    blocks::AIR
                } else {
                    stalk
                })
            );
            put(&mut server, [9, 71, 8], blocks::AIR);
            for y in 70..=72 {
                server.random_tick_at([8, y, 8], 0);
                assert_eq!(server.get_block(8, y, 8), Some(stalk));
            }
            assert_eq!(server.get_block(8, 73, 8), Some(blocks::AIR));
            let cut = if stalk == blocks::CACTUS {
                server.change_block_naturally([9, 71, 8], blocks::GLASS);
                71
            } else {
                server.change_block_naturally([8, 69, 8], blocks::AIR);
                70
            };
            for y in cut..=72 {
                assert_eq!(server.get_block(8, y, 8), Some(blocks::AIR));
            }
            assert_eq!(server.entities.len(), (73 - cut) as usize);
            assert!(server
                .entities
                .values()
                .all(|drop| Some(drop.item) == items::for_block(stalk)));
        }
    }

    #[test]
    fn budding_amethyst_grows_one_stage_per_winning_tick() {
        for initial in [blocks::AIR, blocks::WATER, blocks::STONE] {
            let mut server = empty_world(1);
            let base = [8, 70, 8];
            put(&mut server, base, blocks::BUDDING_AMETHYST);
            put(&mut server, [8, 71, 8], initial);
            server.random_tick_at(base, roll_hash(5, false));
            assert_eq!(server.get_block(8, 71, 8), Some(initial));
            for next in (blocks::SMALL_AMETHYST_BUD..=blocks::AMETHYST_CLUSTER)
                .chain([blocks::AMETHYST_CLUSTER])
            {
                server.random_tick_at(base, roll_hash(5, true));
                assert_eq!(
                    server.get_block(8, 71, 8),
                    Some(if initial == blocks::STONE {
                        initial
                    } else {
                        next
                    })
                );
            }
        }
    }

    #[test]
    fn concrete_powder_random_tick_requires_water_on_a_face() {
        let pos = [8, 70, 8];
        for [dx, dy, dz] in blocks::FACE_NORMALS {
            let mut server = empty_world(1);
            put(&mut server, pos, blocks::PINK_CONCRETE_POWDER);
            put(&mut server, [9, 70, 9], blocks::WATER);
            put(&mut server, [8 + dx, 70 + dy, 8 + dz], blocks::LAVA);
            server.random_tick_at(pos, 0);
            assert_eq!(
                server.get_block(8, 70, 8),
                Some(blocks::PINK_CONCRETE_POWDER)
            );

            put(
                &mut server,
                [8 + dx, 70 + dy, 8 + dz],
                blocks::FALLING_WATER,
            );
            server.random_tick_at(pos, 0);
            assert_eq!(server.get_block(8, 70, 8), Some(blocks::PINK_CONCRETE));
        }
    }

    #[test]
    fn rain_hydrates_uncovered_farmland_without_nearby_water() {
        let mut server = empty_world(1);
        assert!(server.set_weather_data(101));
        let uncovered = [8, 70, 8];
        let covered = [10, 70, 8];
        put(&mut server, uncovered, blocks::FARMLAND);
        put(&mut server, covered, blocks::FARMLAND);
        put(&mut server, [10, 71, 8], blocks::WHEAT);
        put(&mut server, [10, 72, 8], blocks::GLASS);
        server.tick_farmland(uncovered, blocks::FARMLAND);
        server.tick_farmland(covered, blocks::FARMLAND);
        assert_eq!(server.get_block(8, 70, 8), Some(blocks::MOIST_FARMLAND));
        assert_eq!(server.get_block(10, 70, 8), Some(blocks::FARMLAND));
        server.tick_farmland(uncovered, blocks::MOIST_FARMLAND);
        assert_eq!(server.get_block(8, 70, 8), Some(blocks::MOIST_FARMLAND));

        put(&mut server, [8, 71, 8], blocks::STONE);
        server.tick_farmland(uncovered, blocks::MOIST_FARMLAND);
        assert_eq!(server.get_block(8, 70, 8), Some(blocks::DIRT));
    }

    #[test]
    fn farmland_hydrates_from_both_heights_within_four_blocks_on_both_axes() {
        let pos = [8, 70, 8];
        for dy in [0, 1] {
            let mut server = empty_world(1);
            put(&mut server, pos, blocks::FARMLAND);
            put(&mut server, [12, 70 + dy, 4], blocks::WATER);
            server.random_tick_at(pos, 0);
            assert_eq!(server.get_block(8, 70, 8), Some(blocks::MOIST_FARMLAND));
            server.random_tick_at(pos, 0);
            assert_eq!(server.stats.blocks_changed, 1);
        }
    }

    #[test]
    fn flowing_water_and_falling_water_hydrate_farmland() {
        for water in [blocks::FLOWING_WATER + 6, blocks::FALLING_WATER] {
            let mut server = empty_world(1);
            let pos = [8, 70, 8];
            put(&mut server, pos, blocks::FARMLAND);
            put(&mut server, [12, 71, 4], water);
            server.random_tick_at(pos, 0);
            assert_eq!(server.get_block(8, 70, 8), Some(blocks::MOIST_FARMLAND));
        }
    }

    #[test]
    fn farmland_drains_then_reverts_unless_planted_and_opaque_cover_has_priority() {
        let pos = [15, 70, 8];
        let mut server = empty_world(1);
        assert_eq!(server.get_block(16, 70, 8), None);
        put(&mut server, pos, blocks::MOIST_FARMLAND);
        for water in [[10, 70, 8], [15, 69, 8], [15, 72, 8], [15, 70, 13]] {
            put(&mut server, water, blocks::WATER);
        }
        server.random_tick_at(pos, 0);
        assert_eq!(server.get_block(15, 70, 8), Some(blocks::FARMLAND));
        put(&mut server, [15, 71, 8], blocks::WHEAT);
        server.random_tick_at(pos, 0);
        assert_eq!(server.get_block(15, 70, 8), Some(blocks::FARMLAND));
        put(&mut server, [15, 71, 8], blocks::GLASS);
        server.random_tick_at(pos, 0);
        assert_eq!(server.get_block(15, 70, 8), Some(blocks::DIRT));

        put(&mut server, pos, blocks::MOIST_FARMLAND);
        put(&mut server, [15, 71, 8], blocks::STONE);
        put(&mut server, [14, 70, 8], blocks::WATER);
        server.random_tick_at(pos, 0);
        assert_eq!(server.get_block(15, 70, 8), Some(blocks::DIRT));
    }

    #[test]
    fn wheat_grows_each_moist_tick_and_stops_when_ripe() {
        let pos = [8, 71, 8];
        let mut server = empty_world(1);
        put(&mut server, [8, 70, 8], blocks::MOIST_FARMLAND);
        put(&mut server, pos, blocks::WHEAT);
        for next in blocks::WHEAT + 1..=blocks::RIPE_WHEAT {
            server.random_tick_at(pos, 0);
            assert_eq!(server.get_block(8, 71, 8), Some(next));
        }
        server.random_tick_at(pos, 0);
        assert_eq!(server.get_block(8, 71, 8), Some(blocks::RIPE_WHEAT));
        assert_eq!(server.stats.blocks_changed, 7);
    }

    #[test]
    fn dry_wheat_grows_only_on_reproducible_winning_rolls() {
        let pos = [8, 71, 8];
        let run = || {
            let mut server = empty_world(1);
            put(&mut server, [8, 70, 8], blocks::FARMLAND);
            (0..64)
                .map(|sample| {
                    put(&mut server, pos, blocks::WHEAT);
                    let hash = mix_stafford13(sample);
                    server.random_tick_at(pos, hash);
                    let grew = server.get_block(8, 71, 8) == Some(blocks::WHEAT + 1);
                    assert_eq!(
                        grew,
                        JavaRandom::new((hash >> 12) as i64).next_int_bound(3) == 0
                    );
                    grew
                })
                .collect::<Vec<_>>()
        };
        let rolls = run();
        assert_eq!(rolls, run());
        assert!(rolls.windows(2).any(|pair| pair == [false, true]));
    }

    #[test]
    fn new_crops_use_the_selected_hash_and_vines_fruit_on_an_extra_success() {
        let pos = [8, 71, 8];
        let support = [8, 70, 8];
        let mut server = empty_world(1);
        for (farmland, denominator) in [(blocks::MOIST_FARMLAND, 2), (blocks::FARMLAND, 6)] {
            for (base, fruit) in [
                (blocks::CARROTS, None),
                (blocks::POTATOES, None),
                (blocks::BEETROOTS, None),
                (blocks::MELON_VINE, Some(blocks::MELON)),
                (blocks::PUMPKIN_VINE, Some(blocks::PUMPKIN)),
            ] {
                put(&mut server, support, farmland);
                for age in 0..4 {
                    let state = base + age;
                    let grown = if age < 3 {
                        state + 1
                    } else {
                        fruit.unwrap_or(state)
                    };
                    for sample in 0..64 {
                        put(&mut server, pos, state);
                        let hash = mix_stafford13(sample);
                        let wins =
                            JavaRandom::new((hash >> 12) as i64).next_int_bound(denominator) == 0;
                        server.random_tick_at(pos, hash);
                        assert_eq!(
                            server.get_block(8, 71, 8),
                            Some(if wins { grown } else { state })
                        );
                        assert_eq!(server.get_block(8, 70, 8), Some(farmland));
                    }
                }
                put(&mut server, pos, base + 3);
                if farmland == blocks::FARMLAND {
                    server.random_tick_at(support, 0);
                    assert_eq!(server.get_block(8, 70, 8), Some(blocks::FARMLAND));
                }
                if let Some(fruit) = fruit {
                    let winning_hash = (0..64)
                        .map(mix_stafford13)
                        .find(|hash| {
                            JavaRandom::new((hash >> 12) as i64).next_int_bound(denominator) == 0
                        })
                        .unwrap();
                    server.random_tick_at(pos, winning_hash);
                    assert_eq!(server.get_block(8, 71, 8), Some(fruit));
                    server.random_tick_at(support, 0);
                    assert_eq!(server.get_block(8, 70, 8), Some(blocks::DIRT));
                    assert_eq!(server.get_block(8, 71, 8), Some(fruit));
                    assert!(server.entities.is_empty());
                }
            }
        }
    }

    #[test]
    fn wheat_without_farmland_breaks_on_random_tick_or_natural_support_change() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            for support_changed in [false, true] {
                let mut server = empty_world(1);
                server.set_game_mode(mode);
                put(&mut server, [8, 71, 8], blocks::WHEAT);
                if support_changed {
                    put(&mut server, [8, 70, 8], blocks::FARMLAND);
                    server.change_block_naturally([8, 70, 8], blocks::MOIST_FARMLAND);
                    assert_eq!(server.get_block(8, 71, 8), Some(blocks::WHEAT));
                    server.change_block_naturally([8, 70, 8], blocks::DIRT);
                } else {
                    put(&mut server, [8, 70, 8], blocks::DIRT);
                    server.random_tick_at([8, 71, 8], 0);
                }
                assert_eq!(server.get_block(8, 71, 8), Some(blocks::AIR));
                assert_eq!(
                    server.entities.len(),
                    usize::from(mode == GameMode::Survival)
                );
                if let Some(entity) = server.entities.values().next() {
                    assert_eq!(Some(entity.item), items::by_name("wheat_seeds"));
                    assert_eq!(entity.count, 1);
                }
            }
        }
    }

    #[test]
    fn samples_are_ordered_and_repeat_after_loading_the_same_sections() {
        let build = |reverse| {
            let mut server = Server::new(-42, Generator::Flat);
            server.game_time = 137;
            server.connect(1);
            let client = server.clients.get_mut(&1).unwrap();
            client.joined = true;
            client.view = 1;
            client.pos = [0.5, 0.0, 0.5];
            let mut coords = [(-1, 1), (0, 0), (0, 3), (1, -1), (4, 0)];
            if reverse {
                coords.reverse();
            }
            for (cx, cz) in coords {
                let mut chunk = Chunk::empty(cx, cz);
                if (cx, cz) != (1, -1) {
                    chunk.set(0, MIN_Y, 0, blocks::STONE);
                    chunk.set(0, MIN_Y + 32, 0, blocks::STONE);
                }
                assert!(server.load_chunk(cx, cz, &chunk.to_bytes()));
            }
            server
        };
        let server = build(false);
        let samples: Vec<_> = server.random_tick_samples().collect();
        assert_eq!(
            samples,
            build(true).random_tick_samples().collect::<Vec<_>>()
        );
        let sections: Vec<_> = samples
            .chunks(RANDOM_TICKS_PER_SECTION as usize)
            .map(|group| {
                let section = |[x, y, z]: [i32; 3]| (x >> 4, z >> 4, (y - MIN_Y) >> 4);
                let first = section(group[0].0);
                assert_eq!(group.len(), 3);
                assert!(group.iter().all(|(pos, _)| section(*pos) == first));
                first
            })
            .collect();
        assert_eq!(
            sections,
            [
                (-1, 1, 0),
                (-1, 1, 2),
                (0, 0, 0),
                (0, 0, 2),
                (0, 3, 0),
                (0, 3, 2)
            ]
        );
        let mut next = build(false);
        next.game_time += 1;
        assert_ne!(samples, next.random_tick_samples().collect::<Vec<_>>());
    }

    #[test]
    fn server_tick_applies_a_random_tick_to_the_selected_block() {
        let mut server = empty_world(1);
        server.connect(1);
        let client = server.clients.get_mut(&1).unwrap();
        client.joined = true;
        client.pos = [0.5, 0.0, 0.5];
        server.set_external_generation(1);
        put(&mut server, [0, 64, 0], blocks::STONE);
        server.game_time = 1;
        let ([x, y, z], _) = server.random_tick_samples().next().unwrap();
        put(&mut server, [x, y, z], blocks::GRASS_BLOCK);
        put(&mut server, [x, y + 1, z], blocks::STONE);

        server.game_time = 0;
        server.tick();
        assert_eq!(server.game_time, 1);
        assert_eq!(server.get_block(x, y, z), Some(blocks::DIRT));
        assert_eq!(server.stats.blocks_changed, 1);
    }

    #[test]
    fn grass_under_a_full_opaque_cube_dies_and_interrupts_mining() {
        let mut server = empty_world(1);
        let pos = [8, 70, 8];
        server.connect(1);
        let client = server.clients.get_mut(&1).unwrap();
        client.sent.insert((0, 0));
        client.dig = Some(Dig {
            pos,
            state: blocks::GRASS_BLOCK,
            start: 0,
            ticks: 12,
            drops: true,
            stage: None,
        });
        let inventory = client.inventory.clone();
        put(&mut server, pos, blocks::GRASS_BLOCK);
        put(&mut server, [8, 71, 8], blocks::STONE);
        server.random_tick_at(pos, 0);
        assert_eq!(server.get_block(8, 70, 8), Some(blocks::DIRT));
        assert_eq!(server.stats.blocks_changed, 1);
        assert!(server.clients[&1].dig.is_none());
        assert_eq!(server.dig_updates[&(1, pos)], 255);
        assert_eq!(server.clients[&1].inventory, inventory);
        assert_eq!(
            server.take_outbox(),
            vec![(
                1,
                S2C::BlockUpdate {
                    x: 8,
                    y: 70,
                    z: 8,
                    state: blocks::DIRT
                }
                .encode()
            )]
        );
        assert!(server.world.chunks[&(0, 0)].dirty);
    }

    #[test]
    fn grass_spreads_only_to_dirt_with_a_clear_enough_cover() {
        let pos = [8, 70, 8];
        for cover in [
            blocks::AIR,
            blocks::GLASS,
            blocks::OAK_LEAVES,
            blocks::WATER,
        ] {
            let mut server = empty_world(1);
            put(&mut server, pos, blocks::GRASS_BLOCK);
            put(&mut server, [8, 71, 8], cover);
            for (target, state, above) in [
                ([9, 70, 8], blocks::DIRT, blocks::AIR),
                ([7, 70, 8], blocks::DIRT, blocks::GLASS),
                ([8, 70, 9], blocks::DIRT, blocks::STONE),
                ([8, 70, 7], blocks::DIRT, blocks::WATER),
                ([7, 70, 7], blocks::DIRT, blocks::FLOWING_WATER + 2),
                ([7, 70, 9], blocks::DIRT, blocks::FALLING_WATER),
                ([9, 70, 9], blocks::COARSE_DIRT, blocks::AIR),
            ] {
                put(&mut server, target, state);
                put(&mut server, [target[0], target[1] + 1, target[2]], above);
            }
            for i in 0..64 {
                server.random_tick_at(pos, mix_stafford13(i));
            }
            assert_eq!(server.get_block(8, 70, 8), Some(blocks::GRASS_BLOCK));
            assert_eq!(server.get_block(9, 70, 8), Some(blocks::GRASS_BLOCK));
            assert_eq!(server.get_block(7, 70, 8), Some(blocks::GRASS_BLOCK));
            assert_eq!(server.get_block(8, 70, 9), Some(blocks::DIRT));
            assert_eq!(server.get_block(8, 70, 7), Some(blocks::DIRT));
            assert_eq!(server.get_block(7, 70, 7), Some(blocks::DIRT));
            assert_eq!(server.get_block(7, 70, 9), Some(blocks::DIRT));
            assert_eq!(server.get_block(9, 70, 9), Some(blocks::COARSE_DIRT));
        }
    }

    fn roll_hash(bound: i32, wins: bool) -> u64 {
        let seed = (0..)
            .find(|&seed| (JavaRandom::new(seed).next_int_bound(bound) == 0) == wins)
            .unwrap();
        (seed as u64) << 12
    }

    #[test]
    fn saplings_advance_on_winning_ticks_and_retry_when_the_trunk_is_blocked() {
        let mut server = empty_world(1);
        let pos = [8, 70, 8];
        let win = roll_hash(4, true);
        put(&mut server, [8, 69, 8], blocks::COARSE_DIRT);
        put(&mut server, pos, blocks::OAK_SAPLING);
        server.random_tick_at(pos, roll_hash(4, false));
        assert_eq!(server.get_block(8, 70, 8), Some(blocks::OAK_SAPLING));
        server.random_tick_at(pos, win);
        assert_eq!(server.get_block(8, 70, 8), Some(blocks::OAK_SAPLING + 1));
        put(&mut server, [8, 71, 8], blocks::STONE);
        let before = server.stats.blocks_changed;
        server.random_tick_at(pos, win);
        assert_eq!(server.stats.blocks_changed, before);
        assert_eq!(server.get_block(8, 70, 8), Some(blocks::OAK_SAPLING + 1));

        put(&mut server, [8, 71, 8], blocks::PLACED_OAK_LEAVES);
        put(&mut server, [7, 73, 8], blocks::SPRUCE_LEAVES + 1);
        put(&mut server, [9, 73, 8], blocks::STONE);
        put(&mut server, [8, 73, 9], blocks::CORNFLOWER);
        server.random_tick_at(pos, win);
        assert_eq!(server.get_block(8, 70, 8), Some(blocks::OAK_LOG));
        assert_eq!(server.get_block(8, 71, 8), Some(blocks::OAK_LOG));
        assert_eq!(server.get_block(7, 73, 8), Some(blocks::SPRUCE_LEAVES + 1));
        assert_eq!(server.get_block(9, 73, 8), Some(blocks::STONE));
        assert_eq!(server.get_block(8, 73, 9), Some(blocks::OAK_LEAVES));
    }

    #[test]
    fn saplings_break_without_support_even_on_a_miss_and_drop_only_in_survival() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            let mut server = empty_world(1);
            server.set_game_mode(mode);
            let pos = [8, 70, 8];
            put(&mut server, pos, blocks::MANGROVE_PROPAGULE + 1);
            server.random_tick_at(pos, roll_hash(4, false));
            assert_eq!(server.get_block(8, 70, 8), Some(blocks::AIR));
            assert_eq!(
                server.entities.len(),
                usize::from(mode == GameMode::Survival)
            );
            if let Some(drop) = server.entities.values().next() {
                assert_eq!(Some(drop.item), items::by_name("mangrove_propagule"));
                assert_eq!(drop.count, 1);
            }
        }
    }

    #[test]
    fn a_trunk_that_fits_cannot_grow_when_the_canopy_exceeds_world_height() {
        let mut server = empty_world(1);
        let win = roll_hash(4, true);
        let mut random = JavaRandom::new((win >> 12) as i64);
        random.next_int_bound(4);
        let trunk_height = 4 + random.next_int_bound(2);
        let y = MIN_Y + HEIGHT - trunk_height;
        put(&mut server, [8, y - 1, 8], blocks::DIRT);
        put(&mut server, [8, y, 8], blocks::DARK_OAK_SAPLING + 1);
        server.random_tick_at([8, y, 8], win);
        assert_eq!(
            server.get_block(8, y, 8),
            Some(blocks::DARK_OAK_SAPLING + 1)
        );
        assert_eq!(server.stats.blocks_changed, 0);
    }

    #[test]
    fn new_leaves_can_reach_any_log_through_mixed_leaves_within_six_steps() {
        for log in saplings::TREES
            .iter()
            .flat_map(|tree| [tree.log, blocks::stripped_log(tree.log).unwrap()])
        {
            let mut server = empty_world(1);
            put(&mut server, [3, 70, 8], log);
            for (x, state) in (4..=10).zip([
                blocks::PLACED_OAK_LEAVES,
                blocks::CHERRY_LEAVES + 1,
                blocks::BIRCH_LEAVES,
                blocks::DARK_OAK_LEAVES + 1,
                blocks::OAK_LEAVES,
                blocks::SPRUCE_LEAVES,
                blocks::SPRUCE_LEAVES,
            ]) {
                put(&mut server, [x, 70, 8], state);
            }
            server.random_tick_at([9, 70, 8], 0);
            server.random_tick_at([10, 70, 8], 0);
            assert_eq!(server.get_block(9, 70, 8), Some(blocks::SPRUCE_LEAVES));
            assert_eq!(server.get_block(10, 70, 8), Some(blocks::AIR));
            assert!(!leaf_has_support(&server.world, [8, 70, 8]));
        }
    }

    #[test]
    fn new_leaves_decay_and_drop_their_saplings_only_on_a_winning_survival_roll() {
        for state in 0..blocks::COUNT {
            let Some(plant) = saplings::decaying_leaf_drop(state) else {
                continue;
            };
            for (wins, mode, count) in [
                (true, GameMode::Survival, 1),
                (false, GameMode::Survival, 0),
                (true, GameMode::Creative, 0),
            ] {
                let mut server = empty_world(1);
                server.set_game_mode(mode);
                put(&mut server, [8, 70, 8], state);
                put(&mut server, [10, 70, 8], state + 1);
                let hash = roll_hash(20, wins);
                server.random_tick_at([8, 70, 8], hash);
                server.random_tick_at([10, 70, 8], hash);
                assert_eq!(server.get_block(8, 70, 8), Some(blocks::AIR));
                assert_eq!(server.get_block(10, 70, 8), Some(state + 1));
                assert_eq!(server.entities.len(), count);
                if let Some(drop) = server.entities.values().next() {
                    assert_eq!(Some(drop.item), items::for_block(plant));
                    assert_eq!(drop.count, 1);
                    assert_eq!(drop.pos, [8.5, 70.5, 8.5]);
                }
            }
        }
    }

    #[test]
    fn leaves_count_the_log_step_and_can_use_placed_leaves_as_support() {
        let mut server = empty_world(1);
        for log in [blocks::OAK_LOG, blocks::STRIPPED_OAK_LOG] {
            put(&mut server, [3, 70, 8], log);
            for x in 4..=10 {
                put(&mut server, [x, 70, 8], blocks::OAK_LEAVES);
            }
            put(&mut server, [5, 70, 8], blocks::PLACED_OAK_LEAVES);
            server.random_tick_at([9, 70, 8], 0);
            server.random_tick_at([10, 70, 8], 0);
            assert_eq!(server.get_block(9, 70, 8), Some(blocks::OAK_LEAVES));
            assert_eq!(server.get_block(10, 70, 8), Some(blocks::AIR));

            put(&mut server, [3, 70, 8], blocks::AIR);
            server.random_tick_at([9, 70, 8], 0);
            server.random_tick_at([5, 70, 8], 0);
            assert_eq!(server.get_block(9, 70, 8), Some(blocks::AIR));
            assert_eq!(server.get_block(5, 70, 8), Some(blocks::PLACED_OAK_LEAVES));
        }
    }

    #[test]
    fn unloaded_water_neighbor_protects_existing_sugar_cane() {
        let mut server = empty_world(1);
        server.world.insert_chunk(Chunk::empty(1, 0));
        put(&mut server, [15, 70, 8], blocks::DIRT);
        put(&mut server, [16, 70, 8], blocks::WATER);
        put(&mut server, [14, 70, 8], blocks::WATER);
        put(&mut server, [15, 71, 8], blocks::SUGAR_CANE);

        server.world.chunks.remove(&(1, 0));
        assert_eq!(server.get_block(16, 70, 8), None);
        server.change_block_naturally([14, 70, 8], blocks::AIR);
        assert_eq!(server.get_block(15, 71, 8), Some(blocks::SUGAR_CANE));
        server.change_block_naturally([15, 70, 8], blocks::GRASS_BLOCK);
        assert_eq!(server.get_block(15, 71, 8), Some(blocks::SUGAR_CANE));
        assert!(!server.plant_neighbors_allow(
            [15, 71, 8],
            blocks::SUGAR_CANE,
            blocks::GRASS_BLOCK
        ));

        server.world.insert_chunk(Chunk::empty(1, 0));
        assert_eq!(server.get_block(16, 70, 8), Some(blocks::AIR));
        server.change_block_naturally([15, 70, 8], blocks::DIRT);
        assert_eq!(server.get_block(15, 71, 8), Some(blocks::AIR));
    }

    #[test]
    fn unloaded_neighbor_protects_leaves_until_the_chunk_arrives() {
        let mut server = empty_world(1);
        put(&mut server, [14, 70, 8], blocks::OAK_LEAVES);
        put(&mut server, [15, 70, 8], blocks::PLACED_OAK_LEAVES);
        server.random_tick_at([14, 70, 8], 0);
        assert_eq!(server.get_block(14, 70, 8), Some(blocks::OAK_LEAVES));
        server.world.insert_chunk(Chunk::empty(1, 0));
        server.random_tick_at([14, 70, 8], 0);
        assert_eq!(server.get_block(14, 70, 8), Some(blocks::AIR));
    }

    #[test]
    fn decay_drops_only_apples_and_only_on_a_winning_survival_roll() {
        const WINNING_HASH: u64 = 0;
        const LOSING_HASH: u64 = 1 << 12;
        for (hash, mode, expected) in [
            (WINNING_HASH, GameMode::Survival, 1),
            (LOSING_HASH, GameMode::Survival, 0),
            (WINNING_HASH, GameMode::Creative, 0),
        ] {
            let mut server = empty_world(1);
            server.set_game_mode(mode);
            put(&mut server, [8, 70, 8], blocks::OAK_LEAVES);
            server.random_tick_at([8, 70, 8], hash);
            assert_eq!(server.get_block(8, 70, 8), Some(blocks::AIR));
            assert_eq!(server.entities.len(), expected);
            if let Some(drop) = server.entities.values().next() {
                assert_eq!(Some(drop.item), items::by_name("apple"));
                assert_eq!(drop.count, 1);
                assert_eq!(drop.pos, [8.5, 70.5, 8.5]);
                assert_eq!(drop.pickup_delay, 10);
            }
        }
    }

    #[test]
    fn decay_can_drop_apples_after_a_miss_without_other_item_spawns() {
        let run = || {
            let mut server = empty_world(1);
            server.set_game_mode(GameMode::Survival);
            let positions: Vec<_> = (0..40).map(|i| [8, 70 + 2 * i, 8]).collect();
            for &pos in &positions {
                put(&mut server, pos, blocks::OAK_LEAVES);
            }

            let mut rolls = Vec::new();
            for (i, &pos) in positions.iter().enumerate() {
                let before = server.entities.len();
                server.random_tick_at(pos, mix_stafford13(i as u64));
                let dropped = server.entities.len() - before;
                assert!(dropped <= 1);
                rolls.push(dropped == 1);
            }

            for [x, y, z] in positions {
                assert_eq!(server.get_block(x, y, z), Some(blocks::AIR));
            }
            assert!((1..40).contains(&server.entities.len()));
            assert!(rolls.windows(2).any(|pair| pair == [false, true]));
            let apple = items::by_name("apple").unwrap();
            assert!(server
                .entities
                .values()
                .all(|drop| drop.item == apple && drop.count == 1));
            rolls
        };
        assert_eq!(run(), run());
    }
}
