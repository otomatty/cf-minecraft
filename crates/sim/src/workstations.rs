use jmath::{mix_stafford13, JavaRandom};
use world::{blocks, items, Chunk, Fnv64};

use crate::{inventory::Screen, Server};

pub(super) const COMPOST_CURING: u16 = blocks::COMPOSTER + 7;
pub(super) const COMPOST_READY: u16 = blocks::COMPOSTER + 8;
pub(super) const CAULDRON_FULL: u16 = blocks::CAULDRON + 3;
const COMPOST_DELAY: i64 = 20;
const CAULDRON_RAIN_CHANCE: i32 = 20;

pub(super) fn is_barrel(state: u16) -> bool {
    (blocks::BARREL..blocks::BARREL + 12).contains(&state)
}

pub(super) fn is_storage_container(state: u16) -> bool {
    state == blocks::CHEST || is_barrel(state)
}

/// Barrel lids reflect live viewers, which are absent on chunk load.
pub(super) fn close_loaded_barrels(chunk: &mut Chunk) {
    let open_states = (blocks::BARREL + 1..blocks::BARREL + 12).step_by(2);
    for section in &mut chunk.sections {
        if !open_states
            .clone()
            .any(|state| section.states.may_contain(state))
        {
            continue;
        }
        for index in 0..world::palette::SIZE {
            let state = section.states.get(index);
            if is_barrel(state) && (state - blocks::BARREL) % 2 == 1 {
                section.states.set(index, state - 1);
            }
        }
    }
}

impl Server {
    /// These variants preserve collision and support geometry.
    pub(super) fn set_workstation_state(&mut self, pos @ [x, y, z]: [i32; 3], state: u16) {
        if self
            .world
            .set_block(x, y, z, state)
            .is_some_and(|old| old != state)
        {
            self.abort_digs_at(pos);
            self.stats.blocks_changed += 1;
            self.broadcast_block(x, y, z, state);
        }
    }

    pub(super) fn refresh_barrel(&mut self, screen: Screen) {
        let Screen::Chest { pos: [x, y, z] } = screen else {
            return;
        };
        let Some(state) = self.get_block(x, y, z).filter(|&state| is_barrel(state)) else {
            return;
        };
        let open = self
            .clients
            .values()
            .any(|client| client.inventory.screen == screen);
        let base = state - (state - blocks::BARREL) % 2;
        self.set_workstation_state([x, y, z], base + u16::from(open));
    }

    pub(super) fn use_composter(&mut self, id: u32, pos: [i32; 3], state: u16, chance: Option<u8>) {
        if state == COMPOST_READY {
            self.set_workstation_state(pos, blocks::COMPOSTER);
            self.spawn_block_drop(items::by_name("bone_meal").unwrap(), 1, pos, 1.0);
        } else if let Some(chance) = chance.filter(|_| state < COMPOST_CURING) {
            self.clients.get_mut(&id).unwrap().inventory.take_selected();
            let mut hash = Fnv64::new();
            hash.bytes(&self.seed.to_be_bytes());
            hash.bytes(&self.game_time.to_be_bytes());
            for axis in pos {
                hash.i32(axis);
            }
            hash.bytes(&id.to_be_bytes());
            hash.bytes(&self.compost_attempts.to_be_bytes());
            self.compost_attempts += 1;
            if JavaRandom::new(mix_stafford13(hash.finish()) as i64).next_int_bound(100)
                < i32::from(chance)
            {
                let next = state + 1;
                self.set_workstation_state(pos, next);
                if next == COMPOST_CURING {
                    self.schedule_tick(pos, COMPOST_DELAY);
                }
            }
        }
    }

