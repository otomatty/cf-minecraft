use world::Chunk;

use crate::TerrainGenerator;

/// Places V2 structures after trees and plants. Structures may overwrite both,
/// but their footprints should avoid cave entrances.
///
/// Derive each structure's position from the seed and its world-aligned plot.
/// Check nearby plots for structures that cross chunk boundaries, and write
/// only blocks inside the chunk being generated. Keep no shared mutable state.
pub(crate) fn place(_terrain: &TerrainGenerator, _chunk: &mut Chunk, _cx: i32, _cz: i32) {}
