use world::Chunk;

use crate::{village, village_v1, Generator, TerrainGenerator};

pub(crate) enum VillagePlan {
    None,
    V1(Vec<village_v1::Village>),
    V2(Vec<village::Village>),
}

impl VillagePlan {
    pub(crate) fn for_chunk(
        terrain: &TerrainGenerator,
        cx: i32,
        cz: i32,
        surface: &mut impl FnMut(i32, i32) -> i32,
    ) -> Self {
        match terrain.generator() {
            Generator::Terrain2Villages => Self::V1(village_v1::plan(terrain, cx, cz, surface)),
            Generator::Terrain2VillagesV2 | Generator::Terrain2Wild => {
                Self::V2(village::plan(terrain, cx, cz, surface))
            }
            _ => Self::None,
        }
    }

    pub(crate) fn clears_tree_root(&self, x: i32, z: i32) -> bool {
        match self {
            Self::None => false,
            Self::V1(villages) => villages.iter().any(|v| v.clears_tree_root(x, z)),
            Self::V2(villages) => villages.iter().any(|v| v.clears_tree_root(x, z)),
        }
    }

    pub(crate) fn overlaps_decoration(&self, x: i32, z: i32, radius: i32) -> bool {
        match self {
            Self::None => false,
            Self::V1(villages) => villages.iter().any(|v| v.overlaps_decoration(x, z, radius)),
            Self::V2(villages) => villages.iter().any(|v| v.overlaps_decoration(x, z, radius)),
        }
    }

    /// Places structures in world coordinates after trees and plants.
    pub(crate) fn place(
        &self,
        terrain: &TerrainGenerator,
        chunk: &mut Chunk,
        cx: i32,
        cz: i32,
        surface: &mut impl FnMut(i32, i32) -> i32,
    ) {
        match self {
            Self::None => {}
            Self::V1(villages) => village_v1::place(terrain, villages, chunk, cx, cz, surface),
            Self::V2(villages) => village::place(terrain, villages, chunk, cx, cz, surface),
        }
    }
}
