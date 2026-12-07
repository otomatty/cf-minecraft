//! Relative profession weights by biome, generated from the registry.

/// Trade order: armorer, weaponsmith, toolsmith, butcher, cartographer, fletcher,
/// librarian, stonemason, leatherworker, fisherman, shepherd, farmer, cleric.
pub const PROFESSIONS: usize = 13;

/// Weights for the biome, or the default weights for an unlisted biome ID.
pub fn weights(biome: u16) -> &'static [u8; PROFESSIONS] {
    profile(biome).1
}

/// Registry group for the biome, or "default" for an unlisted biome ID.
pub fn group_name(biome: u16) -> &'static str {
    profile(biome).0
}

include!(concat!(env!("OUT_DIR"), "/village_professions.rs"));
