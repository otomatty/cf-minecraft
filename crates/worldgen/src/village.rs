//! Terrain2 villages. A shared layout assigns roadside lots before chunk clipping.
mod buildings;
mod layout;
mod loot;
mod style;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use jmath::mix_stafford13;
use world::{
    biomes::{TerrainKind, BIOMES},
    blocks::*,
    BlockState, Chunk, HEIGHT, MIN_Y,
};

use crate::{
    entrances::ENTRANCE_QUERY_MARGIN, terrain::CELL_XZ, trees::MAX_CROWN_RADIUS, Generator,
    TerrainGenerator, SEA_LEVEL,
};
use buildings::Building;
use layout::Layout;
use style::Style;

pub use loot::chest_loot;

const VILLAGE_SALT: u64 = 0x47ca_91ed_6bf2_3805;
const REGION: i32 = 512;
const MARGIN: i32 = 96;
const VILLAGE_CHANCE: f64 = 0.98;
const EXTENTS: [i32; 3] = [40, 56, 72];
// Reserve room for the largest village, entrance queries and the final lattice corner.
const CENTER_MARGIN: i32 = EXTENTS[2] + ENTRANCE_QUERY_MARGIN + CELL_XZ;
const CENTER_HEIGHT: std::ops::RangeInclusive<i32> = 59..=120;
const SURVEY_MAX_RELIEF: i32 = 12;
const CENTER_SEARCH: i32 = 4096;
const ROAD_CLEARANCE: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    North,
    South,
    West,
    East,
}

impl Direction {
    const ALL: [Self; 4] = [Self::North, Self::South, Self::West, Self::East];

    fn opposite(self) -> Self {
        Self::ALL[self as usize ^ 1]
    }

    fn right(self) -> Self {
        [Self::East, Self::West, Self::North, Self::South][self as usize]
    }

    fn offset(self, [x, z]: [i32; 2], distance: i32) -> [i32; 2] {
        let [dx, _, dz] = bed_delta(self as usize);
        [x + dx * distance, z + dz * distance]
    }

    fn stair(self, base: BlockState) -> BlockState {
        base + self as BlockState * 2
    }
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    min: [i32; 2],
    max: [i32; 2],
}

impl Bounds {
    fn new(a: [i32; 2], b: [i32; 2]) -> Self {
        Self {
            min: std::array::from_fn(|i| a[i].min(b[i])),
            max: std::array::from_fn(|i| a[i].max(b[i])),
        }
    }

    fn square(center: [i32; 2], radius: i32) -> Self {
        Self {
            min: center,
            max: center,
        }
        .expanded(radius)
    }

    fn chunk(cx: i32, cz: i32) -> Self {
        Self {
            min: [cx * 16, cz * 16],
            max: [cx * 16 + 15, cz * 16 + 15],
        }
    }

    fn contains(self, [x, z]: [i32; 2]) -> bool {
        (self.min[0]..=self.max[0]).contains(&x) && (self.min[1]..=self.max[1]).contains(&z)
    }

    fn entrance_query(self) -> [i32; 4] {
        [self.min[0], self.max[0], self.min[1], self.max[1]]
    }

    fn intersects(self, other: Self) -> bool {
        (0..2).all(|i| self.min[i] <= other.max[i] && other.min[i] <= self.max[i])
    }

    fn expanded(self, halo: i32) -> Self {
        Self {
            min: self.min.map(|n| n.saturating_sub(halo)),
            max: self.max.map(|n| n.saturating_add(halo)),
        }
    }

    fn relative_to(self, [x, z]: [i32; 2]) -> Self {
        Self {
            min: [self.min[0] - x, self.min[1] - z],
            max: [self.max[0] - x, self.max[1] - z],
        }
    }

    fn columns(self) -> impl Iterator<Item = [i32; 2]> {
        (self.min[1]..=self.max[1])
            .flat_map(move |z| (self.min[0]..=self.max[0]).map(move |x| [x, z]))
    }

    fn survey(self) -> [[i32; 2]; 5] {
        let [x0, z0] = self.min;
        let [x1, z1] = self.max;
        [
            [x0 + (x1 - x0) / 2, z0 + (z1 - z0) / 2],
            [x0, z0],
            [x0, z1],
            [x1, z0],
            [x1, z1],
        ]
    }
}

