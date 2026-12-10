//! Behavior and spawn rules that distinguish mob variants.
use super::*;
use world::biomes::{Biome, Precipitation, BIOMES};

pub(super) const DROWNED_LOCAL_LIMIT: usize = 2;
pub(super) const DROWNED_COLUMN_SALT: u64 = 63;
pub(super) const GLOW_SQUID_LOCAL_LIMIT: usize = 3;
pub(super) const GLOW_SQUID_COLUMN_SALT: u64 = 70;
pub(super) const GLOW_SQUID_COUNT_SALT: u64 = 71;
pub(super) const GLOW_SQUID_HEIGHT_SALT: u64 = 72;

pub(super) fn is_skeleton(kind: MobKind) -> bool {
    matches!(kind, MobKind::Skeleton | MobKind::Stray)
}

pub(super) fn is_spider(kind: MobKind) -> bool {
    matches!(kind, MobKind::Spider | MobKind::CaveSpider)
}

pub(super) fn is_squid(kind: MobKind) -> bool {
    matches!(kind, MobKind::Squid | MobKind::GlowSquid)
}

pub(super) fn shot_interval(kind: MobKind) -> u8 {
    if kind == MobKind::Stray {
        30
    } else {
        SKELETON_SHOT_INTERVAL
    }
}

pub(super) fn melee_interval(kind: MobKind) -> u8 {
    if kind == MobKind::CaveSpider {
        10
    } else {
        ZOMBIE_ATTACK_INTERVAL
    }
}

pub(super) fn melee_damage(kind: MobKind) -> (u8, DeathCause) {
    match kind {
        MobKind::CaveSpider => (1, DeathCause::Spider),
        MobKind::Spider => (SPIDER_ATTACK_DAMAGE, DeathCause::Spider),
        _ => (ZOMBIE_ATTACK_DAMAGE, DeathCause::Zombie),
    }
}

pub(super) fn dark_spawn_kind(kind: MobKind, feet_y: i32) -> MobKind {
    if kind == MobKind::Spider && feet_y < 48 {
        MobKind::CaveSpider
    } else {
        kind
    }
}

pub(super) fn drowned_spawn_feet(world: &World, x: i32, z: i32) -> Option<[f64; 3]> {
    let (surface, depth) = surface_water_column(world, x, z)?;
    let y = surface + 1 - depth as i32;
    Some([f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5])
}

pub(super) fn glow_squid_spawn_feet(
    world: &World,
    x: i32,
    z: i32,
    start_y: i32,
) -> Option<[f64; 3]> {
    unlit_spawn_feet(world, x, z, start_y, blocks::contains_water)
}

impl Mob {
    pub(super) fn target_range(&self, world: &World, player: [f64; 3]) -> f64 {
        let head_in_water =
            |pos, offset| block_at(world, pos, offset).is_some_and(blocks::contains_water);
        if self.kind == MobKind::Drowned
            && head_in_water(self.pos(), self.spec().head_offset)
            && head_in_water(player, physics::EYE_HEIGHT)
        {
            24.0
        } else {
            HOSTILE_TARGET_RANGE
        }
    }
}

