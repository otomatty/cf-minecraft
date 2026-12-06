//! Seeded village layouts. Terrain is sampled in world coordinates before chunks clip the output.
use jmath::mix_stafford13;
use world::{
    biomes::{TerrainKind, BIOMES},
    blocks::{self, *},
    BlockState, Chunk, Fnv64, HEIGHT, MIN_Y,
};

use crate::{TerrainGenerator, SEA_LEVEL};

const VILLAGE_SALT: u64 = 0x47ca_91ed_6bf2_3805;
const VILLAGE_REGION: i32 = 384;
const REGION_MARGIN: i32 = 64;
const VILLAGE_CHANCE: f64 = 0.65;
const VILLAGE_EXTENT: i32 = 36;
const TREE_CLEAR: i32 = 40;
pub(crate) const CHUNK_HALO: i32 = 8;
const CENTER_HEIGHT: std::ops::RangeInclusive<i32> = SEA_LEVEL + 3..=110;
const SURVEY_RADIUS: i32 = 32;
const SURVEY_STEP: usize = 16;
const SURVEY_MIN_HEIGHT: i32 = SEA_LEVEL + 2;
const SURVEY_MAX_RELIEF: i32 = 12;
const PLAZA_HALF: i32 = 4;
const BASIN_HALF: i32 = 2;
const ROAD_HALF: i32 = 1;
const ROAD_MIN: u8 = 18;
const ROAD_MAX: u8 = 30;
const ROAD_CLEARANCE: i32 = 3;
const LAMP_SPACING: usize = 10;
const POST_HEIGHT: i32 = 2;
const LOT_GAP: i32 = 2;
const LOT_SPACING: usize = 11;
const SMALL_HOUSE_HALF_SIZE: [i32; 2] = [3, 3];
const LONG_HOUSE_HALF_SIZE: [i32; 2] = [4, 3];
const FARM_HALF_SIZE: [i32; 2] = [4, 4];
const SHED_HALF_SIZE: [i32; 2] = [2, 2];
const LOT_MAX_HALF: i32 = 4;
// Leave room for lots beside perpendicular roads, even with two farms.
const FIRST_LOT: i32 = ROAD_HALF + LOT_GAP + 3 * LOT_MAX_HALF + 2;
const LOT_HEIGHT_DELTA: i32 = 8;
const LOT_CORNER_DELTA: i32 = 4;
const LOT_CLEARANCE: i32 = 12;
const DOOR_HEIGHT: i32 = 2;
const HOUSE_WALL_HEIGHT: i32 = 3;
const SHED_WALL_HEIGHT: i32 = 3;
const SMALL_HOUSE_CHANCE: u64 = 35;
const LONG_HOUSE_CHANCE: u64 = 20;
const FARM_CHANCE: u64 = 25;
const SHED_CHANCE: u64 = 10;
const EMPTY_LOT_CHANCE: u64 = 10;
const CENTER_SEARCH: i32 = 2048;

// The registry uses this order for stair, bed and wall torch states.
#[derive(Clone, Copy)]
enum Direction {
    North,
    South,
    West,
    East,
}

impl Direction {
    const ALL: [Self; 4] = [Self::North, Self::South, Self::West, Self::East];

    fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }

    fn right(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::South => Self::West,
            Self::West => Self::North,
            Self::East => Self::South,
        }
    }

    fn offset(self, [x, z]: [i32; 2], distance: i32) -> [i32; 2] {
        let [dx, _, dz] = blocks::bed_delta(self as usize);
        [x + dx * distance, z + dz * distance]
    }

    fn stair(self, base: BlockState) -> BlockState {
        // Each facing in the registry has bottom and top states, in that order.
        base + self as BlockState * 2
    }

    fn wall_torch(self) -> BlockState {
        blocks::torch_for_face(self as usize + 2).unwrap()
    }
}

#[derive(Clone, Copy)]
enum Roof {
    Gable(BlockState),
    Flat,
}

#[derive(Clone, Copy)]
pub(crate) struct Style {
    log: BlockState,
    wall: BlockState,
    foundation: BlockState,
    roof: Roof,
    plaza: BlockState,
    road: BlockState,
    wool: BlockState,
}

