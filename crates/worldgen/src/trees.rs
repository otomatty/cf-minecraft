//! World-aligned feature plots. A tree is a pure description; chunks only clip it.
use jmath::mix_stafford13;
use std::collections::VecDeque;
use world::{
    biomes::{self, TreeKind, TreeShape, BIOMES},
    blocks, BlockState, Chunk, HEIGHT, MIN_Y,
};

use crate::{entrances::Entrance, TerrainGenerator, SEA_LEVEL};

pub(crate) const PLOT_SIZE: i32 = 4;
pub(crate) const MAX_CROWN_RADIUS: i32 = 3;
const _: () = assert!(MAX_CROWN_RADIUS <= 3 && MAX_CROWN_RADIUS < PLOT_SIZE);
const EXIT_CLEARANCE: i32 = 3;
// The root and far edge of its crown can both extend beyond this chunk.
pub(crate) const TREE_ENTRANCE_HALO: i32 = 2 * MAX_CROWN_RADIUS + EXIT_CLEARANCE;
const CROWN_WIDTH: usize = (2 * MAX_CROWN_RADIUS + 1) as usize;
const TREE_SALT: u64 = 0x19ac_62e7_d403_b58f;
const CARDINAL: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

fn plot_hash(seed: i64, qx: i32, qz: i32) -> u64 {
    let h = mix_stafford13(seed as u64 ^ TREE_SALT);
    let h = mix_stafford13(h ^ (qx as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    mix_stafford13(h ^ (qz as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f))
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    x: i32,
    z: i32,
    r: f64,
    variation: u64,
}
impl Candidate {
    fn new(seed: i64, qx: i32, qz: i32) -> Self {
        let h = plot_hash(seed, qx, qz);
        let variation = mix_stafford13(h);
        Self {
            x: qx * PLOT_SIZE + (variation & 3) as i32,
            z: qz * PLOT_SIZE + ((variation >> 2) & 3) as i32,
            r: (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64),
            variation: mix_stafford13(variation),
        }
    }
}

const LEGACY_OAK: TreeKind = TreeKind {
    log: blocks::OAK_LOG,
    leaves: blocks::OAK_LEAVES,
    shape: TreeShape::Round,
    height: [4, 6],
    weight: 1,
    big: 0.0,
};

fn choose_kind(kinds: &[TreeKind], variation: u64) -> Option<TreeKind> {
    if kinds.is_empty() {
        return None;
    }
    let total: u64 = kinds.iter().map(|kind| u64::from(kind.weight)).sum();
    let mut roll = mix_stafford13(variation ^ 0x68ce_25a9_b7f4_d013) % total;
    for &kind in kinds {
        let weight = u64::from(kind.weight);
        if roll < weight {
            return Some(kind);
        }
        roll -= weight;
    }
    unreachable!("tree weights sum to the selection range")
}

#[derive(Debug)]
struct Tree {
    root: Candidate,
    log: BlockState,
    leaves: BlockState,
    top: i32,
    height: i32,
    shape: TreeShape,
    tip: i32,
    large: bool,
    legacy: bool,
}

impl Tree {
    fn new(root: Candidate, top: i32, kind: TreeKind, v2: bool) -> Self {
        let shape = kind.shape;
        let size = mix_stafford13(root.variation ^ 0x834e_06a7_d1c2_5fb9);
        let large = shape == TreeShape::Round
            && if v2 {
                (size >> 11) as f64 * (1.0 / (1u64 << 53) as f64) < kind.big
            } else {
                size.is_multiple_of(40)
            };
        let height = if large {
            i32::from(kind.height[1]) + 3 + (size / 40 % 3) as i32
        } else {
            Self::normal_height(root, kind.height)
        };
        let tip = if shape == TreeShape::Cone {
            1 + ((root.variation >> 8) & 1) as i32
        } else {
            1
        };
        Self {
            root,
            log: kind.log,
            leaves: kind.leaves,
            top,
            height,
            shape,
            tip,
            large,
            legacy: false,
        }
    }

    fn normal_height(root: Candidate, [min, max]: [u8; 2]) -> i32 {
        i32::from(min) + (root.variation % u64::from(max - min + 1)) as i32
    }

    fn fits_world(&self) -> bool {
        self.top + self.height + self.tip < MIN_Y + HEIGHT
    }

    fn obstructs(
        &self,
        entrances: &[Entrance],
        protected: fn(&Entrance, i32, i32, i32) -> bool,
    ) -> bool {
        let mut obstructs = false;
        self.blocks(|x, y, z, _| {
            obstructs |= entrances.iter().any(|e| protected(e, x, y, z));
        });
        obstructs
    }

    fn obstructs_exit(entrance: &Entrance, x: i32, y: i32, z: i32) -> bool {
        if entrance.contains(x, y, z) {
            return true;
        }
        // Check towards the passage so the tree also leaves room to land
        // just outside the opening.
        let dx = entrance.root[0] - x;
        let dz = entrance.root[2] - z;
        let (step_x, step_z) = if dx.abs() >= dz.abs() {
            (dx.signum(), 0)
        } else {
            (0, dz.signum())
        };
        (1..=EXIT_CLEARANCE).any(|step| entrance.contains(x + step_x * step, y, z + step_z * step))
    }

    fn blocks(&self, mut emit: impl FnMut(i32, i32, i32, BlockState)) {
        let mut put = |dx: i32, y, dz: i32, state| {
            debug_assert!(dx.abs() <= MAX_CROWN_RADIUS && dz.abs() <= MAX_CROWN_RADIUS);
            emit(self.root.x + dx, y, self.root.z + dz, state);
        };
        let crown = self.top + self.height;
        let (dx, dz) = if self.shape == TreeShape::Broad && !self.legacy {
            self.broad_bend()
        } else {
            (0, 0)
        };
        let bent = (dx, dz) != (0, 0);
        for y in self.top + 1..=crown - i32::from(bent) {
            put(0, y, 0, self.log);
        }
        if self.legacy {
            self.legacy_crown(crown, &mut put);
            return;
        }
        if bent {
            put(dx, crown - 1, dz, self.log);
            put(dx, crown, dz, self.log);
        }
        match self.shape {
            TreeShape::Round if self.large => self.large_crown(crown, &mut put),
            TreeShape::Round => {
                let radii = self.round_radii();
                let bottom = crown + 2 - radii.len() as i32;
                let corners = mix_stafford13(self.root.variation ^ 0x5e92_1a76_b40d_3fc8);
                for (dy, &radius) in radii.iter().enumerate() {
                    let y = bottom + dy as i32;
                    self.square_layer(
                        (0, 0),
                        y,
                        radius,
                        |corner| {
                            y > crown
                                || mix_stafford13(corners ^ ((dy as u64) << 2 | corner)) & 3 == 0
                        },
                        &mut put,
                    );
                }
            }
            TreeShape::Cone => {
                let (bare, width, retreat) = self.cone_profile();
                let bottom = self.top + bare + 1;
                let mut radius = 1;
                // Give the upper tier a smaller peak when there is room below it.
                let mut peak = if crown - bottom >= 4 { 2 } else { width };
                for y in (bottom..=crown).rev() {
                    self.square_layer((0, 0), y, radius, |_| true, &mut put);
                    if radius == peak {
                        radius = (radius - retreat).max(1);
                        peak = width;
                    } else {
                        radius += 1;
                    }
                }
                for dy in 1..=self.tip {
                    put(0, crown + dy, 0, self.leaves);
                }
            }
            TreeShape::Broad => {
                self.square_layer((dx, dz), crown, 3 - i32::from(bent), |_| true, &mut put);
                self.square_layer((dx, dz), crown + 1, 2 - i32::from(bent), |_| true, &mut put);
            }
            TreeShape::None => unreachable!(),
        }
    }

    fn round_radii(&self) -> &[i32] {
        let profile = mix_stafford13(self.root.variation ^ 0xa9c6_21e8_f357_04bd);
        if self.height >= 7 && profile & 3 == 0 {
            &[2, 2, 2, 1, 1]
        } else if self.height <= 4 {
            &[2, 1, 1]
        } else {
            &[2, 2, 1, 1]
        }
    }

    fn cone_profile(&self) -> (i32, i32, i32) {
        let profile = mix_stafford13(self.root.variation ^ 0x1bf5_902e_76ac_43d8);
        let slender = self.height >= 7 && profile & 7 == 0;
        let width = if slender || profile & 8 == 0 { 2 } else { 3 };
        let bare = if slender {
            self.height / 2
        } else {
            (1 + ((profile >> 4) % 3) as i32).min((self.height - width).max(1))
        };
        let retreat = 1 + ((profile >> 6) & 1) as i32;
        (bare, width, retreat)
    }

    fn broad_bend(&self) -> (i32, i32) {
        let profile = mix_stafford13(self.root.variation ^ 0xc46a_3758_9db1_02ef);
        if profile & 1 == 0 {
            (0, 0)
        } else {
            CARDINAL[((profile >> 1) & 3) as usize]
        }
    }

    fn blocks_above_ground(
        &self,
        mut height_at: impl FnMut(i32, i32) -> i32,
        mut emit: impl FnMut(i32, i32, i32, BlockState),
    ) {
        let bottom = self.top
            + match (self.shape, self.legacy) {
                (TreeShape::Cone, true) => 1 + self.height / 2,
                (_, true) => self.height - 2,
                (TreeShape::Cone, false) => self.cone_profile().0 + 1,
                // Include the off-axis log below the umbrella on bent trees.
                (TreeShape::Broad, false) => self.height - 1,
                (TreeShape::Round, false) if self.large => self.first_branch_height(),
                (TreeShape::Round, false) => self.height + 2 - self.round_radii().len() as i32,
                (TreeShape::None, false) => unreachable!(),
            };
        let x0 = self.root.x - MAX_CROWN_RADIUS;
        let z0 = self.root.z - MAX_CROWN_RADIUS;
        let y0 = self.top + 1;
        let heights: [[i32; CROWN_WIDTH]; CROWN_WIDTH] = std::array::from_fn(|z| {
            std::array::from_fn(|x| height_at(x0 + x as i32, z0 + z as i32))
        });
        if heights.iter().flatten().all(|&height| height < bottom) {
            self.blocks(emit);
            return;
        }

        // A slope may cut a face path through a crown. Start at every
        // placeable log and emit only the leaves it can still support.
        let mut cells =
            vec![[[blocks::AIR; CROWN_WIDTH]; CROWN_WIDTH]; (self.height + self.tip) as usize];
        let mut queue = VecDeque::new();
        self.blocks(|x, y, z, state| {
            let [ix, iy, iz] = [(x - x0) as usize, (y - y0) as usize, (z - z0) as usize];
            if y <= heights[iz][ix] {
                return;
            }
            let cell = &mut cells[iy][iz][ix];
            if *cell != self.log {
                *cell = state;
                if state == self.log {
                    emit(x, y, z, state);
                    queue.push_back(([ix as i32, iy as i32, iz as i32], 0));
                }
            }
        });
        while let Some(([x, y, z], distance)) = queue.pop_front() {
            if distance == 6 {
                continue;
            }
            for [nx, ny, nz] in [
                [x - 1, y, z],
                [x + 1, y, z],
                [x, y - 1, z],
                [x, y + 1, z],
                [x, y, z - 1],
                [x, y, z + 1],
            ] {
                if let Some(cell) = cells
                    .get_mut(ny as usize)
                    .and_then(|layer| layer.get_mut(nz as usize))
                    .and_then(|row| row.get_mut(nx as usize))
                    .filter(|cell| **cell == self.leaves)
                {
                    *cell = blocks::AIR;
                    emit(x0 + nx, y0 + ny, z0 + nz, self.leaves);
                    queue.push_back(([nx, ny, nz], distance + 1));
                }
            }
        }
    }

    // Keep the original footprint for tree eligibility beside entrances and
    // for trees that need it to leave the exit clear.
    fn legacy_crown(&self, crown: i32, put: &mut impl FnMut(i32, i32, i32, BlockState)) {
        let mut layer = |y: i32, radius: i32, cross: bool| {
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    let corner = dx.abs() == radius && dz.abs() == radius;
                    let bit =
                        ((dx + 2) + (dz + 2) * 5 + (y - crown + 3) * 25).rem_euclid(64) as u32;
                    if (cross && dx.abs() + dz.abs() > radius)
                        || (radius == 2 && corner && self.root.variation.rotate_right(bit) & 1 == 0)
                    {
                        continue;
                    }
                    put(dx, y, dz, self.leaves);
                }
            }
        };
        if self.shape == TreeShape::Cone {
            let start = self.top + 1 + self.height / 2;
            for y in start..=crown {
                let radius = (2 - (y - start) % 3).min((crown - y + 1) / 2);
                layer(y, radius, (y & 1) == (self.root.variation & 1) as i32);
            }
            for dy in 1..=self.tip {
                layer(crown + dy, 0, false);
            }
        } else {
            for (dy, radius, cross) in [(-2, 2, false), (-1, 2, false), (0, 1, false), (1, 1, true)]
            {
                layer(crown + dy, radius, cross);
            }
        }
    }

    fn square_layer(
        &self,
        (cx, cz): (i32, i32),
        y: i32,
        radius: i32,
        omit_corner: impl Fn(u64) -> bool,
        put: &mut impl FnMut(i32, i32, i32, BlockState),
    ) {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs() == radius
                    && dz.abs() == radius
                    && omit_corner(u64::from(dx > 0) | (u64::from(dz > 0) << 1))
                {
                    continue;
                }
                put(cx + dx, y, cz + dz, self.leaves);
            }
        }
    }

    fn branch_style(&self) -> u64 {
        mix_stafford13(self.root.variation ^ 0x742d_6c0b_a9f1_358e)
    }

    fn branch_count(&self) -> i32 {
        (2 + (self.branch_style() % 3) as i32).min((self.height - 1) / 2)
    }

    fn first_branch_height(&self) -> i32 {
        self.height / 2 + 1
    }

    fn large_crown(&self, crown: i32, put: &mut impl FnMut(i32, i32, i32, BlockState)) {
        let style = self.branch_style();
        let start = ((style >> 8) & 3) as usize;
        self.leaf_cluster(
            (0, 0),
            crown,
            if start & 1 == 0 { (3, 2) } else { (2, 3) },
            put,
        );
        let intervals = self.branch_count() - 1;
        let first = self.top + self.first_branch_height();
        // Short trunks may need one extra level to give each branch its own start.
        let last = (crown - 2).max(first + intervals);
        for branch in 0..=intervals {
            let (dx, dz) = CARDINAL[(start + branch as usize) % CARDINAL.len()];
            let length = 1 + ((style >> (12 + branch)) & 1) as i32;
            let mut y = first + ((last - first) * branch + intervals / 2) / intervals;
            for step in 1..=length {
                put(dx * step, y, dz * step, self.log);
                // Reserve one level for each remaining step.
                let rise = (crown - y - (length - step)).clamp(0, 2);
                for _ in 0..rise {
                    y += 1;
                    put(dx * step, y, dz * step, self.log);
                }
            }
            let axes = if dx == 0 { (1, 2) } else { (2, 1) };
            self.leaf_cluster((dx * length, dz * length), y, axes, put);
        }
    }

    fn leaf_cluster(
        &self,
        (cx, cz): (i32, i32),
        y: i32,
        (rx, rz): (i32, i32),
        put: &mut impl FnMut(i32, i32, i32, BlockState),
    ) {
        for dy in -1_i32..=1 {
            let a = (rx - dy.abs()).max(1);
            let b = (rz - dy.abs()).max(1);
            for dz in -b..=b {
                for dx in -a..=a {
                    let (x, z) = (cx + dx, cz + dz);
                    if x.abs().max(z.abs()) <= MAX_CROWN_RADIUS
                        && (dx * b).pow(2) + (dz * a).pow(2) <= (a * b).pow(2)
                    {
                        put(x, y + dy, z, self.leaves);
                    }
                }
            }
        }
    }
}

