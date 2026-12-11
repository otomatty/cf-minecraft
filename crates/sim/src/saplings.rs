use jmath::JavaRandom;
use world::{blocks::*, BlockState, HEIGHT, MIN_Y};

use crate::Server;

type Pos = [i32; 3];

#[derive(Clone, Copy)]
pub(super) struct Tree {
    pub(super) sapling: BlockState,
    pub(super) log: BlockState,
    leaves: BlockState,
    min_height: i32,
    max_height: i32,
}

pub(super) const TREES: [Tree; 9] = [
    Tree::new(OAK_SAPLING, OAK_LOG, OAK_LEAVES, 4, 6),
    Tree::new(BIRCH_SAPLING, BIRCH_LOG, BIRCH_LEAVES, 5, 7),
    Tree::new(SPRUCE_SAPLING, SPRUCE_LOG, SPRUCE_LEAVES, 6, 8),
    Tree::new(JUNGLE_SAPLING, JUNGLE_LOG, JUNGLE_LEAVES, 8, 11),
    Tree::new(ACACIA_SAPLING, ACACIA_LOG, ACACIA_LEAVES, 5, 6),
    Tree::new(DARK_OAK_SAPLING, DARK_OAK_LOG, DARK_OAK_LEAVES, 4, 5),
    Tree::new(CHERRY_SAPLING, CHERRY_LOG, CHERRY_LEAVES, 4, 6),
    Tree::new(MANGROVE_PROPAGULE, MANGROVE_LOG, MANGROVE_LEAVES, 5, 7),
    Tree::new(PALE_OAK_SAPLING, PALE_OAK_LOG, PALE_OAK_LEAVES, 5, 6),
];

impl Tree {
    const fn new(
        sapling: BlockState,
        log: BlockState,
        leaves: BlockState,
        min_height: i32,
        max_height: i32,
    ) -> Self {
        Self {
            sapling,
            log,
            leaves,
            min_height,
            max_height,
        }
    }
}

pub(super) fn is_leaf(state: BlockState) -> bool {
    is_oak_leaves(state) || matches!(properties(state), [("persistent", "false" | "true")])
}

pub(super) fn decaying_leaf_drop(state: BlockState) -> Option<BlockState> {
    if properties(state) != [("persistent", "false")] {
        return None;
    }
    match state {
        AZALEA_LEAVES => Some(AZALEA),
        FLOWERING_AZALEA_LEAVES => Some(FLOWERING_AZALEA),
        _ => TREES
            .iter()
            .find(|tree| tree.leaves == state)
            .map(|tree| tree.sapling),
    }
}

#[derive(Clone, Copy)]
enum Corners {
    Full,
    Trimmed,
    Random,
    Rounded,
}

impl Corners {
    fn includes(self, x: i32, z: i32, radius: i32, corner_mask: &mut u32) -> bool {
        let (x, z) = (x.abs(), z.abs());
        match self {
            Self::Full => true,
            Self::Rounded => x + z <= 2 * radius - 2,
            Self::Trimmed => x != radius || z != radius,
            Self::Random if x == radius && z == radius => {
                let keep = *corner_mask & 1 != 0;
                *corner_mask >>= 1;
                keep
            }
            Self::Random => true,
        }
    }
}

const BENDS: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

struct Shape {
    logs: Vec<Pos>,
    leaves: Vec<Pos>,
}

