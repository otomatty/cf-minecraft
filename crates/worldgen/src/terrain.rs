use jmath::mix_stafford13;
use noise::Fbm;
use world::{
    biomes::{self, Biome, BiomeId, TerrainKind, BIOMES},
    blocks, BlockState, Chunk, Fnv64, Section, HEIGHT, MIN_Y,
};

use crate::{column_hash, lattice, structures::VillagePlan, village, village_v1, Generator};

pub const SEA_LEVEL: i32 = 56;
pub(crate) const CELL_XZ: i32 = 4;
const CELL_Y: i32 = 8;
const Y_POINTS: usize = 49;
const CONTINENT_GAIN: f64 = 3.0;
const LAND_OFFSET: f64 = 0.12;
const LAND_WIDTH: f64 = 0.45;
const RELIEF_GAIN: f64 = 3.0;
const RELIEF_OFFSET: f64 = 0.35;
const BASE_CENTER: f64 = 64.0;
const CONTINENT_HEIGHT: f64 = 85.0;
const RELIEF_HEIGHT: f64 = 110.0;
const DETAIL_HEIGHT: f64 = 8.0;
const BEACH_HEIGHT: i32 = 2;
const FBM_LACUNARITY: f64 = 2.0;
const FBM_PERSISTENCE: f64 = 0.5;
const CONTINENT_OCTAVES: u8 = 3;
const LOCAL_OCTAVES: u8 = 2;
const CONTINENT_SCALE: f64 = 1100.0;
const RELIEF_SCALE: f64 = 470.0;
const DETAIL_SCALE: f64 = 95.0;
const DENSITY_XZ_SCALE: f64 = 38.0;
const DENSITY_Y_SCALE: f64 = 19.0;
const BASE_MIN: f64 = 20.0;
const BASE_LOW_KNEE: f64 = 50.0;
const BASE_HIGH_KNEE: f64 = 110.0;
const BASE_MAX: f64 = 180.0;
const DENSITY_MIN: f64 = 2.0;
const DENSITY_RELIEF: f64 = 36.0;
const CONTINENT_SALT: u64 = 0x8ab3_014d_5f22_c617;
const RELIEF_SALT: u64 = 0xd451_72c0_193b_8e65;
const DETAIL_SALT: u64 = 0x27f9_608a_b13d_4ce2;
const DENSITY_SALT: u64 = 0x635c_f81a_904e_2bd7;
const SPAWN_RADIUS: i32 = 512;
const SPAWN_STEP: i32 = 16;
const PLANT_SALT: u64 = 0x42b7_e2d6_5973_9b41;
const FLOWER_SALT: u64 = 0x9860_fdb5_73a1_2c4e;
const WATER_PLANT_SALT: u64 = 0xfb46_0a85_79e3_d2bc;
const LILY_PAD_SALT: u64 = 0x82ab_e97f_4106_c5d3;
const VINE_SALT: u64 = 0x5b84_c1ed_0693_7af2;
const KELP_SALT: u64 = 0x16cd_883a_5fb0_4e27;
const KELP_HEIGHT_SALT: u64 = 0xb053_f8d1_4c62_9a7e;
const PILLAR_SALT: u64 = 0x7a3d_c05e_19b2_84f7;
const PILLAR_BLOCK_SALT: u64 = 0xe61f_2b48_93ac_d705;
const HUGE_MUSHROOM_SALT: u64 = 0x37d8_695a_b2e4_f10c;
const EMERALD_SALT: u64 = 0x2c95_8be0_74d3_1a6f;
const DEEPSLATE_SALT: u64 = 0x6f31_c8a4_29e7_5d0b;
const CAVE_DECOR_SALT: u64 = 0xd58e_17a3_b04c_92f6;
/// Generator 6: banded tops show their band where the patch value exceeds this.
const BANDED_TOP_SHARE: f64 = 0.45;
const BAMBOO_SALT: u64 = 0x1f6a_93d2_0b7e_c458;
const BAMBOO_HEIGHT_SALT: u64 = 0x93c4_5e0a_d1b8_76f2;
const FLORA_PLANT_SALT: u64 = 0x99f5_b986_3aee_15be;
const BERRY_AGE_SALT: u64 = 0x62fb_f8b5_6076_d75c;
const GROUND_COVER_SALT: u64 = 0x1468_a8d9_2884_fa82;
const CACTUS_SALT: u64 = 0x0012_41c4_52f6_68e5;
const CACTUS_HEIGHT_SALT: u64 = 0x8d44_4c17_b742_81a8;
const CACTUS_FLOWER_SALT: u64 = 0x6f26_5eb3_77c1_f550;
const SUGAR_CANE_SALT: u64 = 0x7a1f_944f_cf70_f14a;
const SUGAR_HEIGHT_SALT: u64 = 0x0693_e2b7_8d40_67bf;
const CORAL_FAN_SALT: u64 = 0x0b89_126e_b8cd_5afa;
const CORAL_COLOR_SALT: u64 = 0x1295_9cf0_eeaf_cdce;
const AZALEA_TREE_SALT: u64 = 0x3705_d65a_b990_cca7;
const AZALEA_BUSH_SALT: u64 = 0xa0b8_d211_9def_af15;
const AZALEA_FLOWER_SALT: u64 = 0x33e5_de01_3472_43bb;
const AZALEA_LEAF_SALT: u64 = 0xa530_98ea_adbd_5b00;
const GEODE_SALT: u64 = 0x987e_270b_0b7a_e3a8;
const GEODE_X_SALT: u64 = 0x888e_393c_b4fd_9179;
const GEODE_Z_SALT: u64 = 0x6fd9_ac1b_16d9_2753;
const GEODE_Y_SALT: u64 = 0xb800_7f0c_d408_e244;
const GEODE_BUDDING_SALT: u64 = 0x90a9_6b81_4b15_7adc;
const GEODE_BUD_SALT: u64 = 0x73e2_64e5_55a1_a8eb;
const GEODE_BUD_SIZE_SALT: u64 = 0x60d6_23e6_a73c_e9dc;
/// Stone below this height becomes deepslate; the next 8 layers blend.
const DEEPSLATE_TOP: i32 = 0;
const DEEPSLATE_BLEND: i32 = 8;
/// Cave decoration stays this far below the geological surface.
const CAVE_DECOR_DEPTH: i32 = 6;
/// Sculk depths start below this height.
const SCULK_TOP: i32 = -16;
/// Pillars stand at most one per plot of this size.
const PILLAR_PLOT: i32 = 8;
/// Largest pillar radius allowed by the registry; bounds the plot halo.
const PILLAR_MAX_RADIUS: i32 = 2;
const HUGE_MUSHROOM_PLOT: i32 = 8;
const HUGE_MUSHROOM_MAX_RADIUS: i32 = 3;
/// Emerald ore attempts per chunk in highland and mountain columns.
const EMERALD_TRIES: u64 = 6;

/// Geological column data before caves and surface features are placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnInfo {
    pub surface_y: i32,
    pub biome: BiomeId,
    pub kind: TerrainKind,
    pub underwater: bool,
}

/// Prepared seed-specific noise tables. Retain this value when generating many
/// chunks; all methods are pure and can share it across threads.
pub struct TerrainGenerator {
    pub(crate) seed: i64,
    pub(crate) caves: crate::caves::Caves,
    pub(crate) village_layouts: crate::village::LayoutCache,
    temperature: Fbm,
    humidity: Fbm,
    version: Version,
    generator: Generator,
}

// Keep V1 inline so preparing a legacy generator does not add an allocation.
enum Version {
    V1(NoiseV1),
    V2(Box<NoiseV2>),
}

enum Decoration {
    #[cfg(test)]
    None,
    Terrain,
    All,
}

impl Decoration {
    fn enabled(&self) -> bool {
        match self {
            #[cfg(test)]
            Self::None => false,
            Self::Terrain | Self::All => true,
        }
    }
}

struct NoiseV1 {
    continent: Fbm,
    relief: Fbm,
    detail: Fbm,
    density: Fbm,
    warp: Fbm,
}

struct NoiseV2 {
    continent: Fbm,
    isle: Fbm,
    erosion: Fbm,
    ridge: Fbm,
    roll: Fbm,
    detail: Fbm,
    river: Fbm,
    terrace: Fbm,
    density: Fbm,
    warp: Fbm,
    patch: Fbm,
    band: Fbm,
    jag: Fbm,
    /// Generator 6 cave regions: lush, dripstone and sculk depths.
    cave_lush: Fbm,
    cave_drip: Fbm,
    cave_deep: Fbm,
}

// V2 densities are strictly positive at y <= 8 and negative at y >= 272.
// Keep the endpoints to preserve interpolation with the next cell.
const V2_DENSE_BOTTOM: i32 = 8;
const V2_DENSE_TOP: i32 = 272;
const V2_TOP_INDEX: usize = ((V2_DENSE_TOP - MIN_Y) / CELL_Y) as usize;

fn field(seed: i64, salt: u64, octaves: u8) -> Fbm {
    Fbm::new(
        mix_stafford13(seed as u64 ^ salt) as i64,
        octaves,
        FBM_LACUNARITY,
        FBM_PERSISTENCE,
    )
}

fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}
fn soft_height(raw: f64) -> f64 {
    if raw > BASE_HIGH_KNEE {
        let span = BASE_MAX - BASE_HIGH_KNEE;
        BASE_MAX - span * span / (raw - BASE_HIGH_KNEE + span)
    } else if raw < BASE_LOW_KNEE {
        let span = BASE_LOW_KNEE - BASE_MIN;
        BASE_MIN + span * span / (BASE_LOW_KNEE - raw + span)
    } else {
        raw
    }
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl NoiseV1 {
    fn new(seed: i64) -> Self {
        let field = |salt, octaves| field(seed, salt, octaves);
        Self {
            continent: field(CONTINENT_SALT, CONTINENT_OCTAVES),
            relief: field(RELIEF_SALT, LOCAL_OCTAVES),
            detail: field(DETAIL_SALT, LOCAL_OCTAVES),
            density: field(DENSITY_SALT, LOCAL_OCTAVES),
            warp: field(0xc931_467a_f208_5bed, 2),
        }
    }

    fn shape(&self, x: i32, z: i32) -> (f64, f64) {
        let (x, z) = (x as f64, z as f64);
        let continent = self
            .continent
            .sample2(x / CONTINENT_SCALE, z / CONTINENT_SCALE)
            * CONTINENT_GAIN;
        let land = smooth((continent + LAND_OFFSET) / LAND_WIDTH);
        let relief = smooth(
            self.relief.sample2(x / RELIEF_SCALE, z / RELIEF_SCALE) * RELIEF_GAIN + RELIEF_OFFSET,
        ) * land;
        let detail = self.detail.sample2(x / DETAIL_SCALE, z / DETAIL_SCALE);
        let base = soft_height(
            BASE_CENTER
                + continent * CONTINENT_HEIGHT
                + relief * relief * RELIEF_HEIGHT
                + detail * DETAIL_HEIGHT,
        );
        (base, DENSITY_MIN + DENSITY_RELIEF * relief * relief)
    }

    fn density_line(&self, x: i32, z: i32) -> [f64; Y_POINTS] {
        let (base, strength) = self.shape(x, z);
        std::array::from_fn(|i| {
            let y = MIN_Y + i as i32 * CELL_Y;
            base - y as f64
                + strength
                    * self.density.sample3(
                        x as f64 / DENSITY_XZ_SCALE,
                        y as f64 / DENSITY_Y_SCALE,
                        z as f64 / DENSITY_XZ_SCALE,
                    )
        })
    }
}

impl NoiseV2 {
    fn new(seed: i64) -> Self {
        let field = |salt, octaves| field(seed, salt, octaves);
        Self {
            continent: field(0x243f_6a88_85a3_08d3, 3),
            isle: field(0x96d2_07ce_54a3_18bf, 2),
            erosion: field(0x1319_8a2e_0370_7344, 2),
            ridge: field(0xa409_3822_299f_31d0, 2),
            roll: field(0x082e_fa98_ec4e_6c89, 2),
            detail: field(0x4528_21e6_38d0_1377, 2),
            river: field(0xbe54_66cf_34e9_0c6c, 2),
            terrace: field(0xc0ac_29b7_c97c_50dd, 2),
            density: field(0x3f84_d5b5_b547_0917, 2),
            warp: field(0x2ffd_72db_d01a_dfb7, 2),
            patch: field(0xb8e1_afed_6a26_7e96, 2),
            band: field(0xba7c_9045_f12c_7f99, 2),
            jag: field(0x5e4c_1d93_a7b0_2f61, 2),
            cave_lush: field(0x8e2b_4c71_d03f_a95e, 2),
            cave_drip: field(0x41d7_9a02_c6e8_3b1f, 2),
            cave_deep: field(0xb37f_0d25_6a91_e4c8, 2),
        }
    }

    fn continentality(&self, x: f64, z: f64) -> f64 {
        3.0 * self.continent.sample2(x / 1400.0, z / 1400.0)
    }

    fn river_strengths(&self, x: f64, z: f64, c: f64) -> (f64, f64) {
        let river = self.river.sample2(x / 760.0, z / 760.0).abs();
        let inland = smooth(c / 0.2);
        (
            smooth((0.16 - river) / 0.16) * inland,
            smooth((0.055 - river) / 0.055) * inland,
        )
    }

    fn isle_strength(&self, x: f64, z: f64, c: f64) -> f64 {
        if c >= -0.30 {
            return 0.0;
        }
        smooth((self.isle.sample2(x / 420.0, z / 420.0) - 0.33) / 0.15) * smooth((-c - 0.30) / 0.10)
    }

    fn shape(&self, x: f64, z: f64) -> (f64, f64) {
        let c = self.continentality(x, z);
        let e = 3.0 * self.erosion.sample2(x / 620.0, z / 620.0);
        let ridge = 1.0 - self.ridge.sample2(x / 300.0, z / 300.0).abs();
        let roll = self.roll.sample2(x / 140.0, z / 140.0);
        let d = self.detail.sample2(x / 80.0, z / 80.0);
        let (valley, chan) = self.river_strengths(x, z, c);

        let land = smooth((c + 0.08) / 0.42);
        let rough = smooth(0.55 - 0.5 * e);
        let hills = land * rough * (1.0 - valley);
        let peaks = land
            * smooth((c - 0.15) / 0.5)
            * smooth((ridge - 0.55) / 0.35)
            * rough
            * (1.0 - valley);
        // Regions where the ridge crests rise into sharp, narrow spikes.
        let jag = peaks
            * smooth((self.jag.sample2(x / 900.0, z / 900.0) - 0.05) / 0.25)
            * smooth((ridge - 0.78) / 0.22);
        let sea = 58.0 + 75.0 * c.min(0.0);
        let raw = sea
            + 9.0 * land
            + 4.0 * d
            + 40.0 * hills * (0.6 + 0.4 * roll)
            + 115.0 * peaks
            + 70.0 * jag
            + self.isle_strength(x, z, c) * ((SEA_LEVEL + 10) as f64 - sea);
        let base0 = if raw > 150.0 {
            205.0 - 55.0 * 55.0 / (raw - 150.0 + 55.0)
        } else if raw < 40.0 {
            18.0 + 22.0 * 22.0 / (40.0 - raw + 22.0)
        } else {
            raw
        };
        let base1 = if base0 >= 90.0 {
            let terr = self.terrace.sample2(x / 500.0, z / 500.0);
            let t = smooth((terr - 0.25) / 0.15);
            let q = (base0 - 90.0) / 12.0;
            let step = q.floor();
            let stepped = 90.0 + (step + smooth((q - step - 0.7) / 0.3)) * 12.0;
            lerp(t, base0, stepped)
        } else {
            base0
        };
        (
            lerp(chan, base1, (SEA_LEVEL - 4) as f64),
            2.0 + 10.0 * hills + 30.0 * peaks + 18.0 * jag,
        )
    }

    fn density_line(&self, x: i32, z: i32) -> [f64; Y_POINTS] {
        let (x, z) = (x as f64, z as f64);
        let (base, strength) = self.shape(x, z);
        std::array::from_fn(|i| {
            let y = MIN_Y + i as i32 * CELL_Y;
            self.density_at(x, y, z, base, strength)
        })
    }

    fn density_at(&self, x: f64, y: i32, z: f64, base: f64, strength: f64) -> f64 {
        // All four corners share these signs, so exterior cells need no noise.
        if y < V2_DENSE_BOTTOM {
            1.0
        } else if y > V2_DENSE_TOP {
            -1.0
        } else {
            let y = y as f64;
            base - y + strength * self.density.sample3(x / 40.0, y / 20.0, z / 40.0)
        }
    }

    // The first lattice plane above base + strength bounds all solid cells.
    fn upper_plane(base: f64, strength: f64) -> i32 {
        (((base + strength).floor() as i32).div_euclid(CELL_Y) * CELL_Y + CELL_Y).min(V2_DENSE_TOP)
    }

    // At a lattice vertex the horizontal interpolation returns this line.
    // Start just above its density bound and evaluate only cells near the top.
    fn lattice_top(&self, x: i32, z: i32) -> i32 {
        let (x, z) = (x as f64, z as f64);
        let (base, strength) = self.shape(x, z);
        let mut y = Self::upper_plane(base, strength);
        let mut above = self.density_at(x, y, z, base, strength);
        loop {
            y -= CELL_Y;
            let here = self.density_at(x, y, z, base, strength);
            if here > 0.0 {
                return top_in_cell(y, here, above);
            }
            above = here;
        }
    }

    fn sampled_top(
        &self,
        points: [(i32, i32); 4],
        lines: [Option<&[f64; Y_POINTS]>; 4],
        tx: f64,
        tz: f64,
    ) -> i32 {
        let points = points.map(|(x, z)| (x as f64, z as f64));
        let shapes: [_; 4] = std::array::from_fn(|i| {
            lines[i]
                .is_none()
                .then(|| self.shape(points[i].0, points[i].1))
        });
        let upper = (0..4)
            .map(|i| {
                if let Some(line) = lines[i] {
                    line[..V2_TOP_INDEX].iter().rposition(|&d| d > 0.0).unwrap() + 1
                } else {
                    let (base, strength) = shapes[i].unwrap();
                    ((Self::upper_plane(base, strength) - MIN_Y) / CELL_Y) as usize
                }
            })
            .max()
            .unwrap();
        let density = |i| {
            let y = MIN_Y + i as i32 * CELL_Y;
            let corner = |n: usize| {
                if let Some(line) = lines[n] {
                    line[i]
                } else {
                    let (x, z) = points[n];
                    let (base, strength) = shapes[n].unwrap();
                    self.density_at(x, y, z, base, strength)
                }
            };
            lerp(
                tz,
                lerp(tx, corner(0), corner(1)),
                lerp(tx, corner(2), corner(3)),
            )
        };
        let mut above = density(upper);
        for i in (0..upper).rev() {
            let here = density(i);
            if here > 0.0 {
                return top_in_cell(MIN_Y + i as i32 * CELL_Y, here, above);
            }
            above = here;
        }
        MIN_Y
    }

    fn biome_for_height(
        &self,
        x: i32,
        z: i32,
        top: i32,
        (temperature, humidity): (f64, f64),
        generator: u8,
    ) -> BiomeId {
        let (x, z) = (x as f64, z as f64);
        let c = self.continentality(x, z);
        let kind = if top <= SEA_LEVEL + 1 && self.river_strengths(x, z, c).1 >= 0.5 {
            TerrainKind::River
        } else if top >= SEA_LEVEL && self.isle_strength(x, z, c) >= 0.5 {
            return biomes::MUSHROOM_ISLE;
        } else if top < 36 {
            TerrainKind::DeepSea
        } else if (49..SEA_LEVEL).contains(&top) && temperature >= 0.38 {
            TerrainKind::Shallows
        } else if top < SEA_LEVEL {
            TerrainKind::Sea
        } else if top <= SEA_LEVEL + BEACH_HEIGHT {
            TerrainKind::Beach
        } else {
            TerrainGenerator::v2_dry_kind(top).unwrap_or(TerrainKind::Mountain)
        };
        biomes::select_for(generator, temperature, humidity, kind)
    }

    fn is_lush(&self, x: i32, z: i32) -> bool {
        self.cave_lush
            .sample2(f64::from(x) / 200.0, f64::from(z) / 200.0)
            > 0.25
    }

    /// Cave regions of a column (stage 3): the region above `SCULK_TOP`
    /// and the one below it. The sculk depths win below `SCULK_TOP`.
    fn cave_regions(&self, x: i32, z: i32) -> (CaveRegion, CaveRegion) {
        let lush = self.is_lush(x, z);
        let (x, z) = (x as f64, z as f64);
        let upper = if lush {
            CaveRegion::Lush
        } else if self.cave_drip.sample2(x / 200.0, z / 200.0) > 0.25 {
            CaveRegion::Dripstone
        } else {
            CaveRegion::Plain
        };
        let lower = if self.cave_deep.sample2(x / 180.0, z / 180.0) > 0.28 {
            CaveRegion::Sculk
        } else {
            upper
        };
        (upper, lower)
    }

    fn patch_value(&self, x: i32, z: i32) -> f64 {
        TerrainGenerator::climate_map(self.patch.sample2(x as f64 / 24.0, z as f64 / 24.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaveRegion {
    Plain,
    Lush,
    Dripstone,
    Sculk,
}

/// Deepslate counterpart of stone and the stone ores; other states unchanged.
fn deepslate_of(state: BlockState) -> BlockState {
    use blocks::*;
    match state {
        STONE => DEEPSLATE,
        COAL_ORE => DEEPSLATE_COAL_ORE,
        COPPER_ORE => DEEPSLATE_COPPER_ORE,
        IRON_ORE => DEEPSLATE_IRON_ORE,
        GOLD_ORE => DEEPSLATE_GOLD_ORE,
        DIAMOND_ORE => DEEPSLATE_DIAMOND_ORE,
        EMERALD_ORE => DEEPSLATE_EMERALD_ORE,
        other => other,
    }
}

/// Natural rock that cave decoration may cover.
fn cave_rock(state: BlockState) -> bool {
    matches!(
        state,
        blocks::STONE | blocks::DEEPSLATE | blocks::GRAVEL | blocks::DIRT | blocks::TUFF
    )
}

fn patched(b: &Biome, value: f64, fallback: BlockState) -> BlockState {
    patched_from(b.patches, value, fallback)
}

fn patched_from(patches: &[biomes::Patch], value: f64, fallback: BlockState) -> BlockState {
    // The registry sorts thresholds in ascending order.
    patches
        .iter()
        .rev()
        .find(|p| p.min <= value)
        .map_or(fallback, |p| p.block)
}

struct SurfaceV2 {
    top_block: BlockState,
    below: BlockState,
    bands: &'static [BlockState],
    band_offset: i32,
    ice: BlockState,
    floe_height: i32,
}

impl SurfaceV2 {
    fn new(noise: &NoiseV2, b: &Biome, x: i32, z: i32, top: i32, steep: bool, wild: bool) -> Self {
        let underwater = top < SEA_LEVEL;
        let ice_floes = underwater && b.ice_floes;
        // Generator 6 replaces underwater patches with the biome's reef, if any.
        let underwater_patches = if wild && !b.reef.is_empty() {
            b.reef
        } else {
            b.patches
        };
        let patches = if underwater {
            underwater_patches
        } else {
            b.patches
        };
        let value = if ice_floes || (!patches.is_empty() && (underwater || !steep)) {
            noise.patch_value(x, z)
        } else {
            0.0
        };
        let (mut top_block, below, bands) = if underwater {
            (
                patched_from(patches, value, b.underwater),
                b.underwater,
                &[][..],
            )
        } else if steep {
            (b.slope, b.slope, b.bands)
        } else {
            (patched(b, value, b.surface), b.subsurface, b.bands)
        };
        let band_offset = if bands.is_empty() {
            0
        } else {
            (3.0 * noise.band.sample2(x as f64 / 64.0, z as f64 / 64.0)).floor() as i32
        };
        // Generator 6: on banded land about half of the flat tops show the
        // band of their height, so terraces read as coloured contour stripes.
        // A patch that already replaced the surface wins (and keeps tree roots
        // consistent with `tree_root_material`).
        if wild && !underwater && !steep && !bands.is_empty() && top_block == b.surface {
            let v = if patches.is_empty() {
                noise.patch_value(x, z)
            } else {
                value
            };
            if v > BANDED_TOP_SHARE {
                top_block = bands[(top + band_offset).rem_euclid(bands.len() as i32) as usize];
            }
        }
        let packed = ice_floes && value > 0.70;
        Self {
            top_block,
            below,
            bands,
            band_offset,
            ice: if packed {
                blocks::PACKED_ICE
            } else if b.freeze {
                blocks::ICE
            } else {
                blocks::WATER
            },
            floe_height: if packed {
                i32::from(value > 0.82) + i32::from(value > 0.90)
            } else {
                0
            },
        }
    }

    fn coating(&self, depth: u8, top: i32, y: i32, steep: bool) -> BlockState {
        if top - y > i32::from(depth) {
            blocks::STONE
        } else if y == top && (!steep || top < SEA_LEVEL) {
            self.top_block
        } else if self.bands.is_empty() {
            self.below
        } else {
            self.bands[(y + self.band_offset).rem_euclid(self.bands.len() as i32) as usize]
        }
    }
}

fn local_neighbors(x: usize, z: usize) -> impl Iterator<Item = (usize, usize)> {
    let (x, z) = (x as i32, z as i32);
    [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
        .into_iter()
        .filter(|&(x, z)| (0..16).contains(&x) && (0..16).contains(&z))
        .map(|(x, z)| (x as usize, z as usize))
}

fn supports_plant(below: BlockState, plant: BlockState) -> bool {
    use blocks::*;

    let soil = matches!(
        below,
        GRASS_BLOCK | PODZOL | MOSS_BLOCK | DIRT | COARSE_DIRT
    );
    let dry = matches!(
        below,
        SAND | RED_SAND | COARSE_DIRT | TERRACOTTA..=BLACK_TERRACOTTA
    );
    if below == MYCELIUM {
        return matches!(plant, BROWN_MUSHROOM | RED_MUSHROOM);
    }
    match plant {
        DEAD_BUSH => dry,
        SHORT_DRY_GRASS => soil || dry,
        SHORT_GRASS | FERN | BROWN_MUSHROOM | RED_MUSHROOM | SUNFLOWER | TALL_GRASS
        | LARGE_FERN | ROSE_BUSH => soil,
        _ => soil && is_flower(plant),
    }
}

fn supports_water_plant(below: BlockState, plant: BlockState) -> bool {
    use blocks::*;

    match plant {
        SEAGRASS => matches!(below, SAND | GRAVEL | CLAY | DIRT | MUD),
        TUBE_CORAL | BRAIN_CORAL | BUBBLE_CORAL | FIRE_CORAL | HORN_CORAL => matches!(
            below,
            SAND | TUBE_CORAL_BLOCK
                | BRAIN_CORAL_BLOCK
                | BUBBLE_CORAL_BLOCK
                | FIRE_CORAL_BLOCK
                | HORN_CORAL_BLOCK
        ),
        _ => supports_waterlogged_plant(plant, below),
    }
}

fn lattice_unit(hash: u64) -> f64 {
    (hash >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

fn top_in_cell(y: i32, lower: f64, upper: f64) -> i32 {
    // Match the strict sign test and interpolation order used by solid().
    for dy in (1..CELL_Y).rev() {
        if lerp(dy as f64 / CELL_Y as f64, lower, upper) > 0.0 {
            return y + dy;
        }
    }
    y
}

impl TerrainGenerator {
    pub fn new(seed: i64) -> Self {
        Self {
            seed,
            caves: crate::caves::Caves::new(seed),
            village_layouts: Default::default(),
            temperature: field(seed, 0xa197_854b_32cd_601e, 2),
            humidity: field(seed, 0x732e_b190_4ac5_d86f, 3),
            version: Version::V1(NoiseV1::new(seed)),
            generator: Generator::Terrain,
        }
    }

    pub fn for_generator(gen: Generator, seed: i64) -> Option<Self> {
        match gen {
            Generator::Terrain => Some(Self::new(seed)),
            Generator::Terrain2
            | Generator::Terrain2Villages
            | Generator::Terrain2VillagesV2
            | Generator::Terrain2Wild
            | Generator::Terrain2Flora => Some(Self {
                seed,
                caves: crate::caves::Caves::new(seed),
                village_layouts: Default::default(),
                temperature: field(seed, 0x9216_d5d9_8979_fb1b, 2),
                humidity: field(seed, 0xd131_0ba6_98df_b5ac, 3),
                version: Version::V2(Box::new(NoiseV2::new(seed))),
                generator: gen,
            }),
            _ => None,
        }
    }

    pub fn generator(&self) -> Generator {
        self.generator
    }

    /// Stage 3 landscapes shared by generators 6 and 7.
    fn wild(&self) -> bool {
        matches!(
            self.generator,
            Generator::Terrain2Wild | Generator::Terrain2Flora
        )
    }

    fn flora(&self) -> bool {
        self.generator == Generator::Terrain2Flora
    }

    pub(crate) fn biome_generator(&self) -> u8 {
        match self.version {
            Version::V1(_) => 2,
            Version::V2(_) if self.wild() => 6,
            Version::V2(_) => 3,
        }
    }

    fn density_line(&self, x: i32, z: i32) -> [f64; Y_POINTS] {
        match &self.version {
            Version::V1(noise) => noise.density_line(x, z),
            Version::V2(noise) => noise.density_line(x, z),
        }
    }

    fn column(corners: [&[f64; Y_POINTS]; 4], tx: f64, tz: f64) -> [f64; Y_POINTS] {
        std::array::from_fn(|i| {
            lerp(
                tz,
                lerp(tx, corners[0][i], corners[1][i]),
                lerp(tx, corners[2][i], corners[3][i]),
            )
        })
    }

    fn solid(line: &[f64; Y_POINTS], y: i32) -> bool {
        let offset = (y - MIN_Y) as usize;
        let i = offset / CELL_Y as usize;
        lerp(
            (offset % CELL_Y as usize) as f64 / CELL_Y as f64,
            line[i],
            line[i + 1],
        ) > 0.0
    }

    fn version_top(&self, line: &[f64; Y_POINTS]) -> i32 {
        if let Version::V2(_) = self.version {
            // 272 is the first lattice point above 205 + 2 + 10 + 30 + 18.
            for i in (0..V2_TOP_INDEX).rev() {
                if line[i] > 0.0 {
                    return top_in_cell(MIN_Y + i as i32 * CELL_Y, line[i], line[i + 1]);
                }
            }
            return MIN_Y;
        }
        Self::top(line)
    }

    fn top(line: &[f64; Y_POINTS]) -> i32 {
        // The proven upper bound is BASE_MAX + DENSITY_MIN + DENSITY_RELIEF.
        (0..=(BASE_MAX + DENSITY_MIN + DENSITY_RELIEF) as i32)
            .rev()
            .find(|&y| Self::solid(line, y))
            .unwrap_or(MIN_Y)
    }

    /// Geological surface height; unchanged by coatings and sea-surface ice.
    pub fn surface_y(&self, x: i32, z: i32) -> i32 {
        if let Version::V2(noise) = &self.version {
            if x % CELL_XZ == 0 && z % CELL_XZ == 0 {
                return noise.lattice_top(x, z);
            }
        }
        let gx = x.div_euclid(CELL_XZ) * CELL_XZ;
        let gz = z.div_euclid(CELL_XZ) * CELL_XZ;
        let corners = [
            self.density_line(gx, gz),
            self.density_line(gx + CELL_XZ, gz),
            self.density_line(gx, gz + CELL_XZ),
            self.density_line(gx + CELL_XZ, gz + CELL_XZ),
        ];
        self.version_top(&Self::column(
            corners.each_ref(),
            (x - gx) as f64 / CELL_XZ as f64,
            (z - gz) as f64 / CELL_XZ as f64,
        ))
    }

    // A single sampler shares lattice points and heights across all candidates.
    // Optional chunk data is read before allocating or evaluating new samples.
    fn surface_sampler_with<'a>(
        &'a self,
        known_height: impl Fn(i32, i32) -> Option<i32> + 'a,
        known_line: impl Fn(i32, i32) -> Option<&'a [f64; Y_POINTS]> + 'a,
    ) -> impl FnMut(i32, i32) -> i32 + 'a {
        let mut lines = std::collections::BTreeMap::new();
        let mut heights = std::collections::BTreeMap::new();
        move |x: i32, z: i32| {
            if let Some(top) = known_height(x, z) {
                return top;
            }
            if let Some(&top) = heights.get(&(x, z)) {
                return top;
            }
            let gx = x.div_euclid(CELL_XZ) * CELL_XZ;
            let gz = z.div_euclid(CELL_XZ) * CELL_XZ;
            let points = [
                (gx, gz),
                (gx + CELL_XZ, gz),
                (gx, gz + CELL_XZ),
                (gx + CELL_XZ, gz + CELL_XZ),
            ];
            let tx = (x - gx) as f64 / CELL_XZ as f64;
            let tz = (z - gz) as f64 / CELL_XZ as f64;
            let top = if let Version::V2(noise) = &self.version {
                if tx == 0.0 && tz == 0.0 && known_line(gx, gz).is_none() {
                    noise.lattice_top(gx, gz)
                } else {
                    noise.sampled_top(points, points.map(|(x, z)| known_line(x, z)), tx, tz)
                }
            } else {
                for point in points {
                    lines.entry(point).or_insert_with(|| {
                        known_line(point.0, point.1)
                            .copied()
                            .unwrap_or_else(|| self.density_line(point.0, point.1))
                    });
                }
                self.version_top(&Self::column(points.map(|point| &lines[&point]), tx, tz))
            };
            heights.insert((x, z), top);
            top
        }
    }

    pub(crate) fn surface_sampler(&self) -> impl FnMut(i32, i32) -> i32 + '_ {
        self.surface_sampler_with(|_, _| None, |_, _| None)
    }

    fn chunk_surface_sampler<'a>(
        &'a self,
        cx: i32,
        cz: i32,
        grid: &'a [[f64; Y_POINTS]; 49],
        heights: &'a [[i32; 18]; 18],
    ) -> impl FnMut(i32, i32) -> i32 + 'a {
        self.surface_sampler_with(
            move |x, z| {
                let (x, z) = (x - cx * 16, z - cz * 16);
                if (-1..=16).contains(&x) && (-1..=16).contains(&z) {
                    Some(heights[(z + 1) as usize][(x + 1) as usize])
                } else {
                    None
                }
            },
            move |x, z| {
                let (x, z) = (x - cx * 16, z - cz * 16);
                if (-4..=20).contains(&x) && (-4..=20).contains(&z) {
                    Some(&grid[((z + 4) / 4 * 7 + (x + 4) / 4) as usize])
                } else {
                    None
                }
            },
        )
    }

    /// Piecewise linear, symmetric approximation of this fBm's cumulative distribution.
    /// Expands the common central values without turning the tails into hard plateaus.
    fn climate_map(v: f64) -> f64 {
        let knots = [
            (-1.0, 0.0),
            (-0.3, 0.005),
            (-0.2, 0.04),
            (-0.15, 0.1),
            (-0.1, 0.2),
            (-0.05, 0.34),
            (0.0, 0.5),
            (0.05, 0.66),
            (0.1, 0.8),
            (0.15, 0.9),
            (0.2, 0.96),
            (0.3, 0.995),
            (1.0, 1.0),
        ];
        for pair in knots.windows(2) {
            let [(a, va), (b, vb)] = [pair[0], pair[1]];
            if v <= b {
                return lerp(((v - a) / (b - a)).clamp(0.0, 1.0), va, vb);
            }
        }
        1.0
    }

    /// Gentler temperature mapping keeps intermediate climate belts broad.
    /// Humidity retains the more even distribution used by `climate_map`.
    fn temperature_map(v: f64) -> f64 {
        let knots = [
            (-1.0, 0.0),
            (-0.3, 0.04),
            (-0.15, 0.2),
            (0.0, 0.5),
            (0.15, 0.8),
            (0.3, 0.96),
            (1.0, 1.0),
        ];
        for pair in knots.windows(2) {
            let [(a, va), (b, vb)] = [pair[0], pair[1]];
            if v <= b {
                return lerp(((v - a) / (b - a)).clamp(0.0, 1.0), va, vb);
            }
        }
        1.0
    }

    #[cfg(test)]
    fn climate_at(&self, x: i32, z: i32, top: i32) -> (f64, f64) {
        match &self.version {
            Version::V1(noise) => self.climate_v1(noise, x, z, top),
            Version::V2(noise) => self.climate_v2(noise, x, z, top),
        }
    }

    fn climate_v1(&self, noise: &NoiseV1, x: i32, z: i32, top: i32) -> (f64, f64) {
        let (x, z) = (x as f64, z as f64);
        let wx = x + 18.0 * noise.warp.sample2(x / 47.0, z / 47.0);
        let wz = z + 18.0 * noise.warp.sample2((x + 791.0) / 47.0, (z - 313.0) / 47.0);
        let temperature =
            (Self::temperature_map(self.temperature.sample2(wx / 3000.0, wz / 3000.0))
                - (top - 80).max(0) as f64 * 0.002)
                .clamp(0.0, 1.0);
        let humidity = Self::climate_map(self.humidity.sample2(wx / 900.0, wz / 900.0));
        (temperature, humidity)
    }

    fn climate_v2(&self, noise: &NoiseV2, x: i32, z: i32, top: i32) -> (f64, f64) {
        let (x, z) = (x as f64, z as f64);
        let wx = x + 20.0 * noise.warp.sample2(x / 50.0, z / 50.0);
        let wz = z + 20.0 * noise.warp.sample2((x + 791.0) / 50.0, (z - 313.0) / 50.0);
        let temperature =
            (Self::temperature_map(self.temperature.sample2(wx / 2600.0, wz / 2600.0))
                - (top - 90).max(0) as f64 * 0.0025)
                .clamp(0.0, 1.0);
        let humidity = Self::climate_map(self.humidity.sample2(wx / 1000.0, wz / 1000.0));
        (temperature, humidity)
    }

    pub(crate) fn biome_for_height(&self, x: i32, z: i32, top: i32) -> BiomeId {
        let noise = match &self.version {
            Version::V1(noise) => noise,
            Version::V2(noise) => {
                return noise.biome_for_height(
                    x,
                    z,
                    top,
                    self.climate_v2(noise, x, z, top),
                    self.biome_generator(),
                );
            }
        };
        let (temperature, humidity) = self.climate_v1(noise, x, z, top);
        let kind = if top < SEA_LEVEL {
            // Cold water can freeze all the way to shore.
            if top >= SEA_LEVEL - 7 && temperature >= 0.38 {
                TerrainKind::Shallows
            } else {
                TerrainKind::Sea
            }
        } else if top <= SEA_LEVEL + BEACH_HEIGHT {
            TerrainKind::Beach
        } else if top >= 122 {
            TerrainKind::Mountain
        } else {
            TerrainKind::Land
        };
        biomes::select(temperature, humidity, kind)
    }

    // Rivers, water and beaches all end below this height range in Terrain2.
    pub(crate) fn v2_dry_kind(top: i32) -> Option<TerrainKind> {
        match top {
            59..=99 => Some(TerrainKind::Land),
            100..=139 => Some(TerrainKind::Highland),
            _ => None,
        }
    }

    pub fn biome_at(&self, x: i32, z: i32) -> BiomeId {
        self.biome_for_height(x, z, self.surface_y(x, z))
    }

    /// Queries the geological surface and biome at a world column.
    pub fn column_info(&self, x: i32, z: i32) -> ColumnInfo {
        let surface_y = self.surface_y(x, z);
        let biome = self.biome_for_height(x, z, surface_y);
        ColumnInfo {
            surface_y,
            biome,
            kind: BIOMES[biome as usize].terrain,
            underwater: surface_y < SEA_LEVEL,
        }
    }

    /// Biomes at the centers of 4x4-block cells, in z-major order (j * 4 + i).
    /// Shares the chunk's 5x5 density lines across all sixteen samples.
    pub fn biome_cells(&self, cx: i32, cz: i32) -> [BiomeId; 16] {
        let grid = self.grid(cx, cz);
        std::array::from_fn(|index| {
            let (i, j) = (index % 4, index / 4);
            let corner = j * 5 + i;
            let line = Self::column(
                [
                    &grid[corner],
                    &grid[corner + 1],
                    &grid[corner + 5],
                    &grid[corner + 6],
                ],
                0.5,
                0.5,
            );
            self.biome_for_height(
                cx * 16 + i as i32 * 4 + 2,
                cz * 16 + j as i32 * 4 + 2,
                self.version_top(&line),
            )
        })
    }

    pub(crate) fn coating(b: &Biome, top: i32, y: i32, steep: bool) -> world::BlockState {
        if top - y > i32::from(b.depth) {
            blocks::STONE
        } else if top < SEA_LEVEL {
            b.underwater
        } else if steep {
            b.slope
        } else if y == top {
            b.surface
        } else {
            b.subsurface
        }
    }

    pub(crate) fn tree_root_material(&self, b: &Biome, x: i32, z: i32, top: i32) -> bool {
        match &self.version {
            Version::V1(_) => {
                matches!(
                    b.surface,
                    blocks::GRASS_BLOCK | blocks::COARSE_DIRT | blocks::SNOW_BLOCK
                ) && Self::coating(b, top, top, false) == b.surface
            }
            Version::V2(noise) => {
                let state = if b.patches.is_empty() {
                    b.surface
                } else {
                    patched(b, noise.patch_value(x, z), b.surface)
                };
                matches!(
                    state,
                    blocks::GRASS_BLOCK
                        | blocks::COARSE_DIRT
                        | blocks::SNOW_BLOCK
                        | blocks::PODZOL
                        | blocks::MOSS_BLOCK
                        | blocks::MUD
                )
            }
        }
    }

    fn grid(&self, cx: i32, cz: i32) -> [[f64; Y_POINTS]; 25] {
        std::array::from_fn(|i| {
            self.density_line(
                cx * 16 + (i % 5) as i32 * CELL_XZ,
                cz * 16 + (i / 5) as i32 * CELL_XZ,
            )
        })
    }

    pub fn generate(&self, cx: i32, cz: i32) -> Chunk {
        self.generate_chunk(cx, cz, true, true, true, Decoration::All)
    }

    /// Baseline for comparing the cost of structures in the terrain benchmark.
    #[doc(hidden)]
    pub fn generate_without_structures(&self, cx: i32, cz: i32) -> Chunk {
        self.generate_chunk(cx, cz, true, true, true, Decoration::Terrain)
    }

    #[cfg(test)]
    pub(crate) fn generate_geology(&self, cx: i32, cz: i32) -> Chunk {
        self.generate_features(cx, cz, false, true, true)
    }

    #[cfg(test)]
    pub(crate) fn generate_features(
        &self,
        cx: i32,
        cz: i32,
        trees: bool,
        caves: bool,
        ores: bool,
    ) -> Chunk {
        self.generate_chunk(cx, cz, trees, caves, ores, Decoration::None)
    }

    fn generate_chunk(
        &self,
        cx: i32,
        cz: i32,
        trees: bool,
        caves: bool,
        ores: bool,
        decorate: Decoration,
    ) -> Chunk {
        // A one-cell halo supplies exact neighbouring column heights for slopes.
        let grid: [[f64; Y_POINTS]; 49] = std::array::from_fn(|i| {
            self.density_line(
                cx * 16 + (i % 7) as i32 * 4 - 4,
                cz * 16 + (i / 7) as i32 * 4 - 4,
            )
        });
        let column = |x: i32, z: i32| {
            let i = ((z + 4).div_euclid(4) * 7 + (x + 4).div_euclid(4)) as usize;
            Self::column(
                [&grid[i], &grid[i + 1], &grid[i + 7], &grid[i + 8]],
                x.rem_euclid(4) as f64 / 4.0,
                z.rem_euclid(4) as f64 / 4.0,
            )
        };
        let heights: [[i32; 18]; 18] = std::array::from_fn(|z| {
            std::array::from_fn(|x| self.version_top(&column(x as i32 - 1, z as i32 - 1)))
        });
        let mut chunk = Chunk::empty(cx, cz);
        // Positive lattice endpoints bound every interpolated density below them.
        // Leave room for the surface coating before filling uniform stone sections.
        let surface_depth = biomes::iter_for(self.biome_generator())
            .map(|(_, b)| i32::from(b.depth))
            .max()
            .unwrap_or(0);
        let lowest = grid
            .iter()
            .enumerate()
            // Halo columns do not bound densities inside this chunk.
            .filter(|(i, _)| (1..=5).contains(&(i % 7)) && (1..=5).contains(&(i / 7)))
            .map(|(_, line)| {
                line.iter().position(|&d| d <= 0.0).unwrap_or(Y_POINTS) as i32 * CELL_Y + MIN_Y
                    - CELL_Y
            })
            .min()
            .unwrap();
        let filled_to = ((lowest - surface_depth).div_euclid(16) * 16).max(MIN_Y + 16);
        for y in ((MIN_Y + 16)..filled_to).step_by(16) {
            chunk.sections[((y - MIN_Y) / 16) as usize] = Section::uniform(blocks::STONE);
        }
        let biomes = self.fill_columns(&mut chunk, &heights, column, filled_to);
        let mut surface = self.chunk_surface_sampler(cx, cz, &grid, &heights);
        let entrances = if caves || trees {
            self.entrances_for_chunk_with_surface(
                cx,
                cz,
                crate::trees::TREE_ENTRANCE_HALO,
                &mut surface,
            )
        } else {
            Vec::new()
        };
        if caves {
            self.caves.carve(&mut chunk, cx, cz, &heights);
            crate::entrances::carve(&entrances, &mut chunk, cx, cz, &heights);
        }
        if ores {
            crate::ores::place(self.seed, &mut chunk, cx, cz);
        }
        let v2 = matches!(self.version, Version::V2(_));
        if ores && v2 {
            Self::place_emeralds(self.seed, &mut chunk, &heights, &biomes);
        }
        if self.wild() && caves && ores {
            self.deepen_rock(&mut chunk);
            self.decorate_caves(&mut chunk, &heights);
            if self.flora() {
                self.place_geode(&mut chunk, &heights);
            }
        }
        let villages = if matches!(decorate, Decoration::All) {
            VillagePlan::for_chunk(self, cx, cz, &mut surface)
        } else {
            VillagePlan::None
        };
        if v2 && decorate.enabled() {
            self.raise_pillars(&mut chunk, &entrances, &villages, &mut surface);
        }
        if trees {
            self.plant_trees(
                &mut chunk,
                cx,
                cz,
                &entrances,
                |x, z| surface(cx * 16 + x, cz * 16 + z),
                |x, z| villages.clears_tree_root(x, z),
            );
        }
        if v2 && decorate.enabled() {
            self.grow_huge_mushrooms(&mut chunk, &entrances, &villages, &mut surface);
            if self.wild() {
                self.grow_bamboo(&mut chunk, &heights, &biomes, &villages);
            }
            self.plant_ground_cover(&mut chunk, &heights, &biomes, &villages);
            if self.wild() {
                self.plant_underwater(&mut chunk, &heights, &biomes);
                self.hang_vines(&mut chunk, &biomes);
            }
            if self.flora() {
                self.plant_flora(&mut chunk, &heights, &biomes, &villages);
            }
        }
        villages.place(self, &mut chunk, cx, cz, &mut surface);
        chunk
    }

    /// Generator 6: stone and stone ores below `DEEPSLATE_TOP` become their
    /// deepslate forms; the layers just above blend by a per-block hash.
    fn deepen_rock(&self, chunk: &mut Chunk) {
        for (i, section) in chunk.sections.iter_mut().enumerate() {
            if MIN_Y + i as i32 * 16 + 15 < DEEPSLATE_TOP {
                section.states.map_values(deepslate_of);
            }
        }
        let (cx, cz) = (i64::from(chunk.cx), i64::from(chunk.cz));
        for y in DEEPSLATE_TOP..DEEPSLATE_TOP + DEEPSLATE_BLEND {
            // Fewer deepslate blocks higher up: 8/9 at the bottom, 1/9 at the top.
            let share =
                f64::from(DEEPSLATE_TOP + DEEPSLATE_BLEND - y) / f64::from(DEEPSLATE_BLEND + 1);
            for z in 0..16 {
                for x in 0..16 {
                    let old = chunk.get(x, y, z);
                    let new = deepslate_of(old);
                    if new != old
                        && lattice(
                            self.seed,
                            cx * 16 + x as i64,
                            cz * 16 + z as i64,
                            DEEPSLATE_SALT ^ (y as u64),
                        ) < share
                    {
                        chunk.set(x, y, z, new);
                    }
                }
            }
        }
    }

    /// Generator 6: dresses cave floors and ceilings by region. Lush caves get
    /// moss, moss carpets and hanging vines; dripstone caves get dripstone and
    /// points; the depths get sculk. Uses only this chunk's columns.
    fn decorate_caves(&self, chunk: &mut Chunk, heights: &[[i32; 18]; 18]) {
        let Version::V2(noise) = &self.version else {
            return;
        };
        let (cx, cz) = (chunk.cx, chunk.cz);
        for z in 0..16usize {
            for x in 0..16usize {
                let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                let (upper, lower) = noise.cave_regions(wx, wz);
                if upper == CaveRegion::Plain && lower == CaveRegion::Plain {
                    continue;
                }
                let ceiling = heights[z + 1][x + 1] - CAVE_DECOR_DEPTH;
                // From the top down, so hanging vines never see their own blocks as air.
                let mut y = ceiling;
                while y > MIN_Y + 1 {
                    // Sections without air need no per-block work.
                    let section = &chunk.sections[((y - MIN_Y) / 16) as usize];
                    if section.states.uniform().is_some_and(|s| s != blocks::AIR) {
                        y = MIN_Y + ((y - MIN_Y) / 16) * 16 - 1;
                        continue;
                    }
                    if chunk.get(x, y, z) != blocks::AIR {
                        y -= 1;
                        continue;
                    }
                    let region = if y < SCULK_TOP { lower } else { upper };
                    if region != CaveRegion::Plain {
                        y = self.decorate_cave_cell(chunk, x, y, z, wx, wz, region);
                    }
                    y -= 1;
                }
            }
        }
    }

    /// Decorates the air cell at (x, y, z) and returns the lowest cell it filled
    /// (y itself when nothing hangs below it).
    #[allow(clippy::too_many_arguments)]
    fn decorate_cave_cell(
        &self,
        chunk: &mut Chunk,
        x: usize,
        y: i32,
        z: usize,
        wx: i32,
        wz: i32,
        region: CaveRegion,
    ) -> i32 {
        use blocks::*;
        let roll = |salt: u64| {
            lattice(
                self.seed,
                i64::from(wx),
                i64::from(wz),
                CAVE_DECOR_SALT ^ salt ^ (y as u64).wrapping_mul(0x9e37_79b9),
            )
        };
        let above = chunk.get(x, y + 1, z);
        let below = chunk.get(x, y - 1, z);
        let (floor, roof) = match region {
            CaveRegion::Lush => (MOSS_BLOCK, MOSS_BLOCK),
            CaveRegion::Dripstone => (DRIPSTONE_BLOCK, DRIPSTONE_BLOCK),
            CaveRegion::Sculk => (SCULK, SCULK),
            CaveRegion::Plain => return y,
        };
        let (floor_share, roof_share) = match region {
            CaveRegion::Lush => (0.85, 0.45),
            CaveRegion::Dripstone => (0.6, 0.6),
            _ => (0.55, 0.2),
        };
        if cave_rock(below) && roll(1) < floor_share {
            chunk.set(x, y - 1, z, floor);
        }
        if cave_rock(above) && roll(2) < roof_share {
            chunk.set(x, y + 1, z, roof);
        }
        let below = chunk.get(x, y - 1, z);
        let above = chunk.get(x, y + 1, z);
        match region {
            CaveRegion::Lush => {
                if blocks::occludes(above) && roll(3) < 0.10 {
                    // 1 to 4 vines; the lowest one is the head.
                    let length = 1 + (roll(4) * 4.0) as i32;
                    let mut bottom = y;
                    while bottom > y - length + 1 && chunk.get(x, bottom - 1, z) == AIR {
                        bottom -= 1;
                    }
                    for vy in bottom + 1..=y {
                        chunk.set(x, vy, z, cave_vine_body());
                    }
                    chunk.set(x, bottom, z, cave_vine_head());
                    return bottom;
                }
                if below == MOSS_BLOCK && roll(5) < 0.25 {
                    chunk.set(x, y, z, MOSS_CARPET);
                }
            }
            CaveRegion::Dripstone => {
                if blocks::occludes(above) && roll(3) < 0.14 {
                    chunk.set(x, y, z, pointed_dripstone_down());
                } else if blocks::occludes(below) && roll(5) < 0.08 {
                    chunk.set(x, y, z, pointed_dripstone_up());
                }
            }
            _ => {}
        }
        y
    }

    /// Single emerald ores in the stone of highland and mountain columns.
    /// Uses only this chunk's columns, so the result does not depend on neighbours.
    fn place_emeralds(
        seed: i64,
        chunk: &mut Chunk,
        heights: &[[i32; 18]; 18],
        biomes: &[[BiomeId; 16]; 16],
    ) {
        let (cx, cz) = (i64::from(chunk.cx), i64::from(chunk.cz));
        for i in 0..EMERALD_TRIES {
            let h = column_hash(seed, cx, cz, EMERALD_SALT.wrapping_add(i));
            let (x, z) = ((h & 15) as usize, ((h >> 4) & 15) as usize);
            if !matches!(
                BIOMES[biomes[z][x] as usize].terrain,
                TerrainKind::Highland | TerrainKind::Mountain
            ) {
                continue;
            }
            // Between y=8 and 12 blocks under the surface.
            let span = heights[z + 1][x + 1] - 12 - 8;
            if span <= 0 {
                continue;
            }
            let y = 8 + ((h >> 8) % span as u64) as i32;
            if chunk.get(x, y, z) == blocks::STONE {
                chunk.set(x, y, z, blocks::EMERALD_ORE);
            }
        }
    }

    /// Free-standing ice spikes and rock spires. Each 8x8 plot holds at most one,
    /// rooted at a column chosen from the seed and the plot only. Every chunk
    /// checks all plots whose pillars can reach it and writes only its own cells,
    /// visiting plots in a fixed order, so chunk order never changes the result.
    fn raise_pillars(
        &self,
        chunk: &mut Chunk,
        entrances: &[crate::entrances::Entrance],
        villages: &VillagePlan,
        surface: &mut impl FnMut(i32, i32) -> i32,
    ) {
        let Version::V2(noise) = &self.version else {
            return;
        };
        let max_chance = biomes::iter_for(3)
            .filter_map(|(_, b)| b.pillars.map(|p| p.chance))
            .fold(0.0, f64::max);
        let (x0, z0) = (chunk.cx * 16, chunk.cz * 16);
        let plots = |lo: i32| {
            (lo - PILLAR_MAX_RADIUS).div_euclid(PILLAR_PLOT)
                ..=(lo + 15 + PILLAR_MAX_RADIUS).div_euclid(PILLAR_PLOT)
        };
        for pz in plots(z0) {
            for px in plots(x0) {
                let h = column_hash(self.seed, i64::from(px), i64::from(pz), PILLAR_SALT);
                let roll = (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64);
                if roll >= max_chance {
                    continue;
                }
                // Keep the root two blocks inside its plot.
                let x = px * PILLAR_PLOT + 2 + (h & 3) as i32;
                let z = pz * PILLAR_PLOT + 2 + ((h >> 2) & 3) as i32;
                if x + PILLAR_MAX_RADIUS < x0
                    || x - PILLAR_MAX_RADIUS > x0 + 15
                    || z + PILLAR_MAX_RADIUS < z0
                    || z - PILLAR_MAX_RADIUS > z0 + 15
                {
                    continue;
                }
                let top = surface(x, z);
                if top <= SEA_LEVEL {
                    continue;
                }
                let b = &BIOMES[self.biome_for_height(x, z, top) as usize];
                let Some(p) = b.pillars else {
                    continue;
                };
                let steep = [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
                    .into_iter()
                    .any(|(nx, nz)| (surface(nx, nz) - top).abs() >= 3);
                if roll >= p.chance || steep || entrances.iter().any(|e| e.contains(x, top, z)) {
                    continue;
                }
                let pick = |range: [u8; 2], bits: u64| {
                    i32::from(range[0]) + (bits % (u64::from(range[1] - range[0]) + 1)) as i32
                };
                let height = pick(p.height, h >> 4);
                let radius = pick(p.radius, h >> 20);
                // The plan's halo covers the village extent plus the pillar's
                // diameter, so all chunks agree whether to omit the pillar.
                if villages.overlaps_decoration(x, z, radius) {
                    continue;
                }
                let band_offset = if p.block.is_none() {
                    (3.0 * noise.band.sample2(x as f64 / 64.0, z as f64 / 64.0)).floor() as i32
                } else {
                    0
                };
                for dy in -2..height {
                    // Full width at the base, narrower above, a single column at the tip.
                    let r = if dy * 20 < height * 7 {
                        radius
                    } else if dy * 4 < height * 3 {
                        (radius - 1).max(0)
                    } else {
                        0
                    };
                    let y = top + 1 + dy;
                    for dz in -r..=r {
                        for dx in -r..=r {
                            if dx * dx + dz * dz > r * r + r {
                                continue;
                            }
                            let (lx, lz) = (x + dx - x0, z + dz - z0);
                            if !(0..16).contains(&lx) || !(0..16).contains(&lz) {
                                continue;
                            }
                            let (lx, lz) = (lx as usize, lz as usize);
                            let old = chunk.get(lx, y, lz);
                            // Anchor into the ground; above it only fill air outside passages.
                            if old == blocks::BEDROCK
                                || (y > top && old != blocks::AIR)
                                || entrances.iter().any(|e| e.contains(x + dx, y, z + dz))
                            {
                                continue;
                            }
                            let state = match p.block {
                                Some(block) => {
                                    let cell = column_hash(
                                        self.seed,
                                        i64::from(x + dx),
                                        i64::from(z + dz),
                                        PILLAR_BLOCK_SALT ^ (y as u64),
                                    );
                                    if lattice_unit(cell) < p.accent_chance {
                                        p.accent
                                    } else {
                                        block
                                    }
                                }
                                None => {
                                    b.bands[(y + band_offset).rem_euclid(b.bands.len() as i32)
                                        as usize]
                                }
                            };
                            chunk.set(lx, y, lz, state);
                        }
                    }
                }
            }
        }
    }

    /// Evaluate every plot that could overhang this chunk, in world order.
    fn grow_huge_mushrooms(
        &self,
        chunk: &mut Chunk,
        entrances: &[crate::entrances::Entrance],
        villages: &VillagePlan,
        surface: &mut impl FnMut(i32, i32) -> i32,
    ) {
        let max_chance = biomes::iter_for(3)
            .filter_map(|(_, b)| b.huge_mushrooms.map(|m| m.chance))
            .fold(0.0, f64::max);
        let (x0, z0) = (chunk.cx * 16, chunk.cz * 16);
        let plots = |lo: i32| {
            (lo - HUGE_MUSHROOM_MAX_RADIUS).div_euclid(HUGE_MUSHROOM_PLOT)
                ..=(lo + 15 + HUGE_MUSHROOM_MAX_RADIUS).div_euclid(HUGE_MUSHROOM_PLOT)
        };
        for pz in plots(z0) {
            for px in plots(x0) {
                let h = column_hash(self.seed, i64::from(px), i64::from(pz), HUGE_MUSHROOM_SALT);
                let roll = lattice_unit(h);
                if roll >= max_chance {
                    continue;
                }
                let x = px * HUGE_MUSHROOM_PLOT + (h & 7) as i32;
                let z = pz * HUGE_MUSHROOM_PLOT + ((h >> 3) & 7) as i32;
                let red = (h >> 6) & 1 == 0;
                let radius = if red { 2 } else { HUGE_MUSHROOM_MAX_RADIUS };
                if !(-radius..16 + radius).contains(&(x - x0))
                    || !(-radius..16 + radius).contains(&(z - z0))
                {
                    continue;
                }
                // Use the entire cap footprint. The village plan covers the
                // cap's diameter beyond the village bounds in every chunk.
                if villages.overlaps_decoration(x, z, radius) {
                    continue;
                }
                let top = surface(x, z);
                if top <= SEA_LEVEL {
                    continue;
                }
                let b = &BIOMES[self.biome_for_height(x, z, top) as usize];
                let Some(m) = b.huge_mushrooms else {
                    continue;
                };
                if roll >= m.chance
                    || [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
                        .into_iter()
                        .any(|(nx, nz)| (surface(nx, nz) - top).abs() >= 3)
                    || entrances.iter().any(|e| e.contains(x, top, z))
                {
                    continue;
                }
                let [min, max] = m.height;
                let height = i32::from(min) + ((h >> 7) % u64::from(max - min + 1)) as i32;
                let cap_y = top + height + 1;
                let mut put = |dx, y, dz, state| {
                    let (lx, lz) = (x + dx - x0, z + dz - z0);
                    if !(0..16).contains(&lx) || !(0..16).contains(&lz) {
                        return;
                    }
                    let (lx, lz) = (lx as usize, lz as usize);
                    let old = chunk.get(lx, y, lz);
                    // The tree pass writes logs and natural leaves, which take precedence.
                    let replaceable = old == blocks::AIR
                        || blocks::info(old).model.is_cross_plant()
                        || old == blocks::PLACED_OAK_LEAVES
                        || matches!(blocks::properties(old), [("persistent", "true")]);
                    if replaceable && !entrances.iter().any(|e| e.contains(x + dx, y, z + dz)) {
                        chunk.set(lx, y, lz, state);
                    }
                };
                for y in top + 1..cap_y {
                    put(0, y, 0, blocks::MUSHROOM_STEM);
                }
                for dz in -radius..=radius {
                    for dx in -radius..=radius {
                        if dx.abs() == radius && dz.abs() == radius {
                            continue;
                        }
                        if !red {
                            put(dx, cap_y, dz, blocks::BROWN_MUSHROOM_BLOCK);
                        } else if dx.abs().max(dz.abs()) < radius {
                            put(dx, cap_y, dz, blocks::RED_MUSHROOM_BLOCK);
                        } else {
                            for y in cap_y - 3..cap_y {
                                put(dx, y, dz, blocks::RED_MUSHROOM_BLOCK);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Generator 6: bamboo stalks in clumps where the patch noise is high (the
    /// same noise lays podzol). The top one or two segments carry leaves.
    fn grow_bamboo(
        &self,
        chunk: &mut Chunk,
        heights: &[[i32; 18]; 18],
        biomes: &[[BiomeId; 16]; 16],
        villages: &VillagePlan,
    ) {
        let Version::V2(noise) = &self.version else {
            return;
        };
        let (stalk, leafy) = (blocks::BAMBOO, blocks::BAMBOO + 1);
        for (z, row) in biomes.iter().enumerate() {
            for (x, &biome) in row.iter().enumerate() {
                let Some(spec) = BIOMES[biome as usize].bamboo else {
                    continue;
                };
                let top = heights[z + 1][x + 1];
                let ground = chunk.get(x, top, z);
                if top <= SEA_LEVEL
                    || blocks::is_bamboo(ground)
                    || !blocks::supports_bamboo(ground)
                    || chunk.get(x, top + 1, z) != blocks::AIR
                {
                    continue;
                }
                let (wx, wz) = (chunk.cx * 16 + x as i32, chunk.cz * 16 + z as i32);
                if villages.overlaps_decoration(wx, wz, 0) {
                    continue;
                }
                let clump = smooth((noise.patch_value(wx, wz) - 0.25) / 0.35);
                let density = (spec.chance * clump * 1.6).min(1.0);
                if lattice(self.seed, i64::from(wx), i64::from(wz), BAMBOO_SALT) >= density {
                    continue;
                }
                let [min, max] = spec.height;
                let hash = column_hash(self.seed, i64::from(wx), i64::from(wz), BAMBOO_HEIGHT_SALT);
                let height = i32::from(min) + (hash % u64::from(max - min + 1)) as i32;
                let mut placed = 0;
                while placed < height {
                    let y = top + 1 + placed;
                    if y >= MIN_Y + HEIGHT - 1 || chunk.get(x, y, z) != blocks::AIR {
                        break;
                    }
                    chunk.set(x, y, z, stalk);
                    placed += 1;
                }
                let leaves = if placed >= 4 { 2 } else { 1 };
                for y in (top + 1 + placed - leaves.min(placed))..=(top + placed) {
                    chunk.set(x, y, z, leafy);
                }
            }
        }
    }

    fn plant_ground_cover(
        &self,
        chunk: &mut Chunk,
        heights: &[[i32; 18]; 18],
        biomes: &[[BiomeId; 16]; 16],
        villages: &VillagePlan,
    ) {
        for (z, row) in biomes.iter().enumerate() {
            for (x, &biome) in row.iter().enumerate() {
                let top = heights[z + 1][x + 1];
                let plants = BIOMES[biome as usize].plants;
                if plants.is_empty()
                    || top <= SEA_LEVEL
                    || top + 1 >= MIN_Y + HEIGHT
                    || chunk.get(x, top + 1, z) != blocks::AIR
                {
                    continue;
                }
                let wx = i64::from(chunk.cx) * 16 + x as i64;
                let wz = i64::from(chunk.cz) * 16 + z as i64;
                if let Some(state) = self.pick_plant(plants, wx, wz, PLANT_SALT) {
                    if !supports_plant(chunk.get(x, top, z), state) {
                        continue;
                    }
                    if blocks::tall_plant_is_upper(state) == Some(false) {
                        if top + 2 >= MIN_Y + HEIGHT
                            || chunk.get(x, top + 2, z) != blocks::AIR
                            || villages.overlaps_decoration(wx as i32, wz as i32, 0)
                        {
                            continue;
                        }
                        chunk.set(x, top + 2, z, state + 1);
                    }
                    chunk.set(x, top + 1, z, state);
                }
            }
        }
    }

    fn pick_plant(
        &self,
        plants: &[biomes::Plant],
        wx: i64,
        wz: i64,
        salt: u64,
    ) -> Option<BlockState> {
        let roll = lattice(self.seed, wx, wz, salt);
        let mut cumulative = 0.0;
        for plant in plants {
            cumulative += plant.chance;
            if roll < cumulative {
                return Some(if let [state] = plant.blocks {
                    *state
                } else {
                    let hash =
                        column_hash(self.seed, wx.div_euclid(8), wz.div_euclid(8), FLOWER_SALT);
                    plant.blocks[(hash % plant.blocks.len() as u64) as usize]
                });
            }
        }
        None
    }

    fn plant_underwater(
        &self,
        chunk: &mut Chunk,
        heights: &[[i32; 18]; 18],
        biomes: &[[BiomeId; 16]; 16],
    ) {
        use blocks::{KELP, KELP_PLANT, WATER};

        for (z, row) in biomes.iter().enumerate() {
            for (x, &biome) in row.iter().enumerate() {
                let top = heights[z + 1][x + 1];
                let b = &BIOMES[biome as usize];
                let root = top + 1;
                let wx = i64::from(chunk.cx) * 16 + x as i64;
                let wz = i64::from(chunk.cz) * 16 + z as i64;
                if b.lily_pads > 0.0
                    && top < SEA_LEVEL
                    && chunk.get(x, SEA_LEVEL, z) == WATER
                    && chunk.get(x, SEA_LEVEL + 1, z) == blocks::AIR
                    && lattice(self.seed, wx, wz, LILY_PAD_SALT) < b.lily_pads
                {
                    chunk.set(x, SEA_LEVEL + 1, z, blocks::LILY_PAD);
                }
                if (b.kelp.is_none() && b.water_plants.is_empty())
                    || root >= SEA_LEVEL
                    || chunk.get(x, root, z) != WATER
                {
                    continue;
                }
                let below = chunk.get(x, top, z);
                if let Some(kelp) = b.kelp {
                    if root <= SEA_LEVEL - 2
                        && blocks::supports_waterlogged_plant(KELP, below)
                        && lattice(self.seed, wx, wz, KELP_SALT) < kelp.chance
                    {
                        let [min, max] = kelp.height;
                        let hash = column_hash(self.seed, wx, wz, KELP_HEIGHT_SALT);
                        let height = i32::from(min) + (hash % u64::from(max - min + 1)) as i32;
                        let limit = (top + height).min(SEA_LEVEL - 2);
                        let mut tip = root;
                        while tip < limit && chunk.get(x, tip + 1, z) == WATER {
                            tip += 1;
                        }
                        for y in root..tip {
                            chunk.set(x, y, z, KELP_PLANT);
                        }
                        chunk.set(x, tip, z, KELP);
                        continue;
                    }
                }
                if !b.water_plants.is_empty() {
                    if let Some(state) = self.pick_plant(b.water_plants, wx, wz, WATER_PLANT_SALT) {
                        if supports_water_plant(below, state) {
                            chunk.set(x, root, z, state);
                        }
                    }
                }
            }
        }
    }

    fn plant_flora(
        &self,
        chunk: &mut Chunk,
        heights: &[[i32; 18]; 18],
        biomes: &[[BiomeId; 16]; 16],
        villages: &VillagePlan,
    ) {
        use blocks::*;

        let Version::V2(noise) = &self.version else {
            return;
        };
        let (x0, z0) = (chunk.cx * 16, chunk.cz * 16);
        let mut stalks = Vec::new();
        let mut cacti = Vec::new();
        for (z, row) in biomes.iter().enumerate() {
            for (x, &biome) in row.iter().enumerate() {
                let b = &BIOMES[biome as usize];
                let top = heights[z + 1][x + 1];
                let root = top + 1;
                let (wx, wz) = (x0 + x as i32, z0 + z as i32);
                let roll = |salt| lattice(self.seed, i64::from(wx), i64::from(wz), salt);
                if top < SEA_LEVEL {
                    if b.coral_fans > 0.0
                        && chunk.get(x, root, z) == WATER
                        && roll(CORAL_FAN_SALT) < b.coral_fans
                    {
                        let below = chunk.get(x, top, z);
                        let color = match below {
                            TUBE_CORAL_BLOCK..=HORN_CORAL_BLOCK => below - TUBE_CORAL_BLOCK,
                            SAND => (5.0 * roll(CORAL_COLOR_SALT)).floor() as BlockState,
                            _ => continue,
                        };
                        chunk.set(x, root, z, TUBE_CORAL_FAN + color);
                    }
                    continue;
                }
                if root >= MIN_Y + HEIGHT
                    || chunk.get(x, root, z) != AIR
                    || villages.overlaps_decoration(wx, wz, 0)
                {
                    continue;
                }

                let below = chunk.get(x, top, z);
                if !b.flora_plants.is_empty() {
                    if let Some(mut plant) = self.pick_plant(
                        b.flora_plants,
                        i64::from(wx),
                        i64::from(wz),
                        FLORA_PLANT_SALT,
                    ) {
                        if plant == SWEET_BERRY_BUSH {
                            plant += (4.0 * roll(BERRY_AGE_SALT)).floor() as BlockState;
                            // A berry bush in snowy spruce roots in the soil
                            // immediately beneath the snow surface.
                            if below == SNOW_BLOCK && chunk.get(x, top - 1, z) == DIRT {
                                chunk.set(x, top, z, DIRT);
                                chunk.set(x, root, z, plant);
                                continue;
                            }
                        }
                        if plant_floor_support(plant, below)
                            .unwrap_or_else(|| supports_plant(below, plant))
                        {
                            if tall_plant_is_upper(plant) == Some(false) {
                                if root + 1 < MIN_Y + HEIGHT && chunk.get(x, root + 1, z) == AIR {
                                    chunk.set(x, root, z, plant);
                                    chunk.set(x, root + 1, z, plant + 1);
                                    continue;
                                }
                            } else {
                                chunk.set(x, root, z, plant);
                                continue;
                            }
                        }
                    }
                }

                if matches!(below, GRASS_BLOCK | MOSS_BLOCK | DIRT) {
                    let tree = (2..=13).contains(&x)
                        && (2..=13).contains(&z)
                        && roll(AZALEA_TREE_SALT) < 0.004;
                    let bush = roll(AZALEA_BUSH_SALT) < 0.010;
                    if (tree || bush) && noise.is_lush(wx, wz) {
                        if tree
                            && root + 2 < MIN_Y + HEIGHT
                            && !villages.overlaps_decoration(wx, wz, 2)
                            && (root + 1..=root + 2).all(|y| {
                                let state = chunk.get(x, y, z);
                                state == AIR || is_leaves(state)
                            })
                        {
                            self.grow_azalea_tree(chunk, x, root, z);
                            continue;
                        }
                        if bush {
                            let state = if roll(AZALEA_FLOWER_SALT) < 0.30 {
                                FLOWERING_AZALEA
                            } else {
                                AZALEA
                            };
                            chunk.set(x, root, z, state);
                            continue;
                        }
                    }
                }

                if !b.ground_cover.is_empty()
                    && plant_floor_support(LEAF_LITTER, below) == Some(true)
                {
                    let clump = smooth((noise.patch_value(wx, wz) - 0.35) / 0.30);
                    let draw = roll(GROUND_COVER_SALT);
                    let mut cumulative = 0.0;
                    for cover in b.ground_cover {
                        cumulative += cover.chance * clump;
                        if draw < cumulative {
                            chunk.set(x, root, z, cover.block);
                            break;
                        }
                    }
                    if chunk.get(x, root, z) != AIR {
                        continue;
                    }
                }

                // Surface water sources reach only sea level.
                if top == SEA_LEVEL
                    && b.precipitation != biomes::Precipitation::Snow
                    && plant_floor_support(SUGAR_CANE, below) == Some(true)
                    && roll(SUGAR_CANE_SALT) < 0.20
                {
                    stalks.push((
                        x,
                        root,
                        z,
                        1 + (3.0 * roll(SUGAR_HEIGHT_SALT)).floor() as i32,
                    ));
                }
                if let Some(cactus) = b.cactus {
                    if matches!(below, SAND | RED_SAND)
                        && (1..=14).contains(&x)
                        && (1..=14).contains(&z)
                        && roll(CACTUS_SALT) < cactus.chance
                        && !villages.overlaps_decoration(wx, wz, 1)
                    {
                        let [min, max] = cactus.height;
                        let height = i32::from(min)
                            + (f64::from(max - min + 1) * roll(CACTUS_HEIGHT_SALT)).floor() as i32;
                        let flower = roll(CACTUS_FLOWER_SALT) < cactus.flower;
                        cacti.push((x, root, z, height, flower));
                    }
                }
            }
        }

        // Fans can use water at sea level. Check the surviving sources before
        // growing cane, and grow cacti last so nothing fills their side clearance.
        for (x, root, z, height) in stalks {
            if local_neighbors(x, z).any(|(nx, nz)| {
                chunk.get(nx, root - 1, nz) == WATER
                    && !villages.overlaps_decoration(x0 + nx as i32, z0 + nz as i32, 0)
            }) {
                for y in root..(root + height).min(MIN_Y + HEIGHT) {
                    if chunk.get(x, y, z) != AIR {
                        break;
                    }
                    chunk.set(x, y, z, SUGAR_CANE);
                }
            }
        }
        for (x, root, z, height, flower) in cacti {
            let mut tip = root;
            while tip < (root + height).min(MIN_Y + HEIGHT)
                && chunk.get(x, tip, z) == AIR
                && local_neighbors(x, z).all(|(nx, nz)| chunk.get(nx, tip, nz) == AIR)
            {
                chunk.set(x, tip, z, CACTUS);
                tip += 1;
            }
            if flower
                && tip > root
                && tip < MIN_Y + HEIGHT
                && chunk.get(x, tip, z) == AIR
                && local_neighbors(x, z).all(|(nx, nz)| chunk.get(nx, tip, nz) != CACTUS)
            {
                chunk.set(x, tip, z, CACTUS_FLOWER);
            }
        }
    }

    fn grow_azalea_tree(&self, chunk: &mut Chunk, x: usize, root: i32, z: usize) {
        use blocks::*;
        for y in root..=root + 2 {
            chunk.set(x, y, z, OAK_LOG);
        }
        let (x0, z0) = (i64::from(chunk.cx) * 16, i64::from(chunk.cz) * 16);
        for y in root + 1..=root + 2 {
            for lz in z - 2..=z + 2 {
                for lx in x - 2..=x + 2 {
                    if (lx.abs_diff(x) == 2 && lz.abs_diff(z) == 2) || chunk.get(lx, y, lz) != AIR {
                        continue;
                    }
                    let salt = AZALEA_LEAF_SALT ^ (y as u64).wrapping_mul(0x9e37_79b9);
                    let state = if lattice(self.seed, x0 + lx as i64, z0 + lz as i64, salt) < 0.25 {
                        FLOWERING_AZALEA_LEAVES
                    } else {
                        AZALEA_LEAVES
                    };
                    chunk.set(lx, y, lz, state);
                }
            }
        }
    }

    fn place_geode(&self, chunk: &mut Chunk, heights: &[[i32; 18]; 18]) {
        use blocks::*;

        let (x0, z0) = (i64::from(chunk.cx) * 16, i64::from(chunk.cz) * 16);
        let draw = |salt| lattice(self.seed, x0, z0, salt);
        if draw(GEODE_SALT) >= 1.0 / 24.0 {
            return;
        }
        let cx = 5 + (6.0 * draw(GEODE_X_SALT)).floor() as usize;
        let cz = 5 + (6.0 * draw(GEODE_Z_SALT)).floor() as usize;
        let cy = -40 + (65.0 * draw(GEODE_Y_SALT)).floor() as i32;

        // Check the whole sphere before writing so the geode cannot remove a decoration's support.
        let mut cells = Vec::new();
        for z in cz - 4..=cz + 4 {
            for x in cx - 4..=cx + 4 {
                let dx = x as f64 - cx as f64;
                let dz = z as f64 - cz as f64;
                let horizontal = dx * dx + dz * dz;
                for y in cy - 4..=cy + 4 {
                    let dy = f64::from(y - cy);
                    let distance_sq = horizontal + dy * dy;
                    if distance_sq > 4.5 * 4.5 {
                        continue;
                    }
                    if y >= heights[z + 1][x + 1] - 8 {
                        return;
                    }
                    let before = chunk.get(x, y, z);
                    if cave_rock(before)
                        || matches!(
                            before,
                            AIR | COAL_ORE
                                | COPPER_ORE
                                | IRON_ORE
                                | GOLD_ORE
                                | DIAMOND_ORE
                                | EMERALD_ORE
                                | DEEPSLATE_COAL_ORE
                                ..=DEEPSLATE_EMERALD_ORE
                        )
                    {
                        cells.push((x, y, z, distance_sq));
                    } else if !matches!(before, MOSS_BLOCK | DRIPSTONE_BLOCK | SCULK) {
                        return;
                    }
                }
            }
        }
        let roll = |x: usize, y: i32, z: usize, salt| {
            lattice(
                self.seed,
                x0 + x as i64,
                z0 + z as i64,
                salt ^ (y as u64).wrapping_mul(0x9e37_79b9),
            )
        };
        for &(x, y, z, d) in &cells {
            let state = if d <= 2.5 * 2.5 {
                AIR
            } else if d <= 3.5 * 3.5 {
                if roll(x, y, z, GEODE_BUDDING_SALT) < 0.10 {
                    BUDDING_AMETHYST
                } else {
                    AMETHYST_BLOCK
                }
            } else {
                CALCITE
            };
            chunk.set(x, y, z, state);
        }
        for (x, y, z, d) in cells {
            if d <= 2.5 * 2.5
                && chunk.get(x, y - 1, z) == BUDDING_AMETHYST
                && roll(x, y, z, GEODE_BUD_SALT) < 0.50
            {
                let size = (4.0 * roll(x, y, z, GEODE_BUD_SIZE_SALT)).floor() as BlockState;
                chunk.set(x, y, z, SMALL_AMETHYST_BUD + size);
            }
        }
    }

    fn hang_vines(&self, chunk: &mut Chunk, biomes: &[[BiomeId; 16]; 16]) {
        let chances = biomes.map(|row| row.map(|biome| BIOMES[biome as usize].vines));
        if !chances.iter().flatten().any(|&chance| chance > 0.0) {
            return;
        }
        // Consider higher leaves first, so their drapes can use the air below.
        for section in (0..chunk.sections.len()).rev() {
            if chunk.sections[section].states.uniform().is_some() {
                continue;
            }
            let base = MIN_Y + section as i32 * 16;
            for y in (base..base + 16).rev() {
                for (z, row) in chances.iter().enumerate() {
                    for (x, &chance) in row.iter().enumerate() {
                        if chance == 0.0 || !blocks::is_leaves(chunk.get(x, y, z)) {
                            continue;
                        }
                        for (face, [dx, _, dz]) in
                            blocks::FACE_NORMALS.iter().copied().enumerate().skip(2)
                        {
                            let (nx, nz) = (x as i32 - dx, z as i32 - dz);
                            if !(0..16).contains(&nx) || !(0..16).contains(&nz) {
                                continue;
                            }
                            let (nx, nz) = (nx as usize, nz as usize);
                            if chunk.get(nx, y, nz) != blocks::AIR {
                                continue;
                            }
                            let wx = i64::from(chunk.cx) * 16 + nx as i64;
                            let wz = i64::from(chunk.cz) * 16 + nz as i64;
                            let salt = VINE_SALT ^ (y as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                            let hash = column_hash(self.seed, wx, wz, salt);
                            let roll = (hash >> 11) as f64 * (1.0 / (1u64 << 53) as f64);
                            if roll < chance {
                                let state = blocks::vine_state(face);
                                for vy in ((y - 1 - (hash & 3) as i32).max(MIN_Y)..=y).rev() {
                                    if chunk.get(nx, vy, nz) != blocks::AIR {
                                        break;
                                    }
                                    chunk.set(nx, vy, nz, state);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn fill_columns(
        &self,
        chunk: &mut Chunk,
        heights: &[[i32; 18]; 18],
        column: impl Fn(i32, i32) -> [f64; Y_POINTS],
        filled_to: i32,
    ) -> [[BiomeId; 16]; 16] {
        let (cx, cz) = (chunk.cx, chunk.cz);
        let mut biomes = [[0; 16]; 16];
        for (z, row) in biomes.iter_mut().enumerate() {
            for (x, biome) in row.iter_mut().enumerate() {
                let line = column(x as i32, z as i32);
                let top = heights[z + 1][x + 1];
                let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                *biome = self.biome_for_height(wx, wz, top);
                let b = &BIOMES[*biome as usize];
                let steep = [
                    heights[z + 1][x],
                    heights[z + 1][x + 2],
                    heights[z][x + 1],
                    heights[z + 2][x + 1],
                ]
                .iter()
                .any(|&h| (h - top).abs() >= 3);
                if let Version::V2(noise) = &self.version {
                    let surface = SurfaceV2::new(noise, b, wx, wz, top, steep, self.wild());
                    Self::fill_column(chunk, (x, z), &line, top, filled_to, surface.ice, |y| {
                        surface.coating(b.depth, top, y, steep)
                    });
                    for y in SEA_LEVEL + 1..=SEA_LEVEL + surface.floe_height {
                        if chunk.get(x, y, z) == blocks::AIR {
                            chunk.set(x, y, z, blocks::PACKED_ICE);
                        }
                    }
                } else {
                    let ice = if b.freeze { blocks::ICE } else { blocks::WATER };
                    Self::fill_column(chunk, (x, z), &line, top, filled_to, ice, |y| {
                        Self::coating(b, top, y, steep)
                    });
                }
            }
        }
        biomes
    }

    fn fill_column(
        chunk: &mut Chunk,
        (x, z): (usize, usize),
        line: &[f64; Y_POINTS],
        top: i32,
        filled_to: i32,
        ice: BlockState,
        coat: impl Fn(i32) -> BlockState,
    ) {
        chunk.set(x, MIN_Y, z, blocks::BEDROCK);
        for y in (MIN_Y + 1..MIN_Y + 16).chain(filled_to..=top.max(SEA_LEVEL)) {
            let state = if Self::solid(line, y) {
                coat(y)
            } else if y == SEA_LEVEL {
                ice
            } else if y < SEA_LEVEL {
                blocks::WATER
            } else {
                blocks::AIR
            };
            if state != blocks::AIR {
                chunk.set(x, y, z, state);
            }
        }
    }

    pub fn spawn_point(&self) -> [i32; 3] {
        let mut radius = SPAWN_RADIUS;
        loop {
            if let Some(point) = self.find_spawn(radius) {
                return point;
            }
            radius *= 2;
        }
    }

    fn find_spawn(&self, radius: i32) -> Option<[i32; 3]> {
        for r in (0..=radius).step_by(SPAWN_STEP as usize) {
            for z in (-r..=r).step_by(SPAWN_STEP as usize) {
                for x in (-r..=r).step_by(SPAWN_STEP as usize) {
                    if x != -r && x != r && z != -r && z != r {
                        continue;
                    }
                    let y = self.surface_y(x, z);
                    if y > SEA_LEVEL {
                        let chunk = self.generate(x.div_euclid(16), z.div_euclid(16));
                        let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
                        let air_end = match self.version {
                            Version::V1(_) => y + 3,
                            Version::V2(_) => MIN_Y + HEIGHT,
                        };
                        if blocks::info(chunk.get(lx, y, lz)).solid
                            && (y + 1..air_end).all(|air_y| chunk.get(lx, air_y, lz) == blocks::AIR)
                        {
                            return Some([x, y + 1, z]);
                        }
                    }
                }
            }
        }
        None
    }
}

/// FNV-1a of central and widely spaced chunk block IDs; independent of palettes.
pub fn terrain_fingerprint(seed: i64) -> u64 {
    fingerprint(&TerrainGenerator::new(seed))
}

/// FNV-1a of Terrain2 biomes and blocks, including a coated entrance.
pub fn terrain2_fingerprint(seed: i64) -> u64 {
    fingerprint(&TerrainGenerator::for_generator(Generator::Terrain2, seed).unwrap())
}

/// FNV-1a of generator 4, including the nearest #150 village.
pub fn villages_fingerprint(seed: i64) -> u64 {
    fingerprint(&TerrainGenerator::for_generator(Generator::Terrain2Villages, seed).unwrap())
}

/// FNV-1a of generator 5, including the nearest redesigned village.
pub fn villages2_fingerprint(seed: i64) -> u64 {
    fingerprint(&TerrainGenerator::for_generator(Generator::Terrain2VillagesV2, seed).unwrap())
}

/// FNV-1a of generator 6 over the same chunks as `villages2_fingerprint`.
pub fn wild_fingerprint(seed: i64) -> u64 {
    fingerprint(&TerrainGenerator::for_generator(Generator::Terrain2Wild, seed).unwrap())
}

/// FNV-1a of generator 7 over the same chunks as `wild_fingerprint`.
pub fn flora_fingerprint(seed: i64) -> u64 {
    fingerprint(&TerrainGenerator::for_generator(Generator::Terrain2Flora, seed).unwrap())
}

fn fingerprint(terrain: &TerrainGenerator) -> u64 {
    let mut hash = Fnv64::new();
    // Central 5x5 plus 24 spaced probes include ocean floors and mountain caps.
    let mut probes = Vec::new();
    for spacing in [1, 32] {
        for gz in -2..=2 {
            for gx in -2..=2 {
                if spacing != 32 || gx != 0 || gz != 0 {
                    probes.push((gx * spacing, gz * spacing));
                }
            }
        }
    }
    if matches!(terrain.version, Version::V2(_)) {
        // Seed 2026 has a passage through a podzol column here.
        let entrance = (15, -2);
        if !probes.contains(&entrance) {
            probes.push(entrance);
        }
    }
    let nearest = match terrain.generator() {
        Generator::Terrain2Villages => village_v1::nearest_village(terrain),
        g if g.has_villages2() => village::nearest_village(terrain),
        _ => None,
    };
    if let Some([x, _, z]) = nearest {
        let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
        for dz in -2_i32..=2 {
            for dx in -2_i32..=2 {
                if dx.abs() + dz.abs() <= 2 && !probes.contains(&(cx + dx, cz + dz)) {
                    probes.push((cx + dx, cz + dz));
                }
            }
        }
    }
    for (cx, cz) in probes {
        hash_chunk(&mut hash, terrain, cx, cz);
    }
    hash.finish()
}

fn hash_chunk(hash: &mut Fnv64, terrain: &TerrainGenerator, cx: i32, cz: i32) {
    let chunk = terrain.generate(cx, cz);
    for z in 0..16 {
        for x in 0..16 {
            hash.u16(terrain.biome_at(cx * 16 + x, cz * 16 + z));
        }
    }
    for y in MIN_Y..320 {
        for z in 0..16 {
            for x in 0..16 {
                hash.u16(chunk.get(x, y, z));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        caves::{Caves, CAVE_WATER_LEVEL},
        generate, spawn_point, surface_y, Generator,
    };

    const V2_SEEDS: [i64; 3] = [0, 2026, -71];

    fn terrain2(seed: i64) -> TerrainGenerator {
        TerrainGenerator::for_generator(Generator::Terrain2, seed).unwrap()
    }

    #[test]
    fn terrain2_entry_points_and_seed_variation() {
        let gen = Generator::from_id(3);
        let t = terrain2(2026);
        assert_eq!(gen, Generator::Terrain2);
        assert_eq!(t.generator(), gen);
        let with_villages = Generator::from_id(4);
        assert_eq!(with_villages, Generator::Terrain2Villages);
        let with_villages2 = Generator::from_id(5);
        assert_eq!(with_villages2, Generator::Terrain2VillagesV2);
        assert_eq!(Generator::from_id(6), Generator::Terrain2Wild);
        assert_eq!(Generator::from_id(7), Generator::Terrain2Flora);
        assert_eq!(Generator::default(), Generator::Terrain2Flora);
        for generator in [
            with_villages,
            with_villages2,
            Generator::Terrain2Wild,
            Generator::Terrain2Flora,
        ] {
            assert!(generator.is_terrain() && generator.has_villages());
            let village_terrain = TerrainGenerator::for_generator(generator, 2026).unwrap();
            assert_eq!(village_terrain.generator(), generator);
        }
        assert!(!gen.has_villages() && !with_villages.has_villages2());
        assert_eq!(TerrainGenerator::new(2026).generator(), Generator::Terrain);
        assert_eq!(Generator::from_id(u32::MAX), Generator::DebugHills);
        for gen in [Generator::Flat, Generator::DebugHills] {
            assert!(!gen.is_terrain());
            assert!(TerrainGenerator::for_generator(gen, 2026).is_none());
        }
        assert!(gen.is_terrain() && Generator::Terrain.is_terrain());
        for (cx, cz) in [(-1, -1), (17, -33)] {
            let chunk = t.generate(cx, cz);
            assert_eq!(chunk, generate(gen, 2026, cx, cz));
            assert_ne!(chunk, generate(gen, 2027, cx, cz));
            let cells = crate::biome_cells(gen, 2026, cx, cz);
            assert_eq!(cells, t.biome_cells(cx, cz));
            for generator in [with_villages, with_villages2] {
                assert_eq!(cells, crate::biome_cells(generator, 2026, cx, cz));
            }
            for (i, id) in cells.into_iter().enumerate() {
                let x = cx * 16 + (i % 4) as i32 * 4 + 2;
                let z = cz * 16 + (i / 4) as i32 * 4 + 2;
                assert_eq!(id, crate::biome_at(gen, 2026, x, z));
                assert_eq!(surface_y(gen, 2026, x, z), t.surface_y(x, z));
                for generator in [with_villages, with_villages2] {
                    assert_eq!(id, crate::biome_at(generator, 2026, x, z));
                    assert_eq!(surface_y(generator, 2026, x, z), t.surface_y(x, z));
                }
            }
        }

        let [x, y, z] = spawn_point(gen, 2026);
        assert_eq!([x, y, z], t.spawn_point());
        assert_eq!(y - 1, t.surface_y(x, z));
        assert!(y > SEA_LEVEL + 1);
        let chunk = t.generate(x.div_euclid(16), z.div_euclid(16));
        let (x, z) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
        assert!(blocks::info(chunk.get(x, y - 1, z)).solid);
        assert_eq!(chunk.get(x, y, z), blocks::AIR);
        assert_eq!(chunk.get(x, y + 1, z), blocks::AIR);
    }

    #[test]
    fn terrain2_grid_edges_and_geological_surfaces_match() {
        let mut wet = 0;
        let mut dry = 0;
        for seed in V2_SEEDS {
            let t = terrain2(seed);
            for (cx, cz) in [(-1, -2), (0, 0), (31, -32)] {
                let grid = t.grid(cx, cz);
                let east = t.grid(cx + 1, cz);
                let south = t.grid(cx, cz + 1);
                for i in 0..5 {
                    assert_eq!(grid[i * 5 + 4], east[i * 5]);
                    assert_eq!(grid[20 + i], south[i]);
                }

                // Measure the geological surface before caves, entrances and trees.
                let chunk = t.generate_features(cx, cz, false, false, false);
                for z in 0..16 {
                    for x in 0..16 {
                        let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                        let top = t.surface_y(wx, wz);
                        let line = terrain_column(&t, wx, wz);
                        let scanned_top = (0..=247)
                            .rev()
                            .find(|&y| TerrainGenerator::solid(&line, y))
                            .unwrap();
                        assert_eq!(top, scanned_top);
                        assert_eq!(chunk.get(x, MIN_Y, z), blocks::BEDROCK);
                        assert!(blocks::info(chunk.get(x, top, z)).solid);
                        if top < SEA_LEVEL {
                            wet += 1;
                            let b = &BIOMES[t.biome_for_height(wx, wz, top) as usize];
                            let state = chunk.get(x, top, z);
                            assert!(
                                state == b.underwater || b.patches.iter().any(|p| p.block == state)
                            );
                            for y in top + 1..SEA_LEVEL {
                                assert_eq!(chunk.get(x, y, z), blocks::WATER);
                            }
                            assert!(match chunk.get(x, SEA_LEVEL, z) {
                                blocks::WATER => !b.freeze,
                                blocks::ICE => b.freeze,
                                blocks::PACKED_ICE => b.ice_floes,
                                _ => false,
                            });
                        } else {
                            dry += 1;
                            assert_eq!(chunk.get(x, top + 1, z), blocks::AIR);
                        }
                    }
                }
            }
        }
        assert!(wet > 0 && dry > 0);
    }

    #[test]
    fn village_chunk_surface_sampler_matches_geological_queries() {
        for seed in V2_SEEDS {
            let terrain = terrain2(seed);
            for (cx, cz) in [(-1, 0), (29, -40), (-71, 17)] {
                let grid = std::array::from_fn(|i| {
                    terrain.density_line(
                        cx * 16 + (i % 7) as i32 * 4 - 4,
                        cz * 16 + (i / 7) as i32 * 4 - 4,
                    )
                });
                let heights = std::array::from_fn(|z| {
                    std::array::from_fn(|x| {
                        let (x, z) = (cx * 16 + x as i32 - 1, cz * 16 + z as i32 - 1);
                        terrain.version_top(&terrain_column(&terrain, x, z))
                    })
                });
                let mut sample = terrain.chunk_surface_sampler(cx, cz, &grid, &heights);
                for dz in -23..=39 {
                    for dx in -23..=39 {
                        let (x, z) = (cx * 16 + dx, cz * 16 + dz);
                        assert_eq!(
                            sample(x, z),
                            terrain.surface_y(x, z),
                            "seed {seed}, ({x}, {z})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn terrain2_height_and_river_distribution() {
        const SAMPLES: usize = 64 * 64;
        for seed in V2_SEEDS {
            let t = terrain2(seed);
            let (mut sea, mut river_on_land) = (0, 0);
            let (mut min, mut max) = (i32::MAX, i32::MIN);
            for z in (-2048..2048).step_by(64) {
                for x in (-2048..2048).step_by(64) {
                    let top = t.surface_y(x, z);
                    min = min.min(top);
                    max = max.max(top);
                    if top < SEA_LEVEL {
                        sea += 1;
                    } else {
                        let id = t.biome_for_height(x, z, top);
                        river_on_land +=
                            usize::from(BIOMES[id as usize].terrain == TerrainKind::River);
                    }
                }
            }
            let land = SAMPLES - sea;
            eprintln!(
                "terrain2 seed={seed}: sea={sea}/{SAMPLES} ({:.4}%), height={min}..={max}, river on land={river_on_land}/{land} ({:.4}%)",
                sea as f64 * 100.0 / SAMPLES as f64,
                river_on_land as f64 * 100.0 / land as f64,
            );
            assert!(
                (15 * SAMPLES..=65 * SAMPLES).contains(&(sea * 100)),
                "seed={seed}"
            );
            assert!(
                min >= 10 && (151..=250).contains(&max),
                "seed={seed}: {min}..={max}"
            );
            assert!(
                river_on_land * 1000 >= 3 * land,
                "seed={seed}: {river_on_land}/{land}"
            );
        }
    }

    #[test]
    fn terrain2_visits_every_registered_biome() {
        let mut counts = [0usize; BIOMES.len()];
        for seed in V2_SEEDS {
            let t = terrain2(seed);
            for z in (-8192..8192).step_by(32) {
                for x in (-8192..8192).step_by(32) {
                    let id = t.biome_at(x, z) as usize;
                    assert_eq!(BIOMES[id].generator, 3);
                    counts[id] += 1;
                }
            }
        }
        let missing: Vec<_> = biomes::iter_for(3)
            .filter_map(|(id, b)| (counts[id as usize] == 0).then_some(b.name))
            .collect();
        assert!(missing.is_empty(), "missing biomes: {missing:?}");
    }

    #[test]
    fn wild_visits_its_own_biomes() {
        // Generator 6 adds biomes on top of generator 3's; check the additions
        // appear and nothing outside the two sets is chosen.
        let mut counts = [0usize; BIOMES.len()];
        for seed in V2_SEEDS {
            let t = TerrainGenerator::for_generator(Generator::Terrain2Wild, seed).unwrap();
            for z in (-8192..8192).step_by(64) {
                for x in (-8192..8192).step_by(64) {
                    let id = t.biome_at(x, z) as usize;
                    assert!(matches!(BIOMES[id].generator, 3 | 6));
                    counts[id] += 1;
                }
            }
        }
        let missing: Vec<_> = biomes::iter_for(6)
            .filter(|(_, b)| b.generator == 6)
            .filter_map(|(id, b)| (counts[id as usize] == 0).then_some(b.name))
            .collect();
        assert!(missing.is_empty(), "missing biomes: {missing:?}");
    }

    #[test]
    fn terrain2_mushroom_isles_are_surrounded_by_sea() {
        for (seed, x, z) in [(0, 160, -3616), (2026, -4992, 5376), (-71, 3360, -7488)] {
            let t = terrain2(seed);
            let center = t.column_info(x, z);
            assert_eq!(center.biome, biomes::MUSHROOM_ISLE);
            assert!(center.surface_y > SEA_LEVEL);
            let radius = 160;
            for d in (-radius..=radius).step_by(8) {
                for (nx, nz) in [
                    (x + d, z - radius),
                    (x + d, z + radius),
                    (x - radius, z + d),
                    (x + radius, z + d),
                ] {
                    assert!(t.column_info(nx, nz).underwater, "seed={seed}: {nx},{nz}");
                }
            }
        }
    }

    #[test]
    fn terrain2_hot_and_cold_neighbours_are_rare() {
        let hot = |b: &Biome| {
            matches!(
                b.name,
                "dune_waste"
                    | "amber_savanna"
                    | "amber_plateau"
                    | "red_mesa"
                    | "verdant_tangle"
                    | "warm_lagoon"
                    | "spire_badlands"
                    | "mesa_woods"
                    | "sparse_tangle"
            )
        };
        let cold = |b: &Biome| {
            matches!(
                b.name,
                "tundra_flat"
                    | "snowy_spruce"
                    | "frost_tops"
                    | "snow_peaks"
                    | "floe_sea"
                    | "ice_basin"
                    | "ice_river"
                    | "pebble_shore"
                    | "spike_field"
                    | "sharp_crest"
            )
        };
        let land_or_beach = |b: &Biome| matches!(b.terrain, TerrainKind::Land | TerrainKind::Beach);
        for seed in V2_SEEDS {
            let t = terrain2(seed);
            let grid: Vec<_> = (-128..128)
                .flat_map(|z| {
                    let t = &t;
                    (-128..128).map(move |x| &BIOMES[t.biome_at(x * 16, z * 16) as usize])
                })
                .collect();
            let (mut pairs, mut abrupt, mut all_abrupt) = (0, 0, 0);
            for z in 0..256 {
                for x in 0..256 {
                    let a = grid[z * 256 + x];
                    for (nx, nz) in [(x + 1, z), (x, z + 1)] {
                        if nx >= 256 || nz >= 256 {
                            continue;
                        }
                        let b = grid[nz * 256 + nx];
                        let opposite = (hot(a) && cold(b)) || (cold(a) && hot(b));
                        all_abrupt += usize::from(opposite);
                        if a.terrain != TerrainKind::Mountain
                            && b.terrain != TerrainKind::Mountain
                            && (land_or_beach(a) || land_or_beach(b))
                        {
                            pairs += 1;
                            abrupt += usize::from(opposite);
                        }
                    }
                }
            }
            let all_pairs = 2 * 256 * 255;
            eprintln!(
                "terrain2 climate seed={seed}: {abrupt}/{pairs} ({:.4}%), all pairs {all_abrupt}/{all_pairs} ({:.4}%)",
                abrupt as f64 * 100.0 / pairs as f64,
                all_abrupt as f64 * 100.0 / all_pairs as f64,
            );
            assert!(pairs > 10000);
            assert!(abrupt * 200 <= pairs, "seed={seed}: {abrupt}/{pairs}");
            assert!(
                all_abrupt * 200 <= all_pairs,
                "seed={seed}: {all_abrupt}/{all_pairs}"
            );
        }
    }

    #[test]
    fn terrain2_surface_recipes_appear_in_generated_chunks() {
        let t = terrain2(0);
        let Version::V2(noise) = &t.version else {
            unreachable!()
        };
        for (name, cx, cz) in [
            ("red_mesa", -483, -514),
            ("floe_sea", -334, -514),
            ("spruce_reach", -394, -514),
            ("deep_basin", 90, -514),
        ] {
            let chunk = t.generate(cx, cz);
            let mut found = false;
            for z in 0..16 {
                for x in 0..16 {
                    let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                    let top = t.surface_y(wx, wz);
                    let b = &BIOMES[t.biome_for_height(wx, wz, top) as usize];
                    if b.name != name {
                        continue;
                    }
                    match name {
                        "red_mesa" => {
                            let offset = (3.0
                                * noise.band.sample2(wx as f64 / 64.0, wz as f64 / 64.0))
                            .floor() as i32;
                            let y = top - 1;
                            let expected =
                                b.bands[(y + offset).rem_euclid(b.bands.len() as i32) as usize];
                            found |= chunk.get(x, y, z) == expected;
                        }
                        "floe_sea" if top < SEA_LEVEL => {
                            let value = noise.patch_value(wx, wz);
                            for (dy, threshold) in [(0, 0.70), (1, 0.82), (2, 0.90)] {
                                assert_eq!(
                                    chunk.get(x, SEA_LEVEL + dy, z),
                                    if value > threshold {
                                        blocks::PACKED_ICE
                                    } else if dy == 0 {
                                        blocks::ICE
                                    } else {
                                        blocks::AIR
                                    },
                                );
                            }
                            found |= value > 0.90;
                        }
                        "spruce_reach" => found |= chunk.get(x, top, z) == blocks::PODZOL,
                        "deep_basin" => found |= chunk.get(x, top, z) == blocks::CLAY,
                        _ => {}
                    }
                }
            }
            assert!(
                found,
                "missing surface recipe for {name} in chunk ({cx}, {cz})"
            );
        }
    }

    #[test]
    fn terrain2_pillars_rise_from_their_biomes_and_match_across_chunks() {
        let t = terrain2(0);
        let above = |chunk: &Chunk, cx: i32, cz: i32, state: world::BlockState| {
            let mut count = 0;
            for z in 0..16 {
                for x in 0..16 {
                    let top = t.surface_y(cx * 16 + x as i32, cz * 16 + z as i32);
                    count += (top + 1..top + 25)
                        .filter(|&y| chunk.get(x, y, z) == state)
                        .count();
                }
            }
            count
        };
        let spikes = t.generate(-275, -506);
        assert!(above(&spikes, -275, -506, blocks::PACKED_ICE) > 50);
        assert!(above(&spikes, -275, -506, blocks::BLUE_ICE) > 0);
        let spires = t.generate(26, -520);
        let terracotta = (blocks::TERRACOTTA..=blocks::BLACK_TERRACOTTA)
            .map(|state| above(&spires, 26, -520, state))
            .sum::<usize>();
        assert!(terracotta > 20, "{terracotta}");
        // A 3x3 mosaic generated in reverse order is identical.
        let mut forward = Vec::new();
        for cz in -507..=-505 {
            for cx in -276..=-274 {
                forward.push(t.generate(cx, cz));
            }
        }
        let mut reverse = Vec::new();
        for cz in (-507..=-505).rev() {
            for cx in (-276..=-274).rev() {
                reverse.push(t.generate(cx, cz));
            }
        }
        reverse.reverse();
        assert_eq!(forward, reverse);
        // Pillars reach across chunk borders: some ice touches a chunk edge.
        let edge_ice = forward.iter().any(|chunk| {
            (MIN_Y..MIN_Y + world::HEIGHT).any(|y| {
                (0..16).any(|i| {
                    [(0, i), (15, i), (i, 0), (i, 15)]
                        .into_iter()
                        .any(|(x, z)| {
                            matches!(chunk.get(x, y, z), blocks::PACKED_ICE | blocks::BLUE_ICE)
                                && y > t
                                    .surface_y(chunk.cx * 16 + x as i32, chunk.cz * 16 + z as i32)
                        })
                })
            })
        });
        assert!(edge_ice);
    }

    #[test]
    fn terrain2_omits_whole_pillars_that_overlap_villages() {
        let t = terrain2(0);
        let (cx, cz) = (186, -185);
        let without_village = t.generate(cx, cz);
        let with_village = generate(Generator::Terrain2Villages, 0, cx, cz);
        // The village at (3006, -2918) begins at z = -2954. This spire
        // touches the boundary and also extends two blocks outside it.
        for z in -2956..=-2954 {
            let (lx, lz) = ((2988 - cx * 16) as usize, (z - cz * 16) as usize);
            assert_eq!(without_village.get(lx, 64, lz), blocks::BROWN_TERRACOTTA);
            assert_eq!(with_village.get(lx, 64, lz), blocks::AIR);
        }
    }

    #[test]
    fn villages2_omits_whole_pillars_that_overlap_villages() {
        let t = terrain2(0);
        let (cx, cz) = (141, -140);
        let without_village = t.generate(cx, cz);
        let with_village = generate(Generator::Terrain2VillagesV2, 0, cx, cz);
        // The large village at (2203, -2162) begins at z = -2234.
        // Only the southern edge of this pillar touches its boundary.
        for z in -2238..=-2234 {
            let (lx, lz) = ((2269 - cx * 16) as usize, (z - cz * 16) as usize);
            assert_eq!(without_village.get(lx, 77, lz), blocks::WHITE_TERRACOTTA);
            assert_eq!(with_village.get(lx, 77, lz), blocks::AIR);
        }
    }

    #[test]
    fn terrain2_huge_mushrooms_span_chunks_and_match_in_reverse_order() {
        use blocks::*;

        let t = terrain2(0);
        let positions: Vec<_> = (-226..=-224)
            .flat_map(|cz| (9..=11).map(move |cx| (cx, cz)))
            .collect();
        let chunks: Vec<_> = positions
            .iter()
            .map(|&(cx, cz)| t.generate(cx, cz))
            .collect();
        for (&(cx, cz), chunk) in positions.iter().zip(&chunks).rev() {
            assert_eq!(*chunk, t.generate(cx, cz));
        }
        let get = |x: i32, y, z: i32| {
            let cx = x.div_euclid(16);
            let cz = z.div_euclid(16);
            let chunk = &chunks[((cz + 226) * 3 + cx - 9) as usize];
            chunk.get(x.rem_euclid(16) as usize, y, z.rem_euclid(16) as usize)
        };
        let (x, z, cap) = (164, -3601, 66);
        assert_eq!(get(x, 61, z), MYCELIUM);
        for y in 62..cap {
            assert_eq!(get(x, y, z), MUSHROOM_STEM);
        }
        for dz in -2i32..=2 {
            for dx in -2i32..=2 {
                let distance = dx.abs().max(dz.abs());
                let corner = dx.abs() == 2 && dz.abs() == 2;
                assert_eq!(
                    get(x + dx, cap, z + dz) == RED_MUSHROOM_BLOCK,
                    distance <= 1
                );
                for y in cap - 3..cap {
                    assert_eq!(
                        get(x + dx, y, z + dz) == RED_MUSHROOM_BLOCK,
                        distance == 2 && !corner
                    );
                }
            }
        }
        // The red roof crosses the chunk seam between z and z + 1.
        assert_ne!(z.div_euclid(16), (z + 1).div_euclid(16));
        assert_eq!(get(x, cap, z + 1), RED_MUSHROOM_BLOCK);

        let (x, z, cap) = (161, -3589, 64);
        assert_eq!(get(x, 58, z), MYCELIUM);
        for y in 59..cap {
            assert_eq!(get(x, y, z), MUSHROOM_STEM);
        }
        for dz in -3i32..=3 {
            for dx in -3i32..=3 {
                let corner = dx.abs() == 3 && dz.abs() == 3;
                assert_eq!(get(x + dx, cap, z + dz) == BROWN_MUSHROOM_BLOCK, !corner);
                assert_ne!(get(x + dx, cap - 1, z + dz), BROWN_MUSHROOM_BLOCK);
            }
        }
    }

    #[test]
    fn terrain2_omits_stage_two_decorations_that_overlap_villages() {
        let t = terrain2(2026);
        let probes: [([i32; 3], &[BlockState]); 3] = [
            (
                [2502, 64, -8177],
                &[blocks::ROSE_BUSH, blocks::ROSE_BUSH + 1][..],
            ),
            ([2569, 79, -6990], &[blocks::MOSSY_COBBLESTONE][..]),
            // The cap reaches the village at (2603, -4513), but this
            // part lies outside its boundary at z = -4549.
            ([2609, 73, -4551], &[blocks::RED_MUSHROOM_BLOCK][..]),
        ];
        for ([x, y, z], states) in probes {
            let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
            let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
            let without_village = t.generate(cx, cz);
            let with_village = generate(Generator::Terrain2Villages, 2026, cx, cz);
            for (dy, &state) in states.iter().enumerate() {
                let y = y + dy as i32;
                assert_eq!(without_village.get(lx, y, lz), state, "({x}, {y}, {z})");
                assert_eq!(with_village.get(lx, y, lz), blocks::AIR, "({x}, {y}, {z})");
            }
        }
    }

    #[test]
    fn villages2_omits_stage_two_decorations_that_overlap_villages() {
        let t = terrain2(2026);
        let probes: [([i32; 3], &[BlockState]); 3] = [
            (
                [1086, 62, 2298],
                &[blocks::ROSE_BUSH, blocks::ROSE_BUSH + 1][..],
            ),
            ([-1124, 62, 858], &[blocks::MOSSY_COBBLESTONE][..]),
            // The cap reaches the village at (387, -4288), but this
            // part lies outside its boundary at x = 331.
            ([328, 92, -4308], &[blocks::BROWN_MUSHROOM_BLOCK][..]),
        ];
        for ([x, y, z], states) in probes {
            let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
            let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
            let without_village = t.generate(cx, cz);
            let with_village = generate(Generator::Terrain2VillagesV2, 2026, cx, cz);
            for (dy, &state) in states.iter().enumerate() {
                let y = y + dy as i32;
                assert_eq!(without_village.get(lx, y, lz), state, "({x}, {y}, {z})");
                assert_eq!(with_village.get(lx, y, lz), blocks::AIR, "({x}, {y}, {z})");
            }
        }
    }

    #[test]
    fn terrain2_emeralds_stay_in_highland_and_mountain_stone() {
        let t = terrain2(0);
        let mut emeralds = 0;
        for (cx, cz) in [(516, -520), (-51, -513), (-275, -506), (26, -520), (0, 0)] {
            let chunk = t.generate(cx, cz);
            for z in 0..16 {
                for x in 0..16 {
                    let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                    for y in MIN_Y..MIN_Y + world::HEIGHT {
                        if chunk.get(x, y, z) != blocks::EMERALD_ORE {
                            continue;
                        }
                        emeralds += 1;
                        let info = t.column_info(wx, wz);
                        assert!(
                            matches!(info.kind, TerrainKind::Highland | TerrainKind::Mountain),
                            "{wx},{y},{wz}: {:?}",
                            info.kind
                        );
                        assert!((8..info.surface_y - 12).contains(&y));
                    }
                }
            }
        }
        assert!(emeralds >= 10, "{emeralds}");
        // The original Terrain never places emerald ore.
        let v1 = TerrainGenerator::new(0);
        for (cx, cz) in [(0, 0), (40, -12)] {
            let chunk = v1.generate(cx, cz);
            assert!(chunk
                .sections
                .iter()
                .all(|section| section.states.count(|v| v == blocks::EMERALD_ORE) == 0));
        }
    }

    #[test]
    fn column_info_matches_surface_and_biome_queries() {
        for t in [TerrainGenerator::new(2026), terrain2(2026)] {
            let mut has_land = false;
            let mut has_water = false;
            for z in [-4096, -511, -1, 0, 185, 2000] {
                for x in [-6145, -129, -1, 0, 81, 3100] {
                    let info = t.column_info(x, z);
                    assert_eq!(info.surface_y, t.surface_y(x, z));
                    assert_eq!(info.biome, t.biome_at(x, z));
                    assert_eq!(info.kind, BIOMES[info.biome as usize].terrain);
                    assert_eq!(info.underwater, info.surface_y < SEA_LEVEL);
                    has_land |= !info.underwater;
                    has_water |= info.underwater;
                }
            }
            assert!(has_land && has_water);
        }
    }

    #[test]
    fn terrain2_trees_and_plants_match_in_reverse_chunk_order() {
        let t = terrain2(0);
        let chunks: Vec<_> = (-502..=-498)
            .flat_map(|cz| (317..=321).map(move |cx| (cx, cz)))
            .map(|(cx, cz)| t.generate(cx, cz))
            .collect();
        assert!(chunks.iter().any(|chunk| chunk
            .sections
            .iter()
            .any(|section| { section.states.count(blocks::is_flower) > 0 })));
        assert!(chunks
            .iter()
            .any(|chunk| chunk.sections.iter().any(|section| {
                section
                    .states
                    .count(|state| matches!(state, blocks::BIRCH_LOG | blocks::OAK_LOG))
                    > 0
            })));
        for chunk in chunks.into_iter().rev() {
            assert_eq!(chunk, t.generate(chunk.cx, chunk.cz));
        }
    }

    #[test]
    fn terrain2_plants_respect_ground_and_existing_blocks_and_group_flowers() {
        use blocks::*;

        let t = terrain2(0);
        let mut surface = t.surface_sampler();
        let (mut holes, mut occupied, mut dry_plants, mut flower_pairs) = (0, 0, 0, 0);
        for (name, cx, cz) in [
            ("flower_lea", -32, -500),
            ("spruce_reach", -410, -482),
            ("dune_waste", -482, -500),
        ] {
            let before = t.generate_features(cx, cz, true, true, true);
            let after = t.generate(cx, cz);
            let mut flowers = [[None; 2]; 2];
            for z in 0..16 {
                for x in 0..16 {
                    let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                    let top = surface(wx, wz);
                    let biome = &BIOMES[t.biome_for_height(wx, wz, top) as usize];
                    assert_eq!(biome.name, name);
                    let below = after.get(x, top, z);
                    let old = before.get(x, top + 1, z);
                    let new = after.get(x, top + 1, z);
                    if matches!(below, AIR | WATER) {
                        holes += 1;
                        assert_eq!(new, old);
                    }
                    if old != AIR {
                        occupied += 1;
                        assert_eq!(new, old);
                    }
                    if new == old {
                        continue;
                    }
                    assert!(top > SEA_LEVEL);
                    assert_eq!(old, AIR);
                    assert!(biome.plants.iter().any(|plant| plant.blocks.contains(&new)));
                    match new {
                        DEAD_BUSH => {
                            assert!(matches!(
                                below,
                                SAND | RED_SAND | COARSE_DIRT | TERRACOTTA..=BLACK_TERRACOTTA
                            ));
                        }
                        SHORT_DRY_GRASS => {
                            assert!(matches!(
                                below,
                                GRASS_BLOCK
                                    | PODZOL
                                    | MOSS_BLOCK
                                    | DIRT
                                    | COARSE_DIRT
                                    | SAND
                                    | RED_SAND
                                    | TERRACOTTA..=BLACK_TERRACOTTA
                            ));
                        }
                        _ => assert!(matches!(
                            below,
                            GRASS_BLOCK | PODZOL | MOSS_BLOCK | DIRT | COARSE_DIRT
                        )),
                    }
                    if name == "dune_waste" {
                        assert!(matches!(new, DEAD_BUSH | SHORT_DRY_GRASS));
                        dry_plants += 1;
                    }
                    if is_flower(new) {
                        let slot = &mut flowers[z / 8][x / 8];
                        if let Some(first) = *slot {
                            assert_eq!(new, first);
                            flower_pairs += 1;
                        } else {
                            *slot = Some(new);
                        }
                    }
                }
            }
        }
        assert!(holes > 0 && occupied > 0 && dry_plants > 0 && flower_pairs > 0);
    }

    #[test]
    fn terrain2_tall_plants_have_both_halves() {
        use blocks::*;

        let t = terrain2(0);
        let mut seen = [false; 4];
        for (cx, cz) in [(352, -512), (-410, -482), (-32, -500)] {
            let chunk = t.generate(cx, cz);
            for y in MIN_Y..MIN_Y + HEIGHT {
                for z in 0..16 {
                    for x in 0..16 {
                        let state = chunk.get(x, y, z);
                        match tall_plant_is_upper(state) {
                            Some(true) => assert_eq!(chunk.get(x, y - 1, z), state - 1),
                            Some(false) => {
                                assert_eq!(chunk.get(x, y + 1, z), state + 1);
                                assert!(supports_plant(chunk.get(x, y - 1, z), state));
                                seen[usize::from((state - SUNFLOWER) / 2)] = true;
                            }
                            None => {}
                        }
                    }
                }
            }
        }
        assert_eq!(seen, [true; 4]);
        for state in [
            SUNFLOWER,
            TALL_GRASS,
            LARGE_FERN,
            ROSE_BUSH,
            SHORT_GRASS,
            YELLOW_FLOWER,
        ] {
            assert!(!supports_plant(MYCELIUM, state));
        }
        assert!(supports_plant(MYCELIUM, RED_MUSHROOM));
        assert!(supports_plant(MYCELIUM, BROWN_MUSHROOM));
    }

    #[test]
    fn terrain2_tall_plants_need_two_air_blocks_within_build_height() {
        use blocks::*;

        let t = terrain2(0);
        let grassland = biomes::iter_for(3)
            .find(|(_, b)| b.name == "sunflower_plain")
            .unwrap()
            .0;
        let biomes = [[grassland; 16]; 16];
        let fixture = |top, ceiling| {
            let mut chunk = Chunk::empty(352, -512);
            for z in 0..16 {
                for x in 0..16 {
                    chunk.set(x, top, z, GRASS_BLOCK);
                    if ceiling {
                        chunk.set(x, top + 2, z, STONE);
                    }
                }
            }
            t.plant_ground_cover(&mut chunk, &[[top; 18]; 18], &biomes, &VillagePlan::None);
            chunk
        };
        let max_y = MIN_Y + HEIGHT - 1;
        let open = fixture(max_y - 2, false);
        let blocked = fixture(max_y - 2, true);
        let too_high = fixture(max_y - 1, false);
        let mut tall_plants = 0;
        for z in 0..16 {
            for x in 0..16 {
                let state = open.get(x, max_y - 1, z);
                if tall_plant_is_upper(state) == Some(false) {
                    tall_plants += 1;
                    assert_eq!(open.get(x, max_y, z), state + 1);
                    assert_eq!(blocked.get(x, max_y - 1, z), AIR);
                    assert_eq!(blocked.get(x, max_y, z), STONE);
                    assert_eq!(too_high.get(x, max_y, z), AIR);
                }
            }
        }
        assert!(tall_plants > 0);
    }

    #[test]
    fn terrain2_water_plants_grow_on_submerged_floors() {
        use blocks::*;

        let t = TerrainGenerator::for_generator(Generator::Terrain2Wild, 0).unwrap();
        let mut seen_capped_kelp = false;
        for (name, cx, cz, expected) in [
            ("blue_reach", 88, -512, [true, true, false, false]),
            ("deep_basin", 92, -512, [false, true, false, false]),
            ("warm_lagoon", 148, -512, [true, false, true, true]),
            ("sunlit_shoal", 84, -512, [true, false, true, true]),
            ("floe_sea", -334, -514, [false; 4]),
        ] {
            let chunk = t.generate(cx, cz);
            let geology = t.generate_geology(cx, cz);
            let mut seen = [false; 4];
            let mut sampled_biome = false;
            for z in 0..16 {
                for x in 0..16 {
                    let col = t.column_info(cx * 16 + x as i32, cz * 16 + z as i32);
                    if BIOMES[col.biome as usize].name != name {
                        continue;
                    }
                    sampled_biome = true;
                    let top = col.surface_y;
                    let floor = chunk.get(x, top, z);
                    if matches!(
                        floor,
                        TUBE_CORAL_BLOCK
                            | BRAIN_CORAL_BLOCK
                            | BUBBLE_CORAL_BLOCK
                            | FIRE_CORAL_BLOCK
                            | HORN_CORAL_BLOCK
                    ) {
                        assert!(contains_water(chunk.get(x, top + 1, z)));
                        seen[3] = true;
                    }
                    for y in top + 1..=SEA_LEVEL {
                        let state = chunk.get(x, y, z);
                        if !info(state).waterlogged {
                            continue;
                        }
                        assert_eq!(geology.get(x, y, z), WATER);
                        assert!(contains_water(state));
                        let above = chunk.get(x, y + 1, z);
                        match state {
                            KELP | KELP_PLANT => {
                                assert!(y <= SEA_LEVEL - 2);
                                if y == top + 1 {
                                    assert!(occludes(floor));
                                } else {
                                    assert_eq!(chunk.get(x, y - 1, z), KELP_PLANT);
                                }
                                if state == KELP_PLANT {
                                    assert!(matches!(above, KELP_PLANT | KELP));
                                } else {
                                    assert_eq!(above, WATER);
                                    seen[1] = true;
                                    seen_capped_kelp |= y == SEA_LEVEL - 2;
                                }
                            }
                            _ => {
                                assert_eq!(y, top + 1);
                                assert!(contains_water(above));
                                if state == SEAGRASS {
                                    assert!(matches!(floor, SAND | GRAVEL | CLAY | DIRT | MUD));
                                    seen[0] = true;
                                } else {
                                    assert!(matches!(
                                        state,
                                        TUBE_CORAL
                                            | BRAIN_CORAL
                                            | BUBBLE_CORAL
                                            | FIRE_CORAL
                                            | HORN_CORAL
                                    ));
                                    assert!(matches!(
                                        floor,
                                        SAND | TUBE_CORAL_BLOCK
                                            | BRAIN_CORAL_BLOCK
                                            | BUBBLE_CORAL_BLOCK
                                            | FIRE_CORAL_BLOCK
                                            | HORN_CORAL_BLOCK
                                    ));
                                    seen[2] = true;
                                }
                            }
                        }
                    }
                }
            }
            assert!(sampled_biome, "{name}");
            assert_eq!(seen, expected, "{name}");
        }
        assert!(seen_capped_kelp);
    }

    #[test]
    fn terrain2_kelp_stops_at_the_first_cell_without_source_water() {
        use blocks::*;

        let t = terrain2(0);
        let (biome, b) = biomes::iter_for(3)
            .find(|(_, b)| b.name == "blue_reach")
            .unwrap();
        let chance = b.kelp.unwrap().chance;
        let (x, z) = (0..16)
            .flat_map(|z| (0..16).map(move |x| (x, z)))
            .find(|&(x, z)| lattice(t.seed, x as i64, z as i64, KELP_SALT) < chance)
            .unwrap();
        let top = 40;
        let mut chunk = Chunk::empty(0, 0);
        chunk.set(x, top, z, SAND);
        chunk.set(x, top + 1, z, WATER);
        chunk.set(x, top + 2, z, WATER);
        chunk.set(x, top + 3, z, FLOWING_WATER);
        chunk.set(x, top + 4, z, WATER);
        t.plant_underwater(&mut chunk, &[[top; 18]; 18], &[[biome; 16]; 16]);
        assert_eq!(chunk.get(x, top + 1, z), KELP_PLANT);
        assert_eq!(chunk.get(x, top + 2, z), KELP);
        assert_eq!(chunk.get(x, top + 3, z), FLOWING_WATER);
        assert_eq!(chunk.get(x, top + 4, z), WATER);
    }

    #[test]
    fn terrain2_water_plants_match_in_reverse_chunk_order() {
        let t = terrain2(0);
        let chunks: Vec<_> = (-513..=-511)
            .flat_map(|cz| (147..=149).map(move |cx| (cx, cz)))
            .map(|(cx, cz)| t.generate(cx, cz))
            .collect();
        for chunk in chunks.into_iter().rev() {
            assert_eq!(chunk, t.generate(chunk.cx, chunk.cz));
        }
    }

    #[test]
    fn terrain2_wetland_plants_have_local_support_and_are_order_independent() {
        let t = TerrainGenerator::for_generator(Generator::Terrain2Wild, 0).unwrap();
        let pad = blocks::parse_state("lily_pad").unwrap();
        // The centers sample both new water biomes and a mangrove wetland.
        for (cx, cz, expected_biome) in [
            (-420, -512, "mire_channel"),
            (148, -502, "mire_shallows"),
            (200, -512, "mire_flats"),
        ] {
            let chunks: Vec<_> = (cz - 1..=cz + 1)
                .flat_map(|z| (cx - 1..=cx + 1).map(move |x| (x, z)))
                .map(|(x, z)| t.generate(x, z))
                .collect();
            let (mut pads, mut attached, mut hanging) = (0, 0, 0);
            for chunk in chunks.into_iter().rev() {
                assert_eq!(chunk, t.generate(chunk.cx, chunk.cz));
                for z in 0..16 {
                    for x in 0..16 {
                        let wx = chunk.cx * 16 + x as i32;
                        let wz = chunk.cz * 16 + z as i32;
                        for y in MIN_Y..MIN_Y + world::HEIGHT {
                            let state = chunk.get(x, y, z);
                            if state == pad {
                                assert_eq!(y, SEA_LEVEL + 1);
                                assert_eq!(chunk.get(x, y - 1, z), blocks::WATER);
                                let col = t.column_info(wx, wz);
                                assert!(col.surface_y < SEA_LEVEL);
                                pads +=
                                    usize::from(BIOMES[col.biome as usize].name == expected_biome);
                            }
                            if let Some(face) = blocks::vine_face(state) {
                                let [dx, _, dz] = blocks::FACE_NORMALS[face];
                                let (nx, nz) = (x as i32 + dx, z as i32 + dz);
                                assert!((0..16).contains(&nx) && (0..16).contains(&nz));
                                let (nx, nz) = (nx as usize, nz as usize);
                                if blocks::is_leaves(chunk.get(nx, y, nz)) {
                                    attached += 1;
                                    assert!(
                                        BIOMES[t.biome_at(wx + dx, wz + dz) as usize].vines > 0.0
                                    );
                                } else {
                                    hanging += 1;
                                    assert_eq!(chunk.get(x, y + 1, z), state);
                                    assert!((y + 1..=y + 4).any(|vy| {
                                        chunk.get(x, vy, z) == state
                                            && blocks::is_leaves(chunk.get(nx, vy, nz))
                                    }));
                                }
                            }
                        }
                    }
                }
            }
            if expected_biome == "mire_flats" {
                assert!(attached > 0 && hanging > 0);
            } else {
                assert!(pads > 0, "{expected_biome}");
            }
        }
    }

    #[test]
    fn published_generators_have_no_stage3_landscapes() {
        use blocks::*;

        let stage3 = |state: world::BlockState| {
            blocks::info(state).waterlogged
                || matches!(state, TUBE_CORAL_BLOCK..=HORN_CORAL_BLOCK)
                || blocks::info(state).name == "lily_pad"
                || blocks::info(state).name == "vine"
                || matches!(state, DEEPSLATE | SCULK | DRIPSTONE_BLOCK | MOSS_CARPET)
                || blocks::is_cave_vine(state)
                || blocks::is_pointed_dripstone(state)
        };
        // Sea, reef, wetland and jungle chunks from the generator 6 tests.
        let chunks = [
            (88, -512),
            (148, -512),
            (84, -512),
            (-420, -512),
            (148, -502),
            (200, -512),
            (-15, -12),
            (-12, -18),
        ];
        for gen in [Generator::Terrain2, Generator::Terrain2Villages] {
            let t = TerrainGenerator::for_generator(gen, 0).unwrap();
            for (cx, cz) in chunks {
                let chunk = t.generate(cx, cz);
                assert!(
                    chunk
                        .sections
                        .iter()
                        .all(|section| section.states.count(stage3) == 0),
                    "{gen:?} chunk {cx},{cz}"
                );
                for z in 0..16 {
                    for x in 0..16 {
                        let biome = t.biome_at(cx * 16 + x, cz * 16 + z);
                        assert_ne!(BIOMES[biome as usize].generator, 6, "{gen:?}");
                    }
                }
            }
        }
        let wild = TerrainGenerator::for_generator(Generator::Terrain2Wild, 0).unwrap();
        assert!(chunks.iter().any(|&(cx, cz)| wild
            .generate(cx, cz)
            .sections
            .iter()
            .any(|section| section.states.count(stage3) > 0)));
    }

    #[test]
    fn wild_caves_have_deepslate_depths_and_decorated_regions() {
        use blocks::*;

        let t = TerrainGenerator::for_generator(Generator::Terrain2Wild, 0).unwrap();
        let stone_ores = [
            COAL_ORE,
            COPPER_ORE,
            IRON_ORE,
            GOLD_ORE,
            DIAMOND_ORE,
            EMERALD_ORE,
        ];
        let mut found = [false; 6];
        for (cx, cz) in [(-15, -12), (-6, 0), (-12, -18), (-18, -18)] {
            let chunk = t.generate(cx, cz);
            assert_eq!(chunk, t.generate(cx, cz));
            for z in 0..16 {
                for x in 0..16 {
                    for y in MIN_Y + 1..MIN_Y + world::HEIGHT - 1 {
                        let state = chunk.get(x, y, z);
                        if y < DEEPSLATE_TOP {
                            assert!(
                                state != STONE && !stone_ores.contains(&state),
                                "{x},{y},{z}"
                            );
                        }
                        if y >= DEEPSLATE_TOP + DEEPSLATE_BLEND {
                            assert_ne!(state, DEEPSLATE, "{x},{y},{z}");
                        }
                        let (above, below) = (chunk.get(x, y + 1, z), chunk.get(x, y - 1, z));
                        if state == cave_vine_head() {
                            found[0] = true;
                            assert_ne!(below, cave_vine_body());
                        }
                        if blocks::is_cave_vine(state) {
                            assert!(above == cave_vine_body() || occludes(above), "{x},{y},{z}");
                        }
                        if state == MOSS_CARPET {
                            found[1] = true;
                            assert!(occludes(below));
                        }
                        if state == pointed_dripstone_down() {
                            found[2] = true;
                            assert!(occludes(above));
                        }
                        if state == pointed_dripstone_up() {
                            assert!(occludes(below));
                        }
                        found[3] |= state == SCULK;
                        found[4] |= state == DEEPSLATE_IRON_ORE || state == DEEPSLATE_COAL_ORE;
                        found[5] |= state == DRIPSTONE_BLOCK;
                    }
                }
            }
        }
        assert_eq!(
            found, [true; 6],
            "head, carpet, dripstone, sculk, deep ore, dripstone block"
        );
        // Decorations are column-local, so neighbours agree in either generation order.
        let order: Vec<_> = (-16..=-14)
            .flat_map(|cz| (-13..=-11).map(move |cx| (cx, cz)))
            .collect();
        let forward: Vec<_> = order.iter().map(|&(cx, cz)| t.generate(cx, cz)).collect();
        for (&(cx, cz), chunk) in order.iter().zip(&forward).rev() {
            assert_eq!(*chunk, t.generate(cx, cz));
        }
    }

    #[test]
    fn wild_bamboo_stands_on_support_with_leaves_on_top() {
        use blocks::*;

        let t = TerrainGenerator::for_generator(Generator::Terrain2Wild, 0).unwrap();
        let chunk = t.generate(20, 42);
        assert_eq!(chunk, t.generate(20, 42));
        let mut columns = 0;
        for z in 0..16 {
            for x in 0..16 {
                let mut in_stalk = false;
                for y in MIN_Y + 1..MIN_Y + world::HEIGHT - 1 {
                    let state = chunk.get(x, y, z);
                    if !is_bamboo(state) {
                        in_stalk = false;
                        continue;
                    }
                    let (below, above) = (chunk.get(x, y - 1, z), chunk.get(x, y + 1, z));
                    assert!(supports_bamboo(below), "{x},{y},{z}");
                    if !in_stalk {
                        columns += 1;
                        in_stalk = true;
                    }
                    if is_bamboo(above) {
                        // Leaves only at the top: a leafy segment never has a bare one above.
                        assert!(!(state == BAMBOO + 1 && above == BAMBOO), "{x},{y},{z}");
                    } else {
                        assert_eq!(state, BAMBOO + 1, "top segment {x},{y},{z}");
                    }
                }
            }
        }
        assert!(columns > 20, "{columns}");
        // Generator 4 has no bamboo here.
        let villages = TerrainGenerator::for_generator(Generator::Terrain2Villages, 0).unwrap();
        assert!(villages
            .generate(20, 42)
            .sections
            .iter()
            .all(|s| s.states.count(is_bamboo) == 0));
    }

    const FLORA_PROBES: [(i64, &[(i32, i32)]); 3] = [
        (
            0,
            &[
                (0, 0),       // Shoal
                (16, 0),      // Flower lea
                (-32, 16),    // Blossom vale
                (32, 16),     // Windy downs
                (0, 32),      // Shoreline
                (32, 32),     // Mire flats
                (48, 16),     // Geode
                (48, 32),     // Broadleaf wood
                (-16, 48),    // Dune waste
                (-16, 64),    // Dune waste, flowering cactus
                (-80, 80),    // Flowering azalea
                (0, -96),     // Spruce reach
                (144, -32),   // Azalea tree
                (-224, -224), // Azalea bush
            ],
        ),
        (
            2026,
            &[
                (-16, -16),
                (0, 16),
                (-32, -32),
                (-32, -16),
                (32, 0),
                (-48, -48),
                (-16, -48),
                (-48, -32),
                (-48, -16),
                (48, 0),
                (-16, 48),
                (-32, 64),
                (-96, -48),
            ],
        ),
        (
            -71,
            &[
                (0, 0),
                (-16, 0),
                (-16, 16),
                (-32, -32),
                (-16, -32),
                (-32, 0),
                (-32, 16),
                (-32, 32),
                (-48, -16),
                (0, 48),
                (64, -64),
                (-32, -80),
                (-96, -16),
                (-112, 96),
            ],
        ),
    ];

    fn is_stage4(state: BlockState) -> bool {
        (blocks::CACTUS..=blocks::AMETHYST_CLUSTER).contains(&state)
    }

    #[test]
    fn published_generators_have_no_stage4_flora() {
        for gen in [
            Generator::Terrain2,
            Generator::Terrain2Villages,
            Generator::Terrain2VillagesV2,
            Generator::Terrain2Wild,
        ] {
            for (seed, probes) in FLORA_PROBES {
                let terrain = TerrainGenerator::for_generator(gen, seed).unwrap();
                for &(cx, cz) in probes {
                    let chunk = terrain.generate(cx, cz);
                    assert!(
                        chunk
                            .sections
                            .iter()
                            .all(|s| s.states.count(is_stage4) == 0),
                        "{gen:?} seed {seed} chunk {cx},{cz}"
                    );
                }
            }
        }
    }

    #[test]
    fn flora_distribution_and_support() {
        use blocks::*;

        for (seed, probes) in FLORA_PROBES {
            let terrain = TerrainGenerator::for_generator(Generator::Terrain2Flora, seed).unwrap();
            let mut seen = std::collections::BTreeSet::new();
            for &(cx, cz) in probes {
                let chunk = terrain.generate(cx, cz);
                for z in 0..16 {
                    for x in 0..16 {
                        for y in MIN_Y..MIN_Y + HEIGHT {
                            let state = chunk.get(x, y, z);
                            if !is_stage4(state) {
                                continue;
                            }
                            let below = chunk.get(x, y - 1, z);
                            if let Some(upper) = tall_plant_is_upper(state) {
                                if upper {
                                    assert_eq!(below, state - 1);
                                } else {
                                    assert_eq!(chunk.get(x, y + 1, z), state + 1);
                                }
                            }
                            if let Some(supported) = plant_floor_support(state, below) {
                                assert!(supported, "{} on {}", info(state).name, info(below).name);
                            }
                            match state {
                                CACTUS => {
                                    assert!((1..=14).contains(&x) && (1..=14).contains(&z));
                                    assert!(local_neighbors(x, z)
                                        .all(|(nx, nz)| chunk.get(nx, y, nz) == AIR));
                                }
                                SUGAR_CANE if below != SUGAR_CANE => {
                                    assert!(local_neighbors(x, z).any(|(nx, nz)| chunk.get(
                                        nx,
                                        y - 1,
                                        nz
                                    ) == WATER));
                                    let col =
                                        terrain.column_info(cx * 16 + x as i32, cz * 16 + z as i32);
                                    assert_ne!(
                                        BIOMES[col.biome as usize].precipitation,
                                        biomes::Precipitation::Snow
                                    );
                                }
                                TUBE_CORAL_FAN..=HORN_CORAL_FAN => {
                                    assert!(contains_water(state));
                                    if below != SAND {
                                        assert_eq!(
                                            below,
                                            TUBE_CORAL_BLOCK + (state - TUBE_CORAL_FAN)
                                        );
                                    }
                                }
                                _ if is_leaves(state) => {
                                    assert!(matches!(
                                        state,
                                        AZALEA_LEAVES | FLOWERING_AZALEA_LEAVES
                                    ));
                                }
                                AMETHYST_BLOCK..=AMETHYST_CLUSTER => {
                                    assert!((1..=14).contains(&x) && (1..=14).contains(&z));
                                    assert!((-44..=28).contains(&y));
                                    let top =
                                        terrain.surface_y(cx * 16 + x as i32, cz * 16 + z as i32);
                                    assert!(y < top - 8);
                                    if state >= SMALL_AMETHYST_BUD {
                                        assert_eq!(below, BUDDING_AMETHYST);
                                    }
                                }
                                _ => {}
                            }
                            let kind = match state {
                                SWEET_BERRY_BUSH..=RIPE_SWEET_BERRY_BUSH => SWEET_BERRY_BUSH,
                                TUBE_CORAL_FAN..=HORN_CORAL_FAN => TUBE_CORAL_FAN,
                                SMALL_AMETHYST_BUD..=AMETHYST_CLUSTER => SMALL_AMETHYST_BUD,
                                _ => state,
                            };
                            seen.insert(kind);
                        }
                    }
                }
            }
            for state in [
                CACTUS,
                CACTUS_FLOWER,
                SUGAR_CANE,
                SWEET_BERRY_BUSH,
                LILAC,
                PEONY,
                PINK_PETALS,
                WILDFLOWERS,
                LEAF_LITTER,
                BUSH,
                FIREFLY_BUSH,
                AZALEA,
                FLOWERING_AZALEA,
                AZALEA_LEAVES,
                FLOWERING_AZALEA_LEAVES,
                TUBE_CORAL_FAN,
                AMETHYST_BLOCK,
                BUDDING_AMETHYST,
                SMALL_AMETHYST_BUD,
            ] {
                assert!(
                    seen.contains(&state),
                    "seed {seed}: missing {}",
                    info(state).name
                );
            }
        }
    }

    #[test]
    fn flora_berries_root_in_snowy_spruce_soil() {
        use blocks::*;

        let terrain = TerrainGenerator::for_generator(Generator::Terrain2Flora, 0).unwrap();
        let (cx, cz) = (96, -32);
        let chunk = terrain.generate(cx, cz);
        let mut found = false;
        for z in 0..16 {
            for x in 0..16 {
                let col = terrain.column_info(cx * 16 + x as i32, cz * 16 + z as i32);
                let top = col.surface_y;
                if BIOMES[col.biome as usize].name == "snowy_spruce"
                    && is_sweet_berry_bush(chunk.get(x, top + 1, z))
                {
                    assert_eq!(chunk.get(x, top, z), DIRT);
                    found = true;
                }
            }
        }
        assert!(found);
    }

    #[test]
    fn flora_geode_checks_the_entire_sphere_before_writing() {
        use blocks::*;

        let terrain = TerrainGenerator::for_generator(Generator::Terrain2Flora, 0).unwrap();
        let (cx, cz) = (48, 16);
        let (x0, z0) = (i64::from(cx) * 16, i64::from(cz) * 16);
        let draw = |salt| lattice(0, x0, z0, salt);
        assert!(draw(GEODE_SALT) < 1.0 / 24.0);
        let x = 5 + (6.0 * draw(GEODE_X_SALT)).floor() as usize;
        let z = 5 + (6.0 * draw(GEODE_Z_SALT)).floor() as usize;
        let y = -40 + (65.0 * draw(GEODE_Y_SALT)).floor() as i32;
        let mut solid = Chunk::empty(cx, cz);
        for section in &mut solid.sections {
            *section = Section::uniform(STONE);
        }
        let heights = [[SEA_LEVEL; 18]; 18];
        for blocker in [BEDROCK, WATER, LAVA, OAK_LOG] {
            let mut blocked = solid.clone();
            blocked.set(x + 4, y, z, blocker);
            let before = blocked.clone();
            terrain.place_geode(&mut blocked, &heights);
            assert_eq!(blocked, before);
        }
        // Each decoration's stone support lies in the would-be air cavity.
        for decoration in [
            pointed_dripstone_down(),
            pointed_dripstone_up(),
            cave_vine_body(),
            cave_vine_head(),
            MOSS_CARPET,
        ] {
            let mut blocked = solid.clone();
            blocked.set(x + 2, y, z, decoration);
            let before = blocked.clone();
            terrain.place_geode(&mut blocked, &heights);
            assert_eq!(blocked, before, "{}", info(decoration).name);
        }
        let mut shallow = heights;
        shallow[z + 1][x + 5] = y + 8;
        let mut unchanged = solid.clone();
        terrain.place_geode(&mut unchanged, &shallow);
        assert_eq!(unchanged, solid);

        solid.set(x, y, z + 1, MOSS_BLOCK);
        terrain.place_geode(&mut solid, &heights);
        assert_eq!(solid.get(x, y, z + 1), MOSS_BLOCK);
        for lz in 0..16 {
            for lx in 0..16 {
                for ly in y - 5..=y + 5 {
                    if (lx, ly, lz) == (x, y, z + 1) {
                        continue;
                    }
                    let d = lx.abs_diff(x).pow(2)
                        + lz.abs_diff(z).pow(2)
                        + ly.abs_diff(y).pow(2) as usize;
                    let state = solid.get(lx, ly, lz);
                    match d {
                        0..=6 => {
                            assert!(matches!(state, AIR | SMALL_AMETHYST_BUD..=AMETHYST_CLUSTER))
                        }
                        7..=12 => assert!(matches!(state, AMETHYST_BLOCK | BUDDING_AMETHYST)),
                        13..=20 => assert_eq!(state, CALCITE),
                        _ => assert_eq!(state, STONE),
                    }
                }
            }
        }
    }

    #[test]
    fn flora_matches_in_reverse_chunk_order_and_keeps_clear_of_villages() {
        let terrain = TerrainGenerator::for_generator(Generator::Terrain2Flora, 2026).unwrap();
        let [x, _, z] = village::nearest_village(&terrain).unwrap();
        let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
        let reversed = TerrainGenerator::for_generator(Generator::Terrain2Flora, 2026).unwrap();
        for (cx, cz) in [(cx, cz), (-96, -48)] {
            let order = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (cx + dx, cz + dz)));
            let forward: Vec<_> = order.clone().map(|(x, z)| terrain.generate(x, z)).collect();
            for (actual, expected) in order
                .rev()
                .map(|(x, z)| reversed.generate(x, z))
                .zip(forward.iter().rev())
            {
                assert_eq!(&actual, expected);
                let villages = VillagePlan::for_chunk(
                    &terrain,
                    actual.cx,
                    actual.cz,
                    &mut terrain.surface_sampler(),
                );
                for z in 0..16 {
                    for x in 0..16 {
                        let (wx, wz) = (actual.cx * 16 + x as i32, actual.cz * 16 + z as i32);
                        if villages.overlaps_decoration(wx, wz, 0) {
                            assert!((SEA_LEVEL..MIN_Y + HEIGHT)
                                .all(|y| !is_stage4(actual.get(x, y, z))));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn flora_reference_fingerprint() {
        assert_eq!(flora_fingerprint(2026), 0x3995_16a2_03dc_933e);
    }

    #[test]
    fn wild_reference_fingerprint() {
        assert_eq!(wild_fingerprint(2026), 0x1efb_094d_1f63_008f);
    }

    #[test]
    fn terrain2_reference_fingerprint() {
        assert_eq!(terrain2_fingerprint(2026), 0x02aeef975cb69b49);
    }

    #[test]
    fn villages_reference_fingerprint() {
        assert_eq!(villages_fingerprint(2026), 0xfe2a16c472f239fe);
    }

    #[test]
    fn villages2_reference_fingerprint() {
        assert_eq!(villages2_fingerprint(2026), 0xcdaf8107df3fdb80);
    }

    fn underground_at(caves: &Caves, x: i32, z: i32) -> world::BlockState {
        let wet = !caves.is_lava_region(x, z);
        let neighboring_water = [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
            .into_iter()
            .filter(|&(nx, nz)| !caves.is_lava_region(nx, nz))
            .count();
        match (wet, neighboring_water) {
            (true, 4) => blocks::WATER,
            (false, 0) => blocks::LAVA,
            _ => blocks::OBSIDIAN,
        }
    }

    fn terrain_column(t: &TerrainGenerator, x: i32, z: i32) -> [f64; Y_POINTS] {
        let (gx, gz) = (x.div_euclid(4) * 4, z.div_euclid(4) * 4);
        let c = [
            t.density_line(gx, gz),
            t.density_line(gx + 4, gz),
            t.density_line(gx, gz + 4),
            t.density_line(gx + 4, gz + 4),
        ];
        TerrainGenerator::column(
            c.each_ref(),
            x.rem_euclid(4) as f64 / 4.0,
            z.rem_euclid(4) as f64 / 4.0,
        )
    }

    fn chunk_hash(chunk: &Chunk) -> u64 {
        let mut hash = Fnv64::new();
        chunk.hash_into(&mut hash);
        hash.finish()
    }

    #[test]
    fn deterministic_chunks_and_seed_variation() {
        let a = TerrainGenerator::new(2026);
        assert_eq!(
            chunk_hash(&a.generate(-2, 1)),
            chunk_hash(&a.generate(-2, 1))
        );
        assert_ne!(
            chunk_hash(&a.generate(-2, 1)),
            chunk_hash(&TerrainGenerator::new(2027).generate(-2, 1))
        );
        assert_eq!(Generator::from_id(0), Generator::Flat);
        assert_eq!(Generator::from_id(1), Generator::DebugHills);
        assert_eq!(Generator::from_id(2), Generator::Terrain);
        assert_eq!(Generator::from_id(6), Generator::Terrain2Wild);
        for id in [u32::from(Generator::MAX_ID) + 1, 99, u32::MAX] {
            assert_eq!(Generator::from_id(id), Generator::DebugHills);
        }
        assert_eq!(a.generate(0, 0), generate(Generator::Terrain, 2026, 0, 0));
    }

    #[test]
    fn surfaces_water_bedrock_and_materials_match() {
        for seed in [0, 2026, -71] {
            let terrain = TerrainGenerator::new(seed);
            for (cx, cz) in [(0, 0), (-3, -1), (21, -33)] {
                let chunk = terrain.generate(cx, cz);
                for z in 0..16 {
                    for x in 0..16 {
                        let top = (MIN_Y..320)
                            .rev()
                            .find(|&y| {
                                let b = chunk.get(x, y, z);
                                blocks::info(b).solid
                                    && b != blocks::OAK_LOG
                                    && b != blocks::OAK_LEAVES
                            })
                            .unwrap();
                        let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                        let neighbors = [(wx - 1, wz), (wx + 1, wz), (wx, wz - 1), (wx, wz + 1)]
                            .map(|(x, z)| terrain.surface_y(x, z));
                        let shape_top = terrain.surface_y(wx, wz);
                        let b = &BIOMES[terrain.biome_at(wx, wz) as usize];
                        assert_eq!(top, if b.freeze { SEA_LEVEL } else { shape_top });
                        if b.freeze {
                            assert_eq!(chunk.get(x, SEA_LEVEL, z), blocks::ICE);
                        }
                        let steep = [(wx - 1, wz), (wx + 1, wz), (wx, wz - 1), (wx, wz + 1)]
                            .iter()
                            .any(|&(nx, nz)| (terrain.surface_y(nx, nz) - shape_top).abs() >= 3);
                        assert_eq!(chunk.get(x, MIN_Y, z), blocks::BEDROCK);
                        let underground = underground_at(&terrain.caves, wx, wz);
                        for y in (MIN_Y + 1)..=SEA_LEVEL {
                            if let Some(state) =
                                terrain.caves.is_cave(wx, y, wz, shape_top, neighbors)
                            {
                                let expected = if state == blocks::WATER {
                                    underground
                                } else {
                                    state
                                };
                                assert_eq!(chunk.get(x, y, z), expected);
                            } else {
                                assert_ne!(chunk.get(x, y, z), blocks::AIR);
                            }
                        }
                        for depth in 0..=i32::from(b.depth) + 1 {
                            let y = shape_top - depth;
                            if TerrainGenerator::solid(&terrain_column(&terrain, wx, wz), y) {
                                let actual = chunk.get(x, y, z);
                                // Exposed stone can now carry minerals. The ore tests
                                // independently check the exact species and positions.
                                let material = if matches!(
                                    actual,
                                    blocks::COAL_ORE
                                        | blocks::COPPER_ORE
                                        | blocks::IRON_ORE
                                        | blocks::GOLD_ORE
                                        | blocks::DIAMOND_ORE
                                ) {
                                    blocks::STONE
                                } else {
                                    actual
                                };
                                assert_eq!(
                                    material,
                                    TerrainGenerator::coating(b, shape_top, y, steep)
                                );
                            }
                        }
                    }
                }
                for section in &chunk.sections {
                    assert_eq!(
                        section.non_air as usize,
                        section.states.count(|s| s != blocks::AIR)
                    );
                }
                assert_eq!(
                    surface_y(Generator::Terrain, seed, cx * 16, cz * 16),
                    terrain.surface_y(cx * 16, cz * 16)
                );
            }
        }
    }

    #[test]
    fn world_aligned_lattice_and_border_slopes() {
        for seed in [2026, -71] {
            let terrain = TerrainGenerator::new(seed);
            let mut border_max = 0;
            let mut interior_max = 0;
            for cz in -2..=2 {
                for cx in -2..=2 {
                    let a = terrain.generate(cx, cz);
                    let east = terrain.generate(cx + 1, cz);
                    let south = terrain.generate(cx, cz + 1);
                    // Shared lattice planes are exactly identical, including negative coordinates.
                    for i in 0..=4 {
                        let grid = terrain.grid(cx, cz);
                        let east_grid = terrain.grid(cx + 1, cz);
                        let south_grid = terrain.grid(cx, cz + 1);
                        assert_eq!(grid[i as usize * 5 + 4], east_grid[i as usize * 5]);
                        assert_eq!(grid[20 + i as usize], south_grid[i as usize]);
                    }
                    let top = |c: &Chunk, x, z| {
                        (MIN_Y..320)
                            .rev()
                            .find(|&y| {
                                let b = c.get(x, y, z);
                                blocks::info(b).solid
                                    && b != blocks::OAK_LOG
                                    && b != blocks::OAK_LEAVES
                            })
                            .unwrap()
                    };
                    for i in 0..16 {
                        border_max = border_max.max((top(&a, 15, i) - top(&east, 0, i)).abs());
                        border_max = border_max.max((top(&a, i, 15) - top(&south, i, 0)).abs());
                        for j in 0..15 {
                            interior_max =
                                interior_max.max((top(&a, j, i) - top(&a, j + 1, i)).abs());
                            interior_max =
                                interior_max.max((top(&a, i, j) - top(&a, i, j + 1)).abs());
                        }
                    }
                }
            }
            assert!(
                border_max <= interior_max + 3,
                "border={border_max} interior={interior_max}"
            );
            assert!(border_max <= 16);
        }
    }

    #[test]
    fn broad_distribution_and_height_bounds() {
        for seed in [0, 2026, -71] {
            let terrain = TerrainGenerator::new(seed);
            let (mut sea, mut mountain, mut total) = (0, 0, 0);
            let (mut low, mut high) = (i32::MAX, i32::MIN);
            for z in (-2048..=2048).step_by(64) {
                for x in (-2048..=2048).step_by(64) {
                    let y = terrain.surface_y(x, z);
                    sea += i32::from(y < SEA_LEVEL);
                    mountain += i32::from(y > 140);
                    total += 1;
                    low = low.min(y);
                    high = high.max(y);
                }
            }
            let ratio = sea as f64 / total as f64;
            eprintln!("seed={seed}: ocean={ratio:.3} mountains={mountain} range={low}..{high}");
            assert!((0.15..0.65).contains(&ratio));
            assert!(mountain > 0);
            assert!(low >= 1 && high <= 218);
        }
    }

    #[test]
    fn spawn_is_dry_with_headroom_and_legacy_is_unchanged() {
        for seed in [0, 2026, -71, 42] {
            for gen in [Generator::Flat, Generator::DebugHills] {
                assert_eq!(
                    spawn_point(gen, seed),
                    [0, surface_y(gen, seed, 0, 0) + 1, 0]
                );
            }
            let terrain = TerrainGenerator::new(seed);
            let [x, y, z] = spawn_point(Generator::Terrain, seed);
            assert!(x.abs() <= SPAWN_RADIUS && z.abs() <= SPAWN_RADIUS);
            assert!(y > SEA_LEVEL + 1);
            let c = terrain.generate(x.div_euclid(16), z.div_euclid(16));
            let (x, z) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
            assert!(blocks::info(c.get(x, y - 1, z)).solid);
            assert_eq!(c.get(x, y, z), blocks::AIR);
            assert_eq!(c.get(x, y + 1, z), blocks::AIR);
        }
        let ocean = (0..100)
            .map(TerrainGenerator::new)
            .find(|g| g.surface_y(0, 0) <= SEA_LEVEL)
            .unwrap();
        assert_eq!(ocean.find_spawn(0), None);
    }

    #[test]
    fn terrain2_spawn_has_clear_sky() {
        for seed in [0, 7, 2026, -71] {
            let t = terrain2(seed);
            let [x, y, z] = t.spawn_point();
            let chunk = t.generate(x.div_euclid(16), z.div_euclid(16));
            let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
            assert!(
                (SEA_LEVEL + 2..MIN_Y + HEIGHT).contains(&y),
                "seed {seed}: spawn height {y} outside the dry range"
            );
            assert!(
                blocks::info(chunk.get(lx, y - 1, lz)).solid,
                "seed {seed}: spawn lacks a solid floor"
            );
            for block_y in y..MIN_Y + HEIGHT {
                assert_eq!(
                    chunk.get(lx, block_y, lz),
                    blocks::AIR,
                    "seed {seed}: spawn column obstructed at ({x}, {block_y}, {z})"
                );
            }
        }
    }

    #[test]
    fn spawn_skips_a_dry_candidate_obstructed_by_a_tree() {
        for seed in 0..128 {
            let t = TerrainGenerator::new(seed);
            let top = t.surface_y(0, 0);
            if top <= SEA_LEVEL {
                continue;
            }
            let c = t.generate(0, 0);
            if (1..=2).any(|dy| c.get(0, top + dy, 0) != blocks::AIR) {
                assert_eq!(t.find_spawn(0), None);
                let [x, y, z] = t.spawn_point();
                assert_ne!((x, z), (0, 0));
                let c = t.generate(x.div_euclid(16), z.div_euclid(16));
                for dy in 0..2 {
                    assert_eq!(
                        c.get(x.rem_euclid(16) as usize, y + dy, z.rem_euclid(16) as usize),
                        blocks::AIR
                    );
                }
                return;
            }
        }
        panic!("samples must include an obstructed dry spawn candidate");
    }

    #[test]
    fn density_can_form_overhangs() {
        for seed in [2026, 0, -71] {
            let terrain = TerrainGenerator::new(seed);
            for z in (-2048..=2048).step_by(32) {
                for x in (-2048..=2048).step_by(32) {
                    let line = terrain.density_line(x, z);
                    let top = TerrainGenerator::top(&line);
                    if (1..top).any(|y| !TerrainGenerator::solid(&line, y)) {
                        let chunk = terrain.generate(x.div_euclid(16), z.div_euclid(16));
                        let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
                        for y in 1..top - 3 - 1 {
                            if !TerrainGenerator::solid(&line, y)
                                && TerrainGenerator::solid(&line, y + 1)
                            {
                                assert_eq!(chunk.get(lx, y + 1, lz), blocks::STONE);
                                return;
                            }
                        }
                    }
                }
            }
        }
        panic!("sampled mountains contained no overhangs");
    }

    #[test]
    fn height_histogram_has_no_cap_plateau() {
        let terrain = TerrainGenerator::new(2026);
        let mut bins = [0usize; 24];
        for iz in -256..256 {
            for ix in -256..256 {
                let y = terrain.surface_y(ix * 8, iz * 8);
                assert!((1..=218).contains(&y));
                bins[y as usize / 10] += 1;
            }
        }
        eprintln!("height histogram: {bins:?}");
        let highest = bins.iter().rposition(|&n| n > 0).unwrap();
        assert!(highest >= 14);
        assert!(bins[highest] <= 2 * bins[highest - 1]);
        // The upper mountain shoulder must taper too, rather than collect at a cap.
        assert!(bins[17] <= 2 * bins[16]);
        assert!(bins[18] <= 2 * bins[17]);
        assert!(bins[2] <= 2 * bins[3]);
        // Both joins have unit slope; neither side has a constant floor/ceiling.
        for knee in [BASE_LOW_KNEE, BASE_HIGH_KNEE] {
            assert!(
                (soft_height(knee + 0.001) - soft_height(knee - 0.001) - 0.002).abs() < 0.000001
            );
        }
        assert!(soft_height(-100.0) > soft_height(-200.0));
        assert!(soft_height(300.0) > soft_height(200.0));
    }

    #[test]
    fn climate_mapping_spreads_central_fbm_values() {
        let mut bins = [[0usize; 10]; 2];
        for seed in [0, 2026, -71] {
            let t = TerrainGenerator::new(seed);
            for iz in -64..64 {
                for ix in -64..64 {
                    for (i, field) in [&t.temperature, &t.humidity].iter().enumerate() {
                        let raw = field.sample2(ix as f64 * 0.31, iz as f64 * 0.31);
                        let v = if i == 0 {
                            TerrainGenerator::temperature_map(raw)
                        } else {
                            TerrainGenerator::climate_map(raw)
                        };
                        bins[i][((v * 10.0) as usize).min(9)] += 1;
                    }
                }
            }
        }
        eprintln!("temperature/humidity histograms: {bins:?}");
        for count in bins[0] {
            // Temperature retains broad intermediate belts instead of requiring uniformity.
            assert!((500..11000).contains(&count));
        }
        for count in bins[1] {
            assert!((3500..6500).contains(&count));
        }
    }

    #[test]
    fn climate_coverage_and_ties() {
        for kind in [
            TerrainKind::Sea,
            TerrainKind::Shallows,
            TerrainKind::Beach,
            TerrainKind::Land,
            TerrainKind::Mountain,
        ] {
            for ti in 0..=100 {
                for hi in 0..=100 {
                    let (t, h) = (ti as f64 / 100.0, hi as f64 / 100.0);
                    let id = biomes::select(t, h, kind);
                    assert_eq!(BIOMES[id as usize].terrain, kind);
                    // Independent ordered scan also fixes how equal distances resolve.
                    let mut best = (f64::INFINITY, 0);
                    for (i, b) in BIOMES
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| b.generator == 2 && b.terrain == kind)
                    {
                        let d = (t - (b.temperature[0] + b.temperature[1]) / 2.0).powi(2)
                            + (h - (b.humidity[0] + b.humidity[1]) / 2.0).powi(2);
                        if d < best.0 {
                            best = (d, i);
                        }
                    }
                    assert_eq!(id as usize, best.1);
                }
            }
        }
        assert_eq!(biomes::select(0.385, 0.5, TerrainKind::Sea), 6);
        for gen in [Generator::Flat, Generator::DebugHills] {
            assert_eq!(crate::biome_at(gen, 2026, -17, 16), 0);
        }
    }

    #[test]
    fn biome_distribution_and_representative_surfaces() {
        let mut seen = vec![false; BIOMES.len()];
        for seed in [0, 2026, -71] {
            let t = TerrainGenerator::new(seed);
            let mut counts = vec![0usize; BIOMES.len()];
            let mut land = 0;
            for iz in -256..256 {
                for ix in -256..256 {
                    let (x, z) = (ix * 32, iz * 32);
                    let top = t.surface_y(x, z);
                    let id = t.biome_for_height(x, z, top) as usize;
                    let b = &BIOMES[id];
                    counts[id] += 1;
                    if b.terrain == TerrainKind::Land {
                        land += 1;
                    }
                    if seen[id] {
                        continue;
                    }
                    let steep = [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
                        .iter()
                        .any(|&(nx, nz)| (t.surface_y(nx, nz) - top).abs() >= 3);
                    if steep {
                        continue;
                    }
                    seen[id] = true;
                    let c = t.generate(x.div_euclid(16), z.div_euclid(16));
                    let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
                    assert_eq!(t.biome_at(x, z) as usize, id);
                    assert_eq!(crate::biome_at(Generator::Terrain, seed, x, z) as usize, id);
                    assert_eq!(
                        c.get(lx, top, lz),
                        if top < SEA_LEVEL {
                            b.underwater
                        } else {
                            b.surface
                        }
                    );
                    if b.name == "dry_sands" {
                        assert_eq!(c.get(lx, top - 1, lz), blocks::SANDSTONE);
                    }
                    if b.name == "quiet_snow" {
                        assert_eq!(c.get(lx, top, lz), blocks::SNOW_BLOCK);
                    }
                    if b.freeze {
                        assert_eq!(c.get(lx, SEA_LEVEL, lz), blocks::ICE);
                        assert_eq!(c.get(lx, SEA_LEVEL - 1, lz), blocks::WATER);
                    }
                    assert_eq!(c, t.generate(x.div_euclid(16), z.div_euclid(16)));
                }
            }
            eprintln!("biomes seed={seed}: {counts:?}");
            for (i, b) in BIOMES.iter().enumerate().filter(|(_, b)| b.generator == 2) {
                if b.terrain == TerrainKind::Land {
                    assert!(counts[i] * 10 < land * 7);
                }
            }
        }
        for (i, b) in BIOMES.iter().enumerate().filter(|(_, b)| b.generator == 2) {
            assert!(seen[i], "missing {}", b.name);
        }
    }

    #[test]
    fn ambient_temperature_changes_gradually() {
        for seed in [2026, 1, 777] {
            let t = TerrainGenerator::new(seed);
            let mut max_delta = 0.0f64;
            for z in (-8192..8192).step_by(128) {
                for x in (-8192..8192).step_by(128) {
                    let (temperature, _) = t.climate_at(x, z, 80);
                    for (nx, nz) in [(x + 16, z), (x, z + 16)] {
                        max_delta = max_delta.max((temperature - t.climate_at(nx, nz, 80).0).abs());
                    }
                    // Height cooling is still applied independently of ambient climate.
                    assert!(
                        (t.climate_at(x, z, 130).0 - (temperature - 0.1).max(0.0)).abs() < 1e-12
                    );
                }
            }
            eprintln!("ambient temperature seed={seed}: max 16-block delta={max_delta:.5}");
            assert!(max_delta < 0.05, "seed={seed}: {max_delta}");
        }
    }

    #[test]
    fn hot_and_cold_neighbours_are_rare() {
        for seed in [2026, 1, 777] {
            let t = TerrainGenerator::new(seed);
            let grid: Vec<_> = (-128..128)
                .flat_map(|iz| {
                    let t = &t;
                    (-128..128).map(move |ix| t.biome_at(ix * 16, iz * 16))
                })
                .collect();
            let (mut pairs, mut abrupt) = (0usize, 0usize);
            let mut contacts = std::collections::BTreeMap::new();
            let hot = |b: &Biome| matches!(b.name, "dry_sands" | "sun_steppe");
            let cold = |b: &Biome| matches!(b.name, "quiet_snow" | "silent_floe");
            let land = |b: &Biome| matches!(b.terrain, TerrainKind::Land | TerrainKind::Beach);
            for z in 0..256 {
                for x in 0..256 {
                    let a = &BIOMES[grid[z * 256 + x] as usize];
                    for (nx, nz) in [(x + 1, z), (x, z + 1)] {
                        if nx >= 256 || nz >= 256 {
                            continue;
                        }
                        let b = &BIOMES[grid[nz * 256 + nx] as usize];
                        // Include coasts to catch steppe/frozen-sea contacts as well.
                        if a.terrain == TerrainKind::Mountain
                            || b.terrain == TerrainKind::Mountain
                            || !(land(a) || land(b))
                        {
                            continue;
                        }
                        pairs += 1;
                        let opposite = (hot(a) && cold(b)) || (cold(a) && hot(b));
                        abrupt += usize::from(opposite);
                        if opposite {
                            let key = if hot(a) {
                                (a.name, b.name)
                            } else {
                                (b.name, a.name)
                            };
                            *contacts.entry(key).or_insert(0usize) += 1;
                        }
                    }
                }
            }
            eprintln!(
                "climate neighbours seed={seed}: {abrupt}/{pairs} ({:.4}%)",
                abrupt as f64 * 100.0 / pairs as f64
            );
            eprintln!("contacts: {contacts:?}");
            assert!(pairs > 10000);
            assert!(abrupt * 200 <= pairs, "seed={seed}: {abrupt}/{pairs}");
        }
    }

    #[test]
    fn border_columns_use_world_coordinates() {
        for seed in [0, 2026, -71] {
            let t = TerrainGenerator::new(seed);
            for (cx, cz) in [(-1, -1), (0, 0), (31, -32)] {
                for (dx, dz) in [(0, 0), (1, 0), (0, 1)] {
                    let (cx, cz) = (cx + dx, cz + dz);
                    let c = t.generate(cx, cz);
                    for i in 0..16 {
                        for (lx, lz) in [(0, i), (15, i), (i, 0), (i, 15)] {
                            let (x, z) = (cx * 16 + lx as i32, cz * 16 + lz as i32);
                            let top = t.surface_y(x, z);
                            let b = &BIOMES[t.biome_at(x, z) as usize];
                            let steep = [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
                                .iter()
                                .any(|&(nx, nz)| (t.surface_y(nx, nz) - top).abs() >= 3);
                            let expected = if top < SEA_LEVEL {
                                b.underwater
                            } else if steep {
                                b.slope
                            } else {
                                b.surface
                            };
                            assert_eq!(c.get(lx, top, lz), expected);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn lava_matches_world_coordinates_across_chunk_borders_in_both_orders() {
        for (seed, cx, cz) in [(2026, -10, -10), (0, -9, -12), (-71, 11, -8)] {
            let t = TerrainGenerator::new(seed);
            let before = [
                t.generate_features(cx, cz, false, false, false),
                t.generate_features(cx + 1, cz, false, false, false),
            ];
            let west = t.generate(cx, cz);
            let east = t.generate(cx + 1, cz);
            assert_eq!(east, t.generate(cx + 1, cz));
            assert_eq!(west, t.generate(cx, cz));

            let mut shared_lava = 0;
            let border_x = (cx + 1) * 16;
            for z in 0..16 {
                let wz = cz * 16 + z as i32;
                for (i, (chunk, x, wx)) in [(&west, 15, border_x - 1), (&east, 0, border_x)]
                    .into_iter()
                    .enumerate()
                {
                    let top = t.surface_y(wx, wz);
                    let neighbors = [(wx - 1, wz), (wx + 1, wz), (wx, wz - 1), (wx, wz + 1)]
                        .map(|(x, z)| t.surface_y(x, z));
                    let underground = underground_at(&t.caves, wx, wz);
                    for y in MIN_Y..=CAVE_WATER_LEVEL {
                        let old = before[i].get(x, y, z);
                        let actual = chunk.get(x, y, z);
                        if old != blocks::WATER
                            && t.caves.is_cave(wx, y, wz, top, neighbors) == Some(blocks::WATER)
                        {
                            assert_eq!(actual, underground, "seed={seed} at {wx},{y},{wz}");
                        } else {
                            assert!(!matches!(actual, blocks::LAVA | blocks::OBSIDIAN));
                        }
                    }
                }
                shared_lava += (MIN_Y..=CAVE_WATER_LEVEL)
                    .filter(|&y| {
                        west.get(15, y, z) == blocks::LAVA && east.get(0, y, z) == blocks::LAVA
                    })
                    .count();
            }
            assert!(shared_lava > 0, "seed={seed}: no lava across the border");
        }
    }

    #[test]
    fn lava_regions_cover_about_one_fifth_of_the_map() {
        for seed in [2026, 0, -71] {
            let caves = Caves::new(seed);
            let mut count = 0;
            for z in (-4096..4096).step_by(8) {
                for x in (-4096..4096).step_by(8) {
                    count += usize::from(caves.is_lava_region(x, z));
                }
            }
            let share = count as f64 / (1024 * 1024) as f64;
            eprintln!(
                "lava region seed={seed}: {count}/1048576 ({:.2}%)",
                share * 100.0
            );
            assert!((0.15..=0.25).contains(&share));
        }
    }

    #[test]
    fn deep_caves_have_exposed_lava_without_water_contact_or_other_block_changes() {
        const RADIUS: i32 = 12;
        let range = -RADIUS..=RADIUS;
        // Normalized full-block fingerprints captured after correcting the round crown corners.
        // Trees are included, in chunk z/x and block y/z/x order.
        for (seed, baseline) in [
            (2026, 0x951502ad0c82ec3d),
            (0, 0xb9cd6f5c04ef2106),
            (-71, 0x341bc17e1a6cab22),
        ] {
            let terrain = TerrainGenerator::new(seed);
            let rows: Vec<Vec<_>> = range
                .clone()
                .map(|cz| range.clone().map(|cx| terrain.generate(cx, cz)).collect())
                .collect();
            let mut normalized = Fnv64::new();
            let (mut sources, mut exposed, mut walls, mut lava_chunks) = (0, 0, 0, 0);
            for row in &rows {
                for chunk in row {
                    let mut has_lava = false;
                    for y in MIN_Y..MIN_Y + world::HEIGHT {
                        for z in 0..16 {
                            for x in 0..16 {
                                let state = chunk.get(x, y, z);
                                normalized.u16(match state {
                                    blocks::LAVA | blocks::OBSIDIAN => blocks::WATER,
                                    // Diamond candidates only replace stone.
                                    blocks::DIAMOND_ORE => blocks::STONE,
                                    _ => state,
                                });
                                if state == blocks::OBSIDIAN {
                                    assert!(y <= CAVE_WATER_LEVEL);
                                    walls += 1;
                                }
                                if state != blocks::LAVA {
                                    continue;
                                }
                                assert!(y <= CAVE_WATER_LEVEL);
                                sources += 1;
                                exposed += usize::from(chunk.get(x, y + 1, z) == blocks::AIR);
                                has_lava = true;
                                let (wx, wz) = (chunk.cx * 16 + x as i32, chunk.cz * 16 + z as i32);
                                for (nx, nz) in
                                    [(wx - 1, wz), (wx + 1, wz), (wx, wz - 1), (wx, wz + 1)]
                                {
                                    let (cx, cz) = (nx.div_euclid(16), nz.div_euclid(16));
                                    if range.contains(&cx) && range.contains(&cz) {
                                        let neighbor =
                                            &rows[(cz + RADIUS) as usize][(cx + RADIUS) as usize];
                                        let adjacent = neighbor.get(
                                            nx.rem_euclid(16) as usize,
                                            y,
                                            nz.rem_euclid(16) as usize,
                                        );
                                        assert!(!blocks::is_water(adjacent), "seed={seed}: lava at {wx},{y},{wz} touches water at {nx},{y},{nz}");
                                    }
                                }
                            }
                        }
                    }
                    lava_chunks += usize::from(has_lava);
                }
            }
            assert_eq!(normalized.finish(), baseline, "seed={seed}");
            assert!(exposed > 0 && walls > 0, "seed={seed}");
            eprintln!(
                "deep caves seed={seed}: {sources} lava sources, {exposed} exposed, {walls} obsidian, {lava_chunks} chunks with lava"
            );
        }
    }

    #[test]
    fn heights_match_pre_biome_baseline() {
        // Captured by running the HEAD (pre-biome) generator on these probes.
        let mut hash = Fnv64::new();
        for seed in [0, 2026, -71] {
            let t = TerrainGenerator::new(seed);
            for z in (-2048..=2048).step_by(64) {
                for x in (-2048..=2048).step_by(64) {
                    hash.u16(t.surface_y(x, z) as u16);
                }
            }
        }
        assert_eq!(hash.finish(), 0xf3c5543374b0b4b8);
    }

    #[test]
    fn caves_match_coordinate_query_and_preserve_surface() {
        for (seed, lava_chunk, wall_chunk) in [
            (2026, (-8, -8), (-10, 2)),
            (0, (-10, -12), (-11, -12)),
            (-71, (12, -8), (-3, 3)),
        ] {
            let t = TerrainGenerator::new(seed);
            let (mut air, mut water, mut lava, mut walls) = (0, 0, 0, 0);
            let chunks = (-1..=1).flat_map(|z| (-1..=1).map(move |x| (x, z))).chain([
                (-13, 9),
                (-12, 9),
                (-13, 10),
                (-12, 10),
                (-20, -20),
                (20, 20),
                lava_chunk,
                wall_chunk,
            ]);
            for (cx, cz) in chunks {
                let before = t.generate_features(cx, cz, false, false, false);
                let after = t.generate_features(cx, cz, false, true, false);
                let entrances = t.entrances_for_chunk(cx, cz, 0);
                for z in 0..16 {
                    for x in 0..16 {
                        let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                        let top = t.surface_y(wx, wz);
                        let neighbors = [(wx - 1, wz), (wx + 1, wz), (wx, wz - 1), (wx, wz + 1)]
                            .map(|(x, z)| t.surface_y(x, z));
                        let underground = underground_at(&t.caves, wx, wz);
                        for y in MIN_Y..320 {
                            let old = before.get(x, y, z);
                            let cave = t.caves.is_cave(wx, y, wz, top, neighbors);
                            let passage = entrances.iter().any(|e| e.contains(wx, y, wz))
                                && crate::entrances::removable(
                                    old,
                                    y,
                                    *neighbors.iter().min().unwrap(),
                                );
                            let expected = if passage {
                                blocks::AIR
                            } else if old != blocks::AIR && old != blocks::WATER {
                                match cave {
                                    Some(blocks::WATER) => underground,
                                    Some(state) => state,
                                    None => old,
                                }
                            } else {
                                old
                            };
                            let support = y <= top
                                && expected == blocks::AIR
                                && entrances.iter().any(|e| e.supports(wx, y, wz));
                            let expected = if support { blocks::STONE } else { expected };
                            assert_eq!(
                                after.get(x, y, z),
                                expected,
                                "seed={seed} at {wx},{y},{wz}"
                            );
                            if y > top - 6 || y < MIN_Y + 6 {
                                assert_eq!(cave, None);
                                if !passage && !support {
                                    assert_eq!(after.get(x, y, z), old);
                                }
                            }
                            if let Some(state) = cave {
                                assert_eq!(
                                    state,
                                    if y <= CAVE_WATER_LEVEL {
                                        blocks::WATER
                                    } else {
                                        blocks::AIR
                                    }
                                );
                                if old != blocks::AIR && old != blocks::WATER {
                                    water += usize::from(expected == blocks::WATER);
                                    air += usize::from(expected == blocks::AIR);
                                    lava += usize::from(expected == blocks::LAVA);
                                    walls += usize::from(expected == blocks::OBSIDIAN);
                                }
                            }
                        }
                    }
                }
            }
            assert!(air > 0 && water > 0 && lava > 0 && walls > 0, "seed={seed}");
        }
    }

    #[test]
    fn entrances_open_the_surface_and_preserve_coasts_and_outer_regions() {
        let t = TerrainGenerator::new(2026);
        let mut openings = 0;
        for cz in -20..=20 {
            for cx in -20..=20 {
                // Broad, deterministic probes plus all columns around the closest entrance.
                if (!(-13..=-12).contains(&cx) || !(9..=10).contains(&cz))
                    && (cx % 4 != 0 || cz % 4 != 0)
                {
                    continue;
                }
                let before = t.generate_features(cx, cz, false, false, false);
                let after = t.generate_features(cx, cz, false, true, false);
                let entrances = t.entrances_for_chunk(cx, cz, 0);
                for z in 0..16 {
                    for x in 0..16 {
                        let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                        let top = t.surface_y(wx, wz);
                        for y in top - 5..=top {
                            if !entrances.iter().any(|e| e.contains(wx, y, wz)) {
                                assert_eq!(before.get(x, y, z), after.get(x, y, z));
                            }
                        }
                        if after.get(x, top, z) == blocks::AIR {
                            openings += 1;
                            assert!(entrances.iter().any(|e| e.contains(wx, top, wz)));
                            assert_ne!(before.get(x, top, z), blocks::AIR);
                        }
                    }
                }
            }
        }
        assert!(openings > 0);
    }

    #[test]
    fn spawn_skips_surface_holes() {
        for seed in 0..10000 {
            let t = TerrainGenerator::new(seed);
            let top = t.surface_y(0, 0);
            if !t
                .entrances_for_chunk(0, 0, 0)
                .iter()
                .any(|e| e.contains(0, top, 0))
            {
                continue;
            }
            let c = t.generate(0, 0);
            if c.get(0, top, 0) != blocks::AIR {
                continue;
            }
            assert_eq!(t.find_spawn(0), None);
            let [x, y, z] = t.spawn_point();
            assert_ne!((x, z), (0, 0));
            let c = t.generate(x.div_euclid(16), z.div_euclid(16));
            let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
            assert_eq!(y, t.surface_y(x, z) + 1);
            assert!(blocks::info(c.get(lx, y - 1, lz)).solid);
            assert_eq!(c.get(lx, y, lz), blocks::AIR);
            assert_eq!(c.get(lx, y + 1, lz), blocks::AIR);
            return;
        }
        panic!("probes must include a seed with a surface hole at the first spawn candidate");
    }

    #[test]
    fn entrance_regions_cover_a_small_fraction_of_land() {
        for seed in [2026, 0, -71] {
            let t = TerrainGenerator::new(seed);
            let (mut land, mut region) = (0, 0);
            for z in (-4096..4096).step_by(32) {
                for x in (-4096..4096).step_by(32) {
                    let top = t.surface_y(x, z);
                    if top > SEA_LEVEL {
                        land += 1;
                        // Sample the region independently of the coastal exclusion.
                        region += usize::from(
                            t.caves.entrance_value(x, z) > crate::caves::ENTRANCE_THRESHOLD,
                        );
                    }
                }
            }
            let ratio = region as f64 / land as f64;
            eprintln!(
                "entrance region seed={seed}: {region}/{land} = {:.4}%",
                ratio * 100.0
            );
            assert!((0.10..=0.16).contains(&ratio));
        }
    }

    #[test]
    fn cave_air_never_touches_terrain_water() {
        for seed in [2026, 0, -71] {
            let t = TerrainGenerator::new(seed);
            let mut contacts = 0;
            for cz in -10..=10 {
                for cx in -10..=10 {
                    let chunk = t.generate_features(cx, cz, false, true, false);
                    let heights: [[i32; 18]; 18] = std::array::from_fn(|z| {
                        std::array::from_fn(|x| {
                            t.surface_y(cx * 16 + x as i32 - 1, cz * 16 + z as i32 - 1)
                        })
                    });
                    for z in 0..16 {
                        for x in 0..16 {
                            let top = heights[z + 1][x + 1];
                            let lowest = [
                                heights[z + 1][x],
                                heights[z + 1][x + 2],
                                heights[z][x + 1],
                                heights[z + 2][x + 1],
                            ]
                            .into_iter()
                            .min()
                            .unwrap();
                            for y in (crate::caves::CAVE_WATER_LEVEL + 1).max(lowest + 1)
                                ..=SEA_LEVEL.min(top)
                            {
                                contacts += usize::from(chunk.get(x, y, z) == blocks::AIR);
                            }
                        }
                    }
                }
            }
            eprintln!("terrain-water adjacent cave-air blocks seed={seed}: {contacts}");
            assert_eq!(contacts, 0);
        }
    }

    #[test]
    fn cave_volume_ratio() {
        for seed in [2026, 0, -71] {
            let t = TerrainGenerator::new(seed);
            let (mut carved, mut volume, mut pools) = (0u64, 0u64, 0usize);
            // 81 spaced chunks cover 1 km square, with every underground block counted.
            for cz in -4..=4 {
                for cx in -4..=4 {
                    let (cx, cz) = (cx * 8, cz * 8);
                    let before = t.generate_features(cx, cz, false, false, false);
                    let after = t.generate_features(cx, cz, false, true, false);
                    let entrances = t.entrances_for_chunk(cx, cz, 0);
                    for z in 0..16 {
                        for x in 0..16 {
                            let top = t.surface_y(cx * 16 + x as i32, cz * 16 + z as i32);
                            let level = crate::caves::CAVE_WATER_LEVEL;
                            pools += usize::from(
                                after.get(x, level, z) == blocks::WATER
                                    && after.get(x, level + 1, z) == blocks::AIR
                                    && before.get(x, level, z) == blocks::STONE
                                    && before.get(x, level + 1, z) == blocks::STONE,
                            );
                            for y in -56..=top - 6 {
                                volume += 1;
                                carved += u64::from(before.get(x, y, z) != after.get(x, y, z));
                            }
                            // Protected roof blocks are identical, including sea floors.
                            for y in top - 5..=top {
                                let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                                if !entrances.iter().any(|e| e.contains(wx, y, wz)) {
                                    assert_eq!(before.get(x, y, z), after.get(x, y, z));
                                }
                            }
                        }
                    }
                }
            }
            let ratio = carved as f64 / volume as f64;
            eprintln!(
                "caves seed={seed}: {carved}/{volume} = {:.4}%",
                ratio * 100.0
            );
            assert!((0.04..=0.08).contains(&ratio));
            assert!(
                pools > 0,
                "seed={seed}: no groundwater pool in broad probes"
            );
        }
    }

    #[test]
    fn surface_metadata_baseline() {
        let mut h = Fnv64::new();
        for seed in [2026, 0, -71] {
            let t = TerrainGenerator::new(seed);
            for v in t.spawn_point() {
                h.u16(v as u16);
            }
            for cz in -2..=2 {
                for cx in -2..=2 {
                    for b in t.biome_cells(cx, cz) {
                        h.u16(b);
                    }
                    for z in 0..16 {
                        for x in 0..16 {
                            let (x, z) = (cx * 16 + x, cz * 16 + z);
                            h.u16(t.surface_y(x, z) as u16);
                            h.u16(t.biome_at(x, z));
                        }
                    }
                }
            }
        }
        // Captured before caves: surface_y, biome_at, biome_cells and spawn_point.
        assert_eq!(h.finish(), 13697186662624202043);
    }

    #[test]
    fn entrance_surface_sampler_matches_geological_queries() {
        for seed in [2026, 0, -71] {
            let t = TerrainGenerator::new(seed);
            for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                let mut sample = t.surface_sampler();
                for (x, z) in [(-17, 15), (16, -33)] {
                    for step in -39..=39 {
                        let (x, z) = (x + dx * step, z + dz * step);
                        assert_eq!(sample(x, z), t.surface_y(x, z));
                    }
                }
            }
        }
    }

    #[test]
    fn terrain_reference_fingerprint() {
        assert_eq!(terrain_fingerprint(2026), 0xd8a5af4b4cc23828);
    }
}