impl TerrainGenerator {
    fn tree(
        &self,
        root: Candidate,
        entrances: &[Entrance],
        mut height_at: impl FnMut(i32, i32) -> i32,
    ) -> Option<Tree> {
        let top = height_at(root.x, root.z);
        if top <= SEA_LEVEL {
            return None;
        }
        let b = &BIOMES[self.biome_for_height(root.x, root.z, top) as usize];
        if root.r >= b.tree_density {
            return None;
        }
        let v2 = self.generator().is_terrain2();
        let kind = if v2 {
            choose_kind(b.trees, root.variation)?
        } else {
            if b.tree_shape == TreeShape::None {
                return None;
            }
            TreeKind {
                shape: b.tree_shape,
                height: b.tree_height,
                ..LEGACY_OAK
            }
        };
        let steep = [
            (root.x - 1, root.z),
            (root.x + 1, root.z),
            (root.x, root.z - 1),
            (root.x, root.z + 1),
        ]
        .into_iter()
        .any(|(x, z)| (height_at(x, z) - top).abs() >= 3);
        if steep || !self.tree_root_material(b, root.x, root.z, top) {
            return None;
        }
        let neighbors = [
            (root.x - 1, root.z),
            (root.x + 1, root.z),
            (root.x, root.z - 1),
            (root.x, root.z + 1),
        ]
        .map(|(x, z)| height_at(x, z));
        if self
            .caves
            .is_cave(root.x, top, root.z, top, neighbors)
            .is_some()
            || entrances.iter().any(|e| e.contains(root.x, top, root.z))
        {
            return None;
        }
        let tree = Tree::new(root, top, kind, v2);
        if entrances.is_empty() && tree.fits_world() {
            return Some(tree);
        }

        let legacy = Tree {
            height: Tree::normal_height(root, kind.height),
            large: false,
            legacy: true,
            ..tree
        };
        if !legacy.fits_world()
            || (!entrances.is_empty() && legacy.obstructs(entrances, Entrance::contains))
        {
            return None;
        }
        if !tree.fits_world()
            || (!entrances.is_empty() && tree.obstructs(entrances, Tree::obstructs_exit))
        {
            return Some(legacy);
        }
        Some(tree)
    }

