//! Fishing bobbers are transient and keyed by their owner's connection ID.
use std::collections::BTreeMap;

use physics::{Aabb, BlockWorld, CollisionWorld};
use protocol::S2C;
use world::{blocks, items, BlockState, Fnv64, World, HEIGHT, MIN_Y};

use crate::{
    arrow::look_direction, egg::sweep_entry, inventory::Screen, mob::sample, Client, Server,
};

const MAX_DISTANCE: f64 = 32.0;
const BITE_TICKS: u8 = 20;
const WAIT_SALT: u64 = 0x4649_5348_5741_4954;
const CATCH_SALT: u64 = 0x4649_5348_4341_5443;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Flying,
    Grounded,
    Floating { wait: Option<u16>, bite: u8 },
}

pub(super) struct Bobber {
    id: u32,
    slot: u8,
    pos: [f64; 3],
    velocity: [f64; 3],
    stage: Stage,
}

#[derive(Clone, Copy)]
enum Impact {
    Ground,
    Water(i32, i32, i32),
    Vanish,
}

fn chunk([x, _, z]: [f64; 3]) -> (i32, i32) {
    (x.floor() as i32 >> 4, z.floor() as i32 >> 4)
}

fn water_surface(world: &World, x: i32, mut y: i32, z: i32) -> Option<(i32, f64, BlockState)> {
    let mut state = world
        .get_block(x, y, z)
        .filter(|&state| blocks::contains_water(state))?;
    let mut above = world.get_block(x, y + 1, z)?;
    while blocks::contains_water(above) {
        y += 1;
        state = above;
        above = world.get_block(x, y + 1, z)?;
    }
    Some((
        y,
        f64::from(y) + blocks::fluid_surface_height(state, above)?,
        above,
    ))
}

fn catch_for_roll(roll: i32) -> &'static str {
    match roll {
        0..60 => "cod",
        60..85 => "salmon",
        85..98 => "pufferfish",
        _ => "tropical_fish",
    }
}

impl Client {
    pub(super) fn fishing_rod_selected(&self) -> bool {
        self.inventory
            .selected_stack()
            .and_then(|stack| items::info(stack.item))
            .is_some_and(|item| item.name == "fishing_rod")
    }
}

impl Bobber {
    pub(super) fn chunk(&self) -> (i32, i32) {
        chunk(self.pos)
    }

    fn biting(&self) -> bool {
        matches!(self.stage, Stage::Floating { bite: 1.., .. })
    }

    fn owner_valid(&self, client: &Client) -> bool {
        let mut eye = client.pos;
        eye[1] += physics::EYE_HEIGHT;
        client.joined
            && !client.health.vitals.dead
            && client.inventory.selected() == self.slot
            && client.fishing_rod_selected()
            && self
                .pos
                .iter()
                .zip(eye)
                .map(|(pos, eye)| (pos - eye).powi(2))
                .sum::<f64>()
                <= MAX_DISTANCE * MAX_DISTANCE
    }

    fn impact(&self, world: &World, end: [f64; 3]) -> Option<(f64, Impact)> {
        let [lx, ly, lz] = std::array::from_fn(|i| self.pos[i].min(end[i]).floor() as i32);
        let [hx, hy, hz] = std::array::from_fn(|i| self.pos[i].max(end[i]).floor() as i32);
        let mut hit = (end[1] < f64::from(MIN_Y)).then(|| {
            (
                (f64::from(MIN_Y) - self.pos[1]) / self.velocity[1],
                Impact::Vanish,
            )
        });
        let mut record = |bounds, impact| {
            if let Some(time) = sweep_entry(self.pos, self.velocity, bounds, 0.0) {
                if hit.is_none_or(|(best, previous)| {
                    time < best || (time == best && matches!(previous, Impact::Water(..)))
                }) {
                    hit = Some((time, impact));
                }
            }
        };
        let collisions = BlockWorld(|x, y, z| world.get_block(x, y, z));
        for x in lx..=hx {
            for z in lz..=hz {
                if !world.chunks.contains_key(&(x >> 4, z >> 4)) {
                    let mut column = Aabb::block(x, 0, z);
                    column.min[1] = f64::NEG_INFINITY;
                    column.max[1] = f64::INFINITY;
                    for axis in [0, 2] {
                        if self.velocity[axis] == 0.0 {
                            column.min[axis] = f64::NEG_INFINITY;
                            column.max[axis] = f64::INFINITY;
                        }
                    }
                    record(column, Impact::Vanish);
                    continue;
                }
                // Fences can extend above their cell.
                for y in (ly - 1).max(MIN_Y)..=hy.min(MIN_Y + HEIGHT - 1) {
                    let state = world.get_block(x, y, z).unwrap_or(blocks::AIR);
                    if blocks::is_lava(state) || blocks::contains_water(state) {
                        let above = world.get_block(x, y + 1, z).unwrap_or(blocks::AIR);
                        let mut bounds = Aabb::block(x, y, z);
                        bounds.max[1] =
                            f64::from(y) + blocks::fluid_surface_height(state, above).unwrap();
                        let impact = if blocks::is_lava(state) {
                            Impact::Vanish
                        } else {
                            Impact::Water(x, y, z)
                        };
                        record(bounds, impact);
                    }
                    collisions
                        .collision_boxes(x, y, z, &mut |bounds| record(bounds, Impact::Ground));
                }
            }
        }
        hit.or_else(|| (!world.chunks.contains_key(&chunk(end))).then_some((1.0, Impact::Vanish)))
    }
}

