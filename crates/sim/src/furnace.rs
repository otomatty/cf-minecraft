//! Loaded, shared furnace state. All durations are integer ticks.
use crate::inventory::{subtract, Stack};
use world::{
    io::{DecodeError, Reader, Writer},
    items,
    smelting::FurnaceKind,
};
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Furnace {
    pub kind: FurnaceKind,
    pub slots: [Option<Stack>; 3],
    pub burn: u32,
    pub total: u32,
    pub progress: u16,
}
impl Furnace {
    pub fn tick(&mut self) {
        let output = self.slots[0].and_then(|s| self.kind.output(s.item));
        let ready = output.is_some_and(|item| {
            self.slots[2]
                .is_none_or(|s| s.item == item && s.count < items::info(item).unwrap().max_stack)
        });
        if ready && self.burn == 0 {
            if let Some(ticks) = self.slots[1].and_then(|s| items::info(s.item)?.fuel) {
                subtract(&mut self.slots[1], 1);
                self.burn = ticks;
                self.total = ticks;
            }
        }
        if self.burn == 0 {
            self.progress = 0;
            return;
        }
        self.burn -= 1;
        if !ready {
            self.progress = 0;
            return;
        }
        self.progress += 1;
        if self.progress == self.kind.ticks() {
            subtract(&mut self.slots[0], 1);
            self.slots[2] = Some(Stack {
                item: output.unwrap(),
                count: self.slots[2].map_or(1, |s| s.count + 1),
                damage: 0,
            });
            self.progress = 0;
        }
    }
    pub fn write(&self, w: &mut Writer, with_damage: bool) {
        for s in self.slots {
            Stack::write_slot(s, w, with_damage);
        }
        w.raw(&self.burn.to_be_bytes());
        w.raw(&self.total.to_be_bytes());
        w.u16(self.progress);
    }
    pub fn read(
        r: &mut Reader<'_>,
        with_damage: bool,
        kind: FurnaceKind,
    ) -> Result<Self, DecodeError> {
        let mut f = Self {
            kind,
            ..Self::default()
        };
        for s in &mut f.slots {
            *s = Stack::read_slot(r, with_damage)?;
        }
        f.burn = r.i32()? as u32;
        f.total = r.i32()? as u32;
        f.progress = r.u16()?.min(kind.ticks() - 1);
        if f.burn > f.total {
            return Err(DecodeError);
        }
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::smelting;
    #[test]
    fn reads_saved_durations_after_balance_changes() {
        let total = u32::MAX;
        assert!(!items::ITEMS.iter().any(|i| i.fuel == Some(total)));
        for progress in [
            0,
            smelting::SMELT_TICKS - 1,
            smelting::SMELT_TICKS,
            u16::MAX,
        ] {
            let mut f = Furnace {
                slots: [stack("iron_ore", 1), None, None],
                burn: total,
                total,
                progress,
                ..Furnace::default()
            };
            let mut w = Writer::new();
            f.write(&mut w, false);
            f.progress = progress.min(smelting::SMELT_TICKS - 1);
            assert_eq!(
                Furnace::read(&mut Reader::new(&w.finish()), false, FurnaceKind::Furnace).unwrap(),
                f
            );
        }
    }
    #[test]
    fn rejects_saved_burn_greater_than_total() {
        for (burn, total) in [(1, 0), (1001, 1000)] {
            let f = Furnace {
                burn,
                total,
                ..Furnace::default()
            };
            let mut w = Writer::new();
            f.write(&mut w, false);
            assert!(
                Furnace::read(&mut Reader::new(&w.finish()), false, FurnaceKind::Furnace).is_err()
            );
        }
    }
    fn stack(name: &str, count: u8) -> Option<Stack> {
        Some(Stack {
            item: items::by_name(name).unwrap(),
            count,
            damage: 0,
        })
    }
    #[test]
    fn smelts_each_160_ticks_and_burns_without_a_viewer() {
        let mut f = Furnace {
            slots: [stack("iron_ore", 3), stack("coal", 1), None],
            ..Furnace::default()
        };
        for n in 1..=480 {
            f.tick();
            assert_eq!(f.slots[2].map_or(0, |s| s.count), (n / 160) as u8);
        }
        assert_eq!(f.slots[0], None);
        assert_eq!((f.burn, f.total, f.progress), (1120, 1600, 0));
        for _ in 0..1120 {
            f.tick();
        }
        f.slots[0] = stack("iron_ore", 1);
        for _ in 0..160 {
            f.tick();
        }
        assert_eq!(f.slots[2], stack("iron_ingot", 3));
        f.slots[1] = stack("coal", 1);
        for _ in 0..160 {
            f.tick();
        }
        assert_eq!(f.slots[2], stack("iron_ingot", 4));
    }
    #[test]
    fn cooks_fish_in_the_furnace_and_smoker() {
        use smelting::FurnaceKind;
        for kind in [FurnaceKind::Furnace, FurnaceKind::Smoker] {
            for (input, output) in [("cod", "cooked_cod"), ("salmon", "cooked_salmon")] {
                let mut furnace = Furnace {
                    kind,
                    slots: [stack(input, 1), stack("coal", 1), None],
                    ..Furnace::default()
                };
                for _ in 1..kind.ticks() {
                    furnace.tick();
                    assert_eq!(furnace.slots[2], None);
                }
                furnace.tick();
                assert_eq!(furnace.slots[0], None);
                assert_eq!(furnace.slots[2], stack(output, 1));
            }
        }
    }

    #[test]
    fn smelts_raw_beef_gold_ore_and_potatoes() {
        for (input, output) in [
            ("raw_beef", "cooked_beef"),
            ("gold_ore", "gold_ingot"),
            ("potato", "baked_potato"),
            ("clay_ball", "brick"),
            ("clay", "terracotta"),
        ] {
            let mut f = Furnace {
                slots: [stack(input, 1), stack("coal", 1), None],
                ..Furnace::default()
            };
            for _ in 1..smelting::SMELT_TICKS {
                f.tick();
                assert_eq!(f.slots[2], None);
            }
            f.tick();
            assert_eq!(f.slots[0], None);
            assert_eq!(f.slots[2], stack(output, 1));
        }
    }

    #[test]
    fn smelts_normal_and_deepslate_ores_and_raw_metals_into_the_same_ingots() {
        for (ore, deepslate, raw, ingot) in [
            (
                "copper_ore",
                "deepslate_copper_ore",
                "raw_copper",
                "copper_ingot",
            ),
            ("iron_ore", "deepslate_iron_ore", "raw_iron", "iron_ingot"),
            ("gold_ore", "deepslate_gold_ore", "raw_gold", "gold_ingot"),
        ] {
            for kind in [FurnaceKind::Furnace, FurnaceKind::BlastFurnace] {
                for input in [ore, deepslate, raw] {
                    let mut f = Furnace {
                        kind,
                        slots: [stack(input, 1), stack("coal", 1), None],
                        ..Furnace::default()
                    };
                    for _ in 0..kind.ticks() {
                        f.tick();
                    }
                    assert_eq!(f.slots, [None, None, stack(ingot, 1)], "{kind:?}: {input}");
                }
            }
        }
    }

    #[test]
    fn all_logs_smelting_produces_charcoal_that_burns_as_long_as_coal() {
        for wood in [
            "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "cherry", "mangrove",
            "pale_oak",
        ] {
            for prefix in ["", "stripped_"] {
                let log = format!("{prefix}{wood}_log");
                let input = stack(&log, 1);
                let mut furnace = Furnace {
                    slots: [input, stack("charcoal", 1), None],
                    ..Furnace::default()
                };
                for _ in 0..FurnaceKind::Furnace.ticks() {
                    furnace.tick();
                }
                assert_eq!(furnace.slots, [None, None, stack("charcoal", 1)], "{log}");
                assert_eq!(furnace.total, 1600);
                assert_eq!(furnace.burn, 1600 - u32::from(FurnaceKind::Furnace.ticks()));
                assert_eq!(
                    FurnaceKind::BlastFurnace.output(input.unwrap().item),
                    None,
                    "{log}"
                );
            }
        }
        assert_eq!(
            FurnaceKind::BlastFurnace.output(items::by_name("clay_ball").unwrap()),
            None
        );
    }

    #[test]
    fn smelts_building_blocks_using_a_coal_block() {
        let materials = [
            ("stone", "smooth_stone"),
            ("stone_bricks", "cracked_stone_bricks"),
            ("coarse_dirt", "terracotta"),
            ("deepslate_bricks", "cracked_deepslate_bricks"),
            ("deepslate_tiles", "cracked_deepslate_tiles"),
            ("calcite", "quartz_block"),
            ("quartz_block", "smooth_quartz"),
        ];
        let glazed = [
            "white",
            "orange",
            "magenta",
            "light_blue",
            "yellow",
            "lime",
            "pink",
            "gray",
            "light_gray",
            "cyan",
            "purple",
            "blue",
            "brown",
            "green",
            "red",
            "black",
        ]
        .map(|color| {
            (
                format!("{color}_terracotta"),
                format!("{color}_glazed_terracotta"),
            )
        });
        for (input, output) in materials.into_iter().chain(
            glazed
                .iter()
                .map(|(input, output)| (input.as_str(), output.as_str())),
        ) {
            let mut f = Furnace {
                slots: [stack(input, 1), stack("coal_block", 1), None],
                ..Furnace::default()
            };
            for _ in 1..smelting::SMELT_TICKS {
                f.tick();
                assert_eq!(f.slots[2], None);
            }
            f.tick();
            assert_eq!(f.slots, [None, None, stack(output, 1)], "{input}");
            assert_eq!(
                (f.total, f.burn),
                (12800, 12800 - u32::from(smelting::SMELT_TICKS))
            );
        }
    }

    #[test]
    fn one_coal_block_burns_for_eight_coal_durations() {
        let coal = items::info(items::by_name("coal").unwrap()).unwrap();
        let duration = 8 * coal.fuel.unwrap();
        assert_eq!(duration, 12800);

        let mut f = Furnace {
            slots: [stack("stone", 1), stack("coal_block", 1), None],
            ..Furnace::default()
        };
        f.tick();
        assert_eq!(f.slots[1], None);
        assert_eq!((f.total, f.burn), (duration, duration - 1));
        for _ in 1..duration - 1 {
            f.tick();
        }
        assert_eq!(f.burn, 1);
        f.tick();
        assert_eq!(f.burn, 0);
    }

    #[test]
    fn short_fuel_resets_progress_and_blocked_output_does_not_consume_fuel() {
        let mut f = Furnace {
            slots: [stack("iron_ore", 3), stack("stick", 1), None],
            ..Furnace::default()
        };
        for _ in 0..80 {
            f.tick();
        }
        assert_eq!((f.burn, f.progress), (0, 80));
        f.tick();
        assert_eq!(f.progress, 0);
        assert_eq!(f.slots[2], None);
        for out in [stack("iron_ingot", 64), stack("copper_ingot", 1)] {
            f.slots[1] = stack("coal", 1);
            f.slots[2] = out;
            for _ in 0..160 {
                f.tick();
            }
            assert_eq!(f.slots[1], stack("coal", 1));
            assert_eq!(f.slots[2], out);
        }
        f.slots[2] = None;
        f.tick();
        f.slots[2] = stack("copper_ingot", 1);
        f.tick();
        assert_eq!((f.burn, f.progress), (1598, 0));
    }
}
