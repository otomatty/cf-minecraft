//! Scheduled block updates, fluid flow and bucket interactions.

use crate::workstations::{CAULDRON_FULL, COMPOST_CURING, COMPOST_READY};
use world::{blocks, items, HEIGHT, MIN_Y};

use crate::{inventory, players_keep_chunk, GameMode, Server, Stack};

pub(super) const WATER_FLOW_DELAY: i64 = 5;
pub(super) const LAVA_FLOW_DELAY: i64 = 30;
const HORIZONTAL: [[i32; 3]; 4] = [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const ABOVE: [i32; 3] = [0, 1, 0];
const BELOW: [i32; 3] = [0, -1, 0];

fn offset(pos: [i32; 3], delta: [i32; 3]) -> [i32; 3] {
    std::array::from_fn(|axis| pos[axis].wrapping_add(delta[axis]))
}

pub(super) fn neighbors(pos: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    [ABOVE, BELOW]
        .into_iter()
        .chain(HORIZONTAL)
        .map(move |delta| offset(pos, delta))
}

#[derive(Clone, Copy)]
struct Fluid {
    source: u16,
    first_flow: u16,
    falling: u16,
    delay: i64,
}

impl Fluid {
    const WATER: Self = Self {
        source: blocks::WATER,
        first_flow: blocks::FLOWING_WATER,
        falling: blocks::FALLING_WATER,
        delay: WATER_FLOW_DELAY,
    };
    const LAVA: Self = Self {
        source: blocks::LAVA,
        first_flow: blocks::FLOWING_LAVA,
        falling: blocks::FALLING_LAVA,
        delay: LAVA_FLOW_DELAY,
    };

    fn for_state(state: u16) -> Option<Self> {
        if blocks::contains_water(state) {
            Some(Self::WATER)
        } else if blocks::is_lava(state) {
            Some(Self::LAVA)
        } else {
            None
        }
    }

    fn is_flowing(self, state: u16) -> bool {
        (self.first_flow..=self.falling).contains(&state)
    }

    fn can_displace(state: u16) -> bool {
        state == blocks::AIR || blocks::info(state).washes_away
    }

    fn can_place_source(self, state: u16) -> bool {
        Self::can_displace(state) || self.is_flowing(state)
    }

    fn next_level(self, state: u16) -> Option<u16> {
        if state == self.source || state == self.falling {
            Some(self.first_flow)
        } else if (self.first_flow..self.falling - 1).contains(&state) {
            Some(state + 1)
        } else {
            None
        }
    }
}

impl Server {
    pub(super) fn queue_scheduled_tick(&mut self, pos: [i32; 3], time: i64) -> bool {
        if let Some(&previous) = self.scheduled_block_times.get(&pos) {
            if previous <= time {
                return false;
            }
            self.scheduled_blocks.remove(&(previous, pos));
        }
        self.scheduled_block_times.insert(pos, time);
        self.scheduled_blocks.insert((time, pos));
        true
    }

    fn cancel_scheduled_tick(&mut self, pos: [i32; 3]) {
        if let Some(time) = self.scheduled_block_times.remove(&pos) {
            self.scheduled_blocks.remove(&(time, pos));
        }
    }

    pub fn schedule_tick(&mut self, pos: [i32; 3], delay: i64) {
        let [x, y, z] = pos;
        let chunk_pos = (x >> 4, z >> 4);
        if !(MIN_Y..MIN_Y + HEIGHT).contains(&y) || !self.world.chunks.contains_key(&chunk_pos) {
            return;
        }
        let time = self.game_time.saturating_add(delay.max(1));
        if self.queue_scheduled_tick(pos, time) {
            self.world.chunks.get_mut(&chunk_pos).unwrap().dirty = true;
        }
    }

    pub(super) fn schedule_fluid_neighbors(&mut self, pos: [i32; 3], state: u16) {
        self.cancel_scheduled_tick(pos);
        for p in std::iter::once(pos).chain(neighbors(pos)) {
            let Some(neighbor) = self.get_block(p[0], p[1], p[2]) else {
                continue;
            };
            if let Some(fluid) = Fluid::for_state(neighbor) {
                self.schedule_tick(p, fluid.delay);
            } else if blocks::contains_water(state) {
                self.harden_concrete_powder(p, neighbor);
            }
        }
    }

    pub(super) fn tick_scheduled_blocks(&mut self) {
        let loaded = |[x, _, z]: [i32; 3]| self.world.chunks.contains_key(&(x >> 4, z >> 4));
        let due: Vec<_> = self
            .scheduled_blocks
            .iter()
            .copied()
            .take_while(|(time, _)| *time <= self.game_time)
            .filter(|&(_, pos @ [x, _, z])| {
                players_keep_chunk(&self.clients, x >> 4, z >> 4)
                    && loaded(pos)
                    && (self.get_block(pos[0], pos[1], pos[2]) == Some(COMPOST_CURING)
                        || neighbors(pos)
                            .filter(|[_, y, _]| (MIN_Y..MIN_Y + HEIGHT).contains(y))
                            .all(loaded))
            })
            .collect();
        for (time, pos @ [x, y, z]) in due {
            // A change earlier in this batch may have replaced a due tick.
            if self.scheduled_block_times.get(&pos) != Some(&time) {
                continue;
            }
            self.cancel_scheduled_tick(pos);
            if let Some(state) = self.get_block(x, y, z) {
                if let Some(fluid) = Fluid::for_state(state) {
                    self.tick_fluid(pos, state, fluid);
                } else if blocks::info(state).falls {
                    self.tick_falling_block(pos, state);
                } else if state == COMPOST_CURING {
                    self.set_workstation_state(pos, COMPOST_READY);
                }
            }
        }
    }

    fn tick_fluid(&mut self, pos: [i32; 3], state: u16, fluid: Fluid) {
        let neighbor = |delta| {
            let [x, y, z] = offset(pos, delta);
            self.get_block(x, y, z)
        };
        let (Some(above), Some(below), [Some(north), Some(south), Some(west), Some(east)]) =
            (neighbor(ABOVE), neighbor(BELOW), HORIZONTAL.map(neighbor))
        else {
            return;
        };
        let horizontal = [north, south, west, east];
        let water = fluid.source == blocks::WATER;
        if !water
            && (blocks::contains_water(above) || horizontal.into_iter().any(blocks::contains_water))
        {
            let cooled = if state == fluid.source {
                blocks::OBSIDIAN
            } else {
                blocks::COBBLESTONE
            };
            self.change_block_naturally(pos, cooled);
            return;
        }

        let state = blocks::fluid_state(state);
        if fluid.is_flowing(state) {
            let above = blocks::fluid_state(above);
            let horizontal = horizontal.map(blocks::fluid_state);
            let target = if above == fluid.source || fluid.is_flowing(above) {
                fluid.falling
            } else if water
                && horizontal.iter().filter(|&&s| s == fluid.source).count() >= 2
                && (blocks::fluid_state(below) == fluid.source || blocks::info(below).solid)
            {
                fluid.source
            } else {
                horizontal
                    .into_iter()
                    .filter_map(|target| fluid.next_level(target))
                    .min()
                    .unwrap_or(blocks::AIR)
            };
            if target != state {
                self.change_block_naturally(pos, target);
                return;
            }
        }
        if pos[1] > MIN_Y
            && (Fluid::can_displace(below) || (fluid.first_flow..fluid.falling).contains(&below))
        {
            self.change_block_naturally(offset(pos, BELOW), fluid.falling);
            return;
        }
        if let Some(next) = fluid.next_level(state) {
            for (delta, target) in HORIZONTAL.into_iter().zip(horizontal) {
                if Fluid::can_displace(target) || (next + 1..fluid.falling).contains(&target) {
                    self.change_block_naturally(offset(pos, delta), next);
                }
            }
        }
    }

    pub(super) fn use_bucket(&mut self, id: u32, pos @ [x, y, z]: [i32; 3]) {
        let client = &self.clients[&id];
        let held = client.inventory.selected_stack();
        let bucket = items::by_name("bucket").expect("bucket item");
        let water_bucket = items::by_name("water_bucket").expect("water bucket item");
        let lava_bucket = items::by_name("lava_bucket").expect("lava bucket item");
        let target = self.get_block(x, y, z);
        let allowed = client.joined
            && !client.health.vitals.dead
            && client.inventory.screen == inventory::Screen::None
            && (MIN_Y..MIN_Y + HEIGHT).contains(&y)
            && self.within_reach(client.pos, pos);
        let edit = match (held, target) {
            (Some(stack), Some(blocks::CAULDRON..=CAULDRON_FULL)) if stack.item == water_bucket => {
                Some((CAULDRON_FULL, bucket, stack.count))
            }
            (Some(stack), Some(CAULDRON_FULL)) if stack.item == bucket => {
                Some((blocks::CAULDRON, water_bucket, stack.count))
            }
            (Some(stack), Some(blocks::WATER)) if stack.item == bucket => {
                Some((blocks::AIR, water_bucket, stack.count))
            }
            (Some(stack), Some(state))
                if stack.item == water_bucket && Fluid::WATER.can_place_source(state) =>
            {
                Some((blocks::WATER, bucket, stack.count))
            }
            (Some(stack), Some(blocks::LAVA)) if stack.item == bucket => {
                Some((blocks::AIR, lava_bucket, stack.count))
            }
            (Some(stack), Some(state))
                if stack.item == lava_bucket && Fluid::LAVA.can_place_source(state) =>
            {
                Some((blocks::LAVA, bucket, stack.count))
            }
            _ => None,
        };
        let Some((state, item, count)) = edit.filter(|_| allowed) else {
            self.stats.packets_rejected += 1;
            self.correct_block(id, x, y, z);
            return;
        };

        let cauldron = (blocks::CAULDRON..=CAULDRON_FULL).contains(&state);
        if cauldron {
            self.set_workstation_state(pos, state);
        } else {
            self.change_block_naturally(pos, state);
        }
        if cauldron || self.game_mode == GameMode::Survival {
            let client = self.clients.get_mut(&id).unwrap();
            client.inventory_dirty = true;
            if count == 1 {
                client
                    .inventory
                    .set(
                        client.inventory.selected(),
                        Some(Stack {
                            item,
                            count: 1,
                            damage: 0,
                        }),
                    )
                    .expect("bucket fits in the selected slot");
            } else {
                client.inventory.take_selected();
                if client.inventory.add(item, 1) != 0 {
                    let feet = client.pos;
                    self.spawn_item(item, 1, feet, [0.0, 0.1, 0.0], 10);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grass_seed_drop;
    use protocol::{C2S, S2C};
    use world::Chunk;
    use worldgen::Generator;

    const SOURCE: [i32; 3] = [8, 80, 8];
    const EAST_EDGE: [i32; 3] = [15, 80, 8];

    fn setup(mode: GameMode) -> Server {
        let mut server = Server::new(2026, Generator::Flat);
        server.set_game_mode(mode);
        server.connect(1);
        let client = server.clients.get_mut(&1).unwrap();
        client.joined = true;
        client.pos = [8.5, 80.0, 8.5];
        client.sent.insert((0, 0));
        let mut chunk = Chunk::empty(0, 0);
        for x in 0..16 {
            for z in 0..16 {
                chunk.set(x, 79, z, blocks::STONE);
            }
        }
        server.world.insert_chunk(chunk);
        server
    }

    fn advance(server: &mut Server, ticks: i64) {
        for _ in 0..ticks {
            server.game_time += 1;
            server.tick_scheduled_blocks();
        }
    }

    fn at(server: &Server, [x, y, z]: [i32; 3]) -> u16 {
        server.get_block(x, y, z).unwrap()
    }

    fn put(server: &mut Server, [x, y, z]: [i32; 3], state: u16) {
        server.world.set_block(x, y, z, state).unwrap();
    }

    #[test]
    fn aquatic_plants_require_source_water_and_support() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            for (old, below, expected) in [
                (blocks::AIR, blocks::SAND, blocks::AIR),
                (blocks::FLOWING_WATER, blocks::SAND, blocks::FLOWING_WATER),
                (blocks::FALLING_WATER, blocks::SAND, blocks::FALLING_WATER),
                (blocks::WATER, blocks::GLASS, blocks::WATER),
                (blocks::WATER, blocks::SAND, blocks::SEAGRASS),
            ] {
                let mut server = setup(mode);
                put(&mut server, offset(SOURCE, BELOW), below);
                put(&mut server, SOURCE, old);
                hold(&mut server, "seagrass", 1);
                let [x, y, z] = SOURCE;
                server.handle_packet(
                    1,
                    &C2S::SetBlock {
                        x,
                        y,
                        z,
                        state: blocks::SEAGRASS,
                    }
                    .encode(),
                );
                server.tick();
                assert_eq!(at(&server, SOURCE), expected);
                let consumed = server.clients[&1].inventory.selected_stack().is_none();
                assert_eq!(
                    consumed,
                    mode == GameMode::Survival && expected == blocks::SEAGRASS
                );
            }
        }
    }

    #[test]
    fn two_creative_breaks_in_one_tick_leave_water_and_correct_the_second_player() {
        let mut server = setup(GameMode::Creative);
        server.connect(2);
        let client = server.clients.get_mut(&2).unwrap();
        client.joined = true;
        client.pos = [8.5, 80.0, 8.5];
        client.sent.insert((0, 0));
        put(&mut server, SOURCE, blocks::KELP);

        let [x, y, z] = SOURCE;
        let packet = C2S::SetBlock {
            x,
            y,
            z,
            state: blocks::AIR,
        }
        .encode();
        server.handle_packet(1, &packet);
        server.handle_packet(2, &packet);
        server.tick();

        assert_eq!(at(&server, SOURCE), blocks::WATER);
        assert_eq!(server.stats.blocks_changed, 1);
        assert_eq!(server.stats.edits_corrected, 1);
        let update = S2C::BlockUpdate {
            x,
            y,
            z,
            state: blocks::WATER,
        };
        let updates: Vec<_> = server
            .take_outbox()
            .into_iter()
            .map(|(id, bytes)| (id, S2C::decode(&bytes).unwrap()))
            .filter(|(_, packet)| matches!(packet, S2C::BlockUpdate { .. }))
            .collect();
        assert_eq!(
            updates,
            [(1, update.clone()), (2, update.clone()), (2, update)]
        );
    }

    #[test]
    fn kelp_placement_converts_the_tip_and_breaking_the_floor_removes_the_column() {
        let mut server = setup(GameMode::Survival);
        hold(&mut server, "kelp", 3);
        let [x, y, z] = SOURCE;
        put(&mut server, [x, y - 1, z], blocks::DIRT);
        for dy in 0..3 {
            put(&mut server, [x, y + dy, z], blocks::WATER);
            server.handle_packet(
                1,
                &C2S::SetBlock {
                    x,
                    y: y + dy,
                    z,
                    state: blocks::KELP,
                }
                .encode(),
            );
        }
        server.tick();
        assert!(server.clients[&1].inventory.selected_stack().is_none());
        assert_eq!(at(&server, SOURCE), blocks::KELP_PLANT);
        assert_eq!(at(&server, [x, y + 1, z]), blocks::KELP_PLANT);
        assert_eq!(at(&server, [x, y + 2, z]), blocks::KELP);

        server.change_block_naturally([x, y - 1, z], blocks::AIR);
        for dy in 0..3 {
            assert_eq!(at(&server, [x, y + dy, z]), blocks::WATER);
        }
        assert_eq!(server.entities.len(), 3);
        assert!(server
            .entities
            .values()
            .all(|drop| drop.item == items::by_name("kelp").unwrap() && drop.count == 1));
    }

    #[test]
    fn breaking_waterlogged_plants_restores_water_and_placement_replaces_them() {
        let [x, y, z] = SOURCE;
        for (plant, drops) in [
            (blocks::SEAGRASS, 0),
            (blocks::KELP, 1),
            (blocks::KELP_PLANT, 1),
            (blocks::TUBE_CORAL, 1),
        ] {
            let mut server = setup(GameMode::Survival);
            put(&mut server, SOURCE, plant);
            server.handle_packet(1, &C2S::DigStart { x, y, z }.encode());
            server.tick();
            assert_eq!(at(&server, SOURCE), blocks::WATER);
            assert_eq!(server.entities.len(), drops);
        }

        let mut server = setup(GameMode::Creative);
        put(&mut server, SOURCE, blocks::SEAGRASS);
        server.break_exploded_block(SOURCE, false);
        assert_eq!(at(&server, SOURCE), blocks::WATER);
        for plant in [blocks::SEAGRASS, blocks::KELP] {
            for (state, expected) in [(blocks::STONE, blocks::STONE), (blocks::AIR, blocks::WATER)]
            {
                put(&mut server, SOURCE, plant);
                server.handle_packet(1, &C2S::SetBlock { x, y, z, state }.encode());
                server.tick();
                assert_eq!(at(&server, SOURCE), expected);
            }
        }
    }

    #[test]
    fn waterlogged_cells_feed_flow_and_are_never_displaced() {
        let mut server = setup(GameMode::Creative);
        let downstream = offset(SOURCE, HORIZONTAL[0]);
        let upstream = offset(SOURCE, HORIZONTAL[1]);
        server.change_block_naturally(SOURCE, blocks::SEAGRASS);
        advance(&mut server, WATER_FLOW_DELAY);
        assert_eq!(at(&server, downstream), blocks::FLOWING_WATER);

        for pos in [SOURCE, upstream] {
            for delta in HORIZONTAL {
                let side = offset(pos, delta);
                if side != SOURCE && side != upstream {
                    put(&mut server, offset(side, ABOVE), blocks::STONE);
                }
            }
        }
        server.change_block_naturally(offset(upstream, ABOVE), blocks::WATER);
        server.change_block_naturally(offset(SOURCE, ABOVE), blocks::WATER);
        advance(&mut server, WATER_FLOW_DELAY * 3);
        assert_eq!(at(&server, upstream), blocks::FALLING_WATER);
        assert_eq!(at(&server, SOURCE), blocks::SEAGRASS);
        assert_eq!(at(&server, downstream), blocks::FLOWING_WATER);

        hold(&mut server, "bucket", 1);
        use_at(&mut server, SOURCE);
        assert_eq!(at(&server, SOURCE), blocks::SEAGRASS);
    }

    #[test]
    fn scheduled_ticks_run_by_time_then_position_and_deduplicate() {
        let mut server = setup(GameMode::Creative);
        for (x, delay) in [(10, 2), (12, 1), (4, 2), (10, 2)] {
            let pos = [x, 82, 8];
            put(&mut server, pos, blocks::WATER);
            server.schedule_tick(pos, delay);
        }
        assert_eq!(server.scheduled_blocks.len(), 3);
        server.game_time = 2;
        server.tick_scheduled_blocks();
        let updates: Vec<_> = server
            .take_outbox()
            .iter()
            .filter_map(|(_, bytes)| match S2C::decode(bytes).unwrap() {
                S2C::BlockUpdate {
                    x,
                    y: 81,
                    z: 8,
                    state: blocks::FALLING_WATER,
                } => Some(x),
                _ => None,
            })
            .collect();
        assert_eq!(updates, [12, 4, 10]);
        assert!(server.scheduled_blocks.iter().all(|(time, _)| *time == 7));
    }

    #[test]
    fn out_of_range_ticks_remain_pending_and_execute_when_a_player_returns() {
        let mut server = setup(GameMode::Creative);
        let source = [8, 81, 8];
        put(&mut server, source, blocks::WATER);
        server.schedule_tick(source, 2);
        server.clients.get_mut(&1).unwrap().pos[0] = 4096.0;
        advance(&mut server, 10);
        assert_eq!(server.scheduled_blocks.first(), Some(&(2, source)));
        assert_eq!(at(&server, SOURCE), blocks::AIR);
        server.clients.get_mut(&1).unwrap().pos[0] = 8.5;
        advance(&mut server, 1);
        assert_eq!(at(&server, SOURCE), blocks::FALLING_WATER);
        assert!(!server.scheduled_blocks.contains(&(2, source)));
    }

    fn flow_fed_from_the_east() -> Server {
        let mut server = setup(GameMode::Creative);
        server.world.insert_chunk(Chunk::empty(1, 0));
        put(&mut server, [16, 80, 8], blocks::WATER);
        for delta in [[0, 0, -1], [0, 0, 1], [-1, 0, 0]] {
            put(&mut server, offset(EAST_EDGE, delta), blocks::STONE);
        }
        put(&mut server, EAST_EDGE, blocks::FLOWING_WATER);
        server.schedule_tick(EAST_EDGE, WATER_FLOW_DELAY);
        server
    }

    #[test]
    fn boundary_flow_keeps_its_tick_until_the_only_source_is_loaded() {
        let mut server = flow_fed_from_the_east();
        let east = server.world.remove_chunk(1, 0).unwrap();

        advance(&mut server, 2 * WATER_FLOW_DELAY);
        assert_eq!(at(&server, EAST_EDGE), blocks::FLOWING_WATER);
        assert_eq!(
            server.scheduled_blocks.first(),
            Some(&(WATER_FLOW_DELAY, EAST_EDGE))
        );
        assert_eq!(server.scheduled_blocks.len(), 1);

        server.world.insert_chunk(east);
        advance(&mut server, 1);
        assert_eq!(at(&server, EAST_EDGE), blocks::FLOWING_WATER);
        assert!(server.scheduled_blocks.is_empty());
        assert!(server.scheduled_block_times.is_empty());
    }

    #[test]
    fn boundary_source_keeps_its_tick_until_it_can_spread_into_the_next_chunk() {
        let mut server = setup(GameMode::Creative);
        put(&mut server, EAST_EDGE, blocks::WATER);
        server.schedule_tick(EAST_EDGE, WATER_FLOW_DELAY);
        advance(&mut server, 2 * WATER_FLOW_DELAY);
        assert_eq!(
            server.scheduled_blocks,
            [(WATER_FLOW_DELAY, EAST_EDGE)].into_iter().collect()
        );
        assert_eq!(at(&server, [14, 80, 8]), blocks::AIR);

        server.world.insert_chunk(Chunk::empty(1, 0));
        advance(&mut server, 1);
        assert_eq!(at(&server, [16, 80, 8]), blocks::FLOWING_WATER);
        assert_eq!(at(&server, [14, 80, 8]), blocks::FLOWING_WATER);
        assert!(!server
            .scheduled_blocks
            .contains(&(WATER_FLOW_DELAY, EAST_EDGE)));
    }

    #[test]
    fn saved_boundary_flow_waits_when_its_chunk_is_loaded_before_its_source() {
        let mut server = flow_fed_from_the_east();
        let (cx, cz, flow_bytes) = server.take_dirty().unwrap();
        let (east_cx, east_cz, source_bytes) = server.take_dirty().unwrap();
        assert_eq!((cx, cz), (0, 0));
        assert_eq!((east_cx, east_cz), (1, 0));

        server.clients.clear();
        server.unload_far_chunks();
        assert!(server.scheduled_blocks.is_empty());
        assert!(server.scheduled_block_times.is_empty());
        server.connect(1);
        let client = server.clients.get_mut(&1).unwrap();
        client.joined = true;
        client.pos = [8.5, 80.0, 8.5];
        assert!(server.load_chunk(cx, cz, &flow_bytes));
        advance(&mut server, 2 * WATER_FLOW_DELAY);
        assert_eq!(at(&server, EAST_EDGE), blocks::FLOWING_WATER);
        assert_eq!(
            server.scheduled_blocks.first(),
            Some(&(WATER_FLOW_DELAY, EAST_EDGE))
        );
        assert!(server.take_dirty().is_none());

        assert!(server.load_chunk(east_cx, east_cz, &source_bytes));
        advance(&mut server, 1);
        assert_eq!(at(&server, EAST_EDGE), blocks::FLOWING_WATER);
        assert!(server.scheduled_blocks.is_empty());
        assert!(server.scheduled_block_times.is_empty());
        assert!(server.take_dirty().is_none());
    }

    #[test]
    fn repeated_neighbor_edits_keep_the_first_deadline() {
        let mut server = setup(GameMode::Creative);
        put(&mut server, SOURCE, blocks::WATER);
        let neighbor = offset(SOURCE, HORIZONTAL[0]);
        server.change_block_naturally(neighbor, blocks::STONE);
        advance(&mut server, 1);
        server.change_block_naturally(neighbor, blocks::AIR);

        assert_eq!(
            server.scheduled_blocks,
            [(WATER_FLOW_DELAY, SOURCE)].into_iter().collect()
        );
        assert_eq!(
            server.scheduled_block_times.get(&SOURCE),
            Some(&WATER_FLOW_DELAY)
        );
        advance(&mut server, WATER_FLOW_DELAY - 2);
        assert_eq!(at(&server, neighbor), blocks::AIR);
        advance(&mut server, 1);
        assert_eq!(at(&server, neighbor), blocks::FLOWING_WATER);
    }

    #[test]
    fn water_and_lava_replace_floor_and_wall_torches() {
        for mode in [GameMode::Creative, GameMode::Survival] {
            for fluid in [Fluid::WATER, Fluid::LAVA] {
                for torch in blocks::TORCH..=blocks::WALL_TORCH + 3 {
                    for vertical in [false, true] {
                        let mut server = setup(mode);
                        let face = blocks::torch_face(torch).unwrap();
                        let support = offset(SOURCE, blocks::FACE_NORMALS[face].map(|n| -n));
                        let source = if vertical {
                            offset(SOURCE, ABOVE)
                        } else {
                            offset(
                                SOURCE,
                                if face == 3 {
                                    HORIZONTAL[2]
                                } else {
                                    HORIZONTAL[0]
                                },
                            )
                        };
                        put(&mut server, support, blocks::STONE);
                        put(&mut server, SOURCE, torch);
                        server.change_block_naturally(source, fluid.source);
                        advance(&mut server, fluid.delay);

                        let expected = if vertical {
                            fluid.falling
                        } else {
                            fluid.first_flow
                        };
                        assert_eq!(at(&server, SOURCE), expected);
                        assert_eq!(at(&server, support), blocks::STONE);
                        let other = offset(source, HORIZONTAL[0]);
                        assert_eq!(
                            at(&server, other),
                            if vertical {
                                blocks::AIR
                            } else {
                                fluid.first_flow
                            }
                        );
                        if fluid.source == blocks::WATER && mode == GameMode::Survival {
                            assert_drops(&server, SOURCE, &[("torch", 1)]);
                        } else {
                            assert_drops(&server, SOURCE, &[]);
                        }
                    }
                }
            }
        }
    }

    fn assert_drops(server: &Server, pos: [i32; 3], expected: &[(&str, u8)]) {
        let drops: Vec<_> = server
            .entities
            .values()
            .map(|drop| {
                assert_eq!(drop.pos, pos.map(|n| f64::from(n) + 0.5));
                (drop.item, drop.count)
            })
            .collect();
        let expected: Vec<_> = expected
            .iter()
            .map(|&(name, count)| (items::by_name(name).unwrap(), count))
            .collect();
        assert_eq!(drops, expected);
    }

    #[test]
    fn water_and_lava_replace_plants_from_the_side_and_above() {
        for mode in [GameMode::Creative, GameMode::Survival] {
            for fluid in [Fluid::WATER, Fluid::LAVA] {
                for plant in (0..blocks::COUNT)
                    .filter(|&state| blocks::is_flower(state) || blocks::is_sapling(state))
                    .chain([blocks::SHORT_GRASS])
                    .chain(blocks::WHEAT..=blocks::RIPE_WHEAT)
                {
                    for (delta, expected) in
                        [(HORIZONTAL[0], fluid.first_flow), (ABOVE, fluid.falling)]
                    {
                        let mut server = setup(mode);
                        let below = offset(SOURCE, BELOW);
                        let support = if blocks::is_wheat(plant) || blocks::is_sapling(plant) {
                            blocks::FARMLAND
                        } else {
                            blocks::STONE
                        };
                        put(&mut server, below, support);
                        put(&mut server, SOURCE, plant);
                        server.change_block_naturally(offset(SOURCE, delta), fluid.source);
                        advance(&mut server, fluid.delay);

                        assert_eq!(at(&server, SOURCE), expected);
                        assert_eq!(at(&server, below), support);
                        let mut random = server.block_drop_random(SOURCE);
                        let drops = if fluid.source == blocks::LAVA {
                            vec![]
                        } else {
                            match plant {
                                state if blocks::is_flower(state) || blocks::is_sapling(state) => {
                                    vec![(blocks::info(state).name, 1)]
                                }
                                blocks::SHORT_GRASS => grass_seed_drop(random)
                                    .map_or_else(Vec::new, |item| {
                                        vec![(items::info(item).unwrap().name, 1)]
                                    }),
                                blocks::RIPE_WHEAT => vec![
                                    ("wheat", 1),
                                    ("wheat_seeds", 1 + random.next_int_bound(2) as u8),
                                ],
                                _ => vec![("wheat_seeds", 1)],
                            }
                        };
                        assert_drops(&server, SOURCE, &drops);
                    }
                }
            }
        }
    }

    #[test]
    fn water_can_drop_seeds_from_short_grass() {
        let mut server = setup(GameMode::Creative);
        // With this seed and position, the drop roll succeeds at tick 14.
        server.game_time = 14 - WATER_FLOW_DELAY;
        put(&mut server, SOURCE, blocks::SHORT_GRASS);
        server.change_block_naturally(offset(SOURCE, HORIZONTAL[0]), blocks::WATER);
        advance(&mut server, WATER_FLOW_DELAY);

        assert_eq!(at(&server, SOURCE), blocks::FLOWING_WATER);
        let item = grass_seed_drop(server.block_drop_random(SOURCE)).unwrap();
        assert_drops(&server, SOURCE, &[(items::info(item).unwrap().name, 1)]);
    }

    #[test]
    fn water_washes_away_both_tall_plant_halves_with_one_drop() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            for half in [0, 1] {
                let mut server = setup(mode);
                let [x, y, z] = SOURCE;
                put(&mut server, SOURCE, blocks::SUNFLOWER);
                put(&mut server, [x, y + 1, z], blocks::SUNFLOWER + 1);
                let washed = [x, y + half, z];
                let partner = [x, y + 1 - half, z];
                let source = offset(washed, HORIZONTAL[0]);
                put(&mut server, offset(source, BELOW), blocks::STONE);
                server.change_block_naturally(source, blocks::WATER);
                advance(&mut server, WATER_FLOW_DELAY);

                assert_eq!(at(&server, washed), blocks::FLOWING_WATER);
                assert_eq!(at(&server, partner), blocks::AIR);
                let expected: &[_] = if mode == GameMode::Survival {
                    &[("sunflower", 1)]
                } else {
                    &[]
                };
                assert_drops(&server, washed, expected);
            }
        }
    }

    #[test]
    fn water_drops_the_harvest_for_each_new_crop_state_and_lava_drops_nothing() {
        for mode in [GameMode::Creative, GameMode::Survival] {
            for fluid in [Fluid::WATER, Fluid::LAVA] {
                for plant in blocks::CARROTS..blocks::MELON {
                    let mut server = setup(mode);
                    let below = offset(SOURCE, BELOW);
                    put(&mut server, below, blocks::FARMLAND);
                    put(&mut server, SOURCE, plant);
                    server.change_block_naturally(offset(SOURCE, HORIZONTAL[0]), fluid.source);
                    advance(&mut server, fluid.delay);
                    assert_eq!(at(&server, SOURCE), fluid.first_flow);
                    assert_eq!(at(&server, below), blocks::FARMLAND);

                    let mut expected = setup(mode);
                    if fluid.source == blocks::WATER {
                        expected.game_time = server.game_time;
                        expected.spawn_mining_drops(SOURCE, plant, false);
                    }
                    let drops: Vec<_> = expected
                        .entities
                        .values()
                        .map(|drop| (items::info(drop.item).unwrap().name, drop.count))
                        .collect();
                    assert_drops(&server, SOURCE, &drops);
                }
            }
        }
    }

    #[test]
    fn washing_away_a_flower_schedules_the_sand_above_it() {
        let mut server = setup(GameMode::Creative);
        let above = offset(SOURCE, ABOVE);
        put(&mut server, SOURCE, blocks::RED_FLOWER);
        put(&mut server, above, blocks::SAND);
        server.change_block_naturally(offset(SOURCE, HORIZONTAL[0]), blocks::WATER);
        advance(&mut server, WATER_FLOW_DELAY);
        assert_eq!(at(&server, SOURCE), blocks::FLOWING_WATER);
        assert_eq!(at(&server, above), blocks::SAND);
        advance(&mut server, 2);
        assert_eq!(at(&server, SOURCE), blocks::SAND);
        assert_eq!(at(&server, above), blocks::AIR);
    }

    #[test]
    fn washing_away_ripe_wheat_repeats_the_state_hash() {
        let run = || {
            let mut server = setup(GameMode::Creative);
            put(&mut server, offset(SOURCE, BELOW), blocks::FARMLAND);
            put(&mut server, SOURCE, blocks::RIPE_WHEAT);
            server.change_block_naturally(offset(SOURCE, HORIZONTAL[0]), blocks::WATER);
            advance(&mut server, WATER_FLOW_DELAY);
            assert_eq!(server.entities.len(), 2);
            server.state_hash()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn neither_fluid_enters_slabs_stairs_fences_or_glass() {
        for fluid in [Fluid::WATER, Fluid::LAVA] {
            for obstacle in [
                blocks::OAK_SLAB,
                blocks::OAK_STAIRS,
                blocks::OAK_FENCE,
                blocks::GLASS,
            ] {
                for delta in [HORIZONTAL[0], ABOVE] {
                    let mut server = setup(GameMode::Creative);
                    let source = offset(SOURCE, delta);
                    put(&mut server, SOURCE, obstacle);
                    server.change_block_naturally(source, fluid.source);
                    advance(&mut server, fluid.delay);
                    assert_eq!(at(&server, SOURCE), obstacle);
                    assert_eq!(at(&server, offset(source, HORIZONTAL[3])), fluid.first_flow);
                    assert!(server.entities.is_empty());
                }
            }
        }
    }

    #[test]
    fn replacing_a_support_with_water_through_the_natural_update_drops_its_torch() {
        let mut server = setup(GameMode::Survival);
        let torch_pos = offset(SOURCE, HORIZONTAL[3]);
        let support = offset(torch_pos, HORIZONTAL[3]);
        put(&mut server, support, blocks::STONE);
        put(&mut server, torch_pos, blocks::WALL_TORCH + 2);
        // Flow never replaces solid blocks on its own. Exercise the same
        // mutation path a fluid tick uses with a direct transition to water.
        server.change_block_naturally(support, blocks::WATER);
        assert_eq!(at(&server, torch_pos), blocks::AIR);
        assert_eq!(server.entities.len(), 1);
        let drop = server.entities.values().next().unwrap();
        assert_eq!(Some(drop.item), items::by_name("torch"));
        assert_eq!(drop.count, 1);
        advance(&mut server, WATER_FLOW_DELAY);
        assert_eq!(at(&server, torch_pos), blocks::FLOWING_WATER);
    }

    #[test]
    fn a_water_state_change_supersedes_an_old_tick_and_waits_five_more_ticks() {
        let mut server = setup(GameMode::Creative);
        put(&mut server, offset(SOURCE, ABOVE), blocks::WATER);
        put(&mut server, SOURCE, blocks::FLOWING_WATER);
        server.schedule_tick(SOURCE, WATER_FLOW_DELAY + 1);
        server.schedule_tick(SOURCE, WATER_FLOW_DELAY);
        assert_eq!(
            server.scheduled_blocks,
            [(WATER_FLOW_DELAY, SOURCE)].into_iter().collect()
        );

        let neighbor = offset(SOURCE, HORIZONTAL[0]);
        advance(&mut server, WATER_FLOW_DELAY);
        assert_eq!(at(&server, SOURCE), blocks::FALLING_WATER);
        assert_eq!(
            server.scheduled_block_times.get(&SOURCE),
            Some(&(2 * WATER_FLOW_DELAY))
        );
        advance(&mut server, WATER_FLOW_DELAY - 1);
        assert_eq!(at(&server, neighbor), blocks::AIR);
        advance(&mut server, 1);
        assert_eq!(at(&server, neighbor), blocks::FLOWING_WATER);
    }

    #[test]
    fn a_tick_replaced_during_the_same_batch_waits_for_its_new_deadline() {
        let mut server = setup(GameMode::Creative);
        let source = [8, 80, 7];
        put(&mut server, source, blocks::WATER);
        put(&mut server, SOURCE, blocks::FLOWING_WATER + 1);
        server.schedule_tick(source, WATER_FLOW_DELAY);
        server.schedule_tick(SOURCE, WATER_FLOW_DELAY);

        advance(&mut server, WATER_FLOW_DELAY);
        assert_eq!(at(&server, SOURCE), blocks::FLOWING_WATER);
        let neighbor = [8, 80, 9];
        assert_eq!(at(&server, neighbor), blocks::AIR);
        assert_eq!(
            server.scheduled_block_times.get(&SOURCE),
            Some(&(2 * WATER_FLOW_DELAY))
        );
        advance(&mut server, WATER_FLOW_DELAY - 1);
        assert_eq!(at(&server, neighbor), blocks::AIR);
        advance(&mut server, 1);
        assert_eq!(at(&server, neighbor), blocks::FLOWING_WATER + 1);
    }

    #[test]
    fn loading_legacy_duplicate_positions_keeps_the_earliest_tick() {
        let mut server = setup(GameMode::Creative);
        let mut saved = world::io::Writer::new();
        saved.raw(&server.world.remove_chunk(0, 0).unwrap().to_bytes());
        saved.varint(0); // Furnaces.
        saved.varint(3);
        for delay in [9, 2, 7] {
            saved.u8(SOURCE[0] as u8);
            saved.i32(SOURCE[1]);
            saved.u8(SOURCE[2] as u8);
            saved.u16(delay);
        }
        server.game_time = 10;
        assert!(server.load_chunk(0, 0, &saved.finish()));
        assert_eq!(
            server.scheduled_blocks,
            [(12, SOURCE)].into_iter().collect()
        );
        assert_eq!(server.scheduled_block_times.get(&SOURCE), Some(&12));
        assert!(server.take_dirty().is_none());
    }

    #[test]
    fn scheduled_ticks_save_delays_change_the_hash_and_leave_with_the_chunk() {
        let mut server = setup(GameMode::Creative);
        let old = server.state_hash();
        server.schedule_tick(SOURCE, 9);
        server.schedule_tick([0, 80, 15], i64::MAX);
        server.schedule_tick([14, 80, 1], 0);
        assert_ne!(server.state_hash(), old);
        server.game_time = 2;
        let (cx, cz, bytes) = server.take_dirty().unwrap();
        server.clients.clear();
        server.unload_far_chunks();
        assert!(server.scheduled_blocks.is_empty());
        server.game_time = 100;
        assert!(server.load_chunk(cx, cz, &bytes));
        assert_eq!(
            server.scheduled_blocks,
            [(100, [14, 80, 1]), (107, SOURCE), (65_635, [0, 80, 15]),]
                .into_iter()
                .collect()
        );
        assert_eq!(server.dirty_chunks(), 0);
        server.connect(1);
        let client = server.clients.get_mut(&1).unwrap();
        client.joined = true;
        client.pos = [8.5, 80.0, 8.5];
        advance(&mut server, 1);
        assert!(!server.scheduled_blocks.contains(&(100, [14, 80, 1])));
        assert_eq!(server.dirty_chunks(), 0);
    }

    #[test]
    fn saved_tick_tail_checks_coordinates_count_and_exact_length() {
        let mut server = setup(GameMode::Creative);
        let prefix = server.world.chunks[&(0, 0)].to_bytes();
        assert!(Server::read_saved_chunk(0, 0, &prefix)
            .unwrap()
            .scheduled_blocks
            .is_empty());
        server.schedule_tick(SOURCE, 5);
        let (_, _, bytes) = server.take_dirty().unwrap();
        let new_tail = prefix.len() + 1;
        let legacy_end = new_tail + 1 + 8;
        for end in new_tail + 1..legacy_end {
            assert!(Server::read_saved_chunk(0, 0, &bytes[..end]).is_err());
        }
        let legacy = Server::read_saved_chunk(0, 0, &bytes[..legacy_end]).unwrap();
        assert_eq!(legacy.scheduled_blocks, [(5, SOURCE)]);
        assert!(legacy.entities.is_empty());
        for (offset, value) in [(0, 2), (1, 16), (2, 0xff), (6, 16)] {
            let mut bad = bytes.clone();
            bad[new_tail + offset] = value;
            assert!(Server::read_saved_chunk(0, 0, &bad).is_err());
        }
        let mut bad = bytes;
        bad.push(0);
        assert!(Server::read_saved_chunk(0, 0, &bad).is_err());
    }

    #[test]
    fn dry_stone_placement_and_break_at_a_chunk_boundary_dirty_only_the_edited_chunk() {
        let mut server = setup(GameMode::Creative);
        server.world.insert_chunk(Chunk::empty(1, 0));
        let [x, y, z] = [15, 80, 8];
        assert_eq!(server.dirty_chunks(), 0);
        for state in [blocks::STONE, blocks::AIR] {
            server.apply(1, C2S::SetBlock { x, y, z, state });
            assert_eq!(server.get_block(x, y, z), Some(state));
            assert!(server.scheduled_blocks.is_empty());
            let (cx, cz, _) = server.take_dirty().unwrap();
            assert_eq!((cx, cz), (0, 0));
            assert!(server.take_dirty().is_none());
        }
    }

    #[test]
    fn breaking_stone_next_to_water_schedules_only_the_source_and_opens_a_flow() {
        let mut server = setup(GameMode::Creative);
        put(&mut server, SOURCE, blocks::WATER);
        let [x, y, z] = offset(SOURCE, BELOW);
        server.apply(
            1,
            C2S::SetBlock {
                x,
                y,
                z,
                state: blocks::AIR,
            },
        );
        assert_eq!(
            server.scheduled_blocks,
            [(WATER_FLOW_DELAY, SOURCE)].into_iter().collect()
        );
        advance(&mut server, WATER_FLOW_DELAY - 1);
        assert_eq!(server.get_block(x, y, z), Some(blocks::AIR));
        advance(&mut server, 1);
        assert_eq!(server.get_block(x, y, z), Some(blocks::FALLING_WATER));
    }

    #[test]
    fn consuming_a_saved_tick_for_still_water_keeps_the_chunk_clean() {
        let mut server = setup(GameMode::Creative);
        for delta in HORIZONTAL {
            put(&mut server, offset(SOURCE, delta), blocks::STONE);
        }
        server.change_block_naturally(SOURCE, blocks::WATER);
        let (cx, cz, bytes) = server.take_dirty().unwrap();
        advance(&mut server, WATER_FLOW_DELAY);
        assert!(server.scheduled_blocks.is_empty());
        assert_eq!(server.dirty_chunks(), 0);

        server.clients.clear();
        server.unload_far_chunks();
        assert!(server.load_chunk(cx, cz, &bytes));
        assert_eq!(server.scheduled_blocks.len(), 1);
        server.connect(1);
        let client = server.clients.get_mut(&1).unwrap();
        client.joined = true;
        client.pos = [8.5, 80.0, 8.5];
        advance(&mut server, WATER_FLOW_DELAY);
        assert!(server.scheduled_blocks.is_empty());
        assert_eq!(server.dirty_chunks(), 0);
        assert_eq!(at(&server, SOURCE), blocks::WATER);
        assert_eq!(server.stats.blocks_changed, 1);
    }

    #[test]
    fn water_spreads_one_level_every_five_ticks_then_drains_without_a_source() {
        let mut server = setup(GameMode::Creative);
        // The last level reaches the east and south edges of the fixture.
        for (cx, cz) in [(1, 0), (0, 1)] {
            server.world.insert_chunk(Chunk::empty(cx, cz));
        }
        server.change_block_naturally(SOURCE, blocks::WATER);
        for level in 1..=7 {
            let pos = [8 - level, 80, 8];
            advance(&mut server, 4);
            assert_eq!(at(&server, pos), blocks::AIR);
            advance(&mut server, 1);
            assert_eq!(at(&server, pos), blocks::FLOWING_WATER + level as u16 - 1);
        }
        advance(&mut server, 5);
        assert_eq!(at(&server, [0, 80, 8]), blocks::AIR);
        assert!(server.scheduled_blocks.is_empty());
        hold(&mut server, "bucket", 1);
        server.use_bucket(1, SOURCE);
        assert_eq!(at(&server, SOURCE), blocks::AIR);
        assert_eq!(
            server.scheduled_blocks,
            HORIZONTAL
                .map(|delta| (server.game_time + WATER_FLOW_DELAY, offset(SOURCE, delta)))
                .into_iter()
                .collect()
        );
        advance(&mut server, 5);
        assert_ne!(at(&server, [7, 80, 8]), blocks::FLOWING_WATER);
        assert!(blocks::is_water(at(&server, [7, 80, 8])));
        advance(&mut server, 60);
        for x in 0..16 {
            for z in 0..16 {
                assert_eq!(at(&server, [x, 80, z]), blocks::AIR, "{x}, {z}");
            }
        }
    }

    #[test]
    fn water_falls_before_spreading_through_flowers_but_respects_slabs_and_glass() {
        let mut server = setup(GameMode::Creative);
        for (pos, state) in [
            ([8, 80, 7], blocks::RED_FLOWER),
            ([8, 80, 9], blocks::OAK_SLAB),
            ([7, 80, 8], blocks::GLASS),
        ] {
            put(&mut server, pos, state);
        }
        server.change_block_naturally([8, 82, 8], blocks::WATER);
        advance(&mut server, 5);
        assert_eq!(at(&server, [8, 81, 8]), blocks::FALLING_WATER);
        assert_eq!(at(&server, [9, 82, 8]), blocks::AIR);
        advance(&mut server, 5);
        assert_eq!(at(&server, SOURCE), blocks::FALLING_WATER);
        assert_eq!(at(&server, [9, 81, 8]), blocks::AIR);
        advance(&mut server, 5);
        assert_eq!(at(&server, [9, 80, 8]), blocks::FLOWING_WATER);
        assert_eq!(at(&server, [8, 80, 7]), blocks::FLOWING_WATER);
        assert_eq!(at(&server, [8, 80, 9]), blocks::OAK_SLAB);
        assert_eq!(at(&server, [7, 80, 8]), blocks::GLASS);
    }

    #[test]
    fn two_sources_replenish_flow_on_solid_support_or_another_source() {
        for (support, expected) in [
            (blocks::STONE, blocks::WATER),
            (blocks::WATER, blocks::WATER),
            (blocks::SHORT_GRASS, blocks::FLOWING_WATER),
        ] {
            let mut server = setup(GameMode::Creative);
            put(&mut server, [8, 79, 8], support);
            server.change_block_naturally([7, 80, 8], blocks::WATER);
            server.change_block_naturally([9, 80, 8], blocks::WATER);
            advance(&mut server, 5);
            assert_eq!(at(&server, SOURCE), blocks::FLOWING_WATER);
            advance(&mut server, 5);
            assert_eq!(at(&server, SOURCE), expected);
        }
    }

    #[test]
    fn generated_water_is_idle_until_a_block_changes_next_to_it() {
        let mut server = Server::new(2026, Generator::Terrain);
        server.connect(1);
        let terrain = server.terrain.as_ref().unwrap();
        let (x, z) = (-512..=512)
            .step_by(16)
            .flat_map(|x| (-512..=512).step_by(16).map(move |z| (x, z)))
            .find(|&(x, z)| {
                terrain.surface_y(x, z) < worldgen::SEA_LEVEL
                    && !world::biomes::BIOMES[terrain.biome_at(x, z) as usize].freeze
            })
            .expect("expected a generated sea column");
        let source = [x, worldgen::SEA_LEVEL, z];
        let below = offset(source, BELOW);
        for p in std::iter::once(source).chain(neighbors(source)) {
            server.generate_now(p[0] >> 4, p[2] >> 4);
        }
        assert_eq!(at(&server, source), blocks::WATER);
        assert!(server.scheduled_blocks.is_empty());
        let client = server.clients.get_mut(&1).unwrap();
        client.joined = true;
        client.pos = source.map(|v| f64::from(v) + 0.5);
        advance(&mut server, 20);
        assert_eq!(server.stats.blocks_changed, 0);
        assert!(server.scheduled_blocks.is_empty());
        server.change_block_naturally(below, blocks::AIR);
        assert!(server.scheduled_blocks.contains(&(25, source)));
        advance(&mut server, WATER_FLOW_DELAY);
        assert_eq!(at(&server, below), blocks::FALLING_WATER);
    }

    #[test]
    fn generated_and_reloaded_lava_is_idle_until_adjacent_stone_is_broken() {
        let mut server = Server::new(2026, Generator::Terrain);
        server.set_game_mode(GameMode::Creative);
        let source = [-127, -41, -127];
        let below = offset(source, BELOW);
        let coords = (source[0] >> 4, source[2] >> 4);
        server.generate_now(coords.0, coords.1);
        server.connect(1);
        let client = server.clients.get_mut(&1).unwrap();
        client.joined = true;
        client.pos = [
            f64::from(source[0]) + 0.5,
            f64::from(source[1] + 1),
            f64::from(source[2]) + 0.5,
        ];
        client.sent.insert(coords);

        for reload in [false, true] {
            if reload {
                server.world.chunks.get_mut(&coords).unwrap().dirty = true;
                let (cx, cz, bytes) = server.take_dirty().unwrap();
                assert_eq!((cx, cz), coords);
                server.world.chunks.remove(&coords);
                assert!(server.load_chunk(cx, cz, &bytes));
            }
            assert_eq!(at(&server, source), blocks::LAVA);
            assert_eq!(at(&server, offset(source, ABOVE)), blocks::AIR);
            assert_eq!(at(&server, below), blocks::STONE);
            assert!(server.scheduled_blocks.is_empty());
            advance(&mut server, 2 * LAVA_FLOW_DELAY);
            assert_eq!(server.stats.blocks_changed, 0);
            assert!(server.scheduled_blocks.is_empty());
            assert_eq!(at(&server, source), blocks::LAVA);
        }

        let [x, y, z] = below;
        server.apply(
            1,
            C2S::SetBlock {
                x,
                y,
                z,
                state: blocks::AIR,
            },
        );
        assert!(server
            .scheduled_blocks
            .contains(&(server.game_time + LAVA_FLOW_DELAY, source)));
        advance(&mut server, LAVA_FLOW_DELAY - 1);
        assert_eq!(at(&server, below), blocks::AIR);
        advance(&mut server, 1);
        assert_eq!(at(&server, below), blocks::FALLING_LAVA);

        server.set_game_mode(GameMode::Survival);
        hold(&mut server, "bucket", 1);
        use_at(&mut server, source);
        assert_eq!(at(&server, source), blocks::AIR);
        assert_eq!(
            server.clients[&1].inventory.selected_stack(),
            Some(stack("lava_bucket", 1))
        );
    }

    #[test]
    fn lava_spreads_one_level_per_delay_and_drains_after_removing_its_source() {
        let mut server = setup(GameMode::Creative);
        let [x, y, z] = SOURCE;
        server.change_block_naturally(SOURCE, blocks::LAVA);
        for distance in 1..=3 {
            let pos = [x + distance, y, z];
            advance(&mut server, LAVA_FLOW_DELAY - 1);
            assert_eq!(at(&server, pos), blocks::AIR);
            advance(&mut server, 1);
            assert_eq!(at(&server, pos), blocks::FLOWING_LAVA + distance as u16 - 1);
        }
        advance(&mut server, LAVA_FLOW_DELAY);
        assert_eq!(at(&server, [x + 4, y, z]), blocks::AIR);

        server.change_block_naturally(SOURCE, blocks::AIR);
        advance(&mut server, 5 * LAVA_FLOW_DELAY);
        for dx in -3i32..=3 {
            for dz in -3i32..=3 {
                if dx.abs() + dz.abs() <= 3 {
                    assert_eq!(at(&server, [x + dx, y, z + dz]), blocks::AIR);
                }
            }
        }
    }

    #[test]
    fn lava_falls_before_spreading_and_does_not_create_sources() {
        let mut server = setup(GameMode::Creative);
        let above = offset(SOURCE, ABOVE);
        let side = offset(SOURCE, HORIZONTAL[0]);
        server.change_block_naturally(above, blocks::LAVA);
        advance(&mut server, LAVA_FLOW_DELAY);
        assert_eq!(at(&server, SOURCE), blocks::FALLING_LAVA);
        assert_eq!(at(&server, offset(side, ABOVE)), blocks::AIR);
        advance(&mut server, LAVA_FLOW_DELAY);
        assert_eq!(at(&server, side), blocks::FLOWING_LAVA);

        let mut server = setup(GameMode::Creative);
        for x in [7, 9] {
            server.change_block_naturally([x, 80, 8], blocks::LAVA);
        }
        advance(&mut server, 3 * LAVA_FLOW_DELAY);
        assert_eq!(at(&server, SOURCE), blocks::FLOWING_LAVA);
    }

    #[test]
    fn lava_cools_on_its_own_deadline_when_water_reaches_its_side_or_top() {
        for lava in [blocks::LAVA, blocks::FLOWING_LAVA, blocks::FALLING_LAVA] {
            for (water_pos, falling) in [
                (offset(SOURCE, HORIZONTAL[0]), false),
                (offset(SOURCE, HORIZONTAL[0]), true),
                (offset(SOURCE, ABOVE), true),
            ] {
                let mut server = setup(GameMode::Creative);
                put(&mut server, SOURCE, lava);
                let water_source = if falling {
                    offset(water_pos, ABOVE)
                } else {
                    water_pos
                };
                server.change_block_naturally(water_source, blocks::WATER);
                if falling {
                    advance(&mut server, WATER_FLOW_DELAY);
                    assert_eq!(at(&server, water_pos), blocks::FALLING_WATER);
                    assert_eq!(
                        server.scheduled_block_times.get(&SOURCE),
                        Some(&(WATER_FLOW_DELAY + LAVA_FLOW_DELAY))
                    );
                }
                advance(&mut server, LAVA_FLOW_DELAY - 1);
                assert_eq!(at(&server, SOURCE), lava);
                advance(&mut server, 1);
                let cooled = if lava == blocks::LAVA {
                    blocks::OBSIDIAN
                } else {
                    blocks::COBBLESTONE
                };
                assert_eq!(at(&server, SOURCE), cooled);
                assert_eq!(
                    at(&server, water_pos),
                    if falling {
                        blocks::FALLING_WATER
                    } else {
                        blocks::WATER
                    }
                );
            }
        }
    }

    #[test]
    fn horizontally_flowing_water_schedules_lava_cooling() {
        let mut server = setup(GameMode::Creative);
        put(&mut server, SOURCE, blocks::FLOWING_LAVA);
        server.change_block_naturally([10, 80, 8], blocks::WATER);
        advance(&mut server, WATER_FLOW_DELAY);
        assert_eq!(at(&server, [9, 80, 8]), blocks::FLOWING_WATER);
        assert_eq!(
            server.scheduled_block_times.get(&SOURCE),
            Some(&(WATER_FLOW_DELAY + LAVA_FLOW_DELAY))
        );
        advance(&mut server, LAVA_FLOW_DELAY);
        assert_eq!(at(&server, SOURCE), blocks::COBBLESTONE);
        assert_eq!(at(&server, [9, 80, 8]), blocks::FLOWING_WATER);
    }

    #[test]
    fn liquids_do_not_flow_into_each_others_cells() {
        for water in [blocks::WATER, blocks::FLOWING_WATER] {
            let mut server = setup(GameMode::Creative);
            put(&mut server, SOURCE, water);
            server.change_block_naturally(offset(SOURCE, ABOVE), blocks::LAVA);
            if water == blocks::FLOWING_WATER {
                put(&mut server, [9, 80, 8], blocks::WATER);
                put(&mut server, [9, 81, 8], blocks::STONE);
            }
            advance(&mut server, LAVA_FLOW_DELAY);
            assert_eq!(at(&server, SOURCE), water);
            assert_eq!(at(&server, offset(SOURCE, ABOVE)), blocks::LAVA);
        }

        for lava in [blocks::LAVA, blocks::FLOWING_LAVA] {
            let mut server = setup(GameMode::Creative);
            put(&mut server, SOURCE, lava);
            server.change_block_naturally(offset(SOURCE, ABOVE), blocks::WATER);
            advance(&mut server, WATER_FLOW_DELAY);
            assert_eq!(at(&server, SOURCE), lava);
            assert_eq!(at(&server, offset(SOURCE, ABOVE)), blocks::WATER);
        }
    }

    #[test]
    fn lava_ticks_wait_for_adjacent_chunks() {
        let mut server = setup(GameMode::Creative);
        server.change_block_naturally(EAST_EDGE, blocks::LAVA);
        advance(&mut server, 2 * LAVA_FLOW_DELAY);
        assert_eq!(
            server.scheduled_blocks.first(),
            Some(&(LAVA_FLOW_DELAY, EAST_EDGE))
        );
        assert_eq!(at(&server, [14, 80, 8]), blocks::AIR);
        server.world.insert_chunk(Chunk::empty(1, 0));
        advance(&mut server, 1);
        assert_eq!(at(&server, [16, 80, 8]), blocks::FLOWING_LAVA);
    }

    fn stack(name: &str, count: u8) -> Stack {
        Stack {
            item: items::by_name(name).unwrap(),
            count,
            damage: 0,
        }
    }

    fn hold(server: &mut Server, name: &str, count: u8) {
        server
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, Some(stack(name, count)))
            .unwrap();
    }

    fn use_at(server: &mut Server, [x, y, z]: [i32; 3]) {
        server.handle_packet(1, &C2S::UseBucket { x, y, z }.encode());
        server.tick();
    }

    #[test]
    fn survival_buckets_replace_single_stacks_or_add_or_drop_the_filled_bucket() {
        for (count, full) in [(1, false), (2, false), (2, true)] {
            let mut server = setup(GameMode::Survival);
            if full {
                for slot in 1..inventory::SLOT_COUNT as u8 {
                    server
                        .clients
                        .get_mut(&1)
                        .unwrap()
                        .inventory
                        .set(slot, Some(stack("stone", 64)))
                        .unwrap();
                }
            }
            hold(&mut server, "bucket", count);
            put(&mut server, SOURCE, blocks::WATER);
            use_at(&mut server, SOURCE);
            assert_eq!(at(&server, SOURCE), blocks::AIR);
            assert!(server.scheduled_blocks.is_empty());
            let inv = &server.clients[&1].inventory;
            let filled = stack("water_bucket", 1);
            if count == 1 {
                assert_eq!(inv.selected_stack(), Some(filled));
                use_at(&mut server, SOURCE);
                assert_eq!(at(&server, SOURCE), blocks::WATER);
                assert_eq!(
                    server.clients[&1].inventory.selected_stack(),
                    Some(stack("bucket", 1))
                );
            } else {
                assert_eq!(inv.selected_stack(), Some(stack("bucket", count - 1)));
                assert_eq!(inv.slots().contains(&Some(filled)), !full);
                assert_eq!(
                    server
                        .entities
                        .values()
                        .any(|e| e.item == filled.item && e.count == 1),
                    full
                );
            }
        }
    }

    #[test]
    fn lava_buckets_collect_and_place_in_survival_and_creative() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            for place_into in [blocks::AIR, blocks::FALLING_LAVA] {
                let mut server = setup(mode);
                hold(&mut server, "bucket", 1);
                put(&mut server, SOURCE, blocks::LAVA);
                use_at(&mut server, SOURCE);
                assert_eq!(at(&server, SOURCE), blocks::AIR);
                let after_collect = if mode == GameMode::Survival {
                    "lava_bucket"
                } else {
                    "bucket"
                };
                assert_eq!(
                    server.clients[&1].inventory.selected_stack(),
                    Some(stack(after_collect, 1))
                );

                hold(&mut server, "lava_bucket", 1);
                put(&mut server, SOURCE, place_into);
                use_at(&mut server, SOURCE);
                assert_eq!(at(&server, SOURCE), blocks::LAVA);
                let after_place = if mode == GameMode::Survival {
                    "bucket"
                } else {
                    "lava_bucket"
                };
                assert_eq!(
                    server.clients[&1].inventory.selected_stack(),
                    Some(stack(after_place, 1))
                );
                assert_eq!(server.stats.packets_rejected, 0);
            }
        }
    }

    #[test]
    fn filled_buckets_replace_flowers_with_sources() {
        for mode in [GameMode::Creative, GameMode::Survival] {
            for (bucket, fluid) in [
                ("water_bucket", blocks::WATER),
                ("lava_bucket", blocks::LAVA),
            ] {
                let mut server = setup(mode);
                put(&mut server, SOURCE, blocks::RED_FLOWER);
                hold(&mut server, bucket, 1);
                let [x, y, z] = SOURCE;
                server.apply(1, C2S::UseBucket { x, y, z });

                assert_eq!(at(&server, SOURCE), fluid);
                assert_eq!(server.stats.packets_rejected, 0);
                let held = if mode == GameMode::Survival {
                    "bucket"
                } else {
                    bucket
                };
                assert_eq!(
                    server.clients[&1].inventory.selected_stack(),
                    Some(stack(held, 1))
                );
                if fluid == blocks::WATER {
                    assert_drops(&server, SOURCE, &[("red_flower", 1)]);
                } else {
                    assert_drops(&server, SOURCE, &[]);
                }
            }
        }
    }

    #[test]
    fn buckets_reject_other_liquids_and_only_collect_sources() {
        for (held, state) in [
            ("lava_bucket", blocks::FLOWING_WATER),
            ("lava_bucket", blocks::WATER),
            ("lava_bucket", blocks::LAVA),
            ("water_bucket", blocks::FLOWING_LAVA),
            ("water_bucket", blocks::LAVA),
            ("bucket", blocks::FALLING_LAVA),
        ] {
            let mut server = setup(GameMode::Survival);
            hold(&mut server, held, 1);
            put(&mut server, SOURCE, state);
            use_at(&mut server, SOURCE);
            let [x, y, z] = SOURCE;
            assert_eq!(server.stats.packets_rejected, 1);
            assert_eq!(at(&server, SOURCE), state);
            assert_eq!(
                server.clients[&1].inventory.selected_stack(),
                Some(stack(held, 1))
            );
            assert!(server.take_outbox().iter().any(|(_, bytes)| {
                S2C::decode(bytes) == Ok(S2C::BlockUpdate { x, y, z, state })
            }));
        }
    }

    #[test]
    fn bucket_rejections_correct_visible_targets() {
        for reason in ["flow", "source", "distance", "screen", "dead", "wrong_item"] {
            let mut server = setup(GameMode::Survival);
            let [x, y, z] = SOURCE;
            let state = if reason == "flow" {
                blocks::FLOWING_WATER
            } else {
                blocks::WATER
            };
            put(&mut server, SOURCE, state);
            let item = match reason {
                "wrong_item" => "stone",
                "source" => "water_bucket",
                _ => "bucket",
            };
            hold(&mut server, item, 1);
            let client = server.clients.get_mut(&1).unwrap();
            match reason {
                "distance" => client.pos[0] = 0.0,
                "screen" => {
                    client.inventory.screen = inventory::Screen::CraftingTable { pos: SOURCE }
                }
                "dead" => {
                    client.health.vitals.dead = true;
                    client.health.vitals.health = 0;
                }
                _ => {}
            }
            use_at(&mut server, SOURCE);
            assert_eq!(server.stats.packets_rejected, 1, "{reason}");
            assert_eq!(at(&server, SOURCE), state);
            assert_eq!(
                server.clients[&1].inventory.selected_stack(),
                Some(stack(item, 1))
            );
            assert!(
                server.take_outbox().iter().any(|(_, packet)| {
                    S2C::decode(packet) == Ok(S2C::BlockUpdate { x, y, z, state })
                }),
                "{reason}"
            );
        }
    }

    #[test]
    fn creative_bucket_can_replace_flow_and_keeps_its_contents_on_both_actions() {
        let mut server = setup(GameMode::Creative);
        put(&mut server, SOURCE, blocks::FALLING_WATER);
        for (item, expected) in [("water_bucket", blocks::WATER), ("bucket", blocks::AIR)] {
            hold(&mut server, item, 1);
            use_at(&mut server, SOURCE);
            assert_eq!(at(&server, SOURCE), expected);
            assert_eq!(
                server.clients[&1].inventory.selected_stack(),
                Some(stack(item, 1))
            );
        }
    }

    #[test]
    fn three_iron_ingots_in_a_v_craft_one_bucket() {
        let iron = Some(stack("iron_ingot", 1));
        let grid = [iron, None, iron, None, iron, None, None, None, None];
        let recipe = inventory::matching_recipe(&grid, 3, 3, world::recipes::RECIPES).unwrap();
        assert_eq!(recipe.item, stack("bucket", 1).item);
        assert_eq!(recipe.count, 1);
    }
}