    pub(crate) fn plant_trees(
        &self,
        chunk: &mut Chunk,
        cx: i32,
        cz: i32,
        entrances: &[Entrance],
        mut local_height: impl FnMut(i32, i32) -> i32,
        skip_root: impl Fn(i32, i32) -> bool,
    ) {
        let mut height_at = |x, z| local_height(x - cx * 16, z - cz * 16);
        let max_density = biomes::iter_for(self.biome_generator())
            .map(|(_, b)| b.tree_density)
            .fold(0.0, f64::max);
        // Four interior plots plus one halo plot on each side: exactly 6 x 6.
        for qz in cz * 4 - 1..=cz * 4 + 4 {
            for qx in cx * 4 - 1..=cx * 4 + 4 {
                let root = Candidate::new(self.seed, qx, qz);
                let (x, z) = (root.x - cx * 16, root.z - cz * 16);
                if root.r >= max_density
                    || !(-MAX_CROWN_RADIUS..16 + MAX_CROWN_RADIUS).contains(&x)
                    || !(-MAX_CROWN_RADIUS..16 + MAX_CROWN_RADIUS).contains(&z)
                    || skip_root(root.x, root.z)
                {
                    continue;
                }
                if let Some(tree) = self.tree(root, entrances, &mut height_at) {
                    tree.blocks_above_ground(&mut height_at, |x, y, z, state| {
                        let (x, z) = (x - cx * 16, z - cz * 16);
                        if (0..16).contains(&x) && (0..16).contains(&z) {
                            let old = chunk.get(x as usize, y, z as usize);
                            if old == blocks::AIR
                                || (state == tree.log
                                    && (blocks::is_oak_leaves(old)
                                        || matches!(
                                            blocks::properties(old),
                                            [("persistent", "false" | "true")]
                                        )))
                            {
                                chunk.set(x as usize, y, z as usize, state);
                            }
                        }
                    });
                }
            }
        }
    }