impl Server {
    pub(super) fn check_fishing_owner(&mut self, owner: u32) {
        if self
            .bobbers
            .get(&owner)
            .is_some_and(|bobber| !bobber.owner_valid(&self.clients[&owner]))
        {
            self.bobbers.remove(&owner);
        }
    }

    pub(super) fn use_fishing_rod(&mut self, owner: u32) {
        let client = &self.clients[&owner];
        if client.inventory.screen != Screen::None {
            return;
        }
        if let Some(bobber) = self.bobbers.remove(&owner) {
            if !bobber.owner_valid(client) {
                return;
            }
            if bobber.biting() {
                let roll = self
                    .fishing_random(bobber.id, CATCH_SALT)
                    .next_int_bound(100);
                let item = items::by_name(catch_for_roll(roll)).unwrap();
                let client = self.clients.get_mut(&owner).unwrap();
                let pos = client.pos;
                if client.inventory.add(item, 1) == 0 {
                    client.inventory_dirty = true;
                } else {
                    self.spawn_item(item, 1, pos, [0.0; 3], 10);
                }
                self.fishing_splash(bobber.pos);
                self.wear_held_item(owner);
            } else if bobber.stage == Stage::Grounded {
                self.wear_held_item(owner);
            }
            return;
        }
        let mut pos = client.pos;
        pos[1] += physics::EYE_HEIGHT;
        let slot = client.inventory.selected();
        let velocity = look_direction(client.yaw, client.pitch).map(|axis| axis * 0.6);
        let Some(id) = self.allocate_entity_id() else {
            return;
        };
        self.bobbers.insert(
            owner,
            Bobber {
                id,
                slot,
                pos,
                velocity,
                stage: Stage::Flying,
            },
        );
    }

    fn fishing_random(&self, id: u32, salt: u64) -> jmath::JavaRandom {
        jmath::JavaRandom::new(sample(self.seed, id, self.game_time, salt) as i64)
    }

    fn fishing_wait(&self, id: u32, x: i32, y: i32, z: i32) -> u16 {
        let wait = 100 + self.fishing_random(id, WAIT_SALT).next_int_bound(501) as u16;
        if self.rain_reaches(x, y, z) {
            wait * 3 / 4
        } else {
            wait
        }
    }

    fn fishing_splash(&mut self, pos: [f64; 3]) {
        let bytes = S2C::FishingSplash { pos }.encode();
        for (&viewer, client) in &self.clients {
            if client.joined && client.sent.contains(&chunk(pos)) {
                self.outbox.push((viewer, bytes.clone()));
            }
        }
    }

    pub(super) fn tick_fishing(&mut self) {
        let mut bobbers = std::mem::take(&mut self.bobbers);
        bobbers.retain(|&owner, bobber| {
            let loaded = |server: &Self, bobber: &Bobber| {
                bobber.owner_valid(&server.clients[&owner])
                    && bobber.pos[1] >= f64::from(MIN_Y)
                    && server.world.chunks.contains_key(&bobber.chunk())
            };
            loaded(self, bobber) && self.tick_bobber(bobber) && loaded(self, bobber)
        });
        self.bobbers = bobbers;
    }

