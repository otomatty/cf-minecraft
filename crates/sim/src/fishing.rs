//! Fishing bobbers are transient projectiles owned by one player.
use std::collections::BTreeMap;

use protocol::{FishingSound, S2C};
use world::{blocks, items, Fnv64, World, HEIGHT, MIN_Y};

use crate::{
    arrow::look_direction,
    egg::{Impact, ProjectileSweep},
    inventory::Screen,
    mob::sample,
    point_in_lava, Server,
};

const WAIT_SALT: u64 = 0x4649_5348_5741_4954;
const CATCH_SALT: u64 = 0x4649_5348_4c4f_4f54;
const BITE_TICKS: u8 = 20;
const DRY_LIMIT: u16 = 1200;
const RANGE_SQUARED: f64 = 32.0 * 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Flying,
    Stopped,
    Waiting(u16),
    Biting(u8),
}

#[derive(Clone, Copy)]
pub(super) struct Bobber {
    owner: u32,
    pos: [f64; 3],
    velocity: [f64; 3],
    dry_ticks: u16,
    state: State,
}

pub(super) fn is_rod(item: Option<u16>) -> bool {
    item.is_some_and(|id| items::info(id).is_some_and(|info| info.name == "fishing_rod"))
}

fn cell(pos: [f64; 3]) -> [i32; 3] {
    pos.map(|axis| axis.floor() as i32)
}

fn chunk(pos: [f64; 3]) -> (i32, i32) {
    let [x, _, z] = cell(pos);
    (x >> 4, z >> 4)
}

fn water_surface(world: &World, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
    if !world.get_block(x, y, z).is_some_and(blocks::contains_water) {
        return None;
    }
    let top = (y + 1..MIN_Y + HEIGHT)
        .take_while(|&above| {
            world
                .get_block(x, above, z)
                .is_some_and(blocks::contains_water)
        })
        .last()
        .unwrap_or(y);
    Some([x, top, z])
}

fn in_range(pos: [f64; 3], feet: [f64; 3]) -> bool {
    pos.into_iter()
        .zip(feet)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        <= RANGE_SQUARED
}

fn catch(seed: i64, id: u32, time: i64) -> u16 {
    let name = match sample(seed, id, time, CATCH_SALT) % 100 {
        0..=54 => "raw_cod",
        55..=79 => "raw_salmon",
        80..=92 => "pufferfish",
        _ => "tropical_fish",
    };
    items::by_name(name).unwrap()
}

impl Server {
    pub(super) fn remove_bobber(&mut self, owner: u32) {
        self.bobbers.retain(|_, bobber| bobber.owner != owner);
    }

    pub(super) fn use_fishing_rod(&mut self, owner: u32) {
        let client = &self.clients[&owner];
        if client.inventory.screen != Screen::None {
            return;
        }
        if let Some((&id, &bobber)) = self.bobbers.iter().find(|(_, b)| b.owner == owner) {
            self.bobbers.remove(&id);
            let feet = client.pos;
            if !in_range(bobber.pos, feet) || point_in_lava(&self.world, bobber.pos) {
                return;
            }
            self.fishing_sound(bobber.pos, FishingSound::Reel);
            if matches!(bobber.state, State::Biting(_))
                && water_surface(&self.world, cell(bobber.pos)).is_some()
                && self.next_entity_id != 0
            {
                let [dx, dy, dz] = std::array::from_fn(|axis| feet[axis] - bobber.pos[axis]);
                let lift = (dx * dx + dz * dz).sqrt().sqrt() * 0.08;
                self.spawn_item(
                    catch(self.seed, id, self.game_time),
                    1,
                    bobber.pos,
                    [dx * 0.1, dy * 0.1 + lift, dz * 0.1],
                    0,
                );
                self.damage_held_item(owner);
            }
            return;
        }
        let mut pos = client.pos;
        pos[1] += physics::EYE_HEIGHT;
        let mut velocity = look_direction(client.yaw, client.pitch).map(|axis| axis * 0.6);
        velocity[1] += 0.1;
        if let Some(id) = self.allocate_entity_id() {
            self.bobbers.insert(
                id,
                Bobber {
                    owner,
                    pos,
                    velocity,
                    dry_ticks: 0,
                    state: State::Flying,
                },
            );
            self.fishing_sound(pos, FishingSound::Cast);
        }
    }