fn coordinate_hash(seed: i64, x: i32, z: i32) -> u64 {
    let h = mix_stafford13(seed as u64 ^ VILLAGE_SALT);
    let h = mix_stafford13(h ^ (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    mix_stafford13(h ^ (z as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f))
}

fn roll(key: u64, purpose: u64) -> u64 {
    mix_stafford13(key.wrapping_add(purpose.wrapping_mul(0x9e37_79b9_7f4a_7c15)))
}

#[derive(Default)]
pub(crate) struct LayoutCache(Mutex<VecDeque<([i32; 2], Arc<Layout>)>>);

impl LayoutCache {
    fn get_or_build(&self, center: [i32; 2], build: impl FnOnce() -> Layout) -> Arc<Layout> {
        {
            let mut entries = self.0.lock().unwrap();
            if let Some(index) = entries.iter().position(|(pos, _)| *pos == center) {
                let entry = entries.remove(index).unwrap();
                let layout = Arc::clone(&entry.1);
                entries.push_back(entry);
                return layout;
            }
        }
        let layout = Arc::new(build());
        let mut entries = self.0.lock().unwrap();
        if !entries.iter().any(|(pos, _)| *pos == center) {
            if entries.len() == 16 {
                entries.pop_front();
            }
            entries.push_back((center, Arc::clone(&layout)));
        }
        layout
    }
}

pub(crate) struct Village {
    pub(crate) center: [i32; 3],
    size: usize,
    key: u64,
}

impl Village {
    fn position(&self) -> [i32; 2] {
        [self.center[0], self.center[2]]
    }

    fn extent(&self) -> i32 {
        EXTENTS[self.size]
    }

    pub(crate) fn clears_tree_root(&self, x: i32, z: i32) -> bool {
        Bounds::square(self.position(), self.extent() + MAX_CROWN_RADIUS).contains([x, z])
    }

    pub(crate) fn overlaps_decoration(&self, x: i32, z: i32, radius: i32) -> bool {
        Bounds::square(self.position(), self.extent()).intersects(Bounds::square([x, z], radius))
    }

    fn style(&self, terrain: &TerrainGenerator) -> Style {
        let [x, y, z] = self.center;
        let biome = BIOMES[terrain.biome_for_height(x, z, y) as usize].name;
        Style::for_biome(biome, roll(self.key, 2) & 1 != 0)
    }

    fn layout(
        &self,
        terrain: &TerrainGenerator,
        surface: &mut impl FnMut(i32, i32) -> i32,
    ) -> Arc<Layout> {
        terrain
            .village_layouts
            .get_or_build(self.position(), || self.build_layout(terrain, surface))
    }

    fn build_layout(
        &self,
        terrain: &TerrainGenerator,
        surface: &mut impl FnMut(i32, i32) -> i32,
    ) -> Layout {
        let [x, y, z] = self.center;
        let weights = world::village_professions::weights(terrain.biome_for_height(x, z, y));
        let near_water = Direction::ALL.into_iter().any(|direction| {
            let [x, z] = direction.offset([x, z], self.extent());
            surface(x, z) <= SEA_LEVEL
        });
        Layout::new(self.size, self.key, [x, z], near_water, weights, |lot| {
            self.floor(lot, surface).is_some()
        })
    }

    fn floor(&self, lot: &Building, surface: &mut impl FnMut(i32, i32) -> i32) -> Option<i32> {
        let [x, y, z] = self.center;
        lot.floor(y, &mut |[dx, dz]| surface(x + dx, z + dz))
    }

    fn blocks(
        &self,
        terrain: &TerrainGenerator,
        bounds: Bounds,
        surface: &mut impl FnMut(i32, i32) -> i32,
        mut sink: impl FnMut(i32, i32, i32, BlockState),
    ) {
        let [x, h0, z] = self.center;
        let clip = bounds.relative_to([x, z]);
        let style = self.style(terrain);
        let layout = self.layout(terrain, surface);
        let mut surface = |[dx, dz]: [i32; 2]| surface(x + dx, z + dz);
        let range = Bounds::square([0, 0], self.extent());
        let mut emit = |[dx, dz]: [i32; 2], y, state| {
            debug_assert!(range.contains([dx, dz]));
            debug_assert!((MIN_Y..MIN_Y + HEIGHT).contains(&y));
            if clip.contains([dx, dz]) {
                sink(x + dx, y, z + dz, state);
            }
        };
        for p @ [dx, dz] in layout.plaza.columns().filter(|&p| clip.contains(p)) {
            let top = surface(p);
            style.support(p, top, h0, &mut emit);
            emit(p, h0, style.plaza());
            for y in h0 + 1..=top.max(h0) + ROAD_CLEARANCE {
                emit(p, y, AIR);
            }
            if layout.well {
                let distance = dx.abs().max(dz.abs());
                if distance == 2 {
                    emit(p, h0 + 1, style.foundation);
                    if dx.abs() == dz.abs() {
                        for y in h0 + 2..=h0 + 4 {
                            emit(p, y, style.pillar);
                        }
                    }
                } else if distance < 2 {
                    emit(p, h0 + 1, WATER);
                }
                if distance <= 2 {
                    emit(p, h0 + 5, style.slab);
                }
                if p == [0, 0] {
                    emit(p, h0 + 4, LANTERN + 1);
                }
            } else {
                let distance = dx.abs().max(dz.abs());
                match distance {
                    0 => {
                        emit(p, h0 + 1, style.foundation);
                        emit(p, h0 + 2, style.foundation);
                        emit(p, h0 + 3, LAMP_BLOCK);
                    }
                    1 => emit(p, h0 + 1, WATER),
                    2 => emit(p, h0 + 1, style.foundation),
                    _ => {}
                }
            }
        }
        for p in layout.roads.iter().copied().filter(|&p| clip.contains(p)) {
            let top = surface(p);
            if top > SEA_LEVEL {
                emit(p, top, style.road);
                for dy in 1..=ROAD_CLEARANCE {
                    emit(p, top + dy, AIR);
                }
            }
        }
        for p in layout.lamps.iter().copied().filter(|&p| clip.contains(p)) {
            let top = if layout.plaza.contains(p) {
                h0
            } else {
                surface(p)
            };
            if top > SEA_LEVEL {
                emit(p, top + 1, OAK_FENCE);
                emit(p, top + 2, OAK_FENCE);
                emit(p, top + 3, LANTERN);
            }
        }
        for lot in &layout.lots {
            if !lot.footprint().intersects(clip) && !lot.steps().any(|p| clip.contains(p)) {
                continue;
            }
            if let Some(floor) = lot.floor(h0, &mut surface) {
                lot.build(floor, style, clip, &mut surface, &mut emit);
            }
        }
    }
}

/// With no chunk filter, bounds describes the exact rectangle of possible centers.
fn find_villages(
    terrain: &TerrainGenerator,
    bounds: Bounds,
    chunk: Option<Bounds>,
    surface: &mut impl FnMut(i32, i32) -> i32,
) -> Vec<Village> {
    let bounds = Bounds {
        min: bounds.min.map(|n| n.max(i32::MIN + CENTER_MARGIN)),
        max: bounds.max.map(|n| n.min(i32::MAX - CENTER_MARGIN)),
    };
    let [x0, z0] = bounds.min;
    let [x1, z1] = bounds.max;
    let mut villages = Vec::new();
    if x0 > x1 || z0 > z1 {
        return villages;
    }
    for rz in z0.div_euclid(REGION)..=z1.div_euclid(REGION) {
        for rx in x0.div_euclid(REGION)..=x1.div_euclid(REGION) {
            let key = coordinate_hash(terrain.seed, rx, rz);
            let chance = (roll(key, 0) >> 11) as f64 / (1u64 << 53) as f64;
            if chance >= VILLAGE_CHANCE {
                continue;
            }
            let offset = roll(key, 1);
            let span = (REGION - 2 * MARGIN) as u64;
            let x = rx * REGION + MARGIN + (offset % span) as i32;
            let z = rz * REGION + MARGIN + ((offset >> 32) % span) as i32;
            if !bounds.contains([x, z]) {
                continue;
            }
            let size = match roll(key, 3) % 10 {
                0..=2 => 0,
                3..=6 => 1,
                _ => 2,
            };
            if chunk.is_some_and(|b| {
                !b.expanded(EXTENTS[size] + 2 * MAX_CROWN_RADIUS)
                    .contains([x, z])
            }) {
                continue;
            }
            let height = surface(x, z);
            if CENTER_HEIGHT.contains(&height)
                && terrain.biome_for_height(x, z, height) != world::biomes::MUSHROOM_ISLE
                && suitable_surface(x, height, z, EXTENTS[size], surface)
                && !terrain.entrance_overlaps(
                    Bounds::square([x, z], EXTENTS[size]).entrance_query(),
                    &mut *surface,
                )
            {
                villages.push(Village {
                    center: [x, height, z],
                    size,
                    key,
                });
            }
        }
    }
    villages
}

fn survey_points(extent: i32) -> impl Iterator<Item = [i32; 2]> {
    // The inner grid measures relief in the developed area. Four farther
    // probes scale the dry-land check with the size of the village.
    let radius = extent / 2 + 12;
    let near = radius / 2;
    Bounds::new([-1, -1], [1, 1])
        .columns()
        .filter(|&p| p != [0, 0])
        .map(move |[x, z]| [x * near, z * near])
        .chain(Direction::ALL.map(|d| d.offset([0, 0], radius)))
}

fn suitable_surface(
    x: i32,
    height: i32,
    z: i32,
    extent: i32,
    surface: &mut impl FnMut(i32, i32) -> i32,
) -> bool {
    let mut low = height;
    let mut high = height;
    for [dx, dz] in survey_points(extent) {
        let y = surface(x + dx, z + dz);
        low = low.min(y);
        high = high.max(y);
        if !dry_land(y) || high - low > SURVEY_MAX_RELIEF {
            return false;
        }
    }
    true
}

fn dry_land(height: i32) -> bool {
    // These two Terrain2 kinds begin above sea level and the beaches.
    matches!(
        TerrainGenerator::v2_dry_kind(height),
        Some(TerrainKind::Land | TerrainKind::Highland)
    )
}

pub(crate) fn plan(
    terrain: &TerrainGenerator,
    cx: i32,
    cz: i32,
    surface: &mut impl FnMut(i32, i32) -> i32,
) -> Vec<Village> {
    let chunk = Bounds::chunk(cx, cz);
    find_villages(
        terrain,
        chunk.expanded(EXTENTS[2] + 2 * MAX_CROWN_RADIUS),
        Some(chunk),
        surface,
    )
    .into_iter()
    .filter(|village| village.layout(terrain, surface).viable)
    .collect()
}

pub(crate) fn place(
    terrain: &TerrainGenerator,
    villages: &[Village],
    chunk: &mut Chunk,
    cx: i32,
    cz: i32,
    surface: &mut impl FnMut(i32, i32) -> i32,
) {
    let bounds = Bounds::chunk(cx, cz);
    let [x0, z0] = bounds.min;
    for village in villages {
        if bounds
            .expanded(village.extent())
            .contains(village.position())
        {
            village.blocks(terrain, bounds, surface, |x, y, z, state| {
                chunk.set((x - x0) as usize, y, (z - z0) as usize, state);
            });
        }
    }
}

/// Village centers inside the inclusive rectangle, in region z/x order.
/// A margin at the i32 limits is reserved for terrain and entrance queries.
pub fn village_centers(seed: i64, x0: i32, z0: i32, x1: i32, z1: i32) -> Vec<[i32; 3]> {
    let terrain = TerrainGenerator::for_generator(Generator::Terrain2VillagesV2, seed).unwrap();
    let mut surface = terrain.surface_sampler();
    find_villages(
        &terrain,
        Bounds {
            min: [x0, z0],
            max: [x1, z1],
        },
        None,
        &mut surface,
    )
    .into_iter()
    .filter(|village| village.layout(&terrain, &mut surface).viable)
    .map(|v| v.center)
    .collect()
}

/// A new occupant of a generated residence. Coordinates identify the air block
/// at its feet, its bed's head block, and the village center.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VillagerSpawn {
    pub position: [i32; 3],
    pub bed: [i32; 3],
    pub plaza: [i32; 3],
}

/// Each residence is assigned to the chunk containing its lower door block.
pub fn village_villagers(seed: i64, cx: i32, cz: i32) -> Vec<VillagerSpawn> {
    let terrain = TerrainGenerator::for_generator(Generator::Terrain2VillagesV2, seed).unwrap();
    terrain.village_villagers(cx, cz)
}

impl TerrainGenerator {
    /// Initial occupants owned by a newly generated Terrain2+Villages2 chunk.
    pub fn village_villagers(&self, cx: i32, cz: i32) -> Vec<VillagerSpawn> {
        if self.generator() != Generator::Terrain2VillagesV2 {
            return Vec::new();
        }
        let mut surface = self.surface_sampler();
        let bounds = Bounds::chunk(cx, cz);
        let mut villagers = Vec::new();
        for village in plan(self, cx, cz, &mut surface) {
            let [x, _, z] = village.center;
            let clip = bounds.relative_to([x, z]);
            if !clip.expanded(village.extent()).contains([0, 0]) {
                continue;
            }
            for lot in &village.layout(self, &mut surface).lots {
                if lot.beds().next().is_none()
                    || !lot.door_column().is_some_and(|p| clip.contains(p))
                {
                    continue;
                }
                if let Some(floor) = village.floor(lot, &mut surface) {
                    villagers.extend(lot.beds().map(|bed| {
                        let [u, y, v] = bed.head;
                        let [bx, bz] = lot.column([u, v]);
                        let [px, pz] = lot.column(bed.spawn);
                        VillagerSpawn {
                            position: [x + px, floor + y, z + pz],
                            bed: [x + bx, floor + y, z + bz],
                            plaza: village.center,
                        }
                    }));
                }
            }
        }
        villagers
    }
}

pub(crate) fn nearest_village(terrain: &TerrainGenerator) -> Option<[i32; 3]> {
    let mut surface = terrain.surface_sampler();
    let mut villages = find_villages(
        terrain,
        Bounds::square([0, 0], CENTER_SEARCH),
        None,
        &mut surface,
    );
    villages.sort_unstable_by_key(|village| {
        let [x, _, z] = village.center;
        (x * x + z * z, z, x)
    });
    villages
        .into_iter()
        .find(|village| village.layout(terrain, &mut surface).viable)
        .map(|village| village.center)
}

#[cfg(test)]
mod tests;