/// All coordinates are relative to the planting position.
fn tree_shape(tree: Tree, height: i32, [dx, dz]: [i32; 2], mut corner_mask: u32) -> Shape {
    use Corners::{Full, Random, Rounded, Trimmed};

    let top = height - 1;
    let mut logs: Vec<_> = (0..height)
        .map(|y| if y < top - 1 { [0, y, 0] } else { [dx, y, dz] })
        .collect();
    if tree.sapling == ACACIA_SAPLING {
        // An elbow joins the straight trunk to the two offset logs.
        logs.push([0, top - 1, 0]);
    }

    let layers = match tree.sapling {
        OAK_SAPLING => vec![
            (-2, 2, Random),
            (-1, 2, Random),
            (0, 1, Full),
            (1, 1, Trimmed),
        ],
        BIRCH_SAPLING => vec![
            (-2, 2, Trimmed),
            (-1, 2, Trimmed),
            (0, 1, Full),
            (1, 1, Trimmed),
        ],
        SPRUCE_SAPLING => (2..=top + 1)
            .rev()
            .map(|y| {
                (
                    y - top,
                    if y > top { 0 } else { 1 + (top - y) % 2 },
                    Trimmed,
                )
            })
            .collect(),
        JUNGLE_SAPLING | MANGROVE_PROPAGULE => {
            vec![
                (-2, 2, Trimmed),
                (-1, 2, Trimmed),
                (0, 2, Trimmed),
                (1, 1, Trimmed),
            ]
        }
        ACACIA_SAPLING => vec![(0, 3, Rounded), (1, 1, Full)],
        DARK_OAK_SAPLING => vec![(0, 3, Trimmed), (1, 2, Trimmed), (2, 1, Full)],
        CHERRY_SAPLING => vec![(-1, 3, Trimmed), (0, 3, Full), (1, 2, Full), (2, 1, Full)],
        PALE_OAK_SAPLING => vec![(-1, 2, Random), (0, 2, Random), (1, 1, Random)],
        _ => unreachable!("unknown tree"),
    };

    let mut leaves = Vec::new();
    for (dy, radius, corners) in layers {
        for x in -radius..=radius {
            for z in -radius..=radius {
                let pos = [dx + x, top + dy, dz + z];
                if pos[0].abs() <= 3
                    && pos[2].abs() <= 3
                    && !logs.contains(&pos)
                    && (radius == 0 || corners.includes(x, z, radius, &mut corner_mask))
                {
                    leaves.push(pos);
                }
            }
        }
    }
    Shape { logs, leaves }
}

fn offset([x, y, z]: Pos, [dx, dy, dz]: Pos) -> Pos {
    [x + dx, y + dy, z + dz]
}

fn can_grow_into(state: BlockState) -> bool {
    matches!(state, AIR | SHORT_GRASS) || is_flower(state) || is_sapling(state)
}

impl Server {
    pub(super) fn tick_sapling(&mut self, pos: Pos, state: BlockState, hash: u64) {
        let mut random = JavaRandom::new((hash >> 12) as i64);
        let grows = random.next_int_bound(4) == 0;
        self.advance_sapling(pos, state, grows, &mut random);
    }

    fn advance_sapling(
        &mut self,
        [x, y, z]: Pos,
        state: BlockState,
        grows: bool,
        random: &mut JavaRandom,
    ) {
        let pos = [x, y, z];
        if !self
            .world
            .get_block(x, y - 1, z)
            .is_some_and(supports_sapling)
        {
            self.break_unsupported_block(pos, state, false);
        } else if grows {
            if properties(state) == [("stage", "0")] {
                self.change_block_naturally(pos, state + 1);
            } else if let Some(tree) = TREES.iter().copied().find(|tree| tree.sapling + 1 == state)
            {
                self.grow_tree(pos, tree, random);
            }
        }
    }

    fn grow_tree(&mut self, root: Pos, tree: Tree, random: &mut JavaRandom) {
        let height = tree.min_height + random.next_int_bound(tree.max_height - tree.min_height + 1);
        let bend = if tree.sapling == ACACIA_SAPLING {
            BENDS[random.next_int_bound(BENDS.len() as i32) as usize]
        } else {
            [0, 0]
        };
        let shape = tree_shape(tree, height, bend, random.next_int_bound(1 << 12) as u32);
        if shape
            .leaves
            .iter()
            .any(|pos| root[1] + pos[1] >= MIN_Y + HEIGHT)
        {
            return;
        }
        let logs: Vec<_> = shape
            .logs
            .into_iter()
            .map(|pos| offset(root, pos))
            .collect();
        if !logs.iter().all(|&[x, y, z]| {
            self.world
                .get_block(x, y, z)
                .is_some_and(|state| can_grow_into(state) || is_leaf(state))
        }) {
            return;
        }
        for pos in logs {
            self.change_block_naturally(pos, tree.log);
        }
        for [x, y, z] in shape.leaves.into_iter().map(|pos| offset(root, pos)) {
            if self.world.get_block(x, y, z).is_some_and(can_grow_into) {
                self.change_block_naturally([x, y, z], tree.leaves);
            }
        }
    }

