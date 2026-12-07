//! Player-local workstation inputs and server-authoritative results.
use crate::inventory::{subtract, Inventory, Screen, Stack};
use protocol::{
    SCREEN_BREWING_STAND, SCREEN_CARTOGRAPHY_TABLE, SCREEN_FLETCHING_TABLE, SCREEN_GRINDSTONE,
    SCREEN_LECTERN, SCREEN_LOOM, SCREEN_SMITHING_TABLE, SCREEN_STONECUTTER,
    STONECUTTER_CHOICE_COUNT, STONECUTTER_CHOICE_START,
};
use world::{blocks, io::DecodeError, items, recipes::STONECUTTING};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum JobSite {
    Grindstone = SCREEN_GRINDSTONE,
    SmithingTable = SCREEN_SMITHING_TABLE,
    Stonecutter = SCREEN_STONECUTTER,
    Loom = SCREEN_LOOM,
    FletchingTable = SCREEN_FLETCHING_TABLE,
    BrewingStand = SCREEN_BREWING_STAND,
    CartographyTable = SCREEN_CARTOGRAPHY_TABLE,
    Lectern = SCREEN_LECTERN,
}

impl JobSite {
    pub(crate) fn for_block(state: u16) -> Option<Self> {
        Some(match blocks::block(state)?.first {
            blocks::GRINDSTONE => Self::Grindstone,
            blocks::SMITHING_TABLE => Self::SmithingTable,
            blocks::STONECUTTER => Self::Stonecutter,
            blocks::LOOM => Self::Loom,
            blocks::FLETCHING_TABLE => Self::FletchingTable,
            blocks::BREWING_STAND => Self::BrewingStand,
            blocks::CARTOGRAPHY_TABLE => Self::CartographyTable,
            blocks::LECTERN => Self::Lectern,
            _ => return None,
        })
    }

    fn inputs(self) -> u8 {
        match self {
            Self::Stonecutter | Self::Lectern => 1,
            _ => 2,
        }
    }

    fn accepts(self, index: u8, Stack { item, damage, .. }: Stack) -> bool {
        let info = items::info(item).unwrap();
        match (self, index) {
            (Self::Grindstone | Self::Lectern, _) => info.durability.is_some(),
            (Self::SmithingTable, 0) => repair_material(info).is_some(),
            (Self::SmithingTable, _) => {
                info.name.ends_with("_planks")
                    || matches!(
                        info.name,
                        "cobblestone" | "copper_ingot" | "iron_ingot" | "gold_ingot" | "diamond"
                    )
            }
            (Self::Stonecutter, _) => !stonecutting(item).is_empty(),
            (Self::Loom, 0) => info.name == "white_wool",
            (Self::Loom, _) => info.name.ends_with("_dye"),
            (Self::FletchingTable, 0) => info.name == "stick",
            (Self::FletchingTable, _) => info.name == "feather",
            (Self::BrewingStand, 0) => {
                matches!(info.name, "apple" | "melon_slice" | "carrot" | "beetroot")
            }
            (Self::BrewingStand, _) => info.name == "wheat",
            (Self::CartographyTable, 0) => item == items::FILLED_MAP && damage > 0,
            (Self::CartographyTable, _) => item == items::EMPTY_MAP,
        }
    }
}

fn repair_material(info: &items::ItemInfo) -> Option<&'static str> {
    info.durability?;
    Some(match info.name.split_once('_')?.0 {
        "wooden" => "_planks",
        "stone" => "cobblestone",
        "copper" => "copper_ingot",
        "iron" => "iron_ingot",
        "golden" => "gold_ingot",
        "diamond" => "diamond",
        _ => return None,
    })
}

fn stonecutting(item: u16) -> &'static [(u16, u8)] {
    STONECUTTING
        .iter()
        .find(|&&(input, _)| input == item)
        .map_or(&[], |&(_, options)| options)
}

fn stack(item: u16, count: u8) -> Stack {
    Stack {
        item,
        count,
        damage: 0,
    }
}