impl Style {
    fn for_biome(name: &str, alternate: bool) -> Self {
        let (log, wall, foundation, roof, plaza, road, wool) = match name {
            "rain_grove" => {
                let (log, wall) = if alternate {
                    (DARK_OAK_LOG, DARK_OAK_PLANKS)
                } else {
                    (JUNGLE_LOG, JUNGLE_PLANKS)
                };
                (
                    log,
                    wall,
                    MOSSY_COBBLESTONE,
                    Roof::Gable(OAK_STAIRS),
                    MOSSY_STONE_BRICKS,
                    GRAVEL,
                    GREEN_WOOL,
                )
            }
            "sun_steppe" => (
                ACACIA_LOG,
                ACACIA_PLANKS,
                COBBLESTONE,
                Roof::Gable(COBBLESTONE_STAIRS),
                STONE_BRICKS,
                GRAVEL,
                ORANGE_WOOL,
            ),
            "dry_sands" => (
                TERRACOTTA,
                SANDSTONE,
                SANDSTONE,
                Roof::Flat,
                SMOOTH_STONE,
                SMOOTH_STONE,
                YELLOW_WOOL,
            ),
            "quiet_snow" => (
                SPRUCE_LOG,
                SPRUCE_PLANKS,
                STONE_BRICKS,
                Roof::Gable(COBBLESTONE_STAIRS),
                STONE_BRICKS,
                GRAVEL,
                RED_WOOL,
            ),
            "reed_mire" => (
                MANGROVE_LOG,
                MANGROVE_PLANKS,
                COBBLESTONE,
                Roof::Gable(OAK_STAIRS),
                STONE_BRICKS,
                GRAVEL,
                BROWN_WOOL,
            ),
            _ => {
                let (log, wall) = if alternate {
                    (BIRCH_LOG, BIRCH_PLANKS)
                } else {
                    (OAK_LOG, OAK_PLANKS)
                };
                (
                    log,
                    wall,
                    COBBLESTONE,
                    Roof::Gable(OAK_STAIRS),
                    STONE_BRICKS,
                    GRAVEL,
                    WHITE_WOOL,
                )
            }
        };
        Self {
            log,
            wall,
            foundation,
            roof,
            plaza,
            road,
            wool,
        }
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

const CHANCE_ROLL: u64 = 0;
const CENTER_ROLL: u64 = 1;
const STYLE_ROLL: u64 = 2;
const REQUIRED_ROAD_ROLL: u64 = 3;
const ROAD_ROLL: u64 = 4;
const LOT_ROLL: u64 = ROAD_ROLL + 4;
const CROP_ROLL: u64 = 0;
const CROP_AGE_ROLL: u64 = 1;

#[derive(Clone, Copy)]
enum Crop {
    Wheat,
    Carrots,
    Potatoes,
    Beetroots,
}

impl Crop {
    fn new(hash: u64) -> Self {
        [Self::Wheat, Self::Carrots, Self::Potatoes, Self::Beetroots][(hash % 4) as usize]
    }

    fn state(self, hash: u64) -> BlockState {
        let (base, ages) = match self {
            Self::Wheat => (WHEAT, 8),
            Self::Carrots => (CARROTS, 4),
            Self::Potatoes => (POTATOES, 4),
            Self::Beetroots => (BEETROOTS, 4),
        };
        base + (hash % ages) as BlockState
    }
}

#[derive(Clone, Copy)]
enum LotKind {
    SmallHouse,
    LongHouse,
    Farm(Crop),
    Shed,
}

impl LotKind {
    fn choose(key: u64) -> Option<Self> {
        let total =
            SMALL_HOUSE_CHANCE + LONG_HOUSE_CHANCE + FARM_CHANCE + SHED_CHANCE + EMPTY_LOT_CHANCE;
        let ticket = key % total;
        if ticket < SMALL_HOUSE_CHANCE {
            Some(Self::SmallHouse)
        } else if ticket < SMALL_HOUSE_CHANCE + LONG_HOUSE_CHANCE {
            Some(Self::LongHouse)
        } else if ticket < SMALL_HOUSE_CHANCE + LONG_HOUSE_CHANCE + FARM_CHANCE {
            Some(Self::Farm(Crop::new(roll(key, CROP_ROLL))))
        } else if ticket < total - EMPTY_LOT_CHANCE {
            Some(Self::Shed)
        } else {
            None
        }
    }

    fn half_size(self) -> [i32; 2] {
        match self {
            Self::SmallHouse => SMALL_HOUSE_HALF_SIZE,
            Self::LongHouse => LONG_HOUSE_HALF_SIZE,
            Self::Farm(_) => FARM_HALF_SIZE,
            Self::Shed => SHED_HALF_SIZE,
        }
    }
}

struct Lot {
    kind: LotKind,
    center: [i32; 2],
    facing: Direction,
    floor: i32,
    key: u64,
}

impl Lot {
    // u runs across the facade, v points out the entrance toward the road.
    fn column(&self, u: i32, v: i32) -> [i32; 2] {
        self.facing
            .right()
            .offset(self.facing.offset(self.center, v), u)
    }

    fn blocks(
        &self,
        style: Style,
        surface: &mut impl FnMut(i32, i32) -> i32,
        emit: &mut impl FnMut(i32, i32, i32, BlockState),
    ) {
        let [width, depth] = self.kind.half_size();
        let floor = self.floor;
        let emit = &mut |u, dy, v, state| {
            let [x, z] = self.column(u, v);
            emit(x, floor + dy, z, state);
        };
        for v in -depth..=depth {
            for u in -width..=width {
                let [x, z] = self.column(u, v);
                let top = surface(x, z);
                for y in top + 1..floor {
                    emit(u, y - floor, v, style.foundation);
                }
                let state = match self.kind {
                    LotKind::Farm(_) if u.abs() == width || v.abs() == depth => style.log,
                    LotKind::Farm(_) if u == 0 => WATER,
                    LotKind::Farm(_) => MOIST_FARMLAND,
                    LotKind::LongHouse if u == 0 && v.abs() < depth => style.wool,
                    LotKind::Shed => style.foundation,
                    _ => style.wall,
                };
                emit(u, 0, v, state);
                for dy in 1..=LOT_CLEARANCE {
                    emit(u, dy, v, AIR);
                }
            }
        }
        match self.kind {
            LotKind::SmallHouse | LotKind::LongHouse => self.house(style, emit),
            LotKind::Farm(crop) => {
                for u in (-width + 1..width).filter(|&u| u != 0) {
                    let crop = crop.state(roll(self.key, CROP_AGE_ROLL + (u + width - 1) as u64));
                    for v in -depth + 1..depth {
                        emit(u, 1, v, crop);
                    }
                }
                for v in [-depth, depth] {
                    for u in [-width, width] {
                        lamp_post(u, 0, v, emit);
                    }
                }
            }
            LotKind::Shed => {
                for v in -depth..=depth {
                    for u in -width..=width {
                        for y in 1..=SHED_WALL_HEIGHT {
                            if (u.abs() == width || v.abs() == depth)
                                && !(u == 0 && v == depth && y <= DOOR_HEIGHT)
                            {
                                emit(u, y, v, style.foundation);
                            }
                        }
                        emit(u, SHED_WALL_HEIGHT + 1, v, COBBLESTONE_SLAB);
                    }
                }
                emit(-1, 1, -1, CHEST);
                emit(1, 1, -1, CHEST);
                emit(0, 1, -1, TORCH);
            }
        }
    }

    fn house(&self, style: Style, emit: &mut impl FnMut(i32, i32, i32, BlockState)) {
        let [width, depth] = self.kind.half_size();
        let right = self.facing.right();
        let back = self.facing.opposite();
        for u in -width..=width {
            for v in -depth..=depth {
                let side = u.abs() == width;
                let end = v.abs() == depth;
                if side || end {
                    for y in 1..=HOUSE_WALL_HEIGHT {
                        let state = if side && end {
                            style.log
                        } else if u == 0 && v == depth && y <= DOOR_HEIGHT {
                            AIR
                        } else if side && v == 0 && y == 2 {
                            GLASS
                        } else {
                            style.wall
                        };
                        emit(u, y, v, state);
                    }
                }
                let eave = HOUSE_WALL_HEIGHT + 1;
                match style.roof {
                    Roof::Gable(base) => {
                        let rise = width - u.abs();
                        if end {
                            for y in eave..eave + rise {
                                emit(u, y, v, style.wall);
                            }
                        }
                        // The upper half of a bottom stair rises toward its facing.
                        let state = if u < 0 {
                            right.stair(base)
                        } else if u > 0 {
                            right.opposite().stair(base)
                        } else {
                            style.wall
                        };
                        emit(u, eave + rise, v, state);
                    }
                    Roof::Flat => emit(u, eave, v, SANDSTONE),
                }
            }
        }
        let bed = |u, emit: &mut dyn FnMut(i32, i32, i32, BlockState)| {
            emit(u, 1, -depth + 2, blocks::bed_state(back as usize, false));
            emit(u, 1, -depth + 1, blocks::bed_state(back as usize, true));
        };
        bed(-width + 1, emit);
        emit(-1, 1, -depth + 1, CHEST);
        emit(-1, 2, -depth + 1, self.facing.wall_torch());
        if matches!(self.kind, LotKind::LongHouse) {
            bed(width - 1, emit);
            emit(1, 1, -depth + 1, FURNACE);
            emit(1, 2, -depth + 1, self.facing.wall_torch());
        } else {
            emit(width - 1, 1, -depth + 1, CRAFTING_TABLE);
        }
    }
}

pub(crate) struct Village {
    pub(crate) center: [i32; 3],
    style: Style,
    arms: [u8; 4],
    lots: Vec<Lot>,
}

impl Village {
    fn new(
        center: [i32; 3],
        style: Style,
        key: u64,
        surface: &mut impl FnMut(i32, i32) -> i32,
    ) -> Self {
        let [x, h0, z] = center;
        // Choose two distinct mandatory arms, then draw the remaining arms independently.
        let required = roll(key, REQUIRED_ROAD_ROLL);
        let first = (required % 4) as usize;
        let second = (first + 1 + ((required >> 2) % 3) as usize) % 4;
        let arms = std::array::from_fn(|index| {
            let h = roll(key, ROAD_ROLL + index as u64);
            if index == first || index == second || h & 1 == 0 {
                ROAD_MIN + ((h >> 1) % u64::from(ROAD_MAX - ROAD_MIN + 1)) as u8
            } else {
                0
            }
        });
        let mut lots = Vec::new();
        let mut lot_number = LOT_ROLL;
        for (direction, length) in Direction::ALL.into_iter().zip(arms) {
            for distance in (FIRST_LOT..=PLAZA_HALF + i32::from(length)).step_by(LOT_SPACING) {
                let along = direction.offset([x, z], distance);
                let right = direction.right();
                for (side, facing) in [(-1, right), (1, right.opposite())] {
                    let hash = roll(key, lot_number);
                    lot_number += 1;
                    let Some(kind) = LotKind::choose(hash) else {
                        continue;
                    };
                    let [width, depth] = kind.half_size();
                    let away = ROAD_HALF + LOT_GAP + 1 + depth;
                    if distance + width > VILLAGE_EXTENT || away + depth > VILLAGE_EXTENT {
                        continue;
                    }
                    let center @ [lx, lz] = right.offset(along, side * away);
                    let floor = surface(lx, lz);
                    if floor <= SEA_LEVEL || (floor - h0).abs() > LOT_HEIGHT_DELTA {
                        continue;
                    }
                    let lot = Lot {
                        kind,
                        center,
                        facing,
                        floor,
                        key: hash,
                    };
                    let fits = [-width, width].into_iter().all(|u| {
                        [-depth, depth].into_iter().all(|v| {
                            let [x, z] = lot.column(u, v);
                            let height = surface(x, z);
                            height > SEA_LEVEL && (height - floor).abs() <= LOT_CORNER_DELTA
                        })
                    });
                    if fits {
                        lots.push(lot);
                    }
                }
            }
        }
        Self {
            center,
            style,
            arms,
            lots,
        }
    }

    pub(crate) fn clears_tree_root(&self, x: i32, z: i32) -> bool {
        x.abs_diff(self.center[0]) <= TREE_CLEAR as u32
            && z.abs_diff(self.center[2]) <= TREE_CLEAR as u32
    }

    fn roads(&self) -> impl Iterator<Item = (Direction, i32)> + '_ {
        Direction::ALL
            .into_iter()
            .zip(self.arms)
            .flat_map(|(direction, length)| {
                (1..=i32::from(length)).map(move |step| (direction, step))
            })
    }

    pub(crate) fn blocks(
        &self,
        surface: &mut impl FnMut(i32, i32) -> i32,
        mut sink: impl FnMut(i32, i32, i32, BlockState),
    ) {
        let [cx, h0, cz] = self.center;
        let mut emit = |x, y, z, state| {
            debug_assert!(
                cx.abs_diff(x) <= VILLAGE_EXTENT as u32 && cz.abs_diff(z) <= VILLAGE_EXTENT as u32
            );
            debug_assert!((MIN_Y..MIN_Y + HEIGHT).contains(&y));
            sink(x, y, z, state);
        };
        for dz in -PLAZA_HALF..=PLAZA_HALF {
            for dx in -PLAZA_HALF..=PLAZA_HALF {
                let (x, z) = (cx + dx, cz + dz);
                let top = surface(x, z);
                for y in top + 1..h0 {
                    emit(x, y, z, self.style.foundation);
                }
                emit(x, h0, z, self.style.plaza);
                for y in h0 + 1..=top.max(h0 + ROAD_CLEARANCE) {
                    emit(x, y, z, AIR);
                }
                let distance = dx.abs().max(dz.abs());
                if distance == BASIN_HALF || distance == 0 {
                    emit(x, h0 + 1, z, self.style.foundation);
                } else if distance < BASIN_HALF {
                    emit(x, h0 + 1, z, WATER);
                }
                if distance == 0 {
                    emit(x, h0 + 2, z, self.style.foundation);
                    emit(x, h0 + 3, z, LAMP_BLOCK);
                }
            }
        }
        for (direction, step) in self.roads() {
            let along = direction.offset([cx, cz], PLAZA_HALF + step);
            for offset in -ROAD_HALF..=ROAD_HALF {
                let [x, z] = direction.right().offset(along, offset);
                let top = surface(x, z);
                if top > SEA_LEVEL {
                    emit(x, top, z, self.style.road);
                    for dy in 1..=ROAD_CLEARANCE {
                        emit(x, top + dy, z, AIR);
                    }
                }
            }
        }
        for dz in [-PLAZA_HALF, PLAZA_HALF] {
            for dx in [-PLAZA_HALF, PLAZA_HALF] {
                lamp_post(cx + dx, h0, cz + dz, &mut emit);
            }
        }
        for (direction, length) in Direction::ALL.into_iter().zip(self.arms) {
            for step in (LAMP_SPACING as i32..=i32::from(length)).step_by(LAMP_SPACING) {
                let [x, z] = direction
                    .right()
                    .offset(direction.offset([cx, cz], PLAZA_HALF + step), ROAD_HALF + 1);
                let top = surface(x, z);
                if top > SEA_LEVEL {
                    lamp_post(x, top, z, &mut emit);
                }
            }
        }
        for lot in &self.lots {
            lot.blocks(self.style, surface, &mut emit);
        }
    }
}

fn lamp_post(x: i32, y: i32, z: i32, emit: &mut impl FnMut(i32, i32, i32, BlockState)) {
    for dy in 1..=POST_HEIGHT {
        emit(x, y + dy, z, OAK_FENCE);
    }
    emit(x, y + POST_HEIGHT + 1, z, TORCH);
}

pub(crate) fn villages_in(
    terrain: &TerrainGenerator,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    surface: &mut impl FnMut(i32, i32) -> i32,
) -> Vec<Village> {
    find_villages(terrain, [x0, z0, x1, z1], TREE_CLEAR, surface)
}

fn find_villages(
    terrain: &TerrainGenerator,
    [x0, z0, x1, z1]: [i32; 4],
    halo: i32,
    surface: &mut impl FnMut(i32, i32) -> i32,
) -> Vec<Village> {
    let mut villages = Vec::new();
    if x0 > x1 || z0 > z1 {
        return villages;
    }
    let (x0, x1) = (x0.saturating_sub(halo), x1.saturating_add(halo));
    let (z0, z1) = (z0.saturating_sub(halo), z1.saturating_add(halo));
    for rz in z0.div_euclid(VILLAGE_REGION)..=z1.div_euclid(VILLAGE_REGION) {
        for rx in x0.div_euclid(VILLAGE_REGION)..=x1.div_euclid(VILLAGE_REGION) {
            let key = coordinate_hash(terrain.seed, rx, rz);
            let chance = (roll(key, CHANCE_ROLL) >> 11) as f64 / (1u64 << 53) as f64;
            if chance >= VILLAGE_CHANCE {
                continue;
            }
            let offset = roll(key, CENTER_ROLL);
            let span = (VILLAGE_REGION - 2 * REGION_MARGIN) as u64;
            let coordinate = |region, bits| {
                i64::from(region) * i64::from(VILLAGE_REGION)
                    + i64::from(REGION_MARGIN)
                    + (bits % span) as i64
            };
            let x = coordinate(rx, offset);
            let z = coordinate(rz, offset >> 32);
            if !(i64::from(x0)..=i64::from(x1)).contains(&x)
                || !(i64::from(z0)..=i64::from(z1)).contains(&z)
            {
                continue;
            }
            let (x, z) = (x as i32, z as i32);
            let height = surface(x, z);
            if !CENTER_HEIGHT.contains(&height) {
                continue;
            }
            // This is biome_at with the geological height already supplied by the sampler.
            let biome = &BIOMES[terrain.biome_for_height(x, z, height) as usize];
            if biome.terrain != TerrainKind::Land || !suitable_surface(x, height, z, surface) {
                continue;
            }
            let style = Style::for_biome(biome.name, roll(key, STYLE_ROLL) & 1 != 0);
            villages.push(Village::new([x, height, z], style, key, surface));
        }
    }
    villages
}

fn suitable_surface(
    x: i32,
    height: i32,
    z: i32,
    surface: &mut impl FnMut(i32, i32) -> i32,
) -> bool {
    let (mut low, mut high) = (height, height);
    for dz in (-SURVEY_RADIUS..=SURVEY_RADIUS).step_by(SURVEY_STEP) {
        for dx in (-SURVEY_RADIUS..=SURVEY_RADIUS).step_by(SURVEY_STEP) {
            if dx == 0 && dz == 0 {
                continue;
            }
            let y = surface(x + dx, z + dz);
            low = low.min(y);
            high = high.max(y);
            if low < SURVEY_MIN_HEIGHT || high - low > SURVEY_MAX_RELIEF {
                return false;
            }
        }
    }
    true
}

pub(crate) fn place(
    villages: &[Village],
    chunk: &mut Chunk,
    cx: i32,
    cz: i32,
    surface: &mut impl FnMut(i32, i32) -> i32,
) {
    let (x0, z0) = (cx * 16, cz * 16);
    for village in villages {
        let [x, _, z] = village.center;
        if !(x0 - VILLAGE_EXTENT..=x0 + 15 + VILLAGE_EXTENT).contains(&x)
            || !(z0 - VILLAGE_EXTENT..=z0 + 15 + VILLAGE_EXTENT).contains(&z)
        {
            continue;
        }
        village.blocks(surface, |x, y, z, state| {
            let (x, z) = (x - x0, z - z0);
            if (0..16).contains(&x) && (0..16).contains(&z) {
                chunk.set(x as usize, y, z as usize, state);
            }
        });
    }
}

const CHEST_SLOTS: usize = 27;
const CHEST_MIN_TYPES: u64 = 3;
const CHEST_MAX_TYPES: u64 = 6;
const CHEST_SIZE_ROLL: u64 = 0;
const CHEST_ITEM_ROLL: u64 = 1;
const CHEST_SLOT_ROLL: u64 = CHEST_ITEM_ROLL + CHEST_MAX_TYPES;
const CHEST_COUNT_ROLL: u64 = CHEST_SLOT_ROLL + CHEST_MAX_TYPES;
const LOOT: [(&str, u8, u8, u64); 12] = [
    ("bread", 1, 4, 6),
    ("wheat", 2, 8, 5),
    ("wheat_seeds", 2, 6, 5),
    ("apple", 1, 3, 4),
    ("carrot", 1, 4, 4),
    ("potato", 1, 4, 4),
    ("torch", 2, 6, 4),
    ("coal", 1, 5, 4),
    ("stick", 2, 6, 3),
    ("leather", 1, 3, 2),
    ("string", 1, 3, 2),
    ("iron_ingot", 1, 3, 1),
];

/// Returns distinct item types in distinct chest slots, in slot order.
pub fn chest_loot(seed: i64, [x, y, z]: [i32; 3]) -> Vec<(usize, &'static str, u8)> {
    let key = roll(coordinate_hash(seed, x, z), u64::from(y as u32) + (1 << 32));
    let count =
        CHEST_MIN_TYPES + roll(key, CHEST_SIZE_ROLL) % (CHEST_MAX_TYPES - CHEST_MIN_TYPES + 1);
    let mut loot = LOOT.to_vec();
    let mut slots = std::array::from_fn::<_, CHEST_SLOTS, _>(|slot| slot);
    let mut result = Vec::with_capacity(count as usize);
    for draw in 0..count {
        let weight: u64 = loot.iter().map(|entry| entry.3).sum();
        let mut ticket = roll(key, CHEST_ITEM_ROLL + draw) % weight;
        let item = loot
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
        let (name, min, max, _) = loot.remove(item);
        let count = min + (roll(key, CHEST_COUNT_ROLL + draw) % u64::from(max - min + 1)) as u8;
        let index = draw as usize;
        let slot =
            index + (roll(key, CHEST_SLOT_ROLL + draw) % (CHEST_SLOTS - index) as u64) as usize;
        slots.swap(index, slot);
        result.push((slots[index], name, count));
    }
    result.sort_unstable_by_key(|&(slot, _, _)| slot);
    result
}

/// All village centers inside the inclusive rectangle, in region z/x order.
pub fn village_centers(seed: i64, x0: i32, z0: i32, x1: i32, z1: i32) -> Vec<[i32; 3]> {
    let terrain = TerrainGenerator::with_villages(seed);
    let mut surface = terrain.surface_sampler();
    find_villages(&terrain, [x0, z0, x1, z1], 0, &mut surface)
        .into_iter()
        .map(|v| v.center)
        .collect()
}

fn chunks_around([x, _, z]: [i32; 3], extent: i32) -> impl DoubleEndedIterator<Item = (i32, i32)> {
    let x0 = (x - extent).div_euclid(16);
    let x1 = (x + extent).div_euclid(16);
    let z0 = (z - extent).div_euclid(16);
    let z1 = (z + extent).div_euclid(16);
    (z0..=z1).flat_map(move |cz| (x0..=x1).map(move |cx| (cx, cz)))
}

/// Hashes serialized origin chunks and the chunks of the two nearest villages.
pub fn villages_fingerprint(seed: i64) -> (u64, Vec<(i32, i32)>) {
    let terrain = TerrainGenerator::with_villages(seed);
    let mut centers = village_centers(
        seed,
        -CENTER_SEARCH,
        -CENTER_SEARCH,
        CENTER_SEARCH,
        CENTER_SEARCH,
    );
    centers.sort_unstable_by_key(|&[x, _, z]| (x * x + z * z, z, x));
    let mut chunks: Vec<_> = (-2..=2)
        .flat_map(|cz| (-2..=2).map(move |cx| (cx, cz)))
        .collect();
    for center in centers.into_iter().take(2) {
        for coords in chunks_around(center, VILLAGE_EXTENT) {
            if !chunks.contains(&coords) {
                chunks.push(coords);
            }
        }
    }
    let mut hash = Fnv64::new();
    for &(cx, cz) in &chunks {
        hash.bytes(&terrain.generate(cx, cz).to_bytes());
    }
    (hash.finish(), chunks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn blocks_match_across_chunk_borders_and_keep_their_bounds() {
        let mut contents = BTreeSet::new();
        for seed in [2026, 0, -71] {
            let terrain = TerrainGenerator::with_villages(seed);
            let legacy = TerrainGenerator::new(seed);
            let mut surface = legacy.surface_sampler();
            let mut villages = find_villages(&terrain, [-4096, -4096, 4096, 4096], 0, &mut surface);
            assert!(!villages.is_empty(), "seed {seed}");
            villages.sort_unstable_by_key(|v| {
                let [x, _, z] = v.center;
                (x * x + z * z, z, x)
            });
            if seed == 2026 {
                // The biome tint E2E visits this village.
                assert_eq!(villages[0].center, [-319, 68, -82]);
            }
            for village in villages.into_iter().take(if seed == 2026 { 2 } else { 1 }) {
                let [x, h0, z] = village.center;
                assert!(CENTER_HEIGHT.contains(&h0));
                assert_eq!(h0, terrain.surface_y(x, z));
                assert_eq!(
                    BIOMES[terrain.biome_at(x, z) as usize].terrain,
                    TerrainKind::Land
                );
                let survey: Vec<_> = (-32..=32)
                    .step_by(16)
                    .flat_map(|dz| (-32..=32).step_by(16).map(move |dx| (x + dx, z + dz)))
                    .map(|(x, z)| surface(x, z))
                    .collect();
                assert!(*survey.iter().min().unwrap() >= SEA_LEVEL + 2);
                assert!(survey.iter().max().unwrap() - survey.iter().min().unwrap() <= 12);
                assert!(village.arms.iter().filter(|&&length| length > 0).count() >= 2);

                assert_disjoint_footprints(&village);
                // A sampler independent of the generated chunks supplies the reference height.
                let mut reference = BTreeMap::new();
                village.blocks(&mut surface, |bx, y, bz, state| {
                    assert!(x.abs_diff(bx) <= 36 && z.abs_diff(bz) <= 36);
                    assert!((MIN_Y..MIN_Y + HEIGHT).contains(&y));
                    reference.insert((bz.div_euclid(16), bx.div_euclid(16), bx, y, bz), state);
                    if (bx, y, bz) == (x + 1, h0 + 1, z) && state == WATER {
                        contents.insert("fountain");
                    }
                });

                let mut has_legacy_tree = false;
                for (cx, cz) in chunks_around(village.center, TREE_CLEAR).rev() {
                    let chunk = terrain.generate(cx, cz);
                    let old = legacy.generate(cx, cz);
                    let at =
                        |bx: i32, bz: i32| (bx.rem_euclid(16) as usize, bz.rem_euclid(16) as usize);
                    for (&(_, _, bx, y, bz), &state) in reference.range(
                        (cz, cx, i32::MIN, i32::MIN, i32::MIN)
                            ..=(cz, cx, i32::MAX, i32::MAX, i32::MAX),
                    ) {
                        let (lx, lz) = at(bx, bz);
                        assert_eq!(
                            chunk.get(lx, y, lz),
                            state,
                            "seed {seed}, block {bx} {y} {bz}"
                        );
                        contents.insert(blocks::info(state).name);
                    }
                    for lz in 0..16 {
                        for lx in 0..16 {
                            let (bx, bz) = (cx * 16 + lx as i32, cz * 16 + lz as i32);
                            if !village.clears_tree_root(bx, bz) {
                                continue;
                            }
                            for y in MIN_Y..MIN_Y + HEIGHT {
                                let old = old.get(lx, y, lz);
                                let old_name = blocks::info(old).name;
                                assert!(!matches!(
                                    old_name,
                                    "chest"
                                        | "bed"
                                        | "farmland"
                                        | "lamp_block"
                                        | "torch"
                                        | "wall_torch"
                                ));
                                has_legacy_tree |= old_name.ends_with("_log");
                                let state = chunk.get(lx, y, lz);
                                if blocks::info(state).name.ends_with("_log") {
                                    assert_eq!(
                                        reference.get(&(cz, cx, bx, y, bz)),
                                        Some(&state),
                                        "seed {seed}, log {bx} {y} {bz}",
                                    );
                                }
                            }
                        }
                    }
                }
                if seed == 2026 {
                    let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
                    assert_eq!(
                        terrain.generate(cx, cz),
                        TerrainGenerator::with_villages(seed).generate(cx, cz)
                    );
                }
                if has_legacy_tree {
                    contents.insert("legacy tree");
                }
            }
        }
        for name in [
            "chest",
            "bed",
            "farmland",
            "lamp_block",
            "fountain",
            "legacy tree",
        ] {
            assert!(contents.contains(name), "missing {name}");
        }
        assert!(contents.contains("torch") || contents.contains("wall_torch"));
    }

    fn assert_disjoint_footprints(village: &Village) {
        let [x, _, z] = village.center;
        let mut used = BTreeSet::new();
        for dz in -4..=4 {
            for dx in -4..=4 {
                used.insert([x + dx, z + dz]);
            }
        }
        for (direction, step) in village.roads() {
            let along = direction.offset([x, z], 4 + step);
            for offset in -1..=1 {
                assert!(used.insert(direction.right().offset(along, offset)));
            }
        }
        for lot in &village.lots {
            let [width, depth] = lot.kind.half_size();
            for v in -depth..=depth {
                for u in -width..=width {
                    assert!(
                        used.insert(lot.column(u, v)),
                        "overlap at {:?}",
                        lot.column(u, v)
                    );
                }
            }
        }
    }

    #[test]
    fn village_surface_sampler_matches_geological_height() {
        for seed in [2026, 0, -71] {
            let terrain = TerrainGenerator::with_villages(seed);
            let mut sample = terrain.surface_sampler();
            for z in (-1536..=1536).step_by(127) {
                for x in (-1536..=1536).step_by(97) {
                    assert_eq!(
                        sample(x, z),
                        terrain.surface_y(x, z),
                        "seed {seed}, ({x}, {z})"
                    );
                }
            }
        }
    }

    #[test]
    fn loot_uses_distinct_slots_and_registered_items() {
        for seed in [2026, 0, -71] {
            for x in -16..16 {
                let pos = [x, 65, x * 7];
                let loot = chest_loot(seed, pos);
                assert_eq!(loot, chest_loot(seed, pos));
                assert!((3..=6).contains(&loot.len()));
                let mut slots = BTreeSet::new();
                let mut items = BTreeSet::new();
                for (slot, name, count) in loot {
                    assert!(slot < 27 && slots.insert(slot));
                    assert!(items.insert(name));
                    assert!(world::items::by_name(name).is_some());
                    let &(_, min, max, _) = LOOT.iter().find(|entry| entry.0 == name).unwrap();
                    assert!((min..=max).contains(&count));
                }
            }
        }
    }

    #[test]
    fn village_reference_fingerprint() {
        let (hash, chunks) = villages_fingerprint(2026);
        assert_eq!(hash, 0xbc2b_c6d5_c296_c2be);
        assert_eq!(chunks.len(), 97);
    }
}