    /// Returns whether the target accepts bone meal, even if nothing can grow.
    pub(super) fn fertilize(&mut self, [x, y, z]: Pos, state: BlockState) -> bool {
        let pos = [x, y, z];
        if (SWEET_BERRY_BUSH..RIPE_SWEET_BERRY_BUSH).contains(&state) {
            self.change_block_naturally(pos, state + 1);
        } else if is_sapling(state) {
            let mut random = self.block_drop_random(pos);
            self.advance_sapling(pos, state, true, &mut random);
        } else if state == GRASS_BLOCK && self.can_plant_on_grass(pos) {
            let mut random = self.block_drop_random(pos);
            for _ in 0..12 {
                let dx = random.next_int_bound(7) - 3;
                let dz = random.next_int_bound(7) - 3;
                if let Some(ground) = [0, -1, 1]
                    .map(|dy| [x + dx, y + dy, z + dz])
                    .into_iter()
                    .find(|&ground| self.can_plant_on_grass(ground))
                {
                    let plant = if random.next_int_bound(3) == 0 {
                        random_flower(&mut random)
                    } else {
                        SHORT_GRASS
                    };
                    self.change_block_naturally(offset(ground, [0, 1, 0]), plant);
                }
            }
        } else {
            return false;
        }
        true
    }

    fn can_plant_on_grass(&self, [x, y, z]: Pos) -> bool {
        y + 1 < MIN_Y + HEIGHT
            && self.world.get_block(x, y, z) == Some(GRASS_BLOCK)
            && self.world.get_block(x, y + 1, z) == Some(AIR)
    }
}