impl Server {
    pub(super) fn spawn_biome(&self, x: i32, z: i32) -> &'static Biome {
        let pos = [f64::from(x) + 0.5, 0.0, f64::from(z) + 0.5];
        let biome =
            Self::biome_id_at_position(self.terrain.as_ref(), self.generator, self.seed, pos);
        &BIOMES[biome as usize]
    }

    pub(super) fn surface_spawn_kind(&self, kind: MobKind, x: i32, z: i32) -> MobKind {
        match kind {
            MobKind::Zombie => {
                let column = [f64::from(x) + 0.5, 0.0, f64::from(z) + 0.5];
                if self.mobs.values().any(|mob| {
                    mob.kind == MobKind::Villager
                        && mob.health != 0
                        && distance_squared(column, mob.pos()) <= 48.0 * 48.0
                }) {
                    return MobKind::ZombieVillager;
                }
                let biome = self.spawn_biome(x, z);
                if matches!(biome.surface, blocks::SAND | blocks::RED_SAND)
                    && biome.precipitation == Precipitation::None
                {
                    return MobKind::Husk;
                }
            }
            MobKind::Skeleton if self.spawn_biome(x, z).precipitation == Precipitation::Snow => {
                return MobKind::Stray;
            }
            _ => {}
        }
        kind
    }

    pub(super) fn shear_mooshroom(&mut self, player: u32, id: u32) {
        // The replacement and the drop each need an ID.
        if self.remaining_entity_ids() < 2 {
            return;
        }
        let new_id = self.allocate_entity_id().unwrap();
        let mut cow = self.mobs.remove(&id).unwrap();
        cow.kind = MobKind::Cow;
        let chunk = cow.chunk();
        self.spawn_mob_drop(
            items::by_name("red_mushroom").unwrap(),
            3,
            cow.pos(),
            cow.spec().height,
        );
        self.mobs.insert(new_id, cow);
        self.dirty_entity_chunk(chunk);
        self.outbox.push((player, S2C::Shear.encode()));
        self.wear_held_item(player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::tests::{arena, combat, decoded, grounded, hold};
    use protocol::{C2S, PROTOCOL_VERSION};
    use world::Chunk;
    use worldgen::Generator;

    fn join_at(server: &mut Server, id: u32, pos: [f64; 3]) {
        server.connect_at(id, false, Some(pos), None, protocol::PlayerSkin::Steve);
        server.apply(
            id,
            C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 4,
            },
        );
    }

    fn tick_mobs_at(server: &mut Server, time: i64, day: i64) {
        server.set_time(time, day);
        server.tick_mobs();
    }

    fn biome_column(server: &Server, cx: i32, cz: i32, name: &str) -> (i32, i32) {
        (cz * 16..cz * 16 + 16)
            .flat_map(|z| (cx * 16..cx * 16 + 16).map(move |x| (x, z)))
            .find(|&(x, z)| server.spawn_biome(x, z).name == name)
            .unwrap()
    }

    #[test]
    fn surface_variants_require_the_selected_kind_and_biome_or_a_living_villager() {
        let mut server = Server::new(0, Generator::Flat);
        assert_eq!(
            server.surface_spawn_kind(MobKind::Zombie, 0, 0),
            MobKind::Zombie
        );
        assert_eq!(
            server.surface_spawn_kind(MobKind::Skeleton, 0, 0),
            MobKind::Skeleton
        );

        server.generator = Generator::Terrain2;
        server.terrain = worldgen::TerrainGenerator::for_generator(server.generator, server.seed);
        for (cx, cz, name) in [(-482, -500, "dune_waste"), (-483, -514, "red_mesa")] {
            let (x, z) = biome_column(&server, cx, cz, name);
            assert_eq!(
                server.surface_spawn_kind(MobKind::Zombie, x, z),
                MobKind::Husk
            );
            assert_eq!(
                server.surface_spawn_kind(MobKind::Skeleton, x, z),
                MobKind::Skeleton
            );

            let villager = [f64::from(x) + 48.5, 100.0, f64::from(z) + 0.5];
            server.spawn_mob(MobKind::Villager, villager);
            assert_eq!(
                server.surface_spawn_kind(MobKind::Zombie, x, z),
                MobKind::ZombieVillager
            );
            let villager = server.mobs.values_mut().next().unwrap();
            villager.body.position[0] += 0.01;
            assert_eq!(
                server.surface_spawn_kind(MobKind::Zombie, x, z),
                MobKind::Husk
            );
            let villager = server.mobs.values_mut().next().unwrap();
            villager.body.position[0] -= 1.0;
            villager.health = 0;
            assert_eq!(
                server.surface_spawn_kind(MobKind::Zombie, x, z),
                MobKind::Husk
            );
            server.mobs.clear();
        }
        let (x, z) = biome_column(&server, -334, -514, "floe_sea");
        assert_eq!(
            server.surface_spawn_kind(MobKind::Skeleton, x, z),
            MobKind::Stray
        );
        assert_eq!(
            server.surface_spawn_kind(MobKind::Zombie, x, z),
            MobKind::Zombie
        );
        assert_eq!(
            server.surface_spawn_kind(MobKind::Spider, x, z),
            MobKind::Spider
        );
    }

    #[test]
    fn husks_ignore_sunlight_and_zombie_villagers_chase_faster() {
        let world = arena(16);
        let start = [5.5, 1.0, 5.5];
        let mut husk = grounded(MobKind::Husk, start);
        let mut zombie = grounded(MobKind::Zombie, start);
        let mut villager = grounded(MobKind::ZombieVillager, start);
        for mob in [&mut husk, &mut zombie, &mut villager] {
            for tick in 1..=SUNLIGHT_INTERVAL {
                let exposed = mob.sun_exposed(&world, true, |_, _, _| false);
                assert_eq!(mob.burning_now(&world, exposed), mob.kind != MobKind::Husk);
                assert_eq!(
                    mob.sunlight_hit(exposed),
                    mob.kind != MobKind::Husk && tick == SUNLIGHT_INTERVAL
                );
            }
            mob.hurt_ticks = 0;
            mob.tick(&world, 0, 1, 1, Some([5.5, 1.0, 12.5]));
        }
        assert_eq!(husk.health, 24);
        assert_eq!(zombie.health, 18);
        assert_eq!(villager.health, 18);
        assert_eq!(husk.pos(), zombie.pos());
        assert_eq!(villager.spec().chase_forward, Some(0.7));
        assert!(villager.pos()[2] > zombie.pos()[2]);
    }

    #[test]
    fn stray_keeps_the_first_shot_delay_and_shoots_every_thirty_ticks_afterward() {
        let world = arena(16);
        let mut stray = grounded(MobKind::Stray, [5.5, 1.0, 5.5]);
        let target = [5.5, 1.0, 12.5];
        let shots: Vec<_> = (1..=81)
            .filter(|&tick| {
                stray.tick(&world, 0, 1, tick, Some(target));
                stray.shoot(&world, target).is_some()
            })
            .collect();
        assert_eq!(shots, [20, 50, 80]);
    }

    #[test]
    fn cave_spider_spawns_in_a_narrow_passage_only_below_the_cutoff() {
        let mut server = Server::new(2026, Generator::Flat);
        let time = (200..40_000)
            .step_by(200)
            .find(|&time| hostile_dark_kind(2026, 1, time) == MobKind::Spider)
            .unwrap();
        let roll = sample(2026, 1, time, HOSTILE_DARK_COLUMN_SALT);
        let [dx, dz] = direction(roll);
        let radius = 24.75 + ((roll >> 16) % 2251) as f64 / 100.0;
        let x = (0.5 + dx * radius).floor() as i32;
        let z = (0.5 + dz * radius).floor() as i32;
        let mut passage = |floor| {
            for tx in x - 1..=x + 1 {
                for tz in z - 1..=z + 1 {
                    insert_chunk(&mut server.world, tx, tz);
                    for y in floor..=floor + 2 {
                        if tx != x || tz != z || y != floor + 1 {
                            server.world.set_block(tx, y, tz, blocks::STONE);
                        }
                    }
                }
            }
        };
        passage(46);
        passage(76);

        server.game_time = time;
        let player = |floor: i32| [0.5, f64::from(floor - ((roll >> 32) % 33) as i32 + 16), 0.5];
        server.spawn_hostile_dark(1, player(76), &[(1, player(76))]);
        assert!(server.mobs.is_empty(), "the full-sized spider cannot fit");
        server.spawn_hostile_dark(1, player(46), &[(1, player(46))]);
        let spider = server.mobs.values().next().unwrap();
        assert_eq!(spider.kind, MobKind::CaveSpider);
        assert_eq!(spider.pos(), [f64::from(x) + 0.5, 47.0, f64::from(z) + 0.5]);
        assert_eq!(dark_spawn_kind(MobKind::Spider, 48), MobKind::Spider);
        assert_eq!(dark_spawn_kind(MobKind::Zombie, 47), MobKind::Zombie);
    }

    #[test]
    fn cave_spider_hits_for_one_damage_every_ten_ticks_and_is_passive_in_sunlight() {
        let (mut server, id) = combat(GameMode::Survival);
        let pos = server.clients[&1].pos;
        server.mobs.insert(id, grounded(MobKind::CaveSpider, pos));
        assert!(!server.mobs[&id].can_target(&server.world, false));
        for step in 0..=20 {
            tick_mobs_at(&mut server, 1 + step, 14000);
            assert_eq!(
                server.clients[&1].health.vitals.health,
                19 - (step / 10) as u8
            );
        }
        assert_eq!(melee_damage(MobKind::CaveSpider).1, DeathCause::Spider);
    }

    fn insert_chunk(world: &mut World, x: i32, z: i32) {
        let (cx, cz) = (x >> 4, z >> 4);
        world
            .chunks
            .entry((cx, cz))
            .or_insert_with(|| Chunk::empty(cx, cz));
    }

    fn water_ring_column(seed: i64, time: i64, salt: u64, pos: [f64; 3]) -> (i32, i32) {
        let roll = sample(seed, 1, time, salt);
        let [dx, dz] = direction(roll);
        let radius = 16.75 + ((roll >> 16) % 2251) as f64 / 100.0;
        (
            (pos[0] + dx * radius).floor() as i32,
            (pos[2] + dz * radius).floor() as i32,
        )
    }

    fn count_kind(server: &Server, kind: MobKind) -> usize {
        server.mobs.values().filter(|mob| mob.kind == kind).count()
    }

    #[test]
    fn drowned_spawn_at_the_water_bottom_with_a_separate_cap() {
        let mut server = Server::new(2026, Generator::Flat);
        server.game_mode = GameMode::Creative;
        let pos = [0.5, 15.0, 0.5];
        join_at(&mut server, 1, pos);
        // Use the ordinary surface roll as well, to exercise the cap in both directions.
        for (time, y) in [(100, 10), (500, 11), (900, 12)] {
            let (x, z) = water_ring_column(server.seed, time, DROWNED_COLUMN_SALT, pos);
            insert_chunk(&mut server.world, x, z);
            server.world.set_block(x, y - 1, z, blocks::STONE);
            for yy in y..=y + 2 {
                server.world.set_block(x, yy, z, blocks::WATER);
            }
            assert_eq!(
                drowned_spawn_feet(&server.world, x, z).unwrap()[1],
                f64::from(y)
            );
            server.world.set_block(x, y + 3, z, blocks::STONE);
            assert_eq!(drowned_spawn_feet(&server.world, x, z), None);
            server.world.set_block(x, y + 3, z, blocks::AIR);
            server.world.set_block(x, y + 2, z, blocks::AIR);
            assert_eq!(drowned_spawn_feet(&server.world, x, z), None);
            server.world.set_block(x, y + 2, z, blocks::WATER);
        }
        insert_chunk(&mut server.world, 0, 0);
        for _ in 0..HOSTILE_LOCAL_LIMIT {
            server.spawn_mob(MobKind::Zombie, pos);
        }
        tick_mobs_at(&mut server, 99, 6000);
        assert_eq!(count_kind(&server, MobKind::Drowned), 0);
        for (time, count, bottom) in [(100, 1, Some(10.0)), (500, 2, Some(11.0)), (900, 2, None)] {
            tick_mobs_at(&mut server, time, 6000);
            assert_eq!(count_kind(&server, MobKind::Drowned), count);
            if let Some(y) = bottom {
                let (x, z) = water_ring_column(server.seed, time, DROWNED_COLUMN_SALT, pos);
                let drowned = server.mobs.last_key_value().unwrap().1;
                assert_eq!(drowned.kind, MobKind::Drowned);
                assert_eq!(
                    drowned.pos().map(f64::floor),
                    [f64::from(x), y, f64::from(z)]
                );
            }
        }
        server.mobs.retain(|_, mob| mob.kind == MobKind::Drowned);
        for _ in 0..HOSTILE_LOCAL_LIMIT - 1 {
            server.spawn_mob(MobKind::Zombie, pos);
        }
        server.game_time = 200;
        let roll = sample(server.seed, 1, server.game_time, HOSTILE_COLUMN_SALT);
        let [dx, dz] = direction(roll);
        let radius = 24.75 + ((roll >> 16) % 2251) as f64 / 100.0;
        let (x, z) = (
            (pos[0] + dx * radius).floor() as i32,
            (pos[2] + dz * radius).floor() as i32,
        );
        for tx in x - 1..=x + 1 {
            for tz in z - 1..=z + 1 {
                insert_chunk(&mut server.world, tx, tz);
                server.world.set_block(tx, 19, tz, blocks::STONE);
            }
        }
        server.spawn_hostile(1, pos, &[(1, pos)]);
        assert_eq!(server.mobs.len(), DROWNED_LOCAL_LIMIT + HOSTILE_LOCAL_LIMIT);
        assert!(server
            .mobs
            .values()
            .filter(|mob| mob.kind == MobKind::Drowned)
            .all(Mob::is_hostile));
    }

    #[test]
    fn drowned_chases_beyond_sixteen_only_when_both_heads_are_underwater() {
        let mut world = arena(16);
        insert_chunk(&mut world, 25, 5);
        let mut drowned = grounded(MobKind::Drowned, [5.5, 1.0, 5.5]);
        let player = [25.5, 1.0, 5.5];
        assert_eq!(drowned.target_range(&world, player), 16.0);
        world.set_block(5, 2, 5, blocks::WATER);
        assert_eq!(drowned.target_range(&world, player), 16.0);
        world.set_block(25, 2, 5, blocks::WATER);
        assert_eq!(drowned.target_range(&world, player), 24.0);
        assert!(!drowned.sun_exposed(&world, true, |_, _, _| false));

        let mut server = Server::new(2026, Generator::Flat);
        server.game_mode = GameMode::Survival;
        server.world = world;
        join_at(&mut server, 1, player);
        drowned.yaw = 0.0;
        let id = server.allocate_entity_id().unwrap();
        server.mobs.insert(id, drowned);
        tick_mobs_at(&mut server, 1, 14000);
        assert_eq!(server.mobs[&id].yaw, 270.0);
    }

    #[test]
    fn glow_squid_spawn_only_in_unlit_water_and_stop_at_three() {
        let mut server = Server::new(2026, Generator::Flat);
        server.game_mode = GameMode::Creative;
        let pos = [0.5, 40.0, 0.5];
        join_at(&mut server, 1, pos);
        let attempts = [(1450, 2), (1850, 3), (2250, 3)];
        for (time, _) in attempts {
            let (x, z) = water_ring_column(server.seed, time, GLOW_SQUID_COLUMN_SALT, pos);
            let y = pos[1] as i32
                + (sample(server.seed, 1, time, GLOW_SQUID_HEIGHT_SALT) % 33) as i32
                - 16;
            for tx in x - 1..=x + 2 {
                for tz in z - 1..=z + 2 {
                    insert_chunk(&mut server.world, tx, tz);
                    server.world.set_block(tx, y, tz, blocks::WATER);
                    server.world.set_block(tx, y - 1, tz, blocks::WATER);
                }
            }
            assert_eq!(glow_squid_spawn_feet(&server.world, x, z, y), None);
            for tx in x - 1..=x + 2 {
                for tz in z - 1..=z + 2 {
                    for yy in y - 2..=y + 1 {
                        if !(x..=x + 1).contains(&tx)
                            || !(z..=z + 1).contains(&tz)
                            || yy == y - 2
                            || yy == y + 1
                        {
                            server.world.set_block(tx, yy, tz, blocks::STONE);
                        }
                    }
                }
            }
            assert_eq!(
                glow_squid_spawn_feet(&server.world, x, z, y).unwrap()[1],
                f64::from(y - 1)
            );
            server.world.set_block(x + 1, y, z, blocks::LAMP_BLOCK);
            assert!(server.world.local_block_light([x, y - 1, z]) > 0);
            assert_eq!(glow_squid_spawn_feet(&server.world, x, z, y), None);
            server.world.set_block(x + 1, y, z, blocks::WATER);
        }
        tick_mobs_at(&mut server, 1449, 14000);
        assert_eq!(count_kind(&server, MobKind::GlowSquid), 0);
        insert_chunk(&mut server.world, 0, 0);
        for y in 39..=41 {
            server.world.set_block(0, y, 0, blocks::WATER);
        }
        for _ in 0..SQUID_LOCAL_LIMIT {
            server.spawn_mob(MobKind::Squid, pos);
        }
        for (time, expected) in attempts {
            tick_mobs_at(&mut server, time, 14000);
            assert_eq!(count_kind(&server, MobKind::GlowSquid), expected);
        }
        assert_eq!(
            count_kind(&server, MobKind::GlowSquid),
            GLOW_SQUID_LOCAL_LIMIT
        );
        assert_eq!(count_kind(&server, MobKind::Squid), SQUID_LOCAL_LIMIT);
    }

    #[test]
    fn the_center_biome_selects_the_entire_mooshroom_herd_and_allows_mycelium() {
        let mut server = Server::new(0, Generator::Terrain2);
        let (x, z) = (160, -3616);
        assert_eq!(server.spawn_biome(x, z).surface, blocks::MYCELIUM);
        let center = [f64::from(x) + 0.5, 81.0, f64::from(z) + 0.5];
        let time = (400..=4000)
            .step_by(400)
            .find(|&time| sample(0, 1, time, 5) % 3 == 2)
            .unwrap();
        server.game_time = time;
        let [dx, dz] = direction(sample(0, 1, time, 3));
        let radius = 24.75 + (sample(0, 1, time, 4) % 2251) as f64 / 100.0;
        let pos = [center[0] - dx * radius, center[1], center[2] - dz * radius];
        for (ox, oz) in HERD_OFFSETS.into_iter().chain([(0, 0)]) {
            let (tx, tz) = (x + ox, z + oz);
            insert_chunk(&mut server.world, tx, tz);
            let ground = if (ox, oz) == (0, 0) {
                blocks::MYCELIUM
            } else {
                blocks::GRASS_BLOCK
            };
            server.world.set_block(tx, 80, tz, ground);
        }
        server.spawn_herd(1, pos, &[(1, pos)]);
        assert_eq!(count_kind(&server, MobKind::Mooshroom), 3);
        assert_eq!(server.nearby_animal_count(pos), 3);
        assert_eq!(server.mobs.values().next().unwrap().pos(), center);

        server.mobs.clear();
        server.generator = Generator::Flat;
        server.terrain = None;
        server.spawn_herd(1, pos, &[(1, pos)]);
        assert!(server.mobs.is_empty());
        server.world.set_block(x, 80, z, blocks::GRASS_BLOCK);
        server.spawn_herd(1, pos, &[(1, pos)]);
        assert_eq!(server.mobs.len(), 3);
        assert_eq!(count_kind(&server, MobKind::Mooshroom), 0);
    }

    #[test]
    fn shearing_mooshrooms_drops_three_mushrooms_and_syncs_a_cow_with_a_new_id() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            let (mut server, id) = combat(mode);
            hold(&mut server, "shears");
            let mob = server.mobs.get_mut(&id).unwrap();
            mob.kind = MobKind::Mooshroom;
            mob.body.velocity = [0.2, 0.1, 0.3];
            mob.health = 6;
            mob.yaw = 45.0;
            let original = mob.clone();
            let viewers = [1, 2, 3];
            for client in [2, 3, 4] {
                join_at(&mut server, client, [40.5, 1.0, 5.5]);
            }
            for client in viewers {
                server
                    .clients
                    .get_mut(&client)
                    .unwrap()
                    .sent
                    .insert(original.chunk());
            }
            server.sync_mobs();
            for client in viewers {
                assert!(server.clients[&client].visible_mobs.contains_key(&id));
            }
            assert!(!server.clients[&4].visible_mobs.contains_key(&id));
            server.take_outbox();
            server.apply(1, C2S::UseEntity { id });
            assert!(!server.mobs.contains_key(&id));
            let (&cow_id, cow) = server.mobs.first_key_value().unwrap();
            assert_eq!(cow.kind, MobKind::Cow);
            assert_eq!(cow.pos(), original.pos());
            assert_eq!(cow.velocity(), original.velocity());
            assert_eq!(cow.health, original.health);
            assert_eq!(cow.yaw, original.yaw);
            let drop = server.entities.values().next().unwrap();
            assert_eq!(server.entities.len(), 1);
            assert_eq!(
                (drop.item, drop.count),
                (items::by_name("red_mushroom").unwrap(), 3)
            );
            let shears = server.clients[&1].inventory.selected_stack().unwrap();
            assert_eq!(shears.damage, u16::from(mode == GameMode::Survival));
            server.sync_mobs();
            let packets = decoded(&mut server);
            assert!(packets.contains(&(1, S2C::Shear)));
            let [x, y, z] = original.pos();
            let spawn = S2C::MobSpawn {
                id: cow_id,
                kind: MobKind::Cow,
                x,
                y,
                z,
                yaw: original.yaw,
            };
            let removal = S2C::EntityRemove { id };
            let updates: Vec<_> = packets
                .into_iter()
                .filter(|(_, packet)| {
                    matches!(packet, S2C::EntityRemove { id: removed } if *removed == id)
                        || matches!(packet, S2C::MobSpawn { id: spawned, .. } if *spawned == cow_id)
                })
                .collect();
            let expected: Vec<_> = viewers
                .into_iter()
                .flat_map(|client| [(client, removal.clone()), (client, spawn.clone())])
                .collect();
            assert_eq!(updates, expected);
        }
    }

    #[test]
    fn only_mooshrooms_round_trip_through_chunk_storage() {
        let mut server = Server::new(0, Generator::Flat);
        server.world.insert_chunk(Chunk::empty(0, 0));
        let pos = [2.5, 4.0, 3.5];
        server.spawn_mob(MobKind::Mooshroom, pos);
        let mob = server.mobs.get_mut(&1).unwrap();
        mob.body.velocity = [0.25, -0.5, 0.75];
        mob.yaw = 45.0;
        mob.health = 7;
        mob.age = 42;
        mob.body.on_ground = true;
        let original = mob.clone();
        for kind in [
            MobKind::Husk,
            MobKind::Stray,
            MobKind::Drowned,
            MobKind::CaveSpider,
            MobKind::GlowSquid,
            MobKind::ZombieVillager,
        ] {
            server.spawn_mob(kind, pos);
        }
        let (_, _, bytes) = server.take_dirty().unwrap();
        let mut restored = Server::new(0, Generator::Flat);
        assert!(restored.load_chunk(0, 0, &bytes));
        assert_eq!(restored.mobs.len(), 1);
        let mooshroom = restored.mobs.values().next().unwrap();
        assert_eq!(mooshroom.kind, MobKind::Mooshroom);
        assert_eq!(mooshroom.pos(), original.pos());
        assert_eq!(mooshroom.velocity(), original.velocity());
        assert_eq!(mooshroom.yaw, original.yaw);
        assert_eq!(mooshroom.health, original.health);
        assert_eq!(mooshroom.age, original.age);
        assert!(mooshroom.body.on_ground);
    }

    #[test]
    fn all_seven_variants_drop_their_registered_items_and_mooshroom_beef_cooks_in_lava() {
        type Loot = &'static [(&'static str, u8, u8)];
        let variants: [(MobKind, Loot); 7] = [
            (MobKind::Husk, &[("rotten_flesh", 0, 2), ("sand", 0, 1)]),
            (MobKind::Stray, &[("bone", 0, 2), ("arrow", 1, 3)]),
            (
                MobKind::Drowned,
                &[("rotten_flesh", 0, 2), ("copper_ingot", 0, 1)],
            ),
            (MobKind::CaveSpider, &[("string", 0, 1)]),
            (
                MobKind::Mooshroom,
                &[
                    ("raw_beef", 1, 3),
                    ("leather", 0, 2),
                    ("red_mushroom", 0, 2),
                ],
            ),
            (MobKind::GlowSquid, &[("ink_sac", 1, 2)]),
            (
                MobKind::ZombieVillager,
                &[("rotten_flesh", 0, 2), ("emerald", 0, 1)],
            ),
        ];
        let mut server = Server::new(0, Generator::Flat);
        let pos = server.spawn();
        for (kind, expected) in variants {
            let mut observed = vec![(u8::MAX, 0); expected.len()];
            for id in 1..=64 {
                server.entities.clear();
                server.drop_mob_loot(id, Mob::new(kind, pos), false);
                for drop in server.entities.values() {
                    assert!(expected
                        .iter()
                        .any(|&(name, _, _)| items::by_name(name) == Some(drop.item)));
                }
                for (&(name, min, max), (seen_min, seen_max)) in expected.iter().zip(&mut observed)
                {
                    let item = items::by_name(name).unwrap();
                    let count: u8 = server
                        .entities
                        .values()
                        .filter(|drop| drop.item == item)
                        .map(|drop| drop.count)
                        .sum();
                    assert!((min..=max).contains(&count));
                    *seen_min = (*seen_min).min(count);
                    *seen_max = (*seen_max).max(count);
                }
            }
            assert_eq!(
                observed,
                expected
                    .iter()
                    .map(|&(_, min, max)| (min, max))
                    .collect::<Vec<_>>()
            );
        }
        server.entities.clear();
        server.drop_mob_loot(1, Mob::new(MobKind::Mooshroom, pos), true);
        assert!(server
            .entities
            .values()
            .any(|drop| Some(drop.item) == items::by_name("cooked_beef")));
        assert!(!server
            .entities
            .values()
            .any(|drop| Some(drop.item) == items::by_name("raw_beef")));
    }
}