    pub(super) fn tick_cauldron(&mut self, [x, y, z]: [i32; 3], state: u16, hash: u64) {
        if JavaRandom::new((hash >> 12) as i64).next_int_bound(100) < CAULDRON_RAIN_CHANCE
            && self.rain_reaches(x, y, z)
        {
            self.set_workstation_state([x, y, z], state + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Stack;
    use protocol::{C2S, CHEST_SLOT_START, S2C};
    use world::smelting::FAST_SMELT_TICKS;
    use worldgen::Generator;

    const POS: [i32; 3] = [15, 80, 8];

    fn setup(state: u16) -> Server {
        let mut server = Server::new(2026, Generator::Flat);
        server.world.insert_chunk(Chunk::empty(0, 0));
        for id in 1..=2 {
            server.connect(id);
            let client = server.clients.get_mut(&id).unwrap();
            client.joined = true;
            client.pos = [14.5, 80.0, 8.5];
            client.sent.insert((0, 0));
        }
        server.change_block(1, POS, state, false);
        server.take_outbox();
        server
    }

    fn state(server: &Server) -> u16 {
        server.get_block(POS[0], POS[1], POS[2]).unwrap()
    }

    fn use_block(server: &mut Server, id: u32) {
        let [x, y, z] = POS;
        server.apply(id, C2S::UseBlock { x, y, z });
    }

    fn shift_click(server: &mut Server, id: u32, slot: u8) {
        server.apply(
            id,
            C2S::ClickSlot {
                slot,
                button: 0,
                shift: true,
            },
        );
    }

    fn stack(name: &str, count: u8) -> Stack {
        Stack {
            item: items::by_name(name).unwrap(),
            count,
            damage: 0,
        }
    }

    fn hold(server: &mut Server, id: u32, stack: Stack) {
        server
            .clients
            .get_mut(&id)
            .unwrap()
            .inventory
            .set(0, Some(stack))
            .unwrap();
    }

    fn saved(server: &mut Server) -> Vec<u8> {
        let (cx, cz, bytes) = server.take_dirty().unwrap();
        assert_eq!((cx, cz), (0, 0));
        bytes
    }

    #[test]
    fn specialized_furnaces_filter_recipes_and_synchronize_lit_and_progress() {
        for (base, input, output, wrong, screen) in [
            (
                blocks::BLAST_FURNACE,
                "iron_ore",
                "iron_ingot",
                "raw_beef",
                protocol::SCREEN_BLAST_FURNACE,
            ),
            (
                blocks::SMOKER,
                "raw_beef",
                "cooked_beef",
                "iron_ore",
                protocol::SCREEN_SMOKER,
            ),
        ] {
            let facing = base + 4;
            let mut server = setup(facing);
            use_block(&mut server, 1);
            hold(&mut server, 1, stack(wrong, 1));
            shift_click(&mut server, 1, 0);
            assert_eq!(server.furnaces[&POS].slots[0], None);

            server.furnaces.get_mut(&POS).unwrap().slots =
                [Some(stack(wrong, 1)), Some(stack("stick", 1)), None];
            for _ in 0..FAST_SMELT_TICKS {
                server.tick_furnaces();
            }
            assert_eq!(
                server.furnaces[&POS].slots,
                [Some(stack(wrong, 1)), Some(stack("stick", 1)), None]
            );
            assert_eq!(state(&server), facing);

            server.furnaces.get_mut(&POS).unwrap().slots[0] = None;
            hold(&mut server, 1, stack(input, 1));
            shift_click(&mut server, 1, 0);
            for _ in 1..FAST_SMELT_TICKS {
                server.tick_furnaces();
                assert_eq!(server.furnaces[&POS].slots[2], None);
                assert_eq!(state(&server), facing + 1);
            }
            server.send_inventory(1);
            let updates = server.take_outbox();
            assert!(updates.iter().any(|(id, packet)| *id == 1
                && matches!(
                S2C::decode(packet), Ok(S2C::Inventory { screen: actual, progress, .. })
                    if actual == screen && progress == FAST_SMELT_TICKS - 1)));
            assert!(updates.iter().any(|(_, packet)| matches!(
                S2C::decode(packet), Ok(S2C::BlockUpdate { state, .. }) if state == facing + 1)));

            let bytes = saved(&mut server);
            server.unload_chunks(&[(0, 0)]);
            assert!(server.load_chunk(0, 0, &bytes));
            assert_eq!(state(&server), facing + 1);
            server.tick_furnaces();
            assert_eq!(
                server.furnaces[&POS].slots,
                [None, None, Some(stack(output, 1))]
            );
            assert_eq!(state(&server), facing);
        }
    }

    #[test]
    fn barrel_shares_slots_and_closes_on_last_viewer_and_on_restore() {
        let facing = blocks::BARREL + 10;
        let mut server = setup(facing);
        let ore = stack("iron_ore", 4);
        hold(&mut server, 1, ore);
        use_block(&mut server, 1);
        use_block(&mut server, 2);
        assert_eq!(state(&server), facing + 1);
        shift_click(&mut server, 1, 0);
        assert_eq!(server.chests[&POS][0], Some(ore));
        shift_click(&mut server, 2, CHEST_SLOT_START);
        assert!(server.chests[&POS].iter().all(Option::is_none));
        let ore_slot = server.clients[&2]
            .inventory
            .slots()
            .iter()
            .position(|slot| *slot == Some(ore))
            .unwrap();
        shift_click(&mut server, 2, ore_slot as u8);
        assert_eq!(server.chests[&POS][0], Some(ore));

        server.apply(1, C2S::CloseInventory);
        assert_eq!(state(&server), facing + 1);
        let bytes = saved(&mut server);
        server.disconnect(2);
        assert_eq!(state(&server), facing);
        use_block(&mut server, 1);
        assert_eq!(server.chests[&POS][0], Some(ore));
        server.clients.get_mut(&1).unwrap().pos[0] -= 12.0;
        server.tick_screens();
        assert_eq!(state(&server), facing);

        let mut restored = Server::new(2026, Generator::Flat);
        assert!(restored.load_chunk(0, 0, &bytes));
        assert_eq!(state(&restored), facing);
        assert_eq!(restored.chests[&POS][0], Some(ore));
        restored.change_block(1, POS, blocks::AIR, false);
        assert!(!restored.chests.contains_key(&POS));
        assert_eq!(
            restored
                .entities
                .values()
                .map(|e| (e.item, e.count))
                .collect::<Vec<_>>(),
            [(ore.item, ore.count)]
        );
    }

    #[test]
    fn compost_consumes_on_failure_cures_after_twenty_ticks_and_drops_bone_meal() {
        let mut server = setup(blocks::COMPOSTER);
        let stone = stack("stone", 1);
        hold(&mut server, 1, stone);
        use_block(&mut server, 1);
        assert_eq!(state(&server), blocks::COMPOSTER);
        assert_eq!(server.clients[&1].inventory.selected_stack(), Some(stone));

        let mut failures = 0;
        let mut successes = 0;
        hold(&mut server, 1, stack("wheat_seeds", 64));
        for count in (1..=64).rev() {
            let before = state(&server);
            use_block(&mut server, 1);
            assert_eq!(
                server.clients[&1]
                    .inventory
                    .selected_stack()
                    .map_or(0, |s| s.count),
                count - 1
            );
            match state(&server) - before {
                0 => failures += 1,
                1 => successes += 1,
                n => panic!("unexpected level increase: {n}"),
            }
            if state(&server) == COMPOST_CURING {
                break;
            }
        }
        assert_eq!(successes, 7);
        assert!(failures > 0);
        let held = server.clients[&1].inventory.selected_stack();
        use_block(&mut server, 1);
        assert_eq!(server.clients[&1].inventory.selected_stack(), held);

        server.game_time = 19;
        server.tick_scheduled_blocks();
        assert_eq!(state(&server), COMPOST_CURING);
        let bytes = saved(&mut server);
        server.unload_chunks(&[(0, 0)]);
        assert!(server.load_chunk(0, 0, &bytes));
        server.game_time += 1;
        server.tick_scheduled_blocks();
        assert_eq!(state(&server), COMPOST_READY);
        use_block(&mut server, 1);
        assert_eq!(state(&server), blocks::COMPOSTER);
        assert_eq!(server.clients[&1].inventory.selected_stack(), held);
        assert_eq!(
            server
                .entities
                .values()
                .map(|e| (e.item, e.count))
                .collect::<Vec<_>>(),
            [(items::by_name("bone_meal").unwrap(), 1)]
        );
    }

    #[test]
    fn cauldron_swaps_buckets_and_fills_in_rain_only_without_a_roof() {
        let mut server = setup(blocks::CAULDRON);
        let [x, y, z] = POS;
        server.set_game_mode(crate::GameMode::Survival);
        hold(&mut server, 1, stack("water_bucket", 1));
        server.apply(1, C2S::UseBucket { x, y, z });
        assert_eq!(state(&server), CAULDRON_FULL);
        assert_eq!(
            server.clients[&1].inventory.selected_stack(),
            Some(stack("bucket", 1))
        );
        server.apply(1, C2S::UseBucket { x, y, z });
        assert_eq!(state(&server), blocks::CAULDRON);
        assert_eq!(
            server.clients[&1].inventory.selected_stack(),
            Some(stack("water_bucket", 1))
        );

        let random_ticks = |server: &mut Server| {
            for hash in 0..100 {
                server.random_tick_at(POS, hash << 12);
            }
        };
        assert!(server.set_weather_data(100));
        random_ticks(&mut server);
        assert_eq!(state(&server), blocks::CAULDRON);
        assert!(server.set_weather_data(101));
        server.world.set_block(x, y + 1, z, blocks::STONE);
        random_ticks(&mut server);
        assert_eq!(state(&server), blocks::CAULDRON);
        server.world.set_block(x, y + 1, z, blocks::AIR);
        for hash in 0..100 {
            let before = state(&server);
            server.random_tick_at(POS, hash << 12);
            assert!((before..=before + 1).contains(&state(&server)));
            if state(&server) > blocks::CAULDRON {
                break;
            }
        }
        assert_eq!(state(&server), blocks::CAULDRON + 1);
        hold(&mut server, 1, stack("bucket", 1));
        server.apply(1, C2S::UseBucket { x, y, z });
        assert_eq!(state(&server), blocks::CAULDRON + 1);
        assert_eq!(
            server.clients[&1].inventory.selected_stack(),
            Some(stack("bucket", 1))
        );
        random_ticks(&mut server);
        assert_eq!(state(&server), CAULDRON_FULL);
        assert_eq!(server.get_block(x - 1, y, z), Some(blocks::AIR));
        assert!(server.scheduled_blocks.is_empty());
    }
}