    fn fishing_sound(&mut self, pos: [f64; 3], sound: FishingSound) {
        let bytes = S2C::FishingSound { pos, sound }.encode();
        let chunk = chunk(pos);
        for (&id, client) in &self.clients {
            if client.joined && client.sent.contains(&chunk) {
                self.outbox.push((id, bytes.clone()));
            }
        }
    }

    fn fishing_wait(&self, id: u32, [x, y, z]: [i32; 3]) -> State {
        let ticks = (100 + sample(self.seed, id, self.game_time, WAIT_SALT) % 301) as u16;
        State::Waiting(if self.rain_reaches(x, y, z) {
            ticks * 3 / 4
        } else {
            ticks
        })
    }

    pub(super) fn tick_bobbers(&mut self) {
        let mut bobbers = std::mem::take(&mut self.bobbers);
        bobbers.retain(|&id, bobber| self.tick_bobber(id, bobber));
        self.bobbers = bobbers;
    }

    fn tick_bobber(&mut self, id: u32, bobber: &mut Bobber) -> bool {
        let Some(client) = self.clients.get(&bobber.owner) else {
            return false;
        };
        let feet = client.pos;
        if client.health.vitals.dead
            || !is_rod(client.inventory.selected_stack().map(|stack| stack.item))
            || !in_range(bobber.pos, feet)
            || bobber.pos[1] < f64::from(MIN_Y)
            || !self.world.chunks.contains_key(&chunk(bobber.pos))
            || point_in_lava(&self.world, bobber.pos)
        {
            return false;
        }

        let was_floating = matches!(bobber.state, State::Waiting(_) | State::Biting(_));
        let mut surface = water_surface(&self.world, cell(bobber.pos));
        if bobber.state != State::Stopped && (was_floating || surface.is_none()) {
            let sweep = ProjectileSweep {
                pos: bobber.pos,
                velocity: bobber.velocity,
                radius: 0.0625,
            };
            let end = sweep.at(1.0);
            match sweep.environment_hit(&self.world, end, !was_floating) {
                Some((_, Impact::Vanish)) => return false,
                Some((time, Impact::Block)) => {
                    bobber.pos = sweep.at(time);
                    bobber.velocity = [0.0; 3];
                    if !was_floating {
                        bobber.state = State::Stopped;
                    }
                }
                Some((time, Impact::Water(at))) => {
                    bobber.pos = sweep.at(time);
                    // At a cell boundary, use the first water cell entered by the center.
                    surface = water_surface(&self.world, at);
                    for axis in [0, 2] {
                        bobber.pos[axis] = bobber.pos[axis]
                            .clamp(f64::from(at[axis]), f64::from(at[axis] + 1).next_down());
                    }
                }
                Some((_, Impact::Mob(_))) => unreachable!("only blocks are swept"),
                None => bobber.pos = end,
            }
            if was_floating || surface.is_none() {
                surface = water_surface(&self.world, cell(bobber.pos));
            }
        }
        if !in_range(bobber.pos, feet) {
            return false;
        }

        if let Some(top) = surface {
            bobber.state = match bobber.state {
                State::Waiting(1) => State::Biting(BITE_TICKS),
                State::Waiting(ticks) => State::Waiting(ticks - 1),
                State::Biting(1) => self.fishing_wait(id, top),
                State::Biting(ticks) => State::Biting(ticks - 1),
                State::Flying | State::Stopped => self.fishing_wait(id, top),
            };
            bobber.pos[1] = f64::from(top[1] + 1) - 0.1;
            if matches!(bobber.state, State::Biting(_)) {
                bobber.pos[1] -= 0.25;
            }
            bobber.velocity = [bobber.velocity[0] * 0.8, 0.0, bobber.velocity[2] * 0.8];
            bobber.dry_ticks = 0;
        } else {
            if bobber.state != State::Stopped {
                bobber.state = State::Flying;
                bobber.velocity = bobber.velocity.map(|axis| axis * 0.92);
                bobber.velocity[1] -= 0.04;
            }
            bobber.dry_ticks += 1;
        }
        let keep = in_range(bobber.pos, feet) && bobber.dry_ticks < DRY_LIMIT;
        if keep && bobber.state == State::Biting(BITE_TICKS) {
            self.fishing_sound(bobber.pos, FishingSound::Bite);
        }
        keep
    }