    fn tick_bobber(&mut self, bobber: &mut Bobber) -> bool {
        if crate::point_in_lava(&self.world, bobber.pos) {
            return false;
        }
        match bobber.stage {
            Stage::Grounded => {}
            Stage::Flying => {
                let end = std::array::from_fn(|i| bobber.pos[i] + bobber.velocity[i]);
                if let Some((time, impact)) = bobber.impact(&self.world, end) {
                    let time = if matches!(impact, Impact::Ground) {
                        (time - 1e-7).max(0.0)
                    } else {
                        time
                    };
                    bobber.pos = std::array::from_fn(|i| bobber.pos[i] + time * bobber.velocity[i]);
                    bobber.velocity = [0.0; 3];
                    match impact {
                        Impact::Vanish => return false,
                        Impact::Ground => {
                            bobber.stage = Stage::Grounded;
                        }
                        Impact::Water(x, y, z) => {
                            for (axis, cell) in [(0, x), (2, z)] {
                                let cell = f64::from(cell);
                                bobber.pos[axis] =
                                    bobber.pos[axis].clamp(cell + 1e-7, cell + 1.0 - 1e-7);
                            }
                            let (y, height, above) = water_surface(&self.world, x, y, z).unwrap();
                            bobber.pos[1] = height;
                            let wait = (above == blocks::AIR)
                                .then(|| self.fishing_wait(bobber.id, x, y, z));
                            bobber.stage = Stage::Floating { wait, bite: 0 };
                            self.fishing_splash(bobber.pos);
                        }
                    }
                } else {
                    bobber.pos = end;
                    bobber.velocity[1] -= 0.03;
                }
            }
            Stage::Floating { mut wait, mut bite } => {
                let [x, y, z] = bobber.pos.map(|axis| axis.floor() as i32);
                let Some((y, height, above)) = water_surface(&self.world, x, y, z) else {
                    bobber.stage = Stage::Flying;
                    bobber.velocity[1] = -0.03;
                    return true;
                };
                bobber.pos[1] = height;
                if bite > 0 {
                    bite -= 1;
                } else if above == blocks::AIR {
                    let left = wait.get_or_insert_with(|| self.fishing_wait(bobber.id, x, y, z));
                    *left -= 1;
                    if *left == 0 {
                        wait = None;
                        bite = BITE_TICKS;
                        self.fishing_splash(bobber.pos);
                    }
                }
                bobber.stage = Stage::Floating { wait, bite };
            }
        }
        true
    }

    pub(super) fn sync_fishing(&mut self) {
        for (&viewer, client) in self.clients.iter_mut().filter(|(_, client)| client.joined) {
            let mut visible = BTreeMap::new();
            for (&owner, bobber) in &self.bobbers {
                if !client.sent.contains(&bobber.chunk()) {
                    continue;
                }
                let id = bobber.id;
                let pos = bobber.pos;
                let biting = bobber.biting();
                visible.insert(id, (pos, biting));
                let packet = match client.visible_bobbers.get(&id) {
                    None => S2C::FishingSpawn {
                        id,
                        pos,
                        owner,
                        own: viewer == owner,
                        biting,
                    },
                    Some(&previous) if previous != (pos, biting) => {
                        S2C::FishingMove { id, pos, biting }
                    }
                    Some(_) => continue,
                };
                self.outbox.push((viewer, packet.encode()));
            }
            for &id in client
                .visible_bobbers
                .keys()
                .filter(|id| !visible.contains_key(id))
            {
                self.outbox
                    .push((viewer, S2C::EntityRemove { id }.encode()));
            }
            client.visible_bobbers = visible;
        }
    }

