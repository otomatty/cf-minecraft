//! Climate representatives and surface recipes by generator.
use crate::BlockState;

pub type BiomeId = u16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainKind {
    Sea,
    Shallows,
    Beach,
    Land,
    Mountain,
    DeepSea,
    River,
    Highland,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeShape {
    None,
    Round,
    Cone,
    Broad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precipitation {
    None,
    Rain,
    Snow,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patch {
    pub block: BlockState,
    pub min: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreeKind {
    pub log: BlockState,
    pub leaves: BlockState,
    pub shape: TreeShape,
    pub height: [u8; 2],
    pub weight: u16,
    pub big: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plant {
    pub blocks: &'static [BlockState],
    pub chance: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundCover {
    pub block: BlockState,
    pub chance: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cactus {
    pub chance: f64,
    pub height: [u8; 2],
    pub flower: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kelp {
    pub chance: f64,
    pub height: [u8; 2],
}

/// Free-standing columns rising from the surface (ice spikes, rock spires).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pillars {
    /// None: each block follows the biome's bands at its height.
    pub block: Option<BlockState>,
    pub accent: BlockState,
    pub accent_chance: f64,
    /// Probability per 8x8-block plot.
    pub chance: f64,
    pub height: [u8; 2],
    pub radius: [u8; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HugeMushrooms {
    /// Probability per 8x8-block plot.
    pub chance: f64,
    pub height: [u8; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Biome {
    pub generator: u8,
    pub climate_select: bool,
    pub precipitation: Precipitation,
    pub tree_density: f64,
    pub tree_shape: TreeShape,
    pub tree_height: [u8; 2],
    pub terrain: TerrainKind,
    pub depth: u8,
    pub underwater: BlockState,
    pub slope: BlockState,
    pub freeze: bool,
    pub name: &'static str,
    pub surface: BlockState,
    pub subsurface: BlockState,
    pub grass_color: [u8; 3],
    pub leaves_color: [u8; 3],
    pub water_color: [u8; 3],
    /// Climate representative is the midpoint of each normalized range.
    pub temperature: [f64; 2],
    pub humidity: [f64; 2],
    pub patches: &'static [Patch],
    /// Underwater top-layer patches used only by generator 6 (coral reefs).
    pub reef: &'static [Patch],
    pub bands: &'static [BlockState],
    pub ice_floes: bool,
    pub trees: &'static [TreeKind],
    pub plants: &'static [Plant],
    /// Stage 4 recipes used by generator 7.
    pub flora_plants: &'static [Plant],
    pub ground_cover: &'static [GroundCover],
    pub cactus: Option<Cactus>,
    pub coral_fans: f64,
    pub water_plants: &'static [Plant],
    pub kelp: Option<Kelp>,
    pub lily_pads: f64,
    /// Bamboo stalks per column (generator 6); same shape as kelp.
    pub bamboo: Option<Kelp>,
    pub vines: f64,
    pub pillars: Option<Pillars>,
    pub huge_mushrooms: Option<HugeMushrooms>,
}

include!(concat!(env!("OUT_DIR"), "/biomes.rs"));

/// Biomes for a generator, in registry order with their global IDs.
pub fn iter_for(generator: u8) -> impl ExactSizeIterator<Item = (BiomeId, &'static Biome)> {
    let ids = match generator {
        2 => BIOME_IDS_BY_GENERATOR[0],
        3 => BIOME_IDS_BY_GENERATOR[1],
        6 => BIOME_IDS_BY_GENERATOR[2],
        _ => &[],
    };
    ids.iter().map(|&id| (id, &BIOMES[usize::from(id)]))
}

/// Nearest climate representative for generator 2. Registry order breaks ties.
/// Panics if the terrain kind is unsupported by generator 2.
pub fn select(temperature: f64, humidity: f64, kind: TerrainKind) -> BiomeId {
    select_for(2, temperature, humidity, kind)
}

/// Nearest climate representative for this generator and terrain kind.
/// Registry order breaks ties. Panics if the generator or terrain kind is unsupported.
pub fn select_for(generator: u8, temperature: f64, humidity: f64, kind: TerrainKind) -> BiomeId {
    iter_for(generator)
        .filter(|(_, b)| b.climate_select && b.terrain == kind)
        .min_by(|(_, a), (_, b)| {
            let distance = |b: &Biome| {
                let dt = temperature - (b.temperature[0] + b.temperature[1]) * 0.5;
                let dh = humidity - (b.humidity[0] + b.humidity[1]) * 0.5;
                dt * dt + dh * dh
            };
            distance(a).total_cmp(&distance(b))
        })
        .unwrap()
        .0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;

    #[test]
    fn original_biomes_have_valid_surface_blocks() {
        let original_names = [
            "mild_meadow",
            "dry_sands",
            "rain_grove",
            "sun_steppe",
            "quiet_snow",
            "reed_mire",
            "open_tide",
            "silent_floe",
            "clear_shoal",
            "pale_strand",
            "shingle_edge",
            "bare_ridge",
            "white_crest",
        ];
        assert_eq!(BIOMES.len(), 57);
        assert_eq!(iter_for(2).len(), 13);
        assert_eq!(iter_for(3).len(), 41);
        assert_eq!(iter_for(6).len(), 44);
        // Generator 6 extends generator 3 and keeps its order.
        assert!(iter_for(3).all(|(id, _)| iter_for(6).any(|(other, _)| other == id)));
        for (b, name) in BIOMES.iter().zip(original_names) {
            assert_eq!(b.name, name);
            assert_eq!(b.generator, 2);
            assert!(b.patches.is_empty() && b.bands.is_empty());
            assert!(b.trees.is_empty() && b.plants.is_empty());
            assert!(!b.ice_floes);
        }
        assert_eq!(BIOMES[0].surface, blocks::GRASS_BLOCK);
        assert_eq!(BIOMES[0].subsurface, blocks::DIRT);
        assert_eq!(BIOMES[1].surface, blocks::SAND);
        for b in BIOMES {
            assert!(blocks::is_valid(b.surface) && blocks::is_valid(b.subsurface));
        }
    }

    #[test]
    fn climate_selection_uses_the_requested_generator() {
        let mut seen = [false; BIOMES.len()];
        for kind in [
            TerrainKind::Sea,
            TerrainKind::Shallows,
            TerrainKind::Beach,
            TerrainKind::Land,
            TerrainKind::Mountain,
            TerrainKind::DeepSea,
            TerrainKind::River,
            TerrainKind::Highland,
        ] {
            let original_kind = !matches!(
                kind,
                TerrainKind::DeepSea | TerrainKind::River | TerrainKind::Highland
            );
            for ti in 0..=100 {
                for hi in 0..=100 {
                    let (t, h) = (f64::from(ti) / 100.0, f64::from(hi) / 100.0);
                    if original_kind {
                        let id = usize::from(select(t, h, kind));
                        assert_eq!(BIOMES[id].generator, 2);
                        assert_eq!(BIOMES[id].terrain, kind);
                    }
                    let id = usize::from(select_for(3, t, h, kind));
                    assert_ne!(id, usize::from(MUSHROOM_ISLE));
                    assert_eq!(BIOMES[id].generator, 3);
                    assert_eq!(BIOMES[id].terrain, kind);
                    seen[id] = true;
                    let wild = usize::from(select_for(6, t, h, kind));
                    assert_ne!(wild, usize::from(MUSHROOM_ISLE));
                    assert!(matches!(BIOMES[wild].generator, 3 | 6));
                    assert_eq!(BIOMES[wild].terrain, kind);
                    seen[wild] = true;
                }
            }
        }
        for (id, b) in BIOMES.iter().enumerate().skip(13) {
            assert!(matches!(b.generator, 3 | 6));
            assert_eq!(seen[id], b.climate_select, "{} ({:?})", b.name, b.terrain);
        }
    }
}
