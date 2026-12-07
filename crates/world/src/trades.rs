//! Villager trade offers, generated from the item registry.
pub const MAX_OFFERS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trade {
    pub stage: u8,
    pub payment: [Option<(u16, u8)>; 2],
    pub result: (u16, u8),
    pub max_uses: u8,
}

include!(concat!(env!("OUT_DIR"), "/trades.rs"));