    pub(super) fn hash_fishing(&self, hash: &mut Fnv64) {
        if self.bobbers.is_empty() {
            return;
        }
        hash.bytes(b"fishing");
        hash.i64(self.bobbers.len() as i64);
        for (&owner, bobber) in &self.bobbers {
            hash.bytes(&owner.to_be_bytes());
            hash.bytes(&bobber.id.to_be_bytes());
            hash.u8(bobber.slot);
            for axis in bobber.pos.into_iter().chain(bobber.velocity) {
                hash.bytes(&axis.to_bits().to_be_bytes());
            }
            match bobber.stage {
                Stage::Flying => hash.u8(0),
                Stage::Grounded => hash.u8(1),
                Stage::Floating { wait, bite } => {
                    hash.u8(2);
                    hash.bytes(&wait.unwrap_or(0).to_be_bytes());
                    hash.u8(bite);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GameMode, Stack};
    use protocol::{PlayerSkin, C2S, PROTOCOL_VERSION};
    use world::Chunk;

    fn setup(mode: GameMode) -> Server {
        let mut server = Server::new(2026, worldgen::Generator::Flat);
        server.game_mode = mode;
        server.world.insert_chunk(Chunk::empty(0, 0));
        join(&mut server, 1);
        let client = server.clients.get_mut(&1).unwrap();
        client.pitch = 90.0;
        client
            .inventory
            .set(0, Some(stack("fishing_rod", 1, 0)))
            .unwrap();
        server
    }

    fn join(server: &mut Server, id: u32) {
        server.connect_at(id, true, Some([0.5, 81.0, 0.5]), None, PlayerSkin::Steve);
        server.apply(
            id,
            C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            },
        );
        server.clients.get_mut(&id).unwrap().sent.insert((0, 0));
    }

    fn stack(name: &str, count: u8, damage: u16) -> Stack {
        Stack {
            item: items::by_name(name).unwrap(),
            count,
            damage,
        }
    }

    fn use_rod(server: &mut Server) {
        server.apply(1, C2S::UseItem);
    }

    fn step(server: &mut Server, ticks: usize) {
        for _ in 0..ticks {
            server.game_time += 1;
            server.tick_fishing();
            server.sync_fishing();
        }
    }

    fn float(server: &mut Server, state: u16) -> u16 {
        server.world.set_block(0, 80, 0, state);
        use_rod(server);
        while server.bobbers[&1].stage == Stage::Flying {
            step(server, 1);
        }
        let Stage::Floating {
            wait: Some(wait),
            bite: 0,
        } = server.bobbers[&1].stage
        else {
            panic!("expected floating bobber");
        };
        wait
    }

    fn selected(server: &Server) -> Option<Stack> {
        server.clients[&1].inventory.selected_stack()
    }

    fn count_catch(server: &Server) -> usize {
        ["cod", "salmon", "tropical_fish", "pufferfish"]
            .into_iter()
            .filter(|name| {
                server.clients[&1]
                    .inventory
                    .first_slot_with(items::by_name(name).unwrap())
                    .is_some()
            })
            .count()
    }

    fn packets(server: &mut Server) -> Vec<(u32, S2C)> {
        server
            .take_outbox()
            .into_iter()
            .map(|(id, bytes)| (id, S2C::decode(&bytes).unwrap()))
            .collect()
    }

    #[test]
    fn casts_from_eyes_and_syncs_only_to_viewers_with_the_chunk() {
        let mut server = setup(GameMode::Survival);
        join(&mut server, 2);
        join(&mut server, 3);
        server.clients.get_mut(&3).unwrap().sent.clear();
        packets(&mut server);
        use_rod(&mut server);
        let bobber = &server.bobbers[&1];
        let id = bobber.id;
        assert_eq!(bobber.pos, [0.5, 81.0 + physics::EYE_HEIGHT, 0.5]);
        assert_eq!(bobber.velocity, [0.0, -0.6, 0.0]);
        step(&mut server, 1);
        let pos = server.bobbers[&1].pos;
        assert_eq!(
            packets(&mut server),
            [
                (
                    1,
                    S2C::FishingSpawn {
                        id,
                        pos,
                        owner: 1,
                        own: true,
                        biting: false
                    }
                ),
                (
                    2,
                    S2C::FishingSpawn {
                        id,
                        pos,
                        owner: 1,
                        own: false,
                        biting: false
                    }
                ),
            ]
        );
        step(&mut server, 1);
        assert_eq!(server.bobbers[&1].velocity[1], -0.66);
        let pos = server.bobbers[&1].pos;
        assert_eq!(
            packets(&mut server),
            [
                (
                    1,
                    S2C::FishingMove {
                        id,
                        pos,
                        biting: false
                    }
                ),
                (
                    2,
                    S2C::FishingMove {
                        id,
                        pos,
                        biting: false
                    }
                ),
            ]
        );
        server.clients.get_mut(&2).unwrap().sent.clear();
        step(&mut server, 1);
        assert!(packets(&mut server).contains(&(2, S2C::EntityRemove { id })));
        assert_eq!(selected(&server), Some(stack("fishing_rod", 1, 0)));
    }

    #[test]
    fn floats_at_source_and_flowing_water_surface_without_drifting() {
        for state in [blocks::WATER, blocks::FLOWING_WATER + 2] {
            let mut server = setup(GameMode::Survival);
            let wait = float(&mut server, state);
            assert!((100..=600).contains(&wait));
            let pos = [
                0.5,
                80.0 + blocks::fluid_surface_height(state, blocks::AIR).unwrap(),
                0.5,
            ];
            assert_eq!(server.bobbers[&1].pos, pos);
            assert!(packets(&mut server).contains(&(1, S2C::FishingSplash { pos })));
            step(&mut server, 10);
            assert_eq!(server.bobbers[&1].pos, pos);
        }
    }

    #[test]
    fn solid_blocks_stop_the_bobber_and_reeling_wears_the_rod() {
        let mut server = setup(GameMode::Survival);
        server.world.set_block(0, 80, 0, blocks::STONE);
        use_rod(&mut server);
        step(&mut server, 8);
        let bobber = &server.bobbers[&1];
        assert_eq!(bobber.stage, Stage::Grounded);
        assert!((bobber.pos[1] - 81.0).abs() < 1e-6);
        use_rod(&mut server);
        assert_eq!(count_catch(&server), 0);
        assert!(server.bobbers.is_empty());
        assert_eq!(selected(&server), Some(stack("fishing_rod", 1, 1)));
    }

    #[test]
    fn waiting_then_reeling_during_a_bite_grants_a_fish_and_wears_the_rod() {
        let mut server = setup(GameMode::Survival);
        let wait = float(&mut server, blocks::WATER);
        let id = server.bobbers[&1].id;
        step(&mut server, usize::from(wait) - 1);
        assert!(!server.bobbers[&1].biting());
        packets(&mut server);
        step(&mut server, 1);
        let pos = server.bobbers[&1].pos;
        assert_eq!(
            packets(&mut server),
            [
                (1, S2C::FishingSplash { pos }),
                (
                    1,
                    S2C::FishingMove {
                        id,
                        pos,
                        biting: true
                    }
                ),
            ]
        );
        use_rod(&mut server);
        assert_eq!(count_catch(&server), 1);
        assert_eq!(selected(&server), Some(stack("fishing_rod", 1, 1)));
        assert!(server.bobbers.is_empty());
        step(&mut server, 1);
        assert_eq!(
            packets(&mut server),
            [
                (1, S2C::FishingSplash { pos }),
                (1, S2C::EntityRemove { id }),
            ]
        );
    }

    #[test]
    fn early_reeling_is_free_and_a_missed_bite_restarts_the_wait() {
        let mut server = setup(GameMode::Survival);
        float(&mut server, blocks::WATER);
        use_rod(&mut server);
        assert!(server.bobbers.is_empty());
        assert_eq!(count_catch(&server), 0);
        assert_eq!(selected(&server), Some(stack("fishing_rod", 1, 0)));

        let wait = float(&mut server, blocks::WATER);
        step(&mut server, usize::from(wait) + usize::from(BITE_TICKS) - 1);
        assert!(server.bobbers[&1].biting());
        step(&mut server, 1);
        assert_eq!(
            server.bobbers[&1].stage,
            Stage::Floating {
                wait: None,
                bite: 0
            }
        );
        step(&mut server, 1);
        assert!(matches!(
            server.bobbers[&1].stage,
            Stage::Floating {
                wait: Some(99..=599),
                bite: 0
            }
        ));
        use_rod(&mut server);
        assert_eq!(count_catch(&server), 0);
        assert_eq!(selected(&server), Some(stack("fishing_rod", 1, 0)));
    }

    #[test]
    fn selecting_another_slot_distance_death_disconnect_and_unload_remove_the_bobber() {
        let mut server = setup(GameMode::Survival);
        server
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(1, Some(stack("fishing_rod", 1, 0)))
            .unwrap();
        use_rod(&mut server);
        server.apply(1, C2S::SelectSlot { slot: 1 });
        assert!(server.bobbers.is_empty());
        use_rod(&mut server);
        server.clients.get_mut(&1).unwrap().pos[0] += 33.0;
        step(&mut server, 1);
        assert!(server.bobbers.is_empty());
        assert_eq!(selected(&server), Some(stack("fishing_rod", 1, 0)));
        server.clients.get_mut(&1).unwrap().pos[0] -= 33.0;
        use_rod(&mut server);
        server.unload_chunks(&[(0, 0)]);
        assert!(server.bobbers.is_empty());
        server.world.insert_chunk(Chunk::empty(0, 0));
        use_rod(&mut server);
        server.finish_player_death(1);
        assert!(server.bobbers.is_empty());
        server
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(1, Some(stack("fishing_rod", 1, 0)))
            .unwrap();
        use_rod(&mut server);
        assert!(!server.bobbers.is_empty());
        server.disconnect(1);
        assert!(server.bobbers.is_empty());
    }

    #[test]
    fn exposed_rain_shortens_the_wait_and_air_is_required_immediately_above() {
        let mut server = setup(GameMode::Survival);
        let dry = server.fishing_wait(10, 0, 80, 0);
        server.weather.raining = true;
        assert_eq!(server.fishing_wait(10, 0, 80, 0), dry * 3 / 4);
        server.world.set_block(0, 84, 0, blocks::GLASS);
        assert_eq!(server.fishing_wait(10, 0, 80, 0), dry);
        server.world.set_block(0, 84, 0, blocks::AIR);
        server.weather.raining = false;
        let wait = float(&mut server, blocks::WATER);
        server.world.set_block(0, 81, 0, blocks::GLASS);
        step(&mut server, 700);
        assert_eq!(
            server.bobbers[&1].stage,
            Stage::Floating {
                wait: Some(wait),
                bite: 0
            }
        );
        server.world.set_block(0, 81, 0, blocks::AIR);
        step(&mut server, usize::from(wait));
        assert!(server.bobbers[&1].biting());
    }

    #[test]
    fn catch_weights_and_seeded_draws_are_stable() {
        let weights = [
            ("cod", 60),
            ("salmon", 25),
            ("pufferfish", 13),
            ("tropical_fish", 2),
        ];
        for (fish, weight) in weights {
            assert_eq!(
                (0..100)
                    .filter(|&roll| catch_for_roll(roll) == fish)
                    .count(),
                weight
            );
        }
        let mut server = setup(GameMode::Survival);
        let mut replay = setup(GameMode::Survival);
        let mut counts = BTreeMap::new();
        for tick in 0..5000 {
            server.game_time = tick;
            replay.game_time = tick;
            let roll = server.fishing_random(3, CATCH_SALT).next_int_bound(100);
            assert_eq!(
                roll,
                replay.fishing_random(3, CATCH_SALT).next_int_bound(100)
            );
            *counts.entry(catch_for_roll(roll)).or_insert(0_i32) += 1;
        }
        for (fish, weight) in weights {
            assert!(
                (counts[fish] - weight as i32 * 50).abs() < 115,
                "{fish}: {}",
                counts[fish]
            );
        }
    }

    #[test]
    fn creative_catches_fish_without_wear() {
        let mut server = setup(GameMode::Creative);
        let wait = float(&mut server, blocks::WATER);
        step(&mut server, usize::from(wait));
        use_rod(&mut server);
        assert_eq!(count_catch(&server), 1);
        assert_eq!(selected(&server), Some(stack("fishing_rod", 1, 0)));
    }

    #[test]
    fn overflow_drops_at_the_players_feet_and_the_last_use_breaks_the_rod() {
        let mut server = setup(GameMode::Survival);
        let inventory = &mut server.clients.get_mut(&1).unwrap().inventory;
        inventory.set(0, Some(stack("fishing_rod", 1, 63))).unwrap();
        for slot in 1..36 {
            inventory
                .set(slot, Some(stack("cobblestone", 64, 0)))
                .unwrap();
        }
        let wait = float(&mut server, blocks::WATER);
        step(&mut server, usize::from(wait));
        use_rod(&mut server);
        assert_eq!(selected(&server), None);
        assert_eq!(count_catch(&server), 0);
        let item = server.entities.values().next().unwrap();
        assert_eq!(item.pos, server.clients[&1].pos);
        assert_eq!(item.count, 1);
        assert!(packets(&mut server).contains(&(1, S2C::ToolBreak)));
    }

    #[test]
    fn lava_below_the_world_and_unloaded_destinations_remove_without_wear() {
        for lava in [Some(blocks::LAVA), Some(blocks::FLOWING_LAVA), None] {
            let mut server = setup(GameMode::Survival);
            if let Some(lava) = lava {
                server.world.set_block(0, 80, 0, lava);
            } else {
                server.clients.get_mut(&1).unwrap().pos[1] = f64::from(MIN_Y);
            }
            use_rod(&mut server);
            step(&mut server, 20);
            assert!(server.bobbers.is_empty());
            assert_eq!(selected(&server), Some(stack("fishing_rod", 1, 0)));
        }
        let mut server = setup(GameMode::Survival);
        let client = server.clients.get_mut(&1).unwrap();
        client.pos[2] = 15.8;
        client.pitch = 0.0;
        use_rod(&mut server);
        step(&mut server, 1);
        assert!(server.bobbers.is_empty());
        assert_eq!(selected(&server), Some(stack("fishing_rod", 1, 0)));
    }
}