    #[cfg(test)]
    fn tree_blocks(&self, qx: i32, qz: i32) -> Vec<(i32, i32, i32, BlockState)> {
        let mut result = Vec::new();
        let root = Candidate::new(self.seed, qx, qz);
        let entrances = self.entrances_for_chunk(
            root.x.div_euclid(16),
            root.z.div_euclid(16),
            TREE_ENTRANCE_HALO,
        );
        let mut surface = self.surface_sampler();
        if let Some(tree) = self.tree(root, &entrances, &mut surface) {
            tree.blocks_above_ground(surface, |x, y, z, state| result.push((x, y, z, state)));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Generator;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn terrain2_mixed_biomes_grow_each_registered_tree_kind() {
        type BiomeSamples = (&'static str, &'static [(i32, i32)]);
        let samples: [(i64, [BiomeSamples; 5]); 3] = [
            (
                0,
                [
                    ("spruce_reach", &[(-41, -491), (-410, -482), (-41, -482)]),
                    ("birch_glade", &[(318, -500), (201, -482), (-428, -464)]),
                    ("verdant_tangle", &[(166, -500), (175, -500), (-464, -365)]),
                    ("broadleaf_wood", &[(337, -500), (184, -491), (193, -482)]),
                    ("dune_waste", &[(-482, -500), (31, -500), (247, -500)]),
                ],
            ),
            (
                2026,
                [
                    ("spruce_reach", &[(211, -500), (220, -491), (-230, -482)]),
                    ("birch_glade", &[(104, -492), (94, -482), (436, -455)]),
                    ("verdant_tangle", &[(-500, -500), (337, -500), (337, -491)]),
                    (
                        "broadleaf_wood",
                        &[(364, -500), (373, -500), (382, -500), (328, -464)],
                    ),
                    ("dune_waste", &[(-122, -500), (-50, -500), (-131, -491)]),
                ],
            ),
            (
                -71,
                [
                    ("spruce_reach", &[(-167, -500), (-158, -500), (166, -482)]),
                    ("birch_glade", &[(147, -483), (-383, -473), (265, -464)]),
                    ("verdant_tangle", &[(11, -498), (319, -446), (-194, -401)]),
                    (
                        "broadleaf_wood",
                        &[(-464, -500), (-401, -500), (-230, -500)],
                    ),
                    ("dune_waste", &[(94, -491), (94, -482), (94, -473)]),
                ],
            ),
        ];
        let all_logs: BTreeSet<_> = biomes::iter_for(3)
            .flat_map(|(_, biome)| biome.trees.iter().map(|kind| kind.log))
            .collect();
        for (seed, samples) in samples {
            let terrain = TerrainGenerator::for_generator(Generator::Terrain2, seed).unwrap();
            let mut surface = terrain.surface_sampler();
            for (name, positions) in samples {
                let mut seen = BTreeSet::new();
                let (id, biome) = biomes::iter_for(3).find(|(_, b)| b.name == name).unwrap();
                for &(cx, cz) in positions {
                    // Include all roots whose crowns can reach the chunk.
                    for dz in -MAX_CROWN_RADIUS..16 + MAX_CROWN_RADIUS {
                        for dx in -MAX_CROWN_RADIUS..16 + MAX_CROWN_RADIUS {
                            let (x, z) = (cx * 16 + dx, cz * 16 + dz);
                            assert_eq!(terrain.biome_for_height(x, z, surface(x, z)), id);
                        }
                    }
                    let chunk = terrain.generate(cx, cz);
                    for section in &chunk.sections {
                        for &log in &all_logs {
                            if section.states.count(|state| state == log) > 0 {
                                seen.insert(log);
                            }
                        }
                    }
                }
                assert_eq!(
                    seen,
                    biome.trees.iter().map(|kind| kind.log).collect(),
                    "seed={seed}, biome={name}",
                );
            }
        }
    }

    #[test]
    fn generated_tree_shapes_have_leaf_paths_to_logs_within_six_steps() {
        let mut trees = 0;
        for seed in [2026, 0, -71] {
            let terrain = TerrainGenerator::new(seed);
            for qz in -12..16 {
                for qx in -12..16 {
                    let emitted = terrain.tree_blocks(qx, qz);
                    if emitted.is_empty() {
                        continue;
                    }
                    trees += 1;
                    assert_leaf_paths(emitted, (seed, qx, qz));
                }
            }
        }
        assert!(trees > 100);
        for shape in [TreeShape::Round, TreeShape::Cone, TreeShape::Broad] {
            for variation in 0..128 {
                for height in 3..=12 {
                    let tree = sample_tree(shape, height, variation);
                    let mut emitted = Vec::new();
                    tree.blocks(|x, y, z, state| emitted.push((x, y, z, state)));
                    assert_leaf_paths(emitted, (shape, height, variation));
                }
            }
        }
    }

    fn assert_leaf_paths(
        emitted: impl IntoIterator<Item = (i32, i32, i32, BlockState)>,
        context: impl std::fmt::Debug,
    ) {
        // Match placement precedence where the logs and leaves overlap.
        let mut blocks = BTreeMap::new();
        let mut queue = VecDeque::new();
        for (x, y, z, state) in emitted {
            let pos = [x, y, z];
            if state == blocks::OAK_LOG {
                blocks.insert(pos, 0);
                queue.push_back((pos, 0));
            } else {
                blocks.entry(pos).or_insert(7);
            }
        }
        while let Some(([x, y, z], distance)) = queue.pop_front() {
            if distance == 6 {
                continue;
            }
            for pos in [
                [x - 1, y, z],
                [x + 1, y, z],
                [x, y - 1, z],
                [x, y + 1, z],
                [x, y, z - 1],
                [x, y, z + 1],
            ] {
                if let Some(steps @ 7) = blocks.get_mut(&pos) {
                    *steps = distance + 1;
                    queue.push_back((pos, *steps));
                }
            }
        }
        for (pos, steps) in blocks {
            assert!(steps <= 6, "{context:?}, leaf={pos:?}");
        }
    }

    #[test]
    fn slopes_cannot_leave_an_isolated_leaf() {
        let isolated = (2, 104, 16, blocks::OAK_LEAVES);
        let tree = (0..128)
            .map(|variation| sample_tree(TreeShape::Broad, 4, variation))
            .find(|tree| tree.broad_bend() == (0, 0))
            .unwrap();
        let mut unclipped_edge = false;
        tree.blocks(|x, y, z, state| unclipped_edge |= (x, y, z, state) == isolated);
        assert!(unclipped_edge);
        let mut emitted = Vec::new();
        tree.blocks_above_ground(
            |x, z| {
                if x <= tree.root.x || (x, z) == (2, 16) {
                    100
                } else {
                    105
                }
            },
            |x, y, z, state| emitted.push((x, y, z, state)),
        );
        assert!(!emitted.contains(&isolated));
        assert!(emitted
            .iter()
            .any(|&(_, _, _, state)| state == blocks::OAK_LEAVES));
        assert_leaf_paths(emitted, "crown clipped by a slope");
    }

    #[test]
    fn plots_match_chunk_blocks_across_borders_and_generation_orders() {
        const { assert!(MAX_CROWN_RADIUS <= 3 && MAX_CROWN_RADIUS < PLOT_SIZE) };
        let mut crossed = 0;
        let mut logs = 0;
        for seed in [2026, 0, -71] {
            let t = TerrainGenerator::new(seed);
            let mut expected = BTreeMap::new();
            for cz in -2..=2 {
                for cx in -2..=2 {
                    expected.insert((cx, cz), t.generate_geology(cx, cz));
                }
            }
            // Reference enumerates a full extra chunk of roots, independently of
            // the production halo, and resolves all block conflicts in reverse order.
            let mut all_blocks = Vec::new();
            for qz in -12..16 {
                for qx in -12..16 {
                    let root = Candidate::new(seed, qx, qz);
                    let blocks = t.tree_blocks(qx, qz);
                    if !blocks.is_empty() {
                        let top = t.surface_y(root.x, root.z);
                        let biome = &BIOMES[t.biome_at(root.x, root.z) as usize];
                        assert!(top > SEA_LEVEL);
                        assert!(
                            [blocks::GRASS_BLOCK, blocks::COARSE_DIRT, blocks::SNOW_BLOCK]
                                .contains(&biome.surface)
                        );
                        for (x, z) in [
                            (root.x - 1, root.z),
                            (root.x + 1, root.z),
                            (root.x, root.z - 1),
                            (root.x, root.z + 1),
                        ] {
                            assert!((t.surface_y(x, z) - top).abs() < 3);
                        }
                        let ground =
                            t.generate_geology(root.x.div_euclid(16), root.z.div_euclid(16));
                        assert_eq!(
                            ground.get(
                                root.x.rem_euclid(16) as usize,
                                top,
                                root.z.rem_euclid(16) as usize
                            ),
                            biome.surface
                        );
                    }
                    for &(x, y, z, state) in &blocks {
                        assert!((x - root.x).abs() <= MAX_CROWN_RADIUS);
                        assert!((z - root.z).abs() <= MAX_CROWN_RADIUS);
                        assert!((MIN_Y..MIN_Y + HEIGHT).contains(&y));
                        crossed += usize::from(
                            (x.div_euclid(16), z.div_euclid(16))
                                != (root.x.div_euclid(16), root.z.div_euclid(16)),
                        );
                        logs += usize::from(state == blocks::OAK_LOG);
                    }
                    all_blocks.extend(blocks);
                }
            }
            for &(x, y, z, state) in all_blocks.iter().rev() {
                if let Some(chunk) = expected.get_mut(&(x.div_euclid(16), z.div_euclid(16))) {
                    let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
                    let old = chunk.get(lx, y, lz);
                    if old == blocks::AIR || (state == blocks::OAK_LOG && old == blocks::OAK_LEAVES)
                    {
                        chunk.set(lx, y, lz, state);
                    }
                }
            }
            let mut forward = Vec::new();
            for (&(cx, cz), reference) in &expected {
                let actual = t.generate(cx, cz);
                for y in MIN_Y..MIN_Y + HEIGHT {
                    for z in 0..16 {
                        for x in 0..16 {
                            assert_eq!(
                                actual.get(x, y, z),
                                reference.get(x, y, z),
                                "seed={seed}, chunk={cx},{cz}, block={x},{y},{z}"
                            );
                        }
                    }
                }
                forward.push(((cx, cz), actual));
            }
            for ((cx, cz), first) in forward.into_iter().rev() {
                assert_eq!(first, t.generate(cx, cz));
            }
        }
        assert!(crossed > 100 && logs > 100);
    }

    #[test]
    fn trees_near_entrances_have_intact_ground_in_either_chunk_order() {
        let t = TerrainGenerator::new(2026);
        let mut chunks = Vec::new();
        let (mut roots, mut holes) = (0, 0);
        // Include wooded origin chunks as well as the rocky entrance hillside.
        let probes = (8..=12)
            .flat_map(|cz| (-15..=-11).map(move |cx| (cx, cz)))
            .chain((-2..=2).flat_map(|cz| (-2..=2).map(move |cx| (cx, cz))));
        for (cx, cz) in probes {
            let chunk = t.generate(cx, cz);
            for z in 0..16 {
                for x in 0..16 {
                    let top = t.surface_y(cx * 16 + x as i32, cz * 16 + z as i32);
                    if chunk.get(x, top, z) == blocks::AIR {
                        holes += 1;
                        assert_ne!(chunk.get(x, top + 1, z), blocks::OAK_LOG);
                    }
                    if chunk.get(x, top + 1, z) == blocks::OAK_LOG {
                        roots += 1;
                        assert!(blocks::info(chunk.get(x, top, z)).solid);
                    }
                }
            }
            chunks.push(((cx, cz), chunk));
        }
        assert!(roots > 0 && holes > 0, "roots={roots}, holes={holes}");
        for ((cx, cz), chunk) in chunks.into_iter().rev() {
            assert_eq!(chunk, t.generate(cx, cz));
        }
    }

    fn sample_tree(shape: TreeShape, height: u8, variation: u64) -> Tree {
        Tree::new(
            Candidate {
                x: -1,
                z: 16,
                r: 0.0,
                variation: mix_stafford13(variation),
            },
            100,
            TreeKind {
                shape,
                height: [height, height],
                ..LEGACY_OAK
            },
            false,
        )
    }

    #[test]
    fn all_shapes_vary_and_respect_height_and_radius() {
        let mut branch_counts = [false; 5];
        let mut low_branch_on_tall_tree = false;
        let mut cone_widths = [false; 4];
        let mut cone_retreat = false;
        let mut broad_directions = [false; 5];
        let mut round_depths = [false; 6];
        let mut round_corners_present = 0;
        let mut round_corners_possible = 0;
        for shape in [TreeShape::Round, TreeShape::Cone, TreeShape::Broad] {
            let mut counts = Vec::new();
            for variation in 0..128 {
                for height in 3..=12 {
                    let mut tree = sample_tree(shape, height, variation);
                    let crown = tree.top + tree.height;
                    if tree.large {
                        assert!(
                            (i32::from(height) + 3..=i32::from(height) + 5).contains(&tree.height)
                        );
                    } else {
                        assert_eq!(tree.height, i32::from(height));
                    }
                    let mut logs = Vec::new();
                    let mut leaves = Vec::new();
                    let mut radii = BTreeMap::<i32, i32>::new();
                    tree.blocks(|x, y, z, state| {
                        let (dx, dz) = (x - tree.root.x, z - tree.root.z);
                        let radius = dx.abs().max(dz.abs());
                        assert!(radius <= MAX_CROWN_RADIUS);
                        assert!((tree.top + 1..=crown + tree.tip).contains(&y));
                        if state == blocks::OAK_LOG {
                            assert!(y <= crown);
                            logs.push((dx, y, dz));
                        } else {
                            assert_eq!(state, blocks::OAK_LEAVES);
                            leaves.push((dx, y, dz));
                            let widest = radii.entry(y).or_default();
                            *widest = (*widest).max(radius);
                        }
                    });
                    assert_eq!(
                        radii.last_key_value().map(|(&y, _)| y),
                        Some(crown + tree.tip)
                    );
                    // Each emitted log is reachable from the root using only log faces.
                    let mut connected = vec![(0, tree.top + 1, 0)];
                    let mut index = 0;
                    while let Some(&(x, y, z)) = connected.get(index) {
                        for next in [
                            (x - 1, y, z),
                            (x + 1, y, z),
                            (x, y - 1, z),
                            (x, y + 1, z),
                            (x, y, z - 1),
                            (x, y, z + 1),
                        ] {
                            if logs.contains(&next) && !connected.contains(&next) {
                                connected.push(next);
                            }
                        }
                        index += 1;
                    }
                    assert_eq!(connected.len(), logs.len());

                    match shape {
                        TreeShape::Round if tree.large => {
                            let mut starts = Vec::new();
                            for (dx, dz) in CARDINAL {
                                let mut branch = logs.iter().filter(|&&(x, _, z)| {
                                    let run = x * dx + z * dz;
                                    (1..=2).contains(&run) && x * dz == z * dx
                                });
                                if let Some(&(_, base, _)) = branch.next() {
                                    let &(x, y, z) = branch
                                        .max_by_key(|&&(x, y, z)| (y, x * dx + z * dz))
                                        .unwrap();
                                    assert!(base > tree.top + tree.height / 2);
                                    assert!(y > base);
                                    assert!(leaves.contains(&(x, y + 1, z)));
                                    starts.push(base);
                                }
                            }
                            starts.sort_unstable();
                            assert!(starts.windows(2).all(|w| w[0] < w[1]));
                            assert!((2..=4).contains(&starts.len()));
                            low_branch_on_tall_tree |= tree.height >= 14 && starts[0] < crown - 4;
                            branch_counts[starts.len()] = true;
                            assert!(leaves.contains(&(0, crown + 1, 0)));
                        }
                        TreeShape::Round => {
                            assert_eq!(
                                logs,
                                (tree.top + 1..=crown)
                                    .map(|y| (0, y, 0))
                                    .collect::<Vec<_>>()
                            );
                            assert!((3..=5).contains(&radii.len()));
                            round_depths[radii.len()] = true;
                            assert!(
                                radii
                                    .iter()
                                    .all(|(&y, &radius)| y > tree.top + tree.height / 2
                                        && radius <= 2)
                            );
                            assert_eq!(radii[&(crown - 1)], 2);
                            assert_eq!(radii[&crown], 1);
                            assert_eq!(radii[&(crown + 1)], 1);
                            round_corners_present += leaves
                                .iter()
                                .filter(|&&(x, _, z)| x.abs() == 2 && z.abs() == 2)
                                .count();
                            round_corners_possible +=
                                4 * radii.values().filter(|&&radius| radius == 2).count();
                            assert_eq!(
                                leaves.iter().filter(|(_, y, _)| *y == crown + 1).count(),
                                5
                            );
                        }
                        TreeShape::Cone => {
                            assert_eq!(
                                logs,
                                (tree.top + 1..=crown)
                                    .map(|y| (0, y, 0))
                                    .collect::<Vec<_>>()
                            );
                            let width = *radii.values().max().unwrap();
                            assert!((2..=3).contains(&width));
                            cone_widths[width as usize] = true;
                            let layers: Vec<_> = radii.values().rev().copied().collect();
                            cone_retreat |= layers.windows(2).any(|w| w[1] < w[0]);
                            assert!(layers.windows(2).all(|w| (-2..=1).contains(&(w[1] - w[0]))));
                            let first_layer = *radii.first_key_value().unwrap().0;
                            assert!(first_layer >= tree.top + 2);
                            for (x, y, z) in &leaves {
                                if *y > crown {
                                    assert_eq!((*x, *z), (0, 0));
                                } else {
                                    let radius = radii[y];
                                    assert!(x.abs() != radius || z.abs() != radius);
                                }
                            }
                        }
                        TreeShape::Broad => {
                            let &(dx, _, dz) = logs.last().unwrap();
                            let direction = CARDINAL.iter().position(|&dir| dir == (dx, dz));
                            assert!(direction.is_some() || (dx, dz) == (0, 0));
                            broad_directions[direction.unwrap_or(4)] = true;
                            let bent = i32::from(direction.is_some());
                            assert_eq!(logs.len(), (tree.height + bent) as usize);
                            assert_eq!(
                                logs.iter().filter(|&&(x, _, z)| (x, z) != (0, 0)).count(),
                                (2 * bent) as usize
                            );
                            assert_eq!(
                                radii.keys().copied().collect::<Vec<_>>(),
                                [crown, crown + 1]
                            );
                            assert!(leaves.contains(&(dx, crown + 1, dz)));
                            for (x, y, z) in &leaves {
                                let radius = 3 - bent - (*y - crown);
                                let (x, z) = ((x - dx).abs(), (z - dz).abs());
                                assert!(x.max(z) <= radius && x.min(z) < radius);
                            }
                        }
                        TreeShape::None => unreachable!(),
                    }
                    counts.push(logs.len() + leaves.len());
                    tree.top = MIN_Y + HEIGHT - 1 - tree.height - tree.tip;
                    assert!(tree.fits_world());
                    tree.top += 1;
                    assert!(!tree.fits_world());
                }
            }
            assert!(counts.windows(2).any(|w| w[0] != w[1]));
        }
        assert!(branch_counts[2..=4].iter().all(|&seen| seen));
        assert!(
            low_branch_on_tall_tree,
            "tall trees should branch below crown - 4"
        );
        assert!(cone_widths[2..=3].iter().all(|&seen| seen) && cone_retreat);
        assert!(broad_directions.into_iter().all(|seen| seen));
        assert!(round_depths[3..=5].iter().all(|&seen| seen));
        assert!(
            round_corners_present * 2 > round_corners_possible,
            "expected most radius-two round corners to remain, found {round_corners_present}/{round_corners_possible}"
        );
    }

    #[test]
    fn taller_trees_have_more_crown_leaves_on_average() {
        for shape in [TreeShape::Round, TreeShape::Cone] {
            let totals = [4, 9].map(|height| {
                (0..128)
                    .map(|variation| sample_tree(shape, height, variation))
                    .filter(|tree| !tree.large)
                    .map(|tree| {
                        let mut placed = BTreeMap::new();
                        tree.blocks(|x, y, z, state| {
                            if state == blocks::OAK_LOG {
                                placed.insert((x, y, z), state);
                            } else {
                                placed.entry((x, y, z)).or_insert(state);
                            }
                        });
                        placed
                            .values()
                            .filter(|&&state| state == blocks::OAK_LEAVES)
                            .count()
                    })
                    .sum::<usize>()
            });
            assert!(totals[1] > totals[0], "{shape:?}: {totals:?}");
        }
    }

    #[test]
    fn real_plots_have_branched_large_trees_and_repeat_exactly() {
        let terrain = TerrainGenerator::new(2026);
        let (mut large, mut branched) = (0, 0);
        for qz in -12..16 {
            for qx in -12..16 {
                let root = Candidate::new(2026, qx, qz);
                let emitted = terrain.tree_blocks(qx, qz);
                assert_eq!(emitted, terrain.tree_blocks(qx, qz));
                let biome = &BIOMES[terrain.biome_at(root.x, root.z) as usize];
                if biome.tree_shape != TreeShape::Round {
                    continue;
                }
                let mut trunk = 0;
                let mut branches = [false; 4];
                for (x, _, z, state) in emitted {
                    if state == blocks::OAK_LOG {
                        let offset = (x - root.x, z - root.z);
                        trunk += u8::from(offset == (0, 0));
                        if let Some(i) = CARDINAL.iter().position(|&dir| dir == offset) {
                            branches[i] = true;
                        }
                    }
                }
                let branch_count = branches.into_iter().filter(|&seen| seen).count();
                if trunk > biome.tree_height[1] {
                    large += 1;
                    branched += usize::from(branch_count >= 2);
                } else {
                    assert_eq!(branch_count, 0);
                }
            }
        }
        assert!(
            large > 0 && branched > 0,
            "large={large}, branched={branched}"
        );
    }

    #[test]
    fn biome_tree_rates_follow_registry_densities() {
        // Widely distributed real plots include all climates, water, slopes and
        // surface recipes. Normalize by plots per biome, not biome land area.
        let mut samples = [0usize; 13];
        let mut trees = [0usize; 13];
        for seed in [2026, 1, 777] {
            let t = TerrainGenerator::new(seed);
            for qz in (-2048..2048).step_by(16) {
                for qx in (-2048..2048).step_by(16) {
                    let root = Candidate::new(seed, qx, qz);
                    let id = t.biome_at(root.x, root.z) as usize;
                    samples[id] += 1;
                    trees[id] += usize::from(!t.tree_blocks(qx, qz).is_empty());
                }
            }
        }
        let rates: Vec<_> = trees
            .iter()
            .zip(samples)
            .map(|(&n, total)| n as f64 / total as f64)
            .collect();
        eprintln!("tree rates: {rates:?}; counts: {trees:?}");
        assert!(
            rates[2] > rates[5] && rates[5] > rates[0] && rates[0] > rates[3] && rates[3] > 0.0
        );
        for id in [1, 6, 7, 8, 9, 10, 11, 12] {
            assert!(samples[id] > 0);
            assert_eq!(trees[id], 0);
        }
    }
}