    pub(super) fn sync_bobbers(&mut self) {
        for (&viewer, client) in self.clients.iter_mut().filter(|(_, c)| c.joined) {
            let visible: BTreeMap<_, _> = self
                .bobbers
                .iter()
                .filter(|(_, b)| client.sent.contains(&chunk(b.pos)))
                .map(|(&id, b)| (id, b.pos))
                .collect();
            for &id in client
                .visible_bobbers
                .keys()
                .filter(|id| !visible.contains_key(id))
            {
                self.outbox
                    .push((viewer, S2C::EntityRemove { id }.encode()));
            }
            for (&id, &pos) in &visible {
                let [x, y, z] = pos;
                let owner = self.bobbers[&id].owner;
                let packet = match client.visible_bobbers.get(&id) {
                    None => S2C::BobberSpawn {
                        id,
                        owner,
                        local: viewer == owner,
                        pos,
                    },
                    Some(&old) if old != pos => S2C::EntityMove { id, x, y, z },
                    Some(_) => continue,
                };
                self.outbox.push((viewer, packet.encode()));
            }
            client.visible_bobbers = visible;
        }
    }

    pub(super) fn hash_bobbers(&self, hash: &mut Fnv64) {
        if self.bobbers.is_empty() {
            return;
        }
        hash.bytes(b"bobbers");
        hash.i64(self.bobbers.len() as i64);
        for (&id, bobber) in &self.bobbers {
            hash.bytes(&id.to_be_bytes());
            hash.bytes(&bobber.owner.to_be_bytes());
            for axis in bobber.pos.into_iter().chain(bobber.velocity) {
                hash.bytes(&axis.to_bits().to_be_bytes());
            }
            hash.bytes(&bobber.dry_ticks.to_be_bytes());
            match bobber.state {
                State::Flying => hash.u8(0),
                State::Stopped => hash.u8(1),
                State::Waiting(ticks) => {
                    hash.u8(2);
                    hash.bytes(&ticks.to_be_bytes());
                }
                State::Biting(ticks) => {
                    hash.u8(3);
                    hash.u8(ticks);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inventory::matching_recipe, GameMode, Stack};
    use protocol::{PlayerSkin, C2S, PROTOCOL_VERSION};
    use world::{recipes::RECIPES, Chunk};
    use worldgen::Generator;

    const FEET: [f64; 3] = [4.5, 4.0, 4.5];
    const HOOK: [f64; 3] = [4.5, 3.65, 8.5];

    fn stack(name: &str, damage: u16) -> Option<Stack> {
        Some(Stack {
            item: items::by_name(name).unwrap(),
            count: 1,
            damage,
        })
    }

    fn join(server: &mut Server, id: u32) {
        server.connect_at(id, true, Some(FEET), None, PlayerSkin::Steve);
        server.apply(
            id,
            C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            },
        );
        let client = server.clients.get_mut(&id).unwrap();
        client.inventory.set(0, stack("fishing_rod", 0)).unwrap();
        client.sent.insert((0, 0));
    }

    fn server(mode: GameMode) -> Server {
        let mut server = Server::new(2026, Generator::Flat);
        server.set_game_mode(mode);
        server.world.insert_chunk(Chunk::empty(0, 0));
        server.set_weather_data(20_000);
        join(&mut server, 1);
        server
    }

    fn cast(server: &mut Server) -> u32 {
        let id = server.next_entity_id;
        server.apply(1, C2S::UseItem);
        assert!(server.bobbers.contains_key(&id));
        id
    }

    fn make_biting(server: &mut Server) -> u32 {
        let id = cast(server);
        server.world.set_block(4, 3, 8, blocks::WATER);
        let bobber = server.bobbers.get_mut(&id).unwrap();
        bobber.pos = HOOK;
        bobber.state = State::Biting(BITE_TICKS);
        id
    }

    fn advance(server: &mut Server) {
        server.game_time += 1;
        server.tick_bobbers();
    }

    #[test]
    fn rod_is_a_durable_fuel_and_matches_the_shaped_table_recipe() {
        let rod = items::by_name("fishing_rod").unwrap();
        let info = items::info(rod).unwrap();
        assert_eq!(
            (rod, info.max_stack, info.durability, info.fuel),
            (714, 1, Some(64), Some(300))
        );
        let grid = |pattern: [&str; 3]| {
            pattern
                .concat()
                .chars()
                .map(|symbol| match symbol {
                    'S' => stack("stick", 0),
                    'X' => stack("string", 0),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let recipe = matching_recipe(&grid(["  S", " SX", "S X"]), 3, 3, RECIPES).unwrap();
        assert_eq!(
            (recipe.item, recipe.count, recipe.table_only),
            (rod, 1, true)
        );
        assert!(matching_recipe(&grid(["S  ", "XS ", "X S"]), 3, 3, RECIPES).is_none());
    }

    #[test]
    fn use_casts_from_the_eye_then_reels_only_that_players_bobber() {
        let mut s = server(GameMode::Survival);
        join(&mut s, 2);
        let id = cast(&mut s);
        assert_eq!(
            s.bobbers[&id].pos,
            [FEET[0], FEET[1] + physics::EYE_HEIGHT, FEET[2]]
        );
        assert_eq!(s.bobbers[&id].velocity, [0.0, 0.1, 0.6]);
        s.apply(2, C2S::UseItem);
        advance(&mut s);
        assert_eq!(
            s.bobbers[&id].velocity,
            [0.0, 0.1 * 0.92 - 0.04, 0.6 * 0.92]
        );
        s.sync_bobbers();
        let packets = s.take_outbox();
        for viewer in [1, 2] {
            assert!(packets.iter().any(|(receiver, bytes)| {
                *receiver == viewer && matches!(S2C::decode(bytes).unwrap(),
                    S2C::BobberSpawn { id: spawned, owner: 1, local, .. } if spawned == id && local == (viewer == 1))
            }));
        }
        s.apply(1, C2S::UseItem);
        assert_eq!(s.bobbers.values().map(|b| b.owner).collect::<Vec<_>>(), [2]);
        s.sync_bobbers();
        assert_eq!(
            s.take_outbox()
                .iter()
                .filter(|(_, bytes)| S2C::decode(bytes).unwrap() == (S2C::EntityRemove { id }))
                .count(),
            2
        );
        assert!(s.entities.is_empty());
        assert_eq!(
            s.clients[&1].inventory.selected_stack(),
            stack("fishing_rod", 0)
        );
    }

    #[test]
    fn bobber_enters_water_and_floats_at_the_top_of_the_column() {
        let mut s = server(GameMode::Creative);
        let id = cast(&mut s);
        s.world.set_block(4, 1, 4, blocks::WATER);
        s.world.set_block(4, 2, 4, blocks::KELP_PLANT);
        s.world.set_block(4, 3, 4, blocks::WATER);
        s.world.set_block(5, 3, 4, blocks::WATER);
        let b = s.bobbers.get_mut(&id).unwrap();
        b.pos = [3.8, 1.5, 4.5];
        b.velocity = [0.3, -0.1, 0.0];
        advance(&mut s);
        assert_eq!(s.bobbers[&id].pos[1], 3.9);
        assert_eq!(s.bobbers[&id].velocity, [0.3 * 0.8, 0.0, 0.0]);
        assert!(matches!(s.bobbers[&id].state, State::Waiting(100..=400)));
        for _ in 0..10 {
            advance(&mut s);
            assert_eq!(s.bobbers[&id].pos[1], 3.9);
        }
    }

    #[test]
    fn bobber_crossing_water_in_one_tick_uses_the_floored_cell_on_a_face() {
        for (x, floats) in [(5.0, true), (6.0, false)] {
            let mut s = server(GameMode::Creative);
            s.world.set_block(5, 1, 5, blocks::WATER);
            let id = cast(&mut s);
            let b = s.bobbers.get_mut(&id).unwrap();
            b.pos = [x, 1.7, 4.9];
            b.velocity = [0.0, 0.5, 0.4];
            advance(&mut s);
            let b = &s.bobbers[&id];
            assert_eq!(b.pos[0], x);
            if floats {
                assert_eq!(b.pos[1], 1.9);
                assert!(matches!(b.state, State::Waiting(100..=400)));
            } else {
                assert_eq!(b.pos[1], 2.2);
                assert_eq!(b.state, State::Flying);
            }
        }
    }

    #[test]
    fn rain_shortens_each_wait_and_bite_lasts_twenty_ticks_then_rerolls() {
        let mut s = server(GameMode::Creative);
        let id = cast(&mut s);
        s.world.set_block(4, 3, 8, blocks::WATER);
        let column = [4, 3, 8];
        for time in 0..100 {
            s.game_time = time;
            s.set_weather_data(20_000);
            let State::Waiting(dry @ 100..=400) = s.fishing_wait(id, column) else {
                panic!("dry wait outside range");
            };
            s.set_weather_data(20_001);
            assert_eq!(s.fishing_wait(id, column), State::Waiting(dry * 3 / 4));
            s.world.set_block(4, 7, 8, blocks::STONE);
            assert_eq!(s.fishing_wait(id, column), State::Waiting(dry));
            s.world.set_block(4, 7, 8, blocks::AIR);
        }

        let b = s.bobbers.get_mut(&id).unwrap();
        b.pos = [4.5, 3.9, 8.5];
        b.velocity = [0.0; 3];
        b.state = State::Waiting(1);
        s.take_outbox();
        for remaining in (1..=BITE_TICKS).rev() {
            advance(&mut s);
            assert_eq!(s.bobbers[&id].state, State::Biting(remaining));
            assert_eq!(s.bobbers[&id].pos, HOOK);
        }
        let sounds = s
            .take_outbox()
            .into_iter()
            .filter_map(|(_, bytes)| match S2C::decode(&bytes).unwrap() {
                S2C::FishingSound { sound, pos } => Some((sound, pos)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(sounds, [(FishingSound::Bite, HOOK)]);
        advance(&mut s);
        assert_eq!(s.bobbers[&id].state, s.fishing_wait(id, column));
        assert!(matches!(s.bobbers[&id].state, State::Waiting(75..=300)));
        assert_eq!(s.bobbers[&id].pos[1], 3.9);
    }

    #[test]
    fn only_a_bite_launches_a_fish_and_wears_the_survival_rod() {
        for (mode, damage) in [
            (GameMode::Creative, 0),
            (GameMode::Survival, 0),
            (GameMode::Survival, 63),
        ] {
            let mut s = server(mode);
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .set(0, stack("fishing_rod", damage))
                .unwrap();
            let id = make_biting(&mut s);
            s.apply(1, C2S::UseItem);
            assert!(s.bobbers.is_empty());
            let fish = s.entities.values().next().unwrap();
            assert_eq!(fish.item, catch(s.seed, id, s.game_time));
            assert_eq!((fish.pos, fish.count, fish.pickup_delay), (HOOK, 1, 0));
            assert_eq!(fish.velocity, [0.0, (FEET[1] - HOOK[1]) * 0.1 + 0.16, -0.4]);
            let expected = match (mode, damage) {
                (GameMode::Survival, 63) => None,
                (GameMode::Survival, _) => stack("fishing_rod", damage + 1),
                _ => stack("fishing_rod", damage),
            };
            assert_eq!(s.clients[&1].inventory.selected_stack(), expected);
            let broke = s
                .take_outbox()
                .iter()
                .any(|(_, bytes)| S2C::decode(bytes).unwrap() == S2C::ToolBreak);
            assert_eq!(broke, expected.is_none());
        }
    }

    #[test]
    fn a_bite_that_sinks_out_of_range_removes_the_bobber_without_sound() {
        let mut s = server(GameMode::Creative);
        let id = make_biting(&mut s);
        let b = s.bobbers.get_mut(&id).unwrap();
        b.pos = [4.5, 3.9, 8.5];
        b.velocity = [0.0; 3];
        b.state = State::Waiting(1);
        s.clients.get_mut(&1).unwrap().pos = [4.5, 3.9 + 31.9, 8.5];
        s.sync_bobbers();
        s.take_outbox();

        advance(&mut s);
        s.sync_bobbers();
        assert!(s.bobbers.is_empty());
        let packets: Vec<_> = s
            .take_outbox()
            .iter()
            .map(|(_, bytes)| S2C::decode(bytes).unwrap())
            .collect();
        assert_eq!(packets, [S2C::EntityRemove { id }]);
    }

    #[test]
    fn switching_to_another_rod_clears_the_bite_before_using_the_new_rod() {
        let mut s = server(GameMode::Survival);
        let biting = make_biting(&mut s);
        let second_rod = stack("fishing_rod", 5);
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(1, second_rod)
            .unwrap();

        s.apply(1, C2S::SelectSlot { slot: 1 });
        assert!(s.bobbers.is_empty());
        // The next use may arrive before the next simulation tick.
        let fresh = cast(&mut s);
        assert_ne!(fresh, biting);
        assert_eq!(s.bobbers[&fresh].state, State::Flying);
        assert!(s.entities.is_empty());
        assert_eq!(s.clients[&1].inventory.selected_stack(), second_rod);
    }

    #[test]
    fn using_the_rod_in_melee_does_not_wear_it() {
        let mut s = server(GameMode::Survival);
        s.spawn_mob(crate::mob::MobKind::Cow, [4.5, 4.0, 5.5]);
        let (&mob, target) = s.mobs.first_key_value().unwrap();
        let health = target.health;
        s.apply(1, C2S::Attack { id: mob });
        assert!(s.mobs[&mob].health < health);
        assert_eq!(
            s.clients[&1].inventory.selected_stack(),
            stack("fishing_rod", 0)
        );
    }

    #[test]
    fn bobber_stops_at_solids_and_expires_after_twelve_hundred_dry_ticks() {
        let mut s = server(GameMode::Creative);
        let id = cast(&mut s);
        s.world.set_block(4, 5, 5, blocks::STONE);
        for _ in 0..1199 {
            advance(&mut s);
        }
        let b = &s.bobbers[&id];
        assert_eq!(b.state, State::Stopped);
        assert_eq!((b.velocity, b.pos[2]), ([0.0; 3], 5.0 - 0.0625));
        advance(&mut s);
        assert!(s.bobbers.is_empty());
    }

    #[test]
    fn switching_death_disconnect_distance_lava_and_void_remove_bobbers() {
        for reason in ["switch", "death", "disconnect", "distance", "lava", "void"] {
            let mut s = server(GameMode::Survival);
            let id = cast(&mut s);
            let b = s.bobbers.get_mut(&id).unwrap();
            match reason {
                "switch" => s.apply(1, C2S::SelectSlot { slot: 1 }),
                "death" => s.finish_player_death(1),
                "disconnect" => s.disconnect(1),
                "distance" => {
                    // Same horizontal position, with a vertical separation beyond the limit.
                    assert!(in_range([FEET[0], FEET[1] + 32.0, FEET[2]], FEET));
                    b.pos[1] = FEET[1] + 32.01;
                }
                "lava" => {
                    s.world.set_block(4, 5, 5, blocks::LAVA);
                }
                "void" => {
                    let y = f64::from(MIN_Y) + 0.01;
                    b.pos[1] = y;
                    b.velocity[1] = -0.2;
                    s.clients.get_mut(&1).unwrap().pos[1] = y;
                }
                _ => unreachable!(),
            }
            advance(&mut s);
            assert!(s.bobbers.is_empty(), "{reason}");
        }
    }

    #[test]
    fn catch_has_four_outcomes_and_fishing_is_deterministic() {
        let outcomes: std::collections::BTreeSet<_> =
            (0..1024).map(|time| catch(2026, 1, time)).collect();
        assert_eq!(outcomes, [705, 707, 709, 710].into());
        let run = || {
            let mut s = server(GameMode::Survival);
            let id = make_biting(&mut s);
            let b = s.bobbers.get_mut(&id).unwrap();
            b.state = State::Waiting(1);
            b.velocity = [0.0; 3];
            let mut hashes: Vec<_> = (0..27)
                .map(|_| {
                    advance(&mut s);
                    s.state_hash()
                })
                .collect();
            for _ in 0..400 {
                if matches!(s.bobbers[&id].state, State::Biting(_)) {
                    break;
                }
                advance(&mut s);
                hashes.push(s.state_hash());
            }
            assert!(matches!(s.bobbers[&id].state, State::Biting(_)));
            s.apply(1, C2S::UseItem);
            (
                hashes,
                s.state_hash(),
                s.entities.values().next().unwrap().item,
            )
        };
        assert_eq!(run(), run());
    }
}
