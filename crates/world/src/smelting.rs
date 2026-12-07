//! Data-driven single-item smelting, measured in integer ticks.
pub const SMELT_TICKS: u16 = 160;
pub const FAST_SMELT_TICKS: u16 = SMELT_TICKS / 2;
include!(concat!(env!("OUT_DIR"), "/smelting.rs"));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FurnaceKind {
    #[default]
    Furnace,
    BlastFurnace,
    Smoker,
}

impl FurnaceKind {
    pub fn for_block(state: u16) -> Option<Self> {
        match crate::blocks::block(state)?.first {
            crate::blocks::FURNACE => Some(Self::Furnace),
            crate::blocks::BLAST_FURNACE => Some(Self::BlastFurnace),
            crate::blocks::SMOKER => Some(Self::Smoker),
            _ => None,
        }
    }

    pub fn ticks(self) -> u16 {
        match self {
            Self::Furnace => SMELT_TICKS,
            Self::BlastFurnace | Self::Smoker => FAST_SMELT_TICKS,
        }
    }

    pub fn output(self, input: u16) -> Option<u16> {
        let &(_, output, blasting) = RECIPES.iter().find(|r| r.0 == input)?;
        match self {
            Self::Furnace => Some(output),
            Self::BlastFurnace => blasting.then_some(output),
            Self::Smoker => crate::items::food(output).map(|_| output),
        }
    }
}

pub fn output(input: u16) -> Option<u16> {
    FurnaceKind::Furnace.output(input)
}
