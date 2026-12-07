use world::{blocks::*, BlockState};

#[derive(Clone, Copy)]
pub(super) struct Style {
    pub pillar: BlockState,
    pub wall: BlockState,
    pub stairs: BlockState,
    pub slab: BlockState,
    pub door: BlockState,
    pub foundation: BlockState,
    pub road: BlockState,
    pub flat_roof: Option<BlockState>,
    mud_base: bool,
}

impl Style {
    pub(super) fn for_biome(name: &str, alternate: bool) -> Self {
        let (pillar, wall, stairs, slab, door, foundation, road) = match name {
            "amber_savanna" | "amber_plateau" | "mesa_woods" => (
                ACACIA_LOG,
                ACACIA_PLANKS,
                ACACIA_STAIRS,
                ACACIA_SLAB,
                ACACIA_DOOR,
                COBBLESTONE,
                DIRT_PATH,
            ),
            "verdant_tangle" | "sparse_tangle" => (
                JUNGLE_LOG,
                JUNGLE_PLANKS,
                JUNGLE_STAIRS,
                JUNGLE_SLAB,
                JUNGLE_DOOR,
                MOSSY_COBBLESTONE,
                DIRT_PATH,
            ),
            "birch_glade" | "tall_birchwood" => (
                BIRCH_LOG,
                BIRCH_PLANKS,
                OAK_STAIRS,
                OAK_SLAB,
                BIRCH_DOOR,
                COBBLESTONE,
                DIRT_PATH,
            ),
            "blossom_vale" => (
                CHERRY_LOG,
                CHERRY_PLANKS,
                DARK_OAK_STAIRS,
                DARK_OAK_SLAB,
                CHERRY_DOOR,
                STONE_BRICKS,
                DIRT_PATH,
            ),
            "broadleaf_wood" => (
                if alternate { DARK_OAK_LOG } else { OAK_LOG },
                OAK_PLANKS,
                DARK_OAK_STAIRS,
                DARK_OAK_SLAB,
                OAK_DOOR,
                COBBLESTONE,
                DIRT_PATH,
            ),
            "pale_thicket" => (
                PALE_OAK_LOG,
                PALE_OAK_PLANKS,
                DARK_OAK_STAIRS,
                DARK_OAK_SLAB,
                DARK_OAK_DOOR,
                MOSSY_COBBLESTONE,
                GRAVEL,
            ),
            "mire_flats" => (
                MANGROVE_LOG,
                MANGROVE_PLANKS,
                MANGROVE_STAIRS,
                MANGROVE_SLAB,
                MANGROVE_DOOR,
                COBBLESTONE,
                DIRT_PATH,
            ),
            "spruce_reach" | "old_spruce_reach" | "snowy_spruce" | "tundra_flat" | "frost_tops"
            | "spike_field" | "sharp_crest" => (
                SPRUCE_LOG,
                SPRUCE_PLANKS,
                SPRUCE_STAIRS,
                SPRUCE_SLAB,
                SPRUCE_DOOR,
                STONE_BRICKS,
                GRAVEL,
            ),
            "dune_waste" => (
                SANDSTONE,
                SANDSTONE,
                COBBLESTONE_STAIRS,
                COBBLESTONE_SLAB,
                ACACIA_DOOR,
                SANDSTONE,
                SANDSTONE,
            ),
            "red_mesa" | "spire_badlands" => (
                TERRACOTTA,
                RED_SANDSTONE,
                COBBLESTONE_STAIRS,
                COBBLESTONE_SLAB,
                ACACIA_DOOR,
                RED_SANDSTONE,
                RED_SANDSTONE,
            ),
            _ => (
                OAK_LOG,
                if alternate { BIRCH_PLANKS } else { OAK_PLANKS },
                SPRUCE_STAIRS,
                SPRUCE_SLAB,
                OAK_DOOR,
                COBBLESTONE,
                DIRT_PATH,
            ),
        };
        let flat_roof = match name {
            "dune_waste" => Some(TERRACOTTA),
            "red_mesa" | "spire_badlands" => Some(RED_SANDSTONE),
            _ => None,
        };
        Self {
            pillar,
            wall,
            stairs,
            slab,
            door,
            foundation,
            road,
            flat_roof,
            mud_base: name == "mire_flats",
        }
    }

    pub(super) fn plaza(self) -> BlockState {
        match self.foundation {
            MOSSY_COBBLESTONE => MOSSY_STONE_BRICKS,
            SANDSTONE | RED_SANDSTONE => self.foundation,
            _ => STONE_BRICKS,
        }
    }

    pub(super) fn support(
        self,
        p: [i32; 2],
        top: i32,
        floor: i32,
        emit: &mut impl FnMut([i32; 2], i32, BlockState),
    ) {
        for y in top + 1..floor {
            emit(
                p,
                y,
                if self.mud_base && y < floor - 1 {
                    MUD
                } else {
                    self.foundation
                },
            );
        }
    }
}