fn random_flower(random: &mut JavaRandom) -> BlockState {
    let flowers = [
        RED_FLOWER,
        YELLOW_FLOWER,
        ALLIUM,
        AZURE_BLUET,
        BLUE_ORCHID,
        CORNFLOWER,
        LILY_OF_THE_VALLEY,
        OXEYE_DAISY,
        ORANGE_TULIP,
        PINK_TULIP,
        RED_TULIP,
        WHITE_TULIP,
    ];
    flowers[random.next_int_bound(flowers.len() as i32) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GameMode, Inventory, Stack};
    use protocol::{C2S, S2C};
    use std::collections::BTreeSet;
    use world::{items, Chunk};
    use worldgen::Generator;

    const POS: Pos = [8, 80, 8];

    #[test]
    fn every_tree_shape_fits_the_radius_and_all_leaves_reach_logs() {
        for tree in TREES {
            let bends = if tree.sapling == ACACIA_SAPLING {
                &BENDS[..]
            } else {
                &[[0, 0]][..]
            };
            let masks = match tree.sapling {
                OAK_SAPLING => 1 << 8,
                PALE_OAK_SAPLING => 1 << 12,
                _ => 1,
            };
            for height in tree.min_height..=tree.max_height {
                for &bend in bends {
                    for mask in 0..masks {
                        let Shape { logs, leaves } = tree_shape(tree, height, bend, mask);
                        let log_set: BTreeSet<_> = logs.iter().copied().collect();
                        assert_eq!(logs.len(), log_set.len());
                        assert_eq!(logs.iter().map(|pos| pos[1]).max(), Some(height - 1));
                        let mut connected = BTreeSet::from([[0, 0, 0]]);
                        let mut frontier = vec![[0, 0, 0]];
                        while let Some(pos) = frontier.pop() {
                            for delta in FACE_NORMALS {
                                let next = offset(pos, delta);
                                if log_set.contains(&next) && connected.insert(next) {
                                    frontier.push(next);
                                }
                            }
                        }
                        assert_eq!(connected, log_set);

                        let mut remaining: BTreeSet<_> = leaves.iter().copied().collect();
                        assert_eq!(remaining.len(), leaves.len());
                        assert!(!leaves.is_empty());
                        assert!(leaves.iter().all(|&[x, _, z]| x.abs() <= 3 && z.abs() <= 3));
                        let mut frontier = logs;
                        for _ in 0..6 {
                            frontier = frontier
                                .iter()
                                .flat_map(|&pos| FACE_NORMALS.map(|delta| offset(pos, delta)))
                                .filter(|pos| remaining.remove(pos))
                                .collect();
                        }
                        assert!(
                            remaining.is_empty(),
                            "{} height={height} bend={bend:?} mask={mask}: {remaining:?}",
                            info(tree.log).name
                        );
                    }
                }
            }
        }
    }

    fn setup(mode: GameMode) -> Server {
        let mut server = Server::new(2026, Generator::Flat);
        server.set_game_mode(mode);
        server.world.insert_chunk(Chunk::empty(0, 0));
        server.connect_at(
            1,
            true,
            Some([6.5, 80.0, 8.5]),
            None,
            protocol::PlayerSkin::Steve,
        );
        server.apply(
            1,
            C2S::Hello {
                protocol: protocol::PROTOCOL_VERSION,
                view_distance: 0,
            },
        );
        let mut inventory = Inventory::default();
        inventory
            .set(
                0,
                Some(Stack {
                    item: items::by_name("bone_meal").unwrap(),
                    count: 4,
                    damage: 0,
                }),
            )
            .unwrap();
        server.clients.get_mut(&1).unwrap().inventory = inventory;
        server
    }

    fn place(server: &mut Server, [x, y, z]: Pos, state: BlockState) {
        server.world.set_block(x, y, z, state).unwrap();
    }

    fn use_block(server: &mut Server, [x, y, z]: Pos) {
        server.apply(1, C2S::UseBlock { x, y, z });
    }

    fn held_count(server: &Server) -> u8 {
        server.clients[&1]
            .inventory
            .selected_stack()
            .map_or(0, |stack| stack.count)
    }

    #[test]
    fn bone_meal_advances_saplings_and_consumes_unproductive_uses_only_in_survival() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            let mut server = setup(mode);
            let spent = u8::from(mode == GameMode::Survival);
            place(&mut server, offset(POS, [0, -1, 0]), DIRT);
            place(&mut server, POS, BIRCH_SAPLING);
            let ceiling = offset(POS, [0, 1, 0]);
            place(&mut server, ceiling, STONE);
            use_block(&mut server, POS);
            assert_eq!(server.world.get_block(8, 80, 8), Some(BIRCH_SAPLING + 1));
            assert_eq!(held_count(&server), 4 - spent);

            let before = server.stats.blocks_changed;
            use_block(&mut server, POS);
            assert_eq!(server.stats.blocks_changed, before);
            assert_eq!(server.world.get_block(8, 80, 8), Some(BIRCH_SAPLING + 1));
            assert_eq!(held_count(&server), 4 - 2 * spent);

            place(&mut server, ceiling, AIR);
            server.stream_chunks();
            while server.take_dirty().is_some() {}
            server.take_outbox();
            use_block(&mut server, POS);
            assert_eq!(server.world.get_block(8, 80, 8), Some(BIRCH_LOG));
            assert_eq!(held_count(&server), 4 - 3 * spent);
            assert!(server.take_dirty().is_some());
            assert!(server.take_outbox().iter().any(|(_, bytes)| {
                matches!(
                    S2C::decode(bytes),
                    Ok(S2C::BlockUpdate {
                        x: 8,
                        y: 80,
                        z: 8,
                        state: BIRCH_LOG,
                        ..
                    })
                )
            }));
            assert_eq!(server.stats.packets_rejected, 0);

            use_block(&mut server, POS);
            assert_eq!(server.stats.packets_rejected, 1);
            assert_eq!(held_count(&server), 4 - 3 * spent);
        }
    }

    #[test]
    fn bone_meal_scatter_is_deterministic_and_can_plant_at_all_three_heights() {
        let run = || {
            let mut server = setup(GameMode::Survival);
            server.game_time = 75;
            for x in 5i32..=11 {
                for z in 5..=11 {
                    let y = 80 + (x - 8).signum();
                    place(&mut server, [x, y, z], GRASS_BLOCK);
                }
            }
            place(&mut server, [7, 80, 7], STONE);

            use_block(&mut server, POS);
            assert_eq!(held_count(&server), 3);
            assert_eq!(server.stats.packets_rejected, 0);
            let mut plants = Vec::new();
            for x in 5i32..=11 {
                for z in 5..=11 {
                    let y = 81 + (x - 8).signum();
                    let state = server.world.get_block(x, y, z).unwrap();
                    if (x, z) == (7, 7) {
                        assert_eq!(state, STONE);
                    } else if state != AIR {
                        assert!(state == SHORT_GRASS || is_flower(state));
                        plants.push(([x, y, z], state));
                    }
                }
            }
            assert!((1..=12).contains(&plants.len()));
            assert!(plants.iter().any(|&(_, state)| state == SHORT_GRASS));
            assert!(plants.iter().any(|&(_, state)| is_flower(state)));
            for y in 80..=82 {
                assert!(plants.iter().any(|&([_, plant_y, _], _)| plant_y == y));
            }

            place(&mut server, offset(POS, [0, 1, 0]), STONE);
            use_block(&mut server, POS);
            assert_eq!(held_count(&server), 3);
            assert_eq!(server.stats.packets_rejected, 1);
            plants
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn bone_meal_tree_is_deterministic() {
        let run = || {
            let mut server = setup(GameMode::Survival);
            server.game_time = 75;
            place(&mut server, offset(POS, [0, -1, 0]), DIRT);
            place(&mut server, POS, ACACIA_SAPLING + 1);
            use_block(&mut server, POS);
            assert_eq!(server.world.get_block(8, 80, 8), Some(ACACIA_LOG));
            server.state_hash()
        };
        assert_eq!(run(), run());
    }
}
