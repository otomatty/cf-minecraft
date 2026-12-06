use world::Chunk;

use crate::{
    village::{self, Village},
    TerrainGenerator,
};

pub(crate) use village::plan;

/// Places structures in world coordinates after trees and plants.
pub(crate) fn place(
    terrain: &TerrainGenerator,
    villages: &[Village],
    chunk: &mut Chunk,
    cx: i32,
    cz: i32,
    surface: &mut impl FnMut(i32, i32) -> i32,
) {
    village::place(terrain, villages, chunk, cx, cz, surface);
}
