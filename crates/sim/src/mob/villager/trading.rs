use protocol::{TradeOffer, TRADE_CHOICE_START};
use world::trades::{self, Trade, MAX_OFFERS};

use super::*;
use crate::inventory::{subtract, Inventory, Screen, Stack};
use crate::{Client, DAY_TICKS};

const MORNING_END: i64 = 6000;
const RESTOCK_RADIUS: f64 = 2.0;

fn offers(profession: VillagerProfession) -> &'static [Trade] {
    use VillagerProfession::*;
    match profession {
        Unemployed => &[],
        Armorer => trades::ARMORER,
        Weaponsmith => trades::WEAPONSMITH,
        Toolsmith => trades::TOOLSMITH,
        Butcher => trades::BUTCHER,
        Cartographer => trades::CARTOGRAPHER,
        Fletcher => trades::FLETCHER,
        Librarian => trades::LIBRARIAN,
        Stonemason => trades::STONEMASON,
        Leatherworker => trades::LEATHERWORKER,
        Fisherman => trades::FISHERMAN,
        Shepherd => trades::SHEPHERD,
        Farmer => trades::FARMER,
        Cleric => trades::CLERIC,
    }
}

fn stage_for(experience: u32) -> u8 {
    match experience {
        0..=9 => 1,
        10..=29 => 2,
        _ => 3,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Trading {
    experience: u32,
    remaining: [u8; MAX_OFFERS],
    last_restock_day: Option<i64>,
}

impl Trading {
    fn stage(&self) -> u8 {
        stage_for(self.experience)
    }

    pub(super) fn for_profession(profession: VillagerProfession) -> Self {
        let mut trading = Self::default();
        trading.reset_stock(profession);
        trading
    }

    pub(super) fn reset_stock(&mut self, profession: VillagerProfession) {
        let rows = offers(profession);
        self.remaining = std::array::from_fn(|i| rows.get(i).map_or(0, |row| row.max_uses));
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.i32(self.experience as i32);
        w.u8(self.stage());
        for remaining in self.remaining {
            w.u8(remaining);
        }
        w.u8(u8::from(self.last_restock_day.is_some()));
        if let Some(day) = self.last_restock_day {
            w.i64(day);
        }
    }

    pub(super) fn read(
        r: &mut Reader,
        profession: VillagerProfession,
    ) -> Result<Self, DecodeError> {
        let experience = r.i32()? as u32;
        if r.u8()? != stage_for(experience) {
            return Err(DecodeError);
        }
        let mut trading = Self::for_profession(profession);
        trading.experience = experience;
        for remaining in &mut trading.remaining {
            let saved = r.u8()?;
            if saved > *remaining {
                return Err(DecodeError);
            }
            *remaining = saved;
        }
        trading.last_restock_day = match r.u8()? {
            0 => None,
            1 => Some(r.i64()?),
            _ => return Err(DecodeError),
        };
        Ok(trading)
    }

    fn available(&self, profession: VillagerProfession, selected: u8) -> Option<&'static Trade> {
        let index = usize::from(selected);
        offers(profession)
            .get(index)
            .filter(|row| row.stage <= self.stage() && self.remaining[index] != 0)
    }
}

impl Villager {
    pub(super) fn restock(&mut self, world: &World, pos: [f64; 3], day_time: i64) -> bool {
        let Some(job) = self.workplace else {
            return false;
        };
        let [x, y, z] = job.pos;
        let day = day_time.div_euclid(DAY_TICKS);
        if day_time.rem_euclid(DAY_TICKS) >= MORNING_END
            || self
                .trading
                .last_restock_day
                .is_some_and(|last| day <= last)
            || world.get_block(x, y, z).and_then(profession_for_block) != Some(job.profession)
        {
            return false;
        }
        let [dx, dy, dz] = std::array::from_fn(|i| pos[i] - (f64::from(job.pos[i]) + 0.5));
        if dx * dx + dy * dy + dz * dz > RESTOCK_RADIUS * RESTOCK_RADIUS {
            return false;
        }
        self.trading.last_restock_day = Some(day);
        self.trading.reset_stock(job.profession);
        true
    }
}

fn result_for(inventory: &Inventory, row: &Trade) -> Option<Stack> {
    if !row
        .payment
        .iter()
        .zip(&inventory.table)
        .all(|(payment, stack)| match payment {
            Some((item, count)) => stack.is_some_and(|s| s.item == *item && s.count >= *count),
            None => stack.is_none(),
        })
    {
        return None;
    }
    let (item, count) = row.result;
    Some(Stack {
        item,
        count,
        damage: 0,
    })
}

impl Server {
    pub(crate) fn trading_valid(
        &self,
        client: &Client,
        mob: u32,
        profession: VillagerProfession,
    ) -> bool {
        client.joined
            && !client.health.vitals.dead
            && self.mobs.get(&mob).is_some_and(|mob| {
                mob.health > 0
                    && self.world.chunks.contains_key(&mob.chunk())
                    && mob.within_attack_reach(client.pos)
                    && mob
                        .villager
                        .as_ref()
                        .and_then(|v| v.workplace)
                        .is_some_and(|job| {
                            let [x, y, z] = job.pos;
                            job.profession == profession
                                && self.world.get_block(x, y, z).is_some_and(|state| {
                                    profession_for_block(state) == Some(profession)
                                })
                        })
            })
    }

    pub(crate) fn open_trading(&mut self, player: u32, mob: u32) {
        let client = &self.clients[&player];
        let villager = self.mobs[&mob].villager.as_ref().unwrap();
        let profession = villager.profession();
        if client.inventory.screen != Screen::None || !self.trading_valid(client, mob, profession) {
            return;
        }
        let selected = (0..offers(profession).len() as u8)
            .find(|&i| villager.trading.available(profession, i).is_some());
        self.return_crafting(player);
        let client = self.clients.get_mut(&player).unwrap();
        client.inventory.screen = Screen::Trading {
            mob,
            profession,
            selected,
        };
        client.inventory_dirty = true;
        self.mobs.get_mut(&mob).unwrap().stop();
        self.abort_dig(player);
    }

    pub(in crate::mob) fn active_traders(&self) -> BTreeSet<u32> {
        self.clients
            .values()
            .filter_map(|client| {
                let Screen::Trading {
                    mob, profession, ..
                } = client.inventory.screen
                else {
                    return None;
                };
                self.trading_valid(client, mob, profession).then_some(mob)
            })
            .collect()
    }

    pub(in crate::mob) fn trade_stock_changed(&mut self, mob: u32) {
        self.dirty_entity_chunk(self.mobs[&mob].chunk());
        for client in self.clients.values_mut() {
            if matches!(client.inventory.screen, Screen::Trading { mob: id, .. } if id == mob) {
                client.inventory_dirty = true;
            }
        }
    }

    pub(crate) fn trading_result(&self, inventory: &Inventory) -> Option<Stack> {
        let Screen::Trading {
            mob,
            profession,
            selected: Some(selected),
        } = inventory.screen
        else {
            return None;
        };
        let trading = &self.mobs.get(&mob)?.villager.as_ref()?.trading;
        result_for(inventory, trading.available(profession, selected)?)
    }

    pub(crate) fn trading_offers(&self, screen: Screen) -> Option<S2C> {
        let Screen::Trading {
            mob,
            profession,
            selected,
        } = screen
        else {
            return None;
        };
        let trading = &self.mobs.get(&mob)?.villager.as_ref()?.trading;
        let stage = trading.stage();
        let offers = offers(profession)
            .iter()
            .zip(trading.remaining)
            .take_while(|(row, _)| row.stage <= stage)
            .map(|(row, remaining)| TradeOffer {
                payment: row
                    .payment
                    .map(|stack| stack.map(|(id, count)| (id, count, 0))),
                result: (row.result.0, row.result.1, 0),
                remaining,
            })
            .collect();
        Some(S2C::TradeOffers {
            stage,
            selected,
            offers,
        })
    }

    pub(crate) fn click_trade(
        &mut self,
        player: u32,
        slot: u8,
        button: u8,
        shift: bool,
    ) -> Result<(), DecodeError> {
        let inventory = &mut self.clients.get_mut(&player).unwrap().inventory;
        let Screen::Trading {
            mob,
            profession,
            selected,
        } = inventory.screen
        else {
            return Err(DecodeError);
        };
        if button > 1 {
            return Err(DecodeError);
        }
        let trading = &mut self
            .mobs
            .get_mut(&mob)
            .unwrap()
            .villager
            .as_mut()
            .unwrap()
            .trading;
        match slot {
            0..=35 | 41..=42 => inventory.click_slots(slot, button, shift, false),
            43..=49 if button == 0 && !shift => {
                let choice = slot - TRADE_CHOICE_START;
                trading.available(profession, choice).ok_or(DecodeError)?;
                inventory.screen = Screen::Trading {
                    mob,
                    profession,
                    selected: Some(choice),
                };
                Ok(())
            }
            50 => {
                let selected = selected.ok_or(DecodeError)?;
                let row = trading.available(profession, selected).ok_or(DecodeError)?;
                let result = result_for(inventory, row).ok_or(DecodeError)?;
                if inventory.take_result(result, shift) {
                    for (input, payment) in inventory.table.iter_mut().zip(row.payment) {
                        if let Some((_, count)) = payment {
                            subtract(input, count);
                        }
                    }
                    trading.remaining[usize::from(selected)] -= 1;
                    trading.experience = trading.experience.saturating_add(1);
                    self.trade_stock_changed(mob);
                }
                Ok(())
            }
            _ => Err(DecodeError),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{C2S, PROTOCOL_VERSION};

    const SITE: [i32; 3] = [6, -60, 4];
    const POS: [f64; 3] = [4.5, -60.0, 4.5];

    fn setup() -> (Server, u32) {
        let mut server = Server::new(2026, worldgen::Generator::Flat);
        server.generate_now(0, 0);
        server.set_time(0, 14000);
        for id in 1..=2 {
            server.connect(id);
            server.apply(
                id,
                C2S::Hello {
                    protocol: PROTOCOL_VERSION,
                    view_distance: 2,
                },
            );
            server.clients.get_mut(&id).unwrap().pos = POS;
        }
        server.spawn_mob(MobKind::Villager, POS);
        let id = *server.mobs.keys().next().unwrap();
        server.apply(1, C2S::UseEntity { id });
        assert_eq!(server.clients[&1].inventory.screen, Screen::None);
        workplace(&mut server, blocks::BLAST_FURNACE);
        server.set_time(i64::from(id), 6000);
        server.prepare_villagers(false);
        assert_eq!(
            villager(&server, id).profession(),
            VillagerProfession::Armorer
        );
        (server, id)
    }

    fn workplace(server: &mut Server, state: u16) {
        let [x, y, z] = SITE;
        server.world.set_block(x, y, z, state).unwrap();
    }

    fn villager(server: &Server, id: u32) -> &Villager {
        server.mobs[&id].villager.as_ref().unwrap()
    }

    fn stack(name: &str, count: u8) -> Stack {
        Stack {
            item: items::by_name(name).unwrap(),
            count,
            damage: 0,
        }
    }

    fn click(server: &mut Server, player: u32, slot: u8, shift: bool) {
        server.apply(
            player,
            C2S::ClickSlot {
                slot,
                button: 0,
                shift,
            },
        );
    }

    #[test]
    fn unloaded_workplace_pauses_trading_without_resetting_the_villager() {
        let (mut server, id) = setup();
        server.generate_now(1, 0);
        let pos = [16.5, POS[1], POS[2]];
        server.mobs.get_mut(&id).unwrap().body.position = pos;
        server.clients.get_mut(&1).unwrap().pos = pos;
        let (cx, cz, workplace_data) = server.take_dirty().unwrap();
        assert_eq!((cx, cz), (0, 0));
        server.apply(1, C2S::UseEntity { id });
        click(&mut server, 1, 44, false);
        server.clients.get_mut(&1).unwrap().inventory.table[0] = Some(stack("emerald", 10));
        click(&mut server, 1, 50, true);
        let remaining = villager(&server, id).trading.remaining;
        assert_eq!(villager(&server, id).trading.experience, 1);

        server.world.chunks.remove(&(cx, cz)).unwrap();
        server.forget_villager_chunk((cx, cz));
        click(&mut server, 1, 50, true);
        assert_eq!(server.clients[&1].inventory.screen, Screen::None);
        server.apply(1, C2S::UseEntity { id });
        assert_eq!(server.clients[&1].inventory.screen, Screen::None);

        server.prepare_villagers(false);
        assert_eq!(
            villager(&server, id).profession(),
            VillagerProfession::Armorer
        );
        assert_eq!(villager(&server, id).trading.remaining, remaining);
        assert!(server.load_chunk(cx, cz, &workplace_data));
        server.apply(1, C2S::UseEntity { id });
        assert!(
            matches!(server.clients[&1].inventory.screen, Screen::Trading { mob, .. } if mob == id)
        );
        assert_eq!(villager(&server, id).trading.remaining, remaining);
    }

    #[test]
    fn trade_requires_payment_and_stock_and_returns_leftovers() {
        let (mut server, id) = setup();
        for player in 1..=2 {
            server.apply(player, C2S::UseEntity { id });
        }
        let before = server.mobs[&id].pos();
        server.tick_mobs();
        assert_eq!(server.mobs[&id].pos(), before);
        let rejected = server.stats.packets_rejected;
        click(&mut server, 1, 45, false); // Locked stage.
        click(&mut server, 1, 49, false); // Outside the table.
        click(&mut server, 1, 50, false); // No payment.
        click(&mut server, 1, 44, false);
        server
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, Some(stack("emerald", 4)))
            .unwrap();
        click(&mut server, 1, 0, false);
        click(&mut server, 1, 41, false);
        click(&mut server, 1, 50, false);
        assert_eq!(server.stats.packets_rejected, rejected + 4);
        assert_eq!(
            server.clients[&1].inventory.table[0],
            Some(stack("emerald", 4))
        );
        assert_eq!(villager(&server, id).trading.experience, 0);

        let trading = &mut server
            .mobs
            .get_mut(&id)
            .unwrap()
            .villager
            .as_mut()
            .unwrap()
            .trading;
        trading.remaining[1] = 1;
        for player in 1..=2 {
            click(&mut server, player, 44, false);
            server.clients.get_mut(&player).unwrap().inventory.table[0] = Some(stack("emerald", 6));
        }
        click(&mut server, 1, 50, false);
        click(&mut server, 2, 50, true);
        click(&mut server, 2, 44, false);
        assert_eq!(server.stats.packets_rejected, rejected + 6);
        assert_eq!(
            server.clients[&1].inventory.cursor,
            Some(stack("iron_helmet", 1))
        );
        assert_eq!(
            server.clients[&1].inventory.table[0],
            Some(stack("emerald", 1))
        );
        assert_eq!(
            server.clients[&2].inventory.table[0],
            Some(stack("emerald", 6))
        );
        assert_eq!(villager(&server, id).trading.remaining[1], 0);
        assert_eq!(villager(&server, id).trading.experience, 1);
        assert!(server.clients[&2].inventory_dirty);
        server.apply(1, C2S::CloseInventory);
        assert_eq!(server.clients[&1].inventory.screen, Screen::None);
        assert!(server.clients[&1]
            .inventory
            .slots()
            .contains(&Some(stack("emerald", 1))));
        assert!(server.clients[&1]
            .inventory
            .slots()
            .contains(&Some(stack("iron_helmet", 1))));
    }

    #[test]
    fn levels_restock_save_and_profession_changes_preserve_experience() {
        let (mut server, id) = setup();
        server.apply(1, C2S::UseEntity { id });
        for completed in 1..=30 {
            // Use the coal offer and visit several mornings to replenish it.
            if matches!(completed, 13 | 25) {
                server.set_time(10, i64::from(completed) * DAY_TICKS);
                server.mobs.get_mut(&id).unwrap().body.position = [5.3, -60.0, 4.5];
                server.prepare_villagers(false);
            }
            server.clients.get_mut(&1).unwrap().inventory.table[0] = Some(stack("coal", 15));
            click(&mut server, 1, 50, false);
            assert_eq!(villager(&server, id).trading.experience, completed as u32);
            assert_eq!(
                villager(&server, id).trading.stage(),
                stage_for(completed as u32)
            );
            let Some(S2C::TradeOffers { offers, .. }) =
                server.trading_offers(server.clients[&1].inventory.screen)
            else {
                panic!("expected offers");
            };
            assert_eq!(
                offers.len(),
                match completed {
                    1..=9 => 2,
                    10..=29 => 3,
                    _ => 4,
                }
            );
        }
        let saved = villager(&server, id).trading.clone();
        assert_eq!(saved.remaining[0], 6);
        server.prepare_villagers(false);
        assert_eq!(villager(&server, id).trading, saved); // Same morning.

        let (cx, cz, bytes) = server.take_dirty().unwrap();
        let mut restored = Server::new(2026, worldgen::Generator::Flat);
        restored.set_time(10, 25 * DAY_TICKS);
        assert!(restored.load_chunk(cx, cz, &bytes));
        let restored_id = *restored.mobs.keys().next().unwrap();
        assert_eq!(villager(&restored, restored_id).trading, saved);
        restored.prepare_villagers(false);
        assert_eq!(villager(&restored, restored_id).trading, saved);

        server.set_time(10, 26 * DAY_TICKS + MORNING_END);
        server.prepare_villagers(false);
        assert_eq!(villager(&server, id).trading, saved); // Afternoon.
        server.set_time(10, 27 * DAY_TICKS);
        server.mobs.get_mut(&id).unwrap().body.position = POS;
        server.prepare_villagers(false);
        assert_eq!(villager(&server, id).trading, saved); // Too far away.
        server.mobs.get_mut(&id).unwrap().body.position = [5.3, -60.0, 4.5];
        server.prepare_villagers(false);
        assert_eq!(villager(&server, id).trading.remaining[0], 12);

        workplace(&mut server, blocks::FLETCHING_TABLE);
        server.clients.get_mut(&1).unwrap().inventory.table[0] = Some(stack("coal", 15));
        click(&mut server, 1, 50, false); // Reject immediately after the block changes.
        assert_eq!(server.clients[&1].inventory.screen, Screen::None);
        assert!(server.clients[&1]
            .inventory
            .slots()
            .contains(&Some(stack("coal", 15))));
        server.prepare_villagers(false);
        assert_eq!(villager(&server, id).trading.remaining, [0; MAX_OFFERS]);
        server.set_time(i64::from(id) + 100, 6000);
        server.prepare_villagers(false);
        let villager = villager(&server, id);
        assert_eq!(villager.profession(), VillagerProfession::Fletcher);
        assert_eq!(villager.trading.experience, 30);
        assert_eq!(villager.trading.stage(), 3);
        assert_eq!(
            villager.trading.remaining,
            Trading::for_profession(VillagerProfession::Fletcher).remaining
        );
    }

    #[test]
    fn old_villager_records_default_to_full_stock_and_stage_one() {
        let (server, id) = setup();
        let mob = &server.mobs[&id];
        let mut writer = Writer::new();
        mob.write_saved(&mut writer);
        let mut bytes = writer.finish();
        let mut trading = Writer::new();
        villager(&server, id).trading.write(&mut trading);
        bytes.truncate(bytes.len() - trading.finish().len());
        let restored =
            Mob::read_saved((0, 0), &mut Reader::new(&bytes), false, true, false).unwrap();
        assert_eq!(
            restored.villager.unwrap().trading,
            Trading::for_profession(VillagerProfession::Armorer)
        );
    }

    #[test]
    fn two_payments_and_inventory_capacity_are_atomic() {
        let (mut server, id) = setup();
        workplace(&mut server, blocks::FLETCHING_TABLE);
        server.prepare_villagers(false);
        server.set_time(i64::from(id) + 100, 6000);
        server.prepare_villagers(false);
        server
            .mobs
            .get_mut(&id)
            .unwrap()
            .villager
            .as_mut()
            .unwrap()
            .trading
            .experience = 30;
        server.apply(1, C2S::UseEntity { id });
        click(&mut server, 1, 46, false);
        let inventory = &mut server.clients.get_mut(&1).unwrap().inventory;
        inventory.table[0] = Some(stack("emerald", 2));
        assert_eq!(server.trading_result(&server.clients[&1].inventory), None);

        let inventory = &mut server.clients.get_mut(&1).unwrap().inventory;
        inventory.table[1] = Some(stack("feather", 5));
        for slot in 0..36 {
            inventory.set(slot, Some(stack("dirt", 64))).unwrap();
        }
        click(&mut server, 1, 50, true);
        assert_eq!(villager(&server, id).trading.remaining[3], 3);
        assert_eq!(
            server.clients[&1].inventory.table[1],
            Some(stack("feather", 5))
        );
        server
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, None)
            .unwrap();
        click(&mut server, 1, 50, true);
        assert_eq!(
            server.clients[&1].inventory.slots()[0],
            Some(stack("arrow", 32))
        );
        assert_eq!(
            server.clients[&1].inventory.table[..2],
            [None, Some(stack("feather", 1))]
        );
        assert_eq!(villager(&server, id).trading.remaining[3], 2);
    }
}