fn repair(tool: Stack, percent: u16) -> Option<Stack> {
    let max = items::info(tool.item)?.durability?;
    let amount = u32::from(max) * u32::from(percent) / 100;
    let damage = tool.damage.saturating_sub(amount as u16);
    (damage < tool.damage).then_some(Stack { damage, ..tool })
}

impl Inventory {
    fn stonecutting_options(&self) -> &'static [(u16, u8)] {
        self.table[0].map_or(&[], |input| stonecutting(input.item))
    }

    pub(crate) fn table_display(&self) -> [Option<protocol::ItemStack>; 9] {
        let mut display = self.table.map(|slot| slot.map(Stack::wire));
        if matches!(
            self.screen,
            Screen::JobSite {
                kind: JobSite::Stonecutter,
                ..
            }
        ) {
            for (slot, &(item, count)) in display[usize::from(STONECUTTER_CHOICE_START - 41)..]
                .iter_mut()
                .zip(self.stonecutting_options())
            {
                *slot = Some((item, count, 0));
            }
        }
        display
    }

    pub(crate) fn job_result(&self, kind: JobSite, now: i64, bookshelves: u16) -> Option<Stack> {
        let first = self.table[0]?;
        if !kind.accepts(0, first) {
            return None;
        }
        match kind {
            JobSite::Stonecutter => {
                let &(item, count) = self.stonecutting_options().get(self.stonecutting_choice?)?;
                return Some(stack(item, count));
            }
            JobSite::Lectern => {
                if self
                    .lectern_last_use
                    .is_some_and(|last| now.saturating_sub(last) < crate::DAY_TICKS)
                {
                    return None;
                }
                return repair(first, bookshelves.min(15) * 2);
            }
            _ => {}
        }
        let second = self.table[1]?;
        if !kind.accepts(1, second) {
            return None;
        }
        let info = items::info(second.item)?;
        match kind {
            JobSite::Grindstone if first.item == second.item => {
                let max = u32::from(info.durability?);
                let remaining = (max - u32::from(first.damage)) + (max - u32::from(second.damage));
                let damage = max.saturating_sub(remaining + max / 20) as u16;
                Some(Stack { damage, ..first })
            }
            JobSite::SmithingTable => {
                let material = repair_material(items::info(first.item)?)?;
                (info.name == material || material == "_planks" && info.name.ends_with(material))
                    .then(|| repair(first, 25))
                    .flatten()
            }
            JobSite::Loom => {
                let name = info.name.strip_suffix("_dye")?;
                Some(stack(items::by_name(&format!("{name}_wool"))?, 1))
            }
            JobSite::FletchingTable => Some(stack(items::by_name("arrow")?, 4)),
            JobSite::BrewingStand => Some(stack(items::by_name("drink")?, 1)),
            JobSite::CartographyTable => Some(Stack { count: 2, ..first }),
            _ => None,
        }
    }

    pub(crate) fn click_job_site(
        &mut self,
        slot: u8,
        button: u8,
        shift: bool,
        now: i64,
        bookshelves: u16,
    ) -> Result<(), DecodeError> {
        let Screen::JobSite { kind, .. } = self.screen else {
            return Err(DecodeError);
        };
        if button > 1 {
            return Err(DecodeError);
        }
        if kind == JobSite::Stonecutter {
            if let Some(index) = slot
                .checked_sub(STONECUTTER_CHOICE_START)
                .map(usize::from)
                .filter(|&index| index < STONECUTTER_CHOICE_COUNT)
            {
                if button != 0 || shift || self.stonecutting_options().get(index).is_none() {
                    return Err(DecodeError);
                }
                self.stonecutting_choice = Some(index);
                return Ok(());
            }
        }
        if slot == 50 {
            let mut result = self.job_result(kind, now, bookshelves).ok_or(DecodeError)?;
            while self.take_result(result, shift) {
                for input in &mut self.table[..usize::from(kind.inputs())] {
                    subtract(input, 1);
                }
                if kind == JobSite::Lectern {
                    self.lectern_last_use = Some(now);
                }
                if self.table[0].is_none() {
                    self.stonecutting_choice = None;
                }
                if !shift {
                    break;
                }
                let Some(next) = self.job_result(kind, now, bookshelves) else {
                    break;
                };
                result = next;
            }
            return Ok(());
        }
        if slot >= 36 {
            let Some(index) = slot.checked_sub(41).filter(|&index| index < kind.inputs()) else {
                return Err(DecodeError);
            };
            if !shift
                && self
                    .cursor
                    .is_some_and(|cursor| !kind.accepts(index, cursor))
            {
                return Err(DecodeError);
            }
        }
        let input = self.table[0].map(|s| s.item);
        self.click_slots(slot, button, shift, false)?;
        if kind == JobSite::Stonecutter && input != self.table[0].map(|s| s.item) {
            self.stonecutting_choice = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GameMode, Server};
    use protocol::{C2S, S2C};
    use worldgen::Generator;

    const POS: [i32; 3] = [1, -60, 0];

    fn send(server: &mut Server, id: u32, message: C2S) -> Vec<S2C> {
        server.handle_packet(id, &message.encode());
        server.tick();
        server
            .take_outbox()
            .iter()
            .filter(|(target, _)| *target == id)
            .map(|(_, packet)| S2C::decode(packet).unwrap())
            .collect()
    }

    fn join(server: &mut Server, id: u32, saved: Option<&[u8]>) {
        server.connect_at(id, true, None, saved, protocol::PlayerSkin::Steve);
        send(
            server,
            id,
            C2S::Hello {
                protocol: protocol::PROTOCOL_VERSION,
                view_distance: 0,
            },
        );
    }

    fn server(block: u16) -> Server {
        let mut server = Server::new(2026, Generator::Flat);
        server.set_game_mode(GameMode::Survival);
        join(&mut server, 1, None);
        server
            .world
            .set_block(POS[0], POS[1], POS[2], block)
            .unwrap();
        server
    }

    fn use_at([x, y, z]: [i32; 3]) -> C2S {
        C2S::UseBlock { x, y, z }
    }

    fn open(server: &mut Server, kind: JobSite) -> Vec<S2C> {
        let responses = send(server, 1, use_at(POS));
        assert!(responses.iter().any(
            |packet| matches!(packet, S2C::Inventory { screen, .. } if *screen == kind as u8)
        ));
        responses
    }

    fn click(slot: u8) -> C2S {
        C2S::ClickSlot {
            slot,
            button: 0,
            shift: false,
        }
    }

    fn worn(name: &str, count: u8, damage: u16) -> Stack {
        Stack {
            damage,
            ..stack(items::by_name(name).unwrap(), count)
        }
    }

    fn put(server: &mut Server, from: u8, to: u8, stack: Stack) {
        server
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(from, Some(stack))
            .unwrap();
        send(server, 1, click(from));
        send(server, 1, click(to));
    }

    fn inv(server: &Server) -> &Inventory {
        &server.clients[&1].inventory
    }

    fn check_preview(packets: &[S2C], expected: Option<Stack>) {
        assert!(packets.iter().any(|packet| matches!(packet, S2C::Inventory { result, .. } if *result == expected.map(Stack::wire))));
    }

    #[test]
    fn two_input_sites_validate_preview_consume_and_return() {
        let cases = [
            (
                blocks::GRINDSTONE + 3,
                JobSite::Grindstone,
                worn("iron_helmet", 1, 140),
                worn("iron_helmet", 1, 130),
                worn("iron_helmet", 1, 92),
            ),
            (
                blocks::SMITHING_TABLE,
                JobSite::SmithingTable,
                worn("copper_pickaxe", 1, 50),
                worn("copper_ingot", 2, 0),
                worn("copper_pickaxe", 1, 10),
            ),
            (
                blocks::LOOM + 1,
                JobSite::Loom,
                worn("white_wool", 2, 0),
                worn("red_dye", 2, 0),
                worn("red_wool", 1, 0),
            ),
            (
                blocks::FLETCHING_TABLE,
                JobSite::FletchingTable,
                worn("stick", 2, 0),
                worn("feather", 2, 0),
                worn("arrow", 4, 0),
            ),
            (
                blocks::BREWING_STAND,
                JobSite::BrewingStand,
                worn("beetroot", 2, 0),
                worn("wheat", 2, 0),
                worn("drink", 1, 0),
            ),
            (
                blocks::CARTOGRAPHY_TABLE,
                JobSite::CartographyTable,
                worn("filled_map", 1, 17),
                worn("empty_map", 1, 0),
                worn("filled_map", 2, 17),
            ),
        ];
        for (block, kind, first, second, result) in cases {
            let mut server = server(block);
            open(&mut server, kind);
            let rejected = server.stats.packets_rejected;
            send(&mut server, 1, click(43)); // Hidden slot.
            send(&mut server, 1, click(50)); // Empty result.
            put(&mut server, 0, 41, worn("dirt", 1, 0));
            assert_eq!(server.stats.packets_rejected, rejected + 3);
            assert_eq!(inv(&server).table[0], None);
            send(&mut server, 1, click(0)); // Put rejected dirt back.
            put(&mut server, 1, 41, first);
            put(&mut server, 2, 42, second);
            check_preview(&send(&mut server, 1, click(44)), Some(result));

            // A different item on the cursor blocks the whole result.
            send(&mut server, 1, click(0));
            send(&mut server, 1, click(50));
            assert_eq!(inv(&server).table[..2], [Some(first), Some(second)]);
            send(&mut server, 1, click(0));
            send(&mut server, 1, click(50));
            assert_eq!(inv(&server).cursor, Some(result));
            let leftovers = [first, second].map(|s| {
                (s.count > 1).then_some(Stack {
                    count: s.count - 1,
                    ..s
                })
            });
            assert_eq!(inv(&server).table[..2], leftovers);
            send(&mut server, 1, C2S::CloseInventory);
            assert_eq!(inv(&server).table, [None; 9]);
            assert_eq!(inv(&server).screen, Screen::None);
            for stack in leftovers.into_iter().flatten().chain([result]) {
                assert!(
                    inv(&server).slots().contains(&Some(stack)),
                    "{kind:?} {stack:?}"
                );
            }
        }
    }

    #[test]
    fn repair_matching_and_color_rules() {
        let mut inventory = Inventory::default();
        inventory.table[..2].copy_from_slice(&[
            Some(worn("wooden_pickaxe", 1, 30)),
            Some(worn("wooden_axe", 1, 30)),
        ]);
        assert_eq!(inventory.job_result(JobSite::Grindstone, 0, 0), None);
        inventory.table[1] = inventory.table[0];
        assert_eq!(
            inventory.job_result(JobSite::Grindstone, 0, 0),
            Some(worn("wooden_pickaxe", 1, 10))
        );
        inventory.table[1] = Some(worn("wooden_pickaxe", 1, 0));
        assert_eq!(
            inventory.job_result(JobSite::Grindstone, 0, 0),
            Some(worn("wooden_pickaxe", 1, 0))
        );

        for (name, material, damage, repaired) in [
            ("wooden_pickaxe", "pale_oak_planks", 40, 28),
            ("stone_pickaxe", "cobblestone", 90, 66),
            ("copper_pickaxe", "copper_ingot", 100, 60),
            ("iron_pickaxe", "iron_ingot", 100, 36),
            ("golden_pickaxe", "gold_ingot", 20, 12),
            ("diamond_pickaxe", "diamond", 100, 0),
        ] {
            let tool = worn(name, 1, damage);
            inventory.table[0] = Some(tool);
            inventory.table[1] = Some(worn("gold_ingot", 1, 0));
            if material == "gold_ingot" {
                inventory.table[1] = Some(worn("iron_ingot", 1, 0));
            }
            assert_eq!(inventory.job_result(JobSite::SmithingTable, 0, 0), None);
            inventory.table[1] = Some(worn(material, 1, 0));
            assert_eq!(
                inventory.job_result(JobSite::SmithingTable, 0, 0),
                Some(worn(name, 1, repaired))
            );
        }
        for fruit in ["apple", "melon_slice", "carrot", "beetroot"] {
            inventory.table[0] = Some(worn(fruit, 1, 0));
            inventory.table[1] = Some(worn("wheat", 1, 0));
            assert_eq!(
                inventory.job_result(JobSite::BrewingStand, 0, 0),
                Some(worn("drink", 1, 0))
            );
        }
        for dye in items::ITEMS
            .iter()
            .filter(|item| item.name.ends_with("_dye"))
        {
            inventory.table[0] = Some(worn("white_wool", 1, 0));
            inventory.table[1] = Some(worn(dye.name, 1, 0));
            let wool = dye.name.replace("_dye", "_wool");
            assert_eq!(
                inventory.job_result(JobSite::Loom, 0, 0),
                Some(worn(&wool, 1, 0))
            );
        }
    }

    #[test]
    fn stonecutter_choices_are_virtual_and_shift_take_is_atomic() {
        let mut server = server(blocks::STONECUTTER + 2);
        open(&mut server, JobSite::Stonecutter);
        put(&mut server, 0, 41, worn("cobblestone", 2, 0));
        let stairs = worn("cobblestone_stairs", 1, 0);
        let slabs = worn("cobblestone_slab", 2, 0);
        let rejected = server.stats.packets_rejected;
        check_preview(&send(&mut server, 1, click(50)), None);
        check_preview(&send(&mut server, 1, click(45)), None);
        assert_eq!(server.stats.packets_rejected, rejected + 2);
        let options = send(&mut server, 1, click(43));
        check_preview(&options, Some(stairs));
        assert!(options
            .iter()
            .any(|packet| matches!(packet, S2C::Inventory { table, .. }
            if table[2..4] == [Some(stairs.wire()), Some(slabs.wire())])));
        assert_eq!(inv(&server).table[2..], [None; 7]);
        check_preview(&send(&mut server, 1, click(44)), Some(slabs));

        let shift_take = C2S::ClickSlot {
            slot: 50,
            button: 0,
            shift: true,
        };
        for slot in 0..36 {
            server
                .clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .set(slot, Some(worn("dirt", 64, 0)))
                .unwrap();
        }
        server
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, Some(worn("cobblestone_slab", 63, 0)))
            .unwrap();
        send(&mut server, 1, shift_take.clone());
        assert_eq!(inv(&server).table[0], Some(worn("cobblestone", 2, 0)));
        assert_eq!(
            inv(&server).slots()[0],
            Some(worn("cobblestone_slab", 63, 0))
        );
        server
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(1, None)
            .unwrap();
        send(&mut server, 1, shift_take);
        assert_eq!(
            inv(&server).slots()[0],
            Some(worn("cobblestone_slab", 64, 0))
        );
        assert_eq!(
            inv(&server).slots()[1],
            Some(worn("cobblestone_slab", 3, 0))
        );
        assert_eq!(inv(&server).table[0], None);

        put(&mut server, 1, 41, worn("stone", 1, 0));
        check_preview(&send(&mut server, 1, click(50)), None);
        check_preview(
            &send(&mut server, 1, click(44)),
            Some(worn("smooth_stone", 1, 0)),
        );
        send(&mut server, 1, click(50));
        assert_eq!(inv(&server).cursor, Some(worn("smooth_stone", 1, 0)));
    }

    #[test]
    fn lectern_rechecks_shelves_and_persists_a_per_player_cooldown() {
        let mut server = server(blocks::LECTERN + 1);
        open(&mut server, JobSite::Lectern);
        let tool = worn("iron_pickaxe", 1, 100);
        put(&mut server, 0, 41, tool);
        check_preview(&send(&mut server, 1, click(50)), None);
        let shelf = [3, -58, 2]; // A corner of the cube counts.
        server
            .world
            .set_block(shelf[0], shelf[1], shelf[2], blocks::BOOKSHELF)
            .unwrap();
        server
            .world
            .set_block(4, -58, 2, blocks::BOOKSHELF)
            .unwrap(); // Outside.
        let repaired = Some(worn("iron_pickaxe", 1, 95));
        check_preview(&send(&mut server, 1, click(50)), repaired);
        assert_eq!(inv(&server).cursor, None);
        assert_eq!(inv(&server).table[0], Some(tool));
        assert_eq!(inv(&server).lectern_last_use, None);
        check_preview(&send(&mut server, 1, click(50)), None);
        assert_eq!(inv(&server).cursor, repaired);
        let last = inv(&server).lectern_last_use.unwrap();
        send(&mut server, 1, click(0)); // Put the repaired tool in the inventory.
        send(&mut server, 1, C2S::CloseInventory);
        let saved = server.inventory_data(1).unwrap();
        server.disconnect(1);
        join(&mut server, 1, Some(&saved));
        assert_eq!(inv(&server).lectern_last_use, Some(last));
        open(&mut server, JobSite::Lectern);
        put(&mut server, 0, 41, tool);
        server.set_time(last + crate::DAY_TICKS - 1, 6000);
        let rejected = server.stats.packets_rejected;
        check_preview(
            &send(&mut server, 1, click(50)),
            Some(worn("iron_pickaxe", 1, 95)),
        );
        assert_eq!(server.stats.packets_rejected, rejected + 1);
        assert_eq!(inv(&server).table[0], Some(tool));

        server
            .world
            .set_block(shelf[0], shelf[1], shelf[2], blocks::AIR)
            .unwrap();
        check_preview(&send(&mut server, 1, click(50)), None);
        assert_eq!(inv(&server).lectern_last_use, Some(last));
        for z in -2..=2 {
            for x in -1..=3 {
                server.generate_now(x >> 4, z >> 4);
                server
                    .world
                    .set_block(x, -59, z, blocks::BOOKSHELF)
                    .unwrap();
            }
        }
        check_preview(
            &send(&mut server, 1, click(50)),
            Some(worn("iron_pickaxe", 1, 24)),
        );
        for z in [-2, 2] {
            for x in -1..=3 {
                server.world.set_block(x, -59, z, blocks::AIR).unwrap();
            }
        }
        server.world.set_block(3, -59, 1, blocks::AIR).unwrap();
        let revised = Some(worn("iron_pickaxe", 1, 29));
        check_preview(&send(&mut server, 1, click(50)), revised);
        assert_eq!(inv(&server).cursor, None);
        assert_eq!(inv(&server).table[0], Some(tool));
        assert_eq!(inv(&server).lectern_last_use, Some(last));
        send(&mut server, 1, click(50));
        assert_eq!(inv(&server).cursor, revised);
        assert_eq!(inv(&server).table[0], None);

        server
            .world
            .set_block(3, -59, 1, blocks::BOOKSHELF)
            .unwrap();
        join(&mut server, 2, None);
        let client = server.clients.get_mut(&2).unwrap();
        client.inventory.set(0, Some(tool)).unwrap();
        send(&mut server, 2, use_at(POS));
        send(&mut server, 2, click(0));
        check_preview(
            &send(&mut server, 2, click(41)),
            Some(worn("iron_pickaxe", 1, 24)),
        );
        send(&mut server, 2, click(50));
        assert_eq!(
            server.clients[&2].inventory.cursor,
            Some(worn("iron_pickaxe", 1, 24))
        );
    }

    #[test]
    fn lectern_save_rejects_bad_cooldown_fields_and_reads_v8_without_one() {
        let mut inventory = Inventory::default();
        inventory.lectern_last_use = Some(55);
        let vitals = protocol::PlayerVitals::default();
        let bytes = inventory.to_bytes(vitals, None);
        assert_eq!(Inventory::from_bytes(&bytes), Ok((inventory, vitals, None)));
        let mut legacy = bytes[..279].to_vec();
        legacy[0] = 8;
        assert_eq!(
            Inventory::from_bytes(&legacy),
            Ok((Inventory::default(), vitals, None))
        );
        for end in 279..bytes.len() {
            assert!(Inventory::from_bytes(&bytes[..end]).is_err());
        }
        let mut corrupt = bytes;
        corrupt[279] = 2;
        assert!(Inventory::from_bytes(&corrupt).is_err());
    }

    #[test]
    fn workstation_closes_and_returns_items_if_replaced_or_out_of_reach() {
        for block in [blocks::AIR, blocks::LECTERN] {
            let mut server = server(blocks::FLETCHING_TABLE);
            open(&mut server, JobSite::FletchingTable);
            let stick = worn("stick", 1, 0);
            put(&mut server, 0, 41, stick);
            put(&mut server, 1, 42, worn("feather", 1, 0));
            server
                .world
                .set_block(POS[0], POS[1], POS[2], block)
                .unwrap();
            let rejected = server.stats.packets_rejected;
            send(&mut server, 1, click(50));
            assert_eq!(server.stats.packets_rejected, rejected + 1);
            assert_eq!(inv(&server).screen, Screen::None);
            assert!(inv(&server).slots().contains(&Some(stick)));
            assert_eq!(inv(&server).table, [None; 9]);
        }
        let mut server = server(blocks::STONECUTTER);
        let near = server.clients[&1].pos;
        server.clients.get_mut(&1).unwrap().pos[0] += 20.0;
        let rejected = server.stats.packets_rejected;
        send(&mut server, 1, use_at(POS));
        assert_eq!(server.stats.packets_rejected, rejected + 1);
        let client = server.clients.get_mut(&1).unwrap();
        client.pos = near;
        open(&mut server, JobSite::Stonecutter);
        let stone = worn("stone", 1, 0);
        put(&mut server, 0, 41, stone);
        server.clients.get_mut(&1).unwrap().pos[0] += 20.0;
        server.tick();
        assert_eq!(inv(&server).screen, Screen::None);
        assert!(inv(&server).slots().contains(&Some(stone)));
    }

    #[test]
    fn cartography_sends_block_center_and_validates_map_inputs() {
        let mut server = server(blocks::CARTOGRAPHY_TABLE);
        let responses = open(&mut server, JobSite::CartographyTable);
        let inventory_packet = responses
            .iter()
            .position(|packet| matches!(packet, S2C::Inventory { .. }))
            .unwrap();
        assert_eq!(
            responses[inventory_packet + 1],
            S2C::CartographyMap {
                generator: 0,
                x: POS[0],
                z: POS[2]
            }
        );
        let rejected = server.stats.packets_rejected;
        let map = worn("filled_map", 3, 17);
        let blank = worn("empty_map", 2, 0);
        for (slot, invalid) in [(41, worn("filled_map", 1, 0)), (41, blank), (42, map)] {
            put(&mut server, 0, slot, invalid);
            assert_eq!(inv(&server).cursor, Some(invalid));
            send(&mut server, 1, click(0));
        }
        assert_eq!(server.stats.packets_rejected, rejected + 3);
        assert_eq!(inv(&server).table, [None; 9]);

        put(&mut server, 0, 42, blank);
        check_preview(&send(&mut server, 1, click(50)), None);
        send(&mut server, 1, click(42));
        send(&mut server, 1, click(0));
        put(&mut server, 1, 41, map);
        check_preview(&send(&mut server, 1, click(50)), None);
        send(&mut server, 1, click(0));
        let responses = send(&mut server, 1, click(42));
        check_preview(&responses, Some(worn("filled_map", 2, 17)));
        assert!(!responses
            .iter()
            .any(|packet| matches!(packet, S2C::CartographyMap { .. })));

        let responses = send(
            &mut server,
            1,
            C2S::ClickSlot {
                slot: 50,
                button: 0,
                shift: true,
            },
        );
        check_preview(&responses, None);
        assert_eq!(
            inv(&server).table[..2],
            [Some(worn("filled_map", 1, 17)), None]
        );
        assert_eq!(inv(&server).cursor, None);
        assert!(inv(&server)
            .slots()
            .contains(&Some(worn("filled_map", 4, 17))));
        send(&mut server, 1, C2S::CloseInventory);
        assert_eq!(inv(&server).screen, Screen::None);
        assert!(inv(&server)
            .slots()
            .contains(&Some(worn("filled_map", 5, 17))));
        assert!(open(&mut server, JobSite::CartographyTable)
            .iter()
            .any(|packet| matches!(packet, S2C::CartographyMap { .. })));
    }
}
