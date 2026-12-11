//! Survival health and the per-tick state that drives it.

use protocol::{DeathCause, PlayerVitals, MAX_AIR, MAX_FOOD, MAX_HEALTH, S2C};
use world::{blocks, items, Fnv64, World, MIN_Y};

use crate::{
    arrow::Arrow,
    inventory::{Screen, Stack},
    point_in_lava, Client, GameMode, Server,
};

const FALL_DAMAGE_OFFSET: f64 = 3.0;
pub(crate) const SUFFOCATION_INTERVAL: u8 = 10;
pub(crate) const SUFFOCATION_DAMAGE: u8 = 1;
const AIR_DRAIN: u16 = 1;
const AIR_RECOVERY: u16 = 5;
const DROWNING_INTERVAL: u8 = 20;
const DROWNING_DAMAGE: u8 = 2;
pub(crate) const VOID_Y: f64 = (MIN_Y - 64) as f64;
const VOID_INTERVAL: u8 = 10;
const VOID_DAMAGE: u8 = 4;
pub(crate) const LAVA_INTERVAL: u8 = 10;
pub(crate) const LAVA_DAMAGE: u8 = 4;
pub(crate) const LAVA_FEET_OFFSET: f64 = 0.4;
pub(crate) const CACTUS_INTERVAL: u8 = 10;
const REGEN_INTERVAL: u8 = 80;
const REGEN_HEALTH: u8 = 1;
const REGEN_FOOD: u8 = 18;
const STARVE_INTERVAL: u8 = 80;
const PVP_IMMUNITY_TICKS: u8 = 10;
const EXHAUSTION_PER_FOOD: u16 = 1200;
const EAT_TICKS: u8 = 32;
const BOW_MAX_DRAW: u8 = 20;
const BOW_MIN_DRAW: u8 = 3;

#[derive(Clone, Copy)]
pub(crate) struct BowDraw {
    pub slot: u8,
    pub ticks: u8,
}

#[derive(Clone, Copy)]
struct EatState {
    slot: u8,
    ticks: u8,
}

#[derive(Default)]
pub(crate) struct Health {
    pub vitals: PlayerVitals,
    pub last_sent: Option<PlayerVitals>,
    pub fall_start_y: Option<f64>,
    fall_damage: u8,
    suffocation_ticks: u8,
    drowning_ticks: u8,
    void_ticks: u8,
    lava_ticks: u8,
    cactus_ticks: u8,
    regen_ticks: u8,
    exhaustion: u16,
    walked: f64,
    starve_ticks: u8,
    pub(crate) pvp_hurt_ticks: u8,
    eating: Option<EatState>,
    pub bow: Option<BowDraw>,
    /// Set when health falls. Cleared after sleepers are woken.
    pub(crate) hurt: bool,
}

impl Health {
    pub fn new(vitals: PlayerVitals, y: f64) -> Self {
        Self {
            vitals,
            fall_start_y: Some(y),
            ..Self::default()
        }
    }

    /// Observe each accepted position to retain the apex and landing when
    /// several movement packets arrive before the next server tick.
    /// `prev` is the last accepted position. With no fall in progress, leaving
    /// ground starts from that height, and leaving a fluid starts from `pos`.
    pub fn observe_fall(&mut self, world: &World, prev: [f64; 3], pos: [f64; 3]) {
        let blocks = physics::BlockWorld(|x, y, z| world.get_block(x, y, z));
        if physics::Player::new(pos).on_ladder(&blocks) {
            self.fall_start_y = None;
            return;
        }
        let prev = if physics::Player::new(prev).on_ladder(&blocks) {
            pos
        } else {
            prev
        };
        let damage = track_fall(
            world,
            prev,
            pos,
            &mut self.fall_start_y,
            grounded(world, pos),
        );
        self.fall_damage = self.fall_damage.saturating_add(damage);
    }

    pub fn add_exhaustion(&mut self, amount: u16) {
        self.exhaustion = self.exhaustion.saturating_add(amount);
    }

    pub fn walk(&mut self, distance: f64) {
        self.walked += distance;
        while self.walked >= 1.0 {
            self.walked -= 1.0;
            self.add_exhaustion(4);
        }
    }

    fn tick(&mut self, world: &World, pos: [f64; 3]) {
        let was_injured = self.vitals.health < MAX_HEALTH;
        self.observe_fall(world, pos, pos);
        let fall = std::mem::take(&mut self.fall_damage);
        self.damage(fall, DeathCause::Fall);
        if self.vitals.dead {
            return;
        }

        let eye = block_at(world, pos, physics::EYE_HEIGHT);
        if interval(
            &mut self.suffocation_ticks,
            eye.is_some_and(blocks::is_full_opaque_cube),
            SUFFOCATION_INTERVAL,
        ) {
            self.damage(SUFFOCATION_DAMAGE, DeathCause::Suffocation);
            if self.vitals.dead {
                return;
            }
        }

        let submerged = eye.is_some_and(blocks::contains_water);
        let out_of_air = submerged && self.vitals.air == 0;
        if submerged {
            self.vitals.air = self.vitals.air.saturating_sub(AIR_DRAIN);
        } else {
            self.vitals.air = (self.vitals.air + AIR_RECOVERY).min(MAX_AIR);
        }
        if interval(&mut self.drowning_ticks, out_of_air, DROWNING_INTERVAL) {
            self.damage(DROWNING_DAMAGE, DeathCause::Drowning);
            if self.vitals.dead {
                return;
            }
        }

        if interval(&mut self.void_ticks, pos[1] < VOID_Y, VOID_INTERVAL) {
            self.damage(VOID_DAMAGE, DeathCause::Void);
            if self.vitals.dead {
                return;
            }
        }

        let [x, y, z] = pos;
        let in_lava = point_in_lava(world, [x, y + physics::EYE_HEIGHT, z])
            || point_in_lava(world, [x, y + LAVA_FEET_OFFSET, z]);
        if interval(&mut self.lava_ticks, in_lava, LAVA_INTERVAL) {
            self.damage(LAVA_DAMAGE, DeathCause::Lava);
            if self.vitals.dead {
                return;
            }
        }
        if interval(
            &mut self.cactus_ticks,
            touches_cactus(world, physics::Player::new(pos).bounds()),
            CACTUS_INTERVAL,
        ) {
            self.damage(1, DeathCause::Cactus);
            if self.vitals.dead {
                return;
            }
        }

        self.add_exhaustion(1);
        while self.exhaustion >= EXHAUSTION_PER_FOOD {
            self.exhaustion -= EXHAUSTION_PER_FOOD;
            self.vitals.food = self.vitals.food.saturating_sub(1);
        }

        if interval(
            &mut self.regen_ticks,
            was_injured && self.vitals.food >= REGEN_FOOD,
            REGEN_INTERVAL,
        ) {
            self.vitals.health += REGEN_HEALTH;
            self.add_exhaustion(600);
        }
        if interval(
            &mut self.starve_ticks,
            self.vitals.food == 0,
            STARVE_INTERVAL,
        ) {
            self.damage(1, DeathCause::Starvation);
        }
    }

    pub(crate) fn damage(&mut self, amount: u8, cause: DeathCause) {
        let before = self.vitals.health;
        let was_dead = self.vitals.dead;
        self.vitals.health = self.vitals.health.saturating_sub(amount);
        if amount > 0 && (self.vitals.health < before || (self.vitals.health == 0 && !was_dead)) {
            self.hurt = true;
        }
        if self.vitals.health == 0 {
            self.cancel_using_item();
            self.vitals.dead = true;
            self.vitals.cause = cause;
        }
    }

    pub(crate) fn cancel_using_item(&mut self) {
        self.eating = None;
        self.bow = None;
    }

    pub fn hash_into(&self, h: &mut Fnv64) {
        h.u8(self.vitals.health);
        h.bytes(&self.vitals.air.to_be_bytes());
        h.u8(u8::from(self.vitals.dead));
        h.u8(self.vitals.cause as u8);
        hash_height(h, self.fall_start_y);
        h.u8(self.fall_damage);
        h.u8(self.suffocation_ticks);
        h.u8(self.drowning_ticks);
        h.u8(self.void_ticks);
        h.u8(self.lava_ticks);
        h.u8(self.regen_ticks);
        h.u8(self.vitals.food);
        h.bytes(&self.exhaustion.to_be_bytes());
        h.bytes(&self.walked.to_bits().to_be_bytes());
        h.u8(self.starve_ticks);
        h.u8(self.pvp_hurt_ticks);
        h.u8(u8::from(self.eating.is_some()));
        if let Some(eating) = self.eating {
            h.u8(eating.slot);
            h.u8(eating.ticks);
        }
        hash_cactus_ticks(h, self.cactus_ticks);
    }
}

pub(crate) fn track_fall(
    world: &World,
    prev: [f64; 3],
    pos: [f64; 3],
    fall_start_y: &mut Option<f64>,
    landed: bool,
) -> u8 {
    let Some(feet) = block_at(world, pos, 0.0) else {
        return 0;
    };
    if blocks::contains_fluid(feet) {
        *fall_start_y = None;
    } else if landed {
        return fall_start_y.take().map_or(0, |start| {
            ((start - pos[1]).floor() - FALL_DAMAGE_OFFSET).max(0.0) as u8
        });
    } else if let Some(start) = *fall_start_y {
        *fall_start_y = Some(start.max(pos[1]));
    } else if block_at(world, prev, 0.0).is_some_and(blocks::contains_fluid) {
        *fall_start_y = Some(pos[1]);
    } else {
        *fall_start_y = Some(prev[1].max(pos[1]));
    }
    0
}

pub(crate) fn interval(ticks: &mut u8, active: bool, period: u8) -> bool {
    if !active {
        *ticks = 0;
        return false;
    }
    *ticks += 1;
    if *ticks == period {
        *ticks = 0;
        return true;
    }
    false
}

pub(crate) fn block_at(world: &World, [x, y, z]: [f64; 3], offset: f64) -> Option<u16> {
    world.get_block(
        x.floor() as i32,
        (y + offset).floor() as i32,
        z.floor() as i32,
    )
}

pub(crate) fn touches_cactus(world: &World, bounds: physics::Aabb) -> bool {
    let expanded = physics::Aabb {
        min: bounds.min.map(|v| v - 1.0 / 16.0),
        max: bounds.max.map(|v| v + 1.0 / 16.0),
    };
    let [x0, y0, z0] = expanded.min.map(|v| v.floor() as i32);
    let [x1, y1, z1] = expanded.max.map(|v| v.ceil() as i32);
    (x0..x1).any(|x| {
        (y0..y1).any(|y| {
            (z0..z1).any(|z| {
                world.get_block(x, y, z) == Some(blocks::CACTUS)
                    && expanded.intersects(physics::shape_box(blocks::CACTUS_BOX, x, y, z))
            })
        })
    })
}

pub(crate) fn hash_cactus_ticks(h: &mut Fnv64, ticks: u8) {
    if ticks != 0 {
        h.bytes(b"cactus_ticks");
        h.u8(ticks);
    }
}

pub(crate) fn grounded(world: &World, pos: [f64; 3]) -> bool {
    physics::Player::new(pos).is_grounded(&physics::BlockWorld(|x, y, z| world.get_block(x, y, z)))
}

pub(crate) fn hash_height(h: &mut Fnv64, height: Option<f64>) {
    h.u8(u8::from(height.is_some()));
    if let Some(y) = height {
        h.bytes(&y.to_bits().to_be_bytes());
    }
}

fn reduced_damage(amount: u8, defense: u8) -> u8 {
    let reduction = (u16::from(amount) * u16::from(defense) / 25) as u8;
    (amount - reduction).max(1)
}

impl Client {
    pub(crate) fn damage_from_player(
        &mut self,
        amount: u8,
        cause: DeathCause,
        id: u32,
        outbox: &mut Vec<(u32, Vec<u8>)>,
    ) -> bool {
        if self.health.pvp_hurt_ticks != 0 {
            return false;
        }
        self.damage(amount, cause, id, outbox);
        self.health.pvp_hurt_ticks = PVP_IMMUNITY_TICKS;
        true
    }

    /// Applies combat damage after the caller's survival and hit checks.
    pub(crate) fn damage(
        &mut self,
        amount: u8,
        cause: DeathCause,
        id: u32,
        outbox: &mut Vec<(u32, Vec<u8>)>,
    ) {
        let mut amount = amount;
        if amount != 0
            && matches!(
                cause,
                DeathCause::Zombie
                    | DeathCause::Spider
                    | DeathCause::Arrow
                    | DeathCause::Player
                    | DeathCause::Explosion
            )
        {
            let defense = self.inventory.defense();
            amount = reduced_damage(amount, defense);
            if defense != 0 {
                self.inventory_dirty = true;
                for _ in 0..self.inventory.wear_armor() {
                    outbox.push((id, S2C::ToolBreak.encode()));
                }
            }
        }
        self.health.damage(amount, cause);
    }

    fn selected_food(&self) -> Option<&'static items::ItemInfo> {
        if self.health.vitals.food == MAX_FOOD || self.inventory.screen != Screen::None {
            return None;
        }
        self.inventory
            .selected_stack()
            .and_then(|stack| items::info(stack.item))
            .filter(|item| item.food.is_some())
    }

    fn bow_selected(&self) -> bool {
        self.inventory.screen == Screen::None
            && self
                .inventory
                .selected_stack()
                .is_some_and(|stack| Some(stack.item) == items::by_name("bow"))
    }

    fn tick_bow(&mut self) {
        let Some(mut bow) = self.health.bow.take() else {
            return;
        };
        if !self.health.vitals.dead && bow.slot == self.inventory.selected() && self.bow_selected()
        {
            bow.ticks = (bow.ticks + 1).min(BOW_MAX_DRAW);
            self.health.bow = Some(bow);
        }
    }

    fn tick_eating(&mut self) -> Option<Stack> {
        let mut eating = self.health.eating.take()?;
        if eating.slot != self.inventory.selected() {
            return None;
        }
        let food = self.selected_food()?;
        let mut overflow = None;
        eating.ticks += 1;
        if eating.ticks == EAT_TICKS {
            if let Some(remainder) = food.remainder {
                overflow = self.inventory.exchange_selected_one(remainder);
            } else {
                self.inventory.take_selected();
            }
            self.inventory_dirty = true;
            self.health.vitals.food = (self.health.vitals.food + food.food.unwrap()).min(MAX_FOOD);
            self.health.vitals.health =
                (self.health.vitals.health + food.food_healing.unwrap_or(0)).min(MAX_HEALTH);
            if food.name == "pufferfish" {
                let damage = self.health.vitals.health.saturating_sub(1).min(2);
                if damage != 0 {
                    self.health.damage(damage, DeathCause::Pufferfish);
                }
            }
            eating.ticks = 0;
        }
        self.health.eating = Some(eating);
        overflow
    }
}

impl Server {
    pub(crate) fn use_item(&mut self, id: u32) {
        let client = self.clients.get_mut(&id).unwrap();
        if client.joined && client.inventory.equip_selected() {
            client.health.cancel_using_item();
            client.inventory_dirty = true;
            return;
        }
        if client.health.eating.is_some() || client.health.bow.is_some() {
            return;
        }
        if client.joined
            && client
                .inventory
                .selected_stack()
                .is_some_and(|stack| Some(stack.item) == items::by_name("egg"))
        {
            self.throw_egg(id);
            return;
        }
        if client.joined && client.fishing_rod_selected() {
            self.use_fishing_rod(id);
            return;
        }
        if client.joined && client.bow_selected() {
            let arrow = items::by_name("arrow").unwrap();
            if self.game_mode == GameMode::Creative
                || client.inventory.first_slot_with(arrow).is_some()
            {
                client.health.bow = Some(BowDraw {
                    slot: client.inventory.selected(),
                    ticks: 0,
                });
            }
            return;
        }
        if self.game_mode != GameMode::Survival
            || !client.joined
            || client.selected_food().is_none()
        {
            self.stats.packets_rejected += 1;
            return;
        }
        client.health.eating = Some(EatState {
            slot: client.inventory.selected(),
            ticks: 0,
        });
    }

    pub(crate) fn stop_using_item(&mut self, id: u32) {
        let client = self.clients.get_mut(&id).unwrap();
        client.health.eating = None;
        let Some(bow) = client.health.bow.take() else {
            return;
        };
        if bow.ticks < BOW_MIN_DRAW
            || bow.slot != client.inventory.selected()
            || !client.bow_selected()
            || self.next_entity_id == 0
        {
            return;
        }

        let survival = self.game_mode == GameMode::Survival;
        if survival {
            let arrow = items::by_name("arrow").unwrap();
            let Some(slot) = client.inventory.first_slot_with(arrow) else {
                return;
            };
            client.inventory.take_one(slot);
            client.inventory_dirty = true;
            client.health.add_exhaustion(50);
        }
        let power = f64::from(bow.ticks) / f64::from(BOW_MAX_DRAW);
        let arrow = Arrow::from_bow(
            id,
            &client.display_name,
            survival,
            power,
            client.pos,
            client.yaw,
            client.pitch,
        );
        let arrow_id = self.allocate_entity_id().unwrap();
        self.arrows.insert(arrow_id, arrow);
        self.wear_held_item(id);
    }

    pub(crate) fn tick_health(&mut self) {
        let mut deaths = Vec::new();
        let mut dropped_remainders = Vec::new();
        for (&id, client) in self.clients.iter_mut().filter(|(_, c)| c.joined) {
            if self.game_mode == GameMode::Survival && !client.health.vitals.dead {
                client.health.tick(&self.world, client.pos);
                if client.health.vitals.dead {
                    deaths.push(id);
                } else if let Some(stack) = client.tick_eating() {
                    dropped_remainders.push((stack, client.pos));
                }
            }
            client.tick_bow();
            let health = &mut client.health;
            if health.last_sent != Some(health.vitals) {
                health.last_sent = Some(health.vitals);
                self.outbox.push((id, health.vitals.packet().encode()));
            }
        }
        for (stack, pos) in dropped_remainders {
            self.drop_carried_stacks([stack], pos);
        }
        for id in deaths {
            self.finish_player_death(id);
        }
    }

    pub(crate) fn finish_player_death(&mut self, id: u32) {
        self.bobbers.remove(&id);
        self.wake(id);
        self.abort_dig(id);
        let client = self.clients.get_mut(&id).unwrap();
        client.inventory_dirty = true;
        let pos = client.pos;
        let screen = client.inventory.screen;
        let stacks: Vec<_> = client.inventory.take_all().collect();
        self.drop_carried_stacks(stacks, pos);
        self.refresh_barrel(screen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inventory::Screen, Dig, Stack};
    use protocol::{C2S, PROTOCOL_VERSION, S2C};
    use world::Chunk;
    use worldgen::Generator;

    const FEET: [f64; 3] = [2.5, 80.0, 2.5];

    fn hello(server: &mut Server) {
        send(
            server,
            C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            },
        );
    }

    fn joined(mode: GameMode) -> Server {
        let mut s = Server::new(1, Generator::Flat);
        s.set_game_mode(mode);
        s.world.insert_chunk_unlit(Chunk::empty(0, 0));
        s.world.set_block(2, 79, 2, blocks::STONE);
        s.connect_at(1, true, Some(FEET), None, protocol::PlayerSkin::Steve);
        hello(&mut s);
        s.tick();
        let packets = packets(&mut s);
        assert!(matches!(packets[0], S2C::Welcome { .. }));
        assert_eq!(statuses(packets), [PlayerVitals::default().packet()]);
        s
    }

    fn pvp_players(mode: GameMode) -> Server {
        let mut s = joined(mode);
        s.set_display_name(1, "アリス");
        for (id, name, feet) in [
            (2, "ボブ", [4.5, 80.0, 2.5]),
            (3, "観戦者", [4.5, 80.0, 4.5]),
        ] {
            s.world
                .set_block(feet[0] as i32, 79, feet[2] as i32, blocks::STONE);
            s.connect_at(id, true, Some(feet), None, protocol::PlayerSkin::Steve);
            s.set_display_name(id, name);
            s.handle_packet(
                id,
                &C2S::Hello {
                    protocol: PROTOCOL_VERSION,
                    view_distance: 2,
                }
                .encode(),
            );
        }
        s.connect(4);
        s.tick();
        s.take_outbox();
        s
    }

    #[test]
    fn armor_damage_rounds_down_reduction_and_checks_the_cause() {
        for (defense, expected) in [(0, [1, 3, 10]), (7, [1, 3, 8]), (20, [1, 1, 2])] {
            assert_eq!(
                [1, 3, 10].map(|damage| reduced_damage(damage, defense)),
                expected
            );
        }
        let mut s = joined(GameMode::Survival);
        let victim = s.clients.get_mut(&1).unwrap();
        for item in 226..=229 {
            victim
                .inventory
                .set(
                    0,
                    Some(Stack {
                        item,
                        count: 1,
                        damage: 0,
                    }),
                )
                .unwrap();
            assert!(victim.inventory.equip_selected());
        }
        assert_eq!(victim.inventory.defense(), 20);
        for cause in [
            DeathCause::Fall,
            DeathCause::Suffocation,
            DeathCause::Drowning,
            DeathCause::Lava,
            DeathCause::Starvation,
            DeathCause::Void,
        ] {
            victim.health.vitals.health = MAX_HEALTH;
            victim.damage(10, cause, 1, &mut s.outbox);
            assert_eq!(victim.health.vitals.health, 10, "{cause:?}");
            assert!(victim
                .inventory
                .armor()
                .iter()
                .flatten()
                .all(|stack| stack.damage == 0));
        }
        for (damage, cause) in [
            DeathCause::Zombie,
            DeathCause::Spider,
            DeathCause::Arrow,
            DeathCause::Player,
            DeathCause::Explosion,
        ]
        .into_iter()
        .enumerate()
        {
            victim.health.vitals.health = MAX_HEALTH;
            victim.damage(3, cause, 1, &mut s.outbox);
            assert_eq!(victim.health.vitals.health, 19, "{cause:?}");
            assert!(victim
                .inventory
                .armor()
                .iter()
                .flatten()
                .all(|stack| usize::from(stack.damage) == damage + 1));
        }
        assert!(s.outbox.is_empty());
    }

    #[test]
    fn armor_breaks_only_on_landed_survival_hits_and_remaining_pieces_drop_on_death() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            let mut s = pvp_players(mode);
            for stack in [
                Stack {
                    item: 210,
                    count: 1,
                    damage: 59,
                },
                Stack {
                    item: 211,
                    count: 1,
                    damage: 15,
                },
            ] {
                s.clients
                    .get_mut(&2)
                    .unwrap()
                    .inventory
                    .set(0, Some(stack))
                    .unwrap();
                s.handle_packet(2, &C2S::UseItem.encode());
                s.tick();
            }
            s.take_outbox();
            let attack = C2S::AttackPlayer { id: 2 }.encode();
            s.handle_packet(1, &attack);
            s.handle_packet(1, &attack);
            s.tick();
            let outbox = s.take_outbox();
            let victim = &s.clients[&2];
            if mode == GameMode::Creative {
                assert_eq!(victim.health.vitals.health, 20);
                assert_eq!(victim.inventory.armor()[0].unwrap().damage, 59);
                assert_eq!(victim.inventory.armor()[1].unwrap().damage, 15);
                assert!(outbox
                    .iter()
                    .all(|(_, bytes)| *bytes != S2C::ToolBreak.encode()));
                continue;
            }
            assert_eq!(victim.health.vitals.health, 19);
            assert_eq!(victim.inventory.armor()[0], None);
            assert_eq!(victim.inventory.armor()[1].unwrap().damage, 16);
            assert_eq!(
                outbox
                    .iter()
                    .filter(|(_, bytes)| *bytes == S2C::ToolBreak.encode())
                    .map(|(id, _)| *id)
                    .collect::<Vec<_>>(),
                [2]
            );
            assert!(outbox.iter().any(|(id, bytes)| *id == 2 &&
                matches!(S2C::decode(bytes), Ok(S2C::Inventory { armor, .. }) if armor[0].is_none() && armor[1] == Some((211, 1, 16)))));
            assert!(outbox.iter().any(|(id, bytes)| *id == 1
                && matches!(
                    S2C::decode(bytes),
                    Ok(S2C::PlayerArmor {
                        id: 2,
                        items: [0, 211, 0, 0]
                    })
                )));
            s.clients
                .get_mut(&2)
                .unwrap()
                .health
                .damage(MAX_HEALTH, DeathCause::Fall);
            s.finish_player_death(2);
            assert_eq!(s.clients[&2].inventory.armor(), &[None; 4]);
            let drop = s.entities.values().next().unwrap();
            assert_eq!(
                (drop.item, drop.count, drop.damage, drop.pickup_delay),
                (211, 1, 16, 40)
            );
        }
    }

    #[test]
    fn melee_pvp_validates_players_reach_and_game_mode() {
        let mut s = pvp_players(GameMode::Survival);
        for (attacker, target) in [(1, 1), (1, 4), (1, 99), (4, 2)] {
            s.handle_packet(attacker, &C2S::AttackPlayer { id: target }.encode());
        }
        s.tick();
        assert_eq!(s.stats.packets_rejected, 4);

        let victim = s.clients.get_mut(&2).unwrap();
        let start = victim.pos;
        victim.pos[0] = FEET[0] + crate::MAX_REACH + 0.31;
        send(&mut s, C2S::AttackPlayer { id: 2 });
        s.tick();
        assert_eq!(s.stats.packets_rejected, 5);

        let victim = s.clients.get_mut(&2).unwrap();
        victim.pos = start;
        victim.health.damage(MAX_HEALTH, DeathCause::Fall);
        send(&mut s, C2S::AttackPlayer { id: 2 });
        s.handle_packet(2, &C2S::AttackPlayer { id: 1 }.encode());
        s.tick();
        assert_eq!(s.stats.packets_rejected, 7);
        assert_eq!(vitals(&s).health, MAX_HEALTH);

        let mut s = pvp_players(GameMode::Creative);
        send(&mut s, C2S::AttackPlayer { id: 2 });
        s.tick();
        assert_eq!(s.stats.packets_rejected, 1);
        assert_eq!(s.clients[&2].health.vitals.health, MAX_HEALTH);
    }

    #[test]
    fn melee_pvp_shares_tool_damage_wear_and_knockback_and_reports_death() {
        let mut s = pvp_players(GameMode::Survival);
        let attack = C2S::AttackPlayer { id: 2 };
        send(&mut s, attack.clone());
        s.tick();
        assert_eq!(s.clients[&2].health.vitals.health, 19);
        let knockbacks = s
            .take_outbox()
            .into_iter()
            .filter_map(|(id, bytes)| match S2C::decode(&bytes).unwrap() {
                S2C::PlayerKnockback { velocity } => Some((id, velocity)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(knockbacks, [(2, [0.4, 0.36, 0.0])]);

        let item = items::by_name("stone_sword").unwrap();
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(
                0,
                Some(Stack {
                    item,
                    count: 1,
                    damage: 0,
                }),
            )
            .unwrap();
        advance(&mut s, 8);
        send(&mut s, attack.clone());
        s.tick();
        assert_eq!(s.clients[&2].health.vitals.health, 19);
        assert_eq!(s.clients[&1].inventory.selected_stack().unwrap().damage, 0);
        assert_eq!(s.stats.packets_rejected, 0);

        send(&mut s, attack.clone());
        s.tick();
        assert_eq!(s.clients[&2].health.vitals.health, 14);
        assert_eq!(s.clients[&1].inventory.selected_stack().unwrap().damage, 1);
        let victim = s.clients.get_mut(&2).unwrap();
        victim.health.damage(11, DeathCause::Fall);
        assert_eq!(victim.health.vitals.health, 3);

        advance(&mut s, 9);
        s.take_outbox();
        send(&mut s, attack);
        s.tick();
        let vitals = s.clients[&2].health.vitals;
        assert!(vitals.dead);
        assert_eq!(vitals.cause, DeathCause::Player);
        assert_eq!(s.clients[&1].inventory.selected_stack().unwrap().damage, 2);
        let mut recipients = Vec::new();
        for (id, bytes) in s.take_outbox() {
            if let S2C::Chat {
                kind: protocol::ChatKind::System,
                sender,
                text,
            } = S2C::decode(&bytes).unwrap()
            {
                assert!(sender.is_empty());
                assert_eq!(text, "ボブ は アリス に倒された");
                recipients.push(id);
            }
        }
        assert_eq!(recipients, [1, 2, 3]);
    }

    #[test]
    fn melee_pvp_wakes_the_victim() {
        let mut s = pvp_players(GameMode::Survival);
        s.world.set_block(4, 79, 3, blocks::STONE);
        s.world.set_block(4, 80, 2, blocks::bed_state(1, false));
        s.world.set_block(4, 80, 3, blocks::bed_state(1, true));
        s.set_time(0, 13000);
        s.handle_packet(2, &C2S::UseBlock { x: 4, y: 80, z: 2 }.encode());
        s.tick();
        assert!(s.clients[&2].sleep.is_some());
        s.take_outbox();

        send(&mut s, C2S::AttackPlayer { id: 2 });
        s.tick();
        assert!(s.clients[&2].sleep.is_none());
        assert_eq!(s.clients[&2].health.vitals.health, 19);
        assert!(s
            .take_outbox()
            .contains(&(2, S2C::Sleeping { sleeping: false }.encode())));
    }

    fn send(s: &mut Server, packet: C2S) {
        s.handle_packet(1, &packet.encode());
    }

    fn teleport(s: &mut Server, [x, y, z]: [f64; 3]) {
        send(s, C2S::Teleport { x, y, z });
    }

    fn movement([x, y, z]: [f64; 3]) -> C2S {
        C2S::PlayerPos {
            x,
            y,
            z,
            yaw: 0.0,
            pitch: 0.0,
        }
    }

    fn advance(s: &mut Server, ticks: u32) {
        for _ in 0..ticks {
            s.tick();
        }
    }

    fn vitals(s: &Server) -> PlayerVitals {
        s.clients[&1].health.vitals
    }

    fn packets(s: &mut Server) -> Vec<S2C> {
        s.take_outbox()
            .iter()
            .map(|(_, bytes)| S2C::decode(bytes).unwrap())
            .collect()
    }

    fn statuses(packets: Vec<S2C>) -> Vec<S2C> {
        packets
            .into_iter()
            .filter(|p| matches!(p, S2C::PlayerStatus { .. }))
            .collect()
    }

    #[test]
    fn fall_uses_accepted_feet_and_teleport_origin_with_safe_falls_water_and_creative() {
        for (mode, distance, water, expected_damage) in [
            (GameMode::Survival, 10.0, false, 7),
            (GameMode::Survival, 4.0, false, 1),
            (GameMode::Survival, 3.0, false, 0),
            (GameMode::Survival, 4.5, false, 1),
            (GameMode::Survival, 10.0, true, 0),
            (GameMode::Creative, 10.0, false, 0),
        ] {
            let mut s = joined(mode);
            if water {
                s.world.set_block(2, 80, 2, blocks::WATER);
            }
            let [x, y, z] = FEET;
            // Both reports arrive in one tick. No server tick sampled the apex.
            teleport(&mut s, [x, y + distance, z]);
            send(&mut s, movement(FEET));
            s.tick();
            assert_eq!(s.client_position(1), Some(FEET));
            assert_eq!(s.stats.packets_rejected, 0);
            assert_eq!(vitals(&s).health, MAX_HEALTH - expected_damage);
            let updates = statuses(packets(&mut s));
            if expected_damage == 0 {
                assert!(updates.is_empty());
            } else {
                assert_eq!(updates, [vitals(&s).packet()]);
            }
            s.tick();
            assert!(statuses(packets(&mut s)).is_empty());
            assert_eq!(vitals(&s).health, MAX_HEALTH - expected_damage);
        }
    }

    #[test]
    fn walking_off_a_ledge_or_removing_support_uses_the_last_grounded_height() {
        for (distance, dig, damage) in [(4.0, false, 1), (10.0, false, 7), (4.0, true, 1)] {
            let mut s = joined(GameMode::Survival);
            let surface = FEET[1] - distance;
            let floor_y = surface as i32 - 1;
            for x in 0..16 {
                for z in 0..16 {
                    s.world.set_block(x, floor_y, z, blocks::STONE);
                }
            }
            let mut player = physics::Player::new(FEET);
            for _ in 0..2 {
                player.tick(
                    physics::Input::default(),
                    &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                );
            }
            assert!(player.on_ground);
            assert_eq!(player.position, FEET);
            assert_eq!(s.client_position(1), Some(FEET));
            if dig {
                s.world.set_block(2, 79, 2, blocks::AIR);
            }
            let mut left_ground = false;
            let mut landed = false;
            for tick in 0..400 {
                let input = if dig || left_ground {
                    physics::Input::default()
                } else {
                    physics::Input {
                        forward: 1.0,
                        ..Default::default()
                    }
                };
                player.tick(
                    input,
                    &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                );
                if dig && tick == 0 {
                    assert_eq!(player.position[1], FEET[1] - 0.08 * f64::from(0.98_f32));
                }
                if !player.on_ground {
                    left_ground = true;
                }
                send(&mut s, movement(player.position));
                s.tick();
                assert_eq!(s.stats.packets_rejected, 0);
                assert_eq!(s.client_position(1), Some(player.position));
                if left_ground && player.on_ground {
                    assert_eq!(player.position[1], surface);
                    assert_eq!(vitals(&s).health, MAX_HEALTH - damage);
                    landed = true;
                    break;
                }
                assert_eq!(vitals(&s).health, MAX_HEALTH);
            }
            assert!(landed);
        }
    }

    #[test]
    fn survival_accepts_predicted_jumps_and_rejects_flight_ascent_and_hover() {
        let mut s = joined(GameMode::Survival);
        let mut player = physics::Player::new(FEET);
        for tick in 0..20 {
            player.tick(
                physics::Input {
                    jump: tick == 2,
                    ..Default::default()
                },
                &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
            );
            send(&mut s, movement(player.position));
            s.tick();
            assert_eq!(s.client_position(1), Some(player.position));
        }
        let [x, y, z] = FEET;
        assert_eq!(s.client_position(1), Some(FEET));
        for rise in [0.5, 1.0, 1.5, 2.0] {
            send(&mut s, movement([x, y + rise, z]));
        }
        s.tick();
        assert_eq!(s.stats.positions_rejected, 1);
        assert_eq!(s.client_position(1), Some([x, y + 1.5, z]));
        advance(&mut s, crate::AIRBORNE_GRACE_TICKS as u32);
        send(&mut s, movement([x + 0.25, y + 1.5, z]));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 2);
        send(&mut s, movement([x, y + 1.0, z]));
        send(&mut s, movement(FEET));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 2);
        assert_eq!(s.client_position(1), Some(FEET));
    }

    #[test]
    fn suffocation_only_checks_full_opaque_cubes_at_eye_level() {
        for block in [
            blocks::STONE,
            blocks::GLASS,
            blocks::OAK_LEAVES,
            blocks::OAK_SLAB,
            blocks::OAK_STAIRS,
        ] {
            let mut s = joined(GameMode::Survival);
            s.world.set_block(2, 81, 2, block);
            advance(&mut s, 9);
            assert_eq!(vitals(&s).health, MAX_HEALTH);
            s.tick();
            let damage = u8::from(block == blocks::STONE);
            assert_eq!(vitals(&s).health, MAX_HEALTH - damage);
            advance(&mut s, 10);
            assert_eq!(vitals(&s).health, MAX_HEALTH - 2 * damage);
        }
    }

    #[test]
    fn flowing_water_resets_fall_origin_and_consumes_air() {
        let mut s = joined(GameMode::Survival);
        s.world.set_block(2, 80, 2, blocks::FLOWING_WATER + 3);
        s.world.set_block(2, 81, 2, blocks::FALLING_WATER);
        let [x, y, z] = FEET;
        teleport(&mut s, [x, y + 10.0, z]);
        send(&mut s, movement(FEET));
        s.tick();
        assert_eq!(s.client_position(1), Some(FEET));
        assert_eq!(vitals(&s).health, MAX_HEALTH);
        assert_eq!(vitals(&s).air, MAX_AIR - 1);
    }

    #[test]
    fn drowning_waits_twenty_more_ticks_at_zero_air_and_air_recovers() {
        let mut s = joined(GameMode::Survival);
        s.world.set_block(2, 81, 2, blocks::WATER);
        advance(&mut s, u32::from(MAX_AIR) - 1);
        assert_eq!(vitals(&s).air, 1);
        s.tick();
        assert_eq!(vitals(&s).air, 0);
        advance(&mut s, 19);
        assert_eq!(vitals(&s).health, MAX_HEALTH);
        s.tick();
        assert_eq!(vitals(&s).health, MAX_HEALTH - 2);
        advance(&mut s, 20);
        assert_eq!(vitals(&s).health, MAX_HEALTH - 4);
        let [x, y, z] = FEET;
        send(&mut s, movement([x + 1.0, y, z]));
        s.tick();
        assert_eq!(vitals(&s).air, 5);
        advance(&mut s, 59);
        assert_eq!(vitals(&s).air, MAX_AIR);
        s.tick();
        assert_eq!(vitals(&s).air, MAX_AIR);
    }

    #[test]
    fn void_uses_strict_boundary_and_damages_every_ten_ticks() {
        let mut s = joined(GameMode::Survival);
        teleport(&mut s, [FEET[0], VOID_Y, FEET[2]]);
        advance(&mut s, 20);
        assert_eq!(vitals(&s).health, MAX_HEALTH);
        send(&mut s, movement([FEET[0], VOID_Y - 1.0, FEET[2]]));
        advance(&mut s, 9);
        assert_eq!(vitals(&s).health, MAX_HEALTH);
        s.tick();
        assert_eq!(vitals(&s).health, MAX_HEALTH - 4);
        advance(&mut s, 10);
        assert_eq!(vitals(&s).health, MAX_HEALTH - 8);
        advance(&mut s, 30);
        assert_eq!(vitals(&s).cause, DeathCause::Void);
    }

    #[test]
    fn natural_regeneration_heals_after_eighty_injured_ticks() {
        let mut s = joined(GameMode::Survival);
        teleport(&mut s, [FEET[0], FEET[1] + 5.0, FEET[2]]);
        send(&mut s, movement(FEET));
        s.tick();
        assert_eq!(vitals(&s).health, 18);
        advance(&mut s, 79);
        assert_eq!(vitals(&s).health, 18);
        s.tick();
        assert_eq!(vitals(&s).health, 19);
        advance(&mut s, 80);
        assert_eq!(vitals(&s).health, 20);
    }

    #[test]
    fn standing_still_drains_food_every_1200_ticks_only_in_survival() {
        for (mode, expected) in [(GameMode::Survival, 19), (GameMode::Creative, 20)] {
            let mut s = joined(mode);
            // Joining already processed the first tick.
            advance(&mut s, 1198);
            assert_eq!(vitals(&s).food, 20);
            assert!(statuses(packets(&mut s)).is_empty());
            s.tick();
            assert_eq!(vitals(&s).food, expected);
            let updates = statuses(packets(&mut s));
            if mode == GameMode::Survival {
                assert_eq!(updates, [vitals(&s).packet()]);
                advance(&mut s, 1199);
                assert_eq!(vitals(&s).food, 19);
                s.tick();
                assert_eq!(vitals(&s).food, 18);
            } else {
                assert!(updates.is_empty());
                assert_eq!(s.clients[&1].health.exhaustion, 0);
            }
        }
    }

    #[test]
    fn accepted_horizontal_movement_adds_fatigue_but_teleport_does_not() {
        let mut s = joined(GameMode::Survival);
        let [x, y, z] = FEET;
        for floor_x in 2..=7 {
            s.world.set_block(floor_x, 79, 2, blocks::STONE);
        }
        for step in 0..600 {
            if step > 0 && step % 20 == 0 {
                teleport(&mut s, FEET);
            }
            send(
                &mut s,
                movement([x + f64::from(step % 20 + 1) * 0.25, y, z]),
            );
            s.tick();
            match step {
                399 => {
                    assert_eq!(s.clients[&1].health.exhaustion, 801);
                    assert_eq!(vitals(&s).food, 20);
                }
                598 => {
                    assert_eq!(s.clients[&1].health.exhaustion, 1196);
                    assert_eq!(s.clients[&1].health.walked, 0.75);
                    assert_eq!(vitals(&s).food, 20);
                }
                _ => {}
            }
        }
        assert_eq!(s.stats.packets_rejected, 0);
        assert_eq!(vitals(&s).food, 19);
        assert_eq!(s.clients[&1].health.exhaustion, 1);
        assert_eq!(s.clients[&1].health.walked, 0.0);
    }

    #[test]
    fn completed_dig_adds_twenty_exhaustion() {
        let mut s = joined(GameMode::Survival);
        s.world.set_block(3, 80, 2, blocks::DIRT);
        send(&mut s, C2S::DigStart { x: 3, y: 80, z: 2 });
        advance(&mut s, 12);
        assert_eq!(s.get_block(3, 80, 2), Some(blocks::DIRT));
        assert_eq!(s.clients[&1].health.exhaustion, 13);
        s.tick();
        assert_eq!(s.get_block(3, 80, 2), Some(blocks::AIR));
        assert_eq!(s.clients[&1].health.exhaustion, 34);
    }

    #[test]
    fn instant_dig_adds_twenty_exhaustion() {
        let mut s = joined(GameMode::Survival);
        s.world.set_block(3, 79, 2, blocks::DIRT);
        s.world.set_block(3, 80, 2, blocks::RED_FLOWER);
        assert_eq!(s.clients[&1].health.exhaustion, 1);
        send(&mut s, C2S::DigStart { x: 3, y: 80, z: 2 });
        s.tick();
        assert_eq!(s.get_block(3, 80, 2), Some(blocks::AIR));
        assert_eq!(s.clients[&1].health.exhaustion, 22);
    }

    #[test]
    fn successful_attack_adds_forty_exhaustion_only_in_survival() {
        for (mode, baseline, attack_cost) in
            [(GameMode::Survival, 1, 40), (GameMode::Creative, 0, 0)]
        {
            let mut s = joined(mode);
            let id = s.next_entity_id;
            s.spawn_cow(FEET);
            let before = s.clients[&1].health.exhaustion;
            send(&mut s, C2S::Attack { id });
            s.tick();
            assert_eq!(s.mobs[&id].health, 9);
            assert_eq!(
                s.clients[&1].health.exhaustion,
                before + baseline + attack_cost
            );
            send(&mut s, C2S::Attack { id });
            s.tick();
            assert_eq!(s.mobs[&id].health, 9);
            assert_eq!(
                s.clients[&1].health.exhaustion,
                before + 2 * baseline + attack_cost
            );
        }
    }

    #[test]
    fn regeneration_requires_enough_food_and_uses_exhaustion_on_the_next_tick() {
        let mut s = joined(GameMode::Survival);
        s.clients.get_mut(&1).unwrap().health.vitals.health = 13;
        advance(&mut s, 79);
        assert_eq!(vitals(&s).health, 13);
        s.tick();
        assert_eq!(vitals(&s).health, 14);
        advance(&mut s, 79);
        assert_eq!(vitals(&s).health, 14);
        s.tick();
        assert_eq!(vitals(&s).health, 15);
        assert_eq!(vitals(&s).food, 20);
        s.tick();
        assert_eq!(vitals(&s).food, 19);

        s.clients.get_mut(&1).unwrap().health.vitals.food = 17;
        advance(&mut s, 80);
        assert_eq!(vitals(&s).health, 15);
        s.clients.get_mut(&1).unwrap().health.vitals.food = 18;
        advance(&mut s, 79);
        assert_eq!(vitals(&s).health, 15);
        s.tick();
        assert_eq!(vitals(&s).health, 16);
    }

    #[test]
    fn starvation_damages_every_eighty_ticks_and_can_kill() {
        let mut s = joined(GameMode::Survival);
        let status = &mut s.clients.get_mut(&1).unwrap().health.vitals;
        status.food = 0;
        status.health = 3;
        advance(&mut s, 79);
        assert_eq!(vitals(&s).health, 3);
        s.tick();
        assert_eq!(vitals(&s).health, 2);
        advance(&mut s, 80);
        assert_eq!(vitals(&s).health, 1);
        advance(&mut s, 79);
        assert_eq!(vitals(&s).health, 1);
        s.tick();
        assert_eq!(vitals(&s).health, 0);
        assert_eq!(vitals(&s).food, 0);
        assert!(vitals(&s).dead);
        assert_eq!(vitals(&s).cause, DeathCause::Starvation);
    }

    #[test]
    fn starvation_wakes_a_sleeper_only_when_health_decreases() {
        let mut s = joined(GameMode::Survival);
        s.world.set_block(4, 79, 2, blocks::STONE);
        s.world.set_block(4, 79, 3, blocks::STONE);
        s.world.set_block(4, 80, 2, blocks::bed_state(1, false));
        s.world.set_block(4, 80, 3, blocks::bed_state(1, true));
        s.set_time(0, 13000);
        let status = &mut s.clients.get_mut(&1).unwrap().health.vitals;
        status.food = 0;
        status.health = 2;
        let use_bed = C2S::UseBlock { x: 4, y: 80, z: 2 }.encode();

        s.handle_packet(1, &use_bed);
        advance(&mut s, u32::from(STARVE_INTERVAL - 1));
        assert_eq!(vitals(&s).health, 2);
        assert!(s.clients[&1].sleep.is_some());
        s.take_outbox();

        s.tick();
        assert_eq!(vitals(&s).health, 1);
        assert!(s.clients[&1].sleep.is_none());
        assert!(packets(&mut s).contains(&S2C::Sleeping { sleeping: false }));

        s.handle_packet(1, &use_bed);
        advance(&mut s, u32::from(STARVE_INTERVAL));
        assert!(vitals(&s).dead);
        assert_eq!(vitals(&s).cause, DeathCause::Starvation);
        assert!(s.clients[&1].sleep.is_none());
        assert!(packets(&mut s).contains(&S2C::Sleeping { sleeping: false }));
    }

    fn with_food(mode: GameMode, food: u8, item: u16) -> Server {
        let mut s = joined(mode);
        let client = s.clients.get_mut(&1).unwrap();
        client.health.vitals.food = food;
        client
            .inventory
            .set(
                0,
                Some(Stack {
                    item,
                    count: 2,
                    damage: 0,
                }),
            )
            .unwrap();
        s
    }

    fn with_bow(mode: GameMode, ammo: &[(u8, u8)]) -> Server {
        let mut s = joined(mode);
        let inventory = &mut s.clients.get_mut(&1).unwrap().inventory;
        inventory
            .set(
                0,
                Some(Stack {
                    item: items::by_name("bow").unwrap(),
                    count: 1,
                    damage: 0,
                }),
            )
            .unwrap();
        for &(slot, count) in ammo {
            inventory
                .set(
                    slot,
                    Some(Stack {
                        item: items::by_name("arrow").unwrap(),
                        count,
                        damage: 0,
                    }),
                )
                .unwrap();
        }
        s
    }

    #[test]
    fn equipping_armor_cancels_eating_or_bow_draw() {
        let food = items::by_name("carrot").unwrap();
        let helmet = Some(Stack {
            item: items::by_name("iron_helmet").unwrap(),
            count: 1,
            damage: 0,
        });
        let old_helmet = Some(Stack {
            item: items::by_name("leather_helmet").unwrap(),
            count: 1,
            damage: 3,
        });
        for (mut s, equipped) in [
            (with_food(GameMode::Survival, 15, food), None),
            (with_bow(GameMode::Survival, &[(1, 2)]), old_helmet),
        ] {
            if equipped.is_some() {
                let inventory = &mut s.clients.get_mut(&1).unwrap().inventory;
                let held = inventory.selected_stack();
                inventory.set(0, equipped).unwrap();
                assert!(inventory.equip_selected());
                inventory.set(0, held).unwrap();
            }
            send(&mut s, C2S::UseItem);
            advance(&mut s, 5);

            let client = s.clients.get_mut(&1).unwrap();
            assert_eq!(client.health.eating.is_some(), equipped.is_none());
            assert_eq!(client.health.bow.is_some(), equipped.is_some());
            client.inventory.set(0, helmet).unwrap();

            // Check immediately, before the tick can clear stale use state.
            s.use_item(1);

            let client = &s.clients[&1];
            assert_eq!(client.inventory.armor()[0], helmet);
            assert_eq!(client.inventory.selected_stack(), equipped);
            assert!(client.health.eating.is_none());
            assert!(client.health.bow.is_none());
            assert!(client.inventory_dirty);
        }
    }

    #[test]
    fn bow_requires_ammo_only_in_survival_and_a_minimum_draw_in_both_modes() {
        let mut s = with_bow(GameMode::Survival, &[]);
        send(&mut s, C2S::UseItem);
        advance(&mut s, 20);
        assert!(s.clients[&1].health.bow.is_none());
        send(&mut s, C2S::StopUsingItem);
        s.tick();
        assert!(s.arrows.is_empty());

        for mode in [GameMode::Survival, GameMode::Creative] {
            let mut s = with_bow(mode, &[(1, 2)]);
            send(&mut s, C2S::UseItem);
            advance(&mut s, 2);
            assert_eq!(s.clients[&1].health.bow.unwrap().ticks, 2);
            send(&mut s, C2S::StopUsingItem);
            s.tick();
            assert!(s.arrows.is_empty());
            assert!(s.clients[&1].health.bow.is_none());
            assert_eq!(s.clients[&1].inventory.slots()[1].unwrap().count, 2);
        }
    }

    #[test]
    fn bow_caps_draw_and_consumes_the_first_carried_arrow_only_in_survival() {
        for (mode, ammo) in [
            (GameMode::Creative, vec![]),
            (GameMode::Creative, vec![(1, 2)]),
            (GameMode::Survival, vec![(30, 2), (9, 2), (8, 1), (4, 1)]),
        ] {
            let mut s = with_bow(mode, &ammo);
            let before = s.clients[&1].inventory.clone();
            s.world.set_block(2, 81, 6, blocks::STONE);
            let shots = if mode == GameMode::Survival { 3 } else { 1 };
            for _ in 0..shots {
                send(&mut s, C2S::UseItem);
                advance(&mut s, 23);
                assert_eq!(s.clients[&1].health.bow.unwrap().ticks, 20);
                let exhaustion = s.clients[&1].health.exhaustion;
                send(&mut s, C2S::StopUsingItem);
                s.tick();
                assert_eq!(
                    s.clients[&1].health.exhaustion,
                    exhaustion + if mode == GameMode::Survival { 51 } else { 0 }
                );
            }
            assert_eq!(s.arrows.len(), shots);
            let inventory = &s.clients[&1].inventory;
            if mode == GameMode::Survival {
                assert_eq!(inventory.slots()[4], None);
                assert_eq!(inventory.slots()[8], None);
                assert_eq!(inventory.slots()[9].unwrap().count, 1);
                assert_eq!(inventory.slots()[30], before.slots()[30]);
            } else {
                assert_eq!(*inventory, before);
            }
        }
    }

    #[test]
    fn changing_slot_item_opening_screen_and_cancelling_end_draw_before_release() {
        for (mode, cancels) in [
            (
                GameMode::Creative,
                vec![
                    C2S::CreativeSetSlot {
                        slot: 0,
                        item: 0,
                        count: 0,
                    },
                    C2S::CreativeSetSlot {
                        slot: 0,
                        item: items::by_name("bow").unwrap(),
                        count: 1,
                    },
                ],
            ),
            (
                GameMode::Survival,
                vec![C2S::SelectSlot { slot: 1 }, C2S::SelectSlot { slot: 0 }],
            ),
            (
                GameMode::Survival,
                vec![C2S::UseBlock { x: 3, y: 80, z: 2 }, C2S::CloseInventory],
            ),
            (GameMode::Survival, vec![C2S::CancelUsingItem]),
        ] {
            let mut s = with_bow(mode, &[(1, 2)]);
            s.world.set_block(3, 80, 2, blocks::CRAFTING_TABLE);
            send(&mut s, C2S::UseItem);
            advance(&mut s, 5);
            assert_eq!(s.clients[&1].health.bow.unwrap().ticks, 5);
            for cancel in cancels {
                send(&mut s, cancel);
            }
            send(&mut s, C2S::StopUsingItem);
            s.tick();
            assert!(s.clients[&1].health.bow.is_none());
            assert!(s.arrows.is_empty());
            assert_eq!(s.clients[&1].inventory.slots()[1].unwrap().count, 2);
        }
        let mut s = with_bow(GameMode::Survival, &[(1, 2)]);
        send(&mut s, C2S::UseItem);
        advance(&mut s, 5);
        teleport(&mut s, [FEET[0], FEET[1] + 23.0, FEET[2]]);
        send(&mut s, movement(FEET));
        s.tick();
        assert!(vitals(&s).dead);
        assert!(s.clients[&1].health.bow.is_none());
        send(&mut s, C2S::Respawn);
        send(&mut s, C2S::StopUsingItem);
        s.tick();
        assert!(s.arrows.is_empty());
    }

    #[test]
    fn eating_bread_consumes_one_and_restores_five_food() {
        let bread = items::by_name("bread").unwrap();
        let mut s = with_food(GameMode::Survival, 12, bread);
        send(&mut s, C2S::UseItem);
        advance(&mut s, 32);
        assert_eq!(vitals(&s).food, 17);
        assert_eq!(
            s.clients[&1].inventory.selected_stack(),
            Some(Stack {
                item: bread,
                count: 1,
                damage: 0,
            })
        );
    }

    #[test]
    fn drinking_restores_six_food_and_two_health_with_caps() {
        let drink = items::by_name("drink").unwrap();
        for (food, health, next_food, next_health) in [(10, 15, 16, 17), (17, 19, 20, 20)] {
            let mut s = with_food(GameMode::Survival, food, drink);
            s.clients.get_mut(&1).unwrap().health.vitals.health = health;
            send(&mut s, C2S::UseItem);
            advance(&mut s, u32::from(EAT_TICKS));
            assert_eq!(
                (vitals(&s).food, vitals(&s).health),
                (next_food, next_health)
            );
            assert_eq!(s.clients[&1].inventory.selected_stack().unwrap().count, 1);
        }
    }

    #[test]
    fn eating_new_crop_foods_consumes_one_and_restores_the_configured_food() {
        for (name, restored) in [
            ("carrot", 3),
            ("potato", 1),
            ("baked_potato", 5),
            ("beetroot", 2),
            ("melon_slice", 2),
            ("pumpkin_pie", 8),
            ("cookie", 2),
            ("golden_carrot", 6),
        ] {
            let item = items::by_name(name).unwrap();
            let mut s = with_food(GameMode::Survival, 10, item);
            send(&mut s, C2S::UseItem);
            advance(&mut s, 32);
            assert_eq!(vitals(&s).food, 10 + restored, "{name}");
            assert_eq!(
                s.clients[&1].inventory.selected_stack(),
                Some(Stack {
                    item,
                    count: 1,
                    damage: 0
                })
            );
        }
    }

    #[test]
    fn eating_stew_or_soup_returns_a_bowl_to_the_selected_slot() {
        for name in ["mushroom_stew", "beetroot_soup"] {
            let mut s = joined(GameMode::Survival);
            let inventory = &mut s.clients.get_mut(&1).unwrap().inventory;
            inventory.select(3).unwrap();
            inventory
                .set(
                    3,
                    Some(Stack {
                        item: items::by_name(name).unwrap(),
                        count: 1,
                        damage: 0,
                    }),
                )
                .unwrap();
            s.clients.get_mut(&1).unwrap().health.vitals.food = 10;
            send(&mut s, C2S::UseItem);
            advance(&mut s, u32::from(EAT_TICKS) - 1);
            assert_eq!(vitals(&s).food, 10);
            advance(&mut s, 1);
            assert_eq!(vitals(&s).food, 16);
            assert_eq!(
                s.clients[&1].inventory.selected_stack(),
                Some(Stack {
                    item: items::by_name("bowl").unwrap(),
                    count: 1,
                    damage: 0
                })
            );
            assert!(s.entities.is_empty());
        }
    }

    #[test]
    fn golden_apple_restores_four_food_and_four_health_with_caps() {
        let apple = items::by_name("golden_apple").unwrap();
        for (food, health, expected) in [(10, 12, (14, 16)), (18, 19, (20, 20))] {
            let mut s = with_food(GameMode::Survival, food, apple);
            s.clients.get_mut(&1).unwrap().health.vitals.health = health;
            send(&mut s, C2S::UseItem);
            advance(&mut s, u32::from(EAT_TICKS));
            assert_eq!((vitals(&s).food, vitals(&s).health), expected);
            assert_eq!(
                s.clients[&1].inventory.selected_stack(),
                Some(Stack {
                    item: apple,
                    count: 1,
                    damage: 0
                })
            );
        }
    }

    #[test]
    fn eating_raw_and_cooked_beef_restores_three_and_eight_food() {
        for (name, restored) in [("raw_beef", 3), ("cooked_beef", 8)] {
            let item = items::by_name(name).unwrap();
            let mut s = with_food(GameMode::Survival, 10, item);
            send(&mut s, C2S::UseItem);
            advance(&mut s, 32);
            assert_eq!(vitals(&s).food, 10 + restored);
            assert_eq!(
                s.clients[&1].inventory.selected_stack(),
                Some(Stack {
                    item,
                    count: 1,
                    damage: 0
                })
            );
        }
    }

    #[test]
    fn eating_pufferfish_restores_food_and_cannot_kill_the_player() {
        let item = items::by_name("pufferfish").unwrap();
        for (health, remaining) in [(5, 3), (3, 1), (2, 1), (1, 1)] {
            let mut server = with_food(GameMode::Survival, 10, item);
            server.clients.get_mut(&1).unwrap().health.vitals.health = health;
            send(&mut server, C2S::UseItem);
            advance(&mut server, 32);
            let state = vitals(&server);
            assert_eq!(
                (state.health, state.food, state.dead, state.cause),
                (remaining, 11, false, DeathCause::None)
            );
            assert_eq!(
                server.clients[&1].inventory.selected_stack().unwrap().count,
                1
            );
        }
    }

    #[test]
    fn eating_repeats_every_32_ticks_and_clamps_food() {
        let mut s = with_food(GameMode::Survival, 15, 49);
        send(&mut s, C2S::UseItem);
        advance(&mut s, 31);
        assert_eq!(vitals(&s).food, 15);
        assert_eq!(s.clients[&1].inventory.selected_stack().unwrap().count, 2);
        packets(&mut s);
        send(&mut s, C2S::UseItem);
        s.tick();
        assert_eq!(vitals(&s).food, 19);
        assert_eq!(s.clients[&1].inventory.selected_stack().unwrap().count, 1);
        let updates = packets(&mut s);
        assert_eq!(statuses(updates.clone()), [vitals(&s).packet()]);
        assert_eq!(
            updates
                .iter()
                .filter(|p| matches!(p, S2C::Inventory { .. }))
                .count(),
            1
        );
        advance(&mut s, 31);
        assert_eq!(vitals(&s).food, 19);
        s.tick();
        assert_eq!(vitals(&s).food, 20);
        assert!(s.clients[&1].inventory.selected_stack().is_none());
        s.tick();
        assert!(s.clients[&1].health.eating.is_none());
        assert_eq!(s.stats.packets_rejected, 0);
    }

    #[test]
    fn eating_cancels_on_release_slot_change_screen_or_death() {
        for cancel in [
            C2S::StopUsingItem,
            C2S::SelectSlot { slot: 1 },
            C2S::UseBlock { x: 3, y: 80, z: 2 },
        ] {
            let mut s = with_food(GameMode::Survival, 15, 49);
            s.world.set_block(3, 80, 2, blocks::CRAFTING_TABLE);
            send(&mut s, C2S::UseItem);
            advance(&mut s, 31);
            send(&mut s, cancel);
            advance(&mut s, 33);
            assert_eq!(vitals(&s).food, 15);
            assert!(s.clients[&1].health.eating.is_none());
            assert_eq!(s.clients[&1].inventory.slots()[0].unwrap().count, 2);
            assert_eq!(s.stats.packets_rejected, 0);
        }
        let mut s = with_food(GameMode::Survival, 15, 49);
        send(&mut s, C2S::UseItem);
        advance(&mut s, 31);
        teleport(&mut s, [FEET[0], FEET[1] + 23.0, FEET[2]]);
        send(&mut s, movement(FEET));
        s.tick();
        assert!(vitals(&s).dead);
        assert_eq!(vitals(&s).food, 15);
        assert!(s.clients[&1].health.eating.is_none());
        assert_eq!(s.entities.values().next().unwrap().count, 2);
        send(&mut s, C2S::Respawn);
        s.tick();
        assert_eq!(vitals(&s).food, 20);
        assert_eq!(s.clients[&1].health.exhaustion, 1);
    }

    #[test]
    fn cannot_start_eating_when_full_in_creative_with_non_food_or_with_a_screen_open() {
        for (mode, food, item) in [
            (GameMode::Survival, 20, 49),
            (GameMode::Creative, 15, 49),
            (GameMode::Survival, 15, 1),
        ] {
            let mut s = with_food(mode, food, item);
            send(&mut s, C2S::UseItem);
            send(&mut s, C2S::StopUsingItem);
            s.tick();
            assert!(s.clients[&1].health.eating.is_none());
            assert_eq!(s.stats.packets_rejected, 1);
        }
        let mut s = with_food(GameMode::Survival, 15, 49);
        s.world.set_block(3, 80, 2, blocks::FURNACE);
        send(&mut s, C2S::UseBlock { x: 3, y: 80, z: 2 });
        send(&mut s, C2S::UseItem);
        s.tick();
        assert!(s.clients[&1].health.eating.is_none());
        assert_eq!(s.stats.packets_rejected, 1);
    }

    #[test]
    fn oak_leaf_mining_drops_either_one_leaf_or_one_apple_deterministically() {
        let harvest = || {
            let mut s = joined(GameMode::Survival);
            let mut results = Vec::new();
            for _ in 0..60 {
                s.world.set_block(3, 80, 2, blocks::OAK_LEAVES);
                send(&mut s, C2S::DigStart { x: 3, y: 80, z: 2 });
                advance(&mut s, 7);
                assert_eq!(s.get_block(3, 80, 2), Some(blocks::AIR));
                assert_eq!(s.entities.len(), 1);
                let drop = s.entities.pop_first().unwrap().1;
                assert_eq!(drop.count, 1);
                results.push(drop.item);
            }
            results
        };
        let results = harvest();
        let leaves = items::for_block(blocks::OAK_LEAVES).unwrap();
        assert!(results.contains(&49));
        assert!(results.contains(&leaves));
        assert!(results.iter().all(|&item| item == 49 || item == leaves));
        assert_eq!(results, harvest());

        let mut s = joined(GameMode::Creative);
        s.world.set_block(3, 80, 2, blocks::OAK_LEAVES);
        send(
            &mut s,
            C2S::SetBlock {
                x: 3,
                y: 80,
                z: 2,
                state: blocks::AIR,
            },
        );
        s.tick();
        assert_eq!(s.get_block(3, 80, 2), Some(blocks::AIR));
        assert!(s.entities.is_empty());
    }

    #[test]
    fn death_drops_all_carried_stacks_in_order_and_keeps_furnace_contents() {
        for screen in [
            Screen::CraftingTable { pos: [3, 80, 2] },
            Screen::Furnace { pos: [3, 80, 2] },
        ] {
            let mut s = joined(GameMode::Survival);
            let pos = [3, 80, 2];
            let block = if matches!(screen, Screen::Furnace { .. }) {
                blocks::FURNACE
            } else {
                blocks::CRAFTING_TABLE
            };
            s.world.set_block(pos[0], pos[1], pos[2], block);
            let furnace_stack = Some(Stack {
                item: 1,
                count: 7,
                damage: 0,
            });
            s.furnaces.entry(pos).or_default().slots[0] = furnace_stack;
            let client = s.clients.get_mut(&1).unwrap();
            client
                .inventory
                .set(
                    35,
                    Some(Stack {
                        item: 1,
                        count: 2,
                        damage: 0,
                    }),
                )
                .unwrap();
            client.inventory.crafting[0] = Some(Stack {
                item: 5,
                count: 3,
                damage: 0,
            });
            client.inventory.table[8] = Some(Stack {
                item: 8,
                count: 4,
                damage: 0,
            });
            client.inventory.cursor = Some(Stack {
                item: 43,
                count: 5,
                damage: 0,
            });
            client.inventory.screen = screen;
            client.dig = Some(Dig {
                pos: [2, 79, 2],
                state: blocks::STONE,
                start: s.game_time,
                ticks: 40,
                drops: true,
                stage: None,
            });
            teleport(&mut s, [FEET[0], FEET[1] + 23.0, FEET[2]]);
            send(&mut s, movement(FEET));
            s.tick();
            assert_eq!(vitals(&s).cause, DeathCause::Fall);
            assert!(vitals(&s).dead);
            assert_eq!(vitals(&s).health, 0);
            assert_eq!(statuses(packets(&mut s)), [vitals(&s).packet()]);
            let client = &s.clients[&1];
            assert!(client.dig.is_none());
            assert_eq!(client.inventory, crate::Inventory::default());
            assert_eq!(s.furnaces[&pos].slots[0], furnace_stack);
            assert_eq!(
                s.entities
                    .values()
                    .map(|e| {
                        assert_eq!(e.pos, FEET);
                        assert_eq!(e.velocity, [0.0, 0.1, 0.0]);
                        assert_eq!(e.pickup_delay, 40);
                        (e.item, e.count)
                    })
                    .collect::<Vec<_>>(),
                [(1, 2), (5, 3), (8, 4), (43, 5)]
            );
            // The dead player cannot pick up the drops after the cooldown.
            advance(&mut s, 80);
            assert_eq!(s.clients[&1].inventory, crate::Inventory::default());
            assert_eq!(
                s.entities.values().map(|e| u32::from(e.count)).sum::<u32>(),
                14
            );
        }
    }

    #[test]
    fn reconnect_restores_vitals_and_only_a_joined_dead_client_can_respawn() {
        let mut s = joined(GameMode::Survival);
        let respawn = C2S::Respawn;
        send(&mut s, respawn.clone());
        s.tick();
        assert_eq!(s.stats.packets_rejected, 1);

        s.world.set_block(2, 81, 2, blocks::WATER);
        advance(&mut s, 10);
        let health = &mut s.clients.get_mut(&1).unwrap().health;
        health.vitals.health = 1;
        health.vitals.food = 6;
        health.walk(0.75);
        release_and_reconnect(&mut s);
        assert_eq!(vitals(&s).health, 1);
        assert_eq!(vitals(&s).air, 290);
        assert_eq!(vitals(&s).food, 6);
        assert_eq!(s.clients[&1].health.exhaustion, 0);
        assert_eq!(s.clients[&1].health.walked, 0.0);
        assert!(!vitals(&s).dead);
        s.world.set_block(2, 81, 2, blocks::STONE);
        hello(&mut s);
        advance(&mut s, 10);
        let dead = vitals(&s);
        assert_eq!(dead.cause, DeathCause::Suffocation);

        release_and_reconnect(&mut s);
        assert_eq!(vitals(&s), dead);
        hello(&mut s);
        s.tick();
        assert_eq!(statuses(packets(&mut s)), [dead.packet()]);
        let denied = [
            movement([FEET[0], FEET[1] + 1.0, FEET[2]]),
            C2S::Teleport {
                x: 0.5,
                y: 100.0,
                z: 0.5,
            },
            C2S::DigStart { x: 2, y: 81, z: 2 },
            C2S::DigAbort,
            C2S::SetBlock {
                x: 2,
                y: 81,
                z: 2,
                state: blocks::AIR,
            },
            C2S::ClickSlot {
                slot: 0,
                button: 0,
                shift: false,
            },
            C2S::DropItem {
                dir: [1.0, 0.0, 0.0],
            },
            C2S::UseBlock { x: 2, y: 81, z: 2 },
            C2S::SelectSlot { slot: 1 },
            C2S::UseItem,
            C2S::StopUsingItem,
        ];
        let rejected = s.stats.packets_rejected;
        for packet in denied.iter().cloned() {
            send(&mut s, packet);
        }
        advance(&mut s, 90);
        assert_eq!(s.stats.packets_rejected, rejected + denied.len() as u64);
        assert_eq!(vitals(&s), dead);
        assert_eq!(s.client_position(1), Some(FEET));
        assert!(statuses(packets(&mut s)).is_empty());

        // Use an airborne spawn to verify that the respawn origin is retained.
        s.spawn = [FEET[0], FEET[1] + 10.0, FEET[2]];
        let [x, y, z] = s.spawn();
        send(&mut s, respawn);
        s.tick();
        assert_eq!(s.client_position(1), Some([x, y, z]));
        assert_eq!(s.clients[&1].health.fall_start_y, Some(y));
        assert_eq!(vitals(&s), PlayerVitals::default());
        let updates = packets(&mut s);
        assert!(updates.contains(&S2C::PlayerCorrect { x, y, z }));
        assert_eq!(statuses(updates), [vitals(&s).packet()]);
    }

    #[test]
    fn cactus_contact_uses_the_inset_box_and_hurts_every_ten_survival_ticks() {
        for (mode, health) in [
            (GameMode::Survival, MAX_HEALTH - 1),
            (GameMode::Creative, MAX_HEALTH),
        ] {
            let mut s = joined(mode);
            s.world.set_block(3, 80, 2, blocks::CACTUS);
            s.clients.get_mut(&1).unwrap().pos[0] = 2.69;
            for _ in 0..CACTUS_INTERVAL {
                s.tick_health();
            }
            assert_eq!(vitals(&s).health, MAX_HEALTH);

            // The player stands flush with the cactus's inset west face.
            s.clients.get_mut(&1).unwrap().pos[0] = 3.0625 - physics::WIDTH / 2.0;
            for _ in 1..CACTUS_INTERVAL {
                s.tick_health();
            }
            assert_eq!(vitals(&s).health, MAX_HEALTH);
            s.tick_health();
            assert_eq!(vitals(&s).health, health);
        }
    }

    #[test]
    fn lava_hurts_survival_at_feet_or_eyes_without_drowning_and_persists_the_death_cause() {
        for (y, state) in [(80, blocks::LAVA), (81, blocks::FLOWING_LAVA)] {
            let mut s = joined(GameMode::Survival);
            s.world.set_block(2, y, 2, state);
            for health in [20, 16, 12, 8, 4] {
                advance(&mut s, 9);
                assert_eq!(vitals(&s).health, health);
                s.tick();
                assert_eq!(vitals(&s).health, health - 4);
                assert_eq!(vitals(&s).air, MAX_AIR);
            }
            let dead = vitals(&s);
            assert_eq!(dead.cause, DeathCause::Lava);
            assert!(statuses(packets(&mut s)).contains(&dead.packet()));

            let mut bytes = s.inventory_data(1).unwrap();
            assert_eq!(bytes[0], 9);
            assert_eq!(bytes[256], 5);
            assert_eq!(bytes[258], 0);
            assert_eq!(crate::Inventory::from_bytes(&bytes).unwrap().1, dead);
            bytes[256] = 14;
            assert!(crate::Inventory::from_bytes(&bytes).is_err());
            release_and_reconnect(&mut s);
            assert_eq!(vitals(&s), dead);
        }
    }

    #[test]
    fn lava_damage_requires_the_feet_or_eye_sample_to_be_below_the_surface() {
        let mut s = joined(GameMode::Survival);
        s.world.set_block(2, 80, 2, blocks::FLOWING_LAVA + 2);
        for offset in [LAVA_FEET_OFFSET, physics::EYE_HEIGHT] {
            for (sample_y, damage) in [(80.75, 0), (80.625, 0), (80.5, LAVA_DAMAGE)] {
                let pos = [FEET[0], sample_y - offset, FEET[2]];
                let mut health = Health::default();
                for _ in 0..LAVA_INTERVAL {
                    health.tick(&s.world, pos);
                }
                assert_eq!(
                    health.vitals.health,
                    MAX_HEALTH - damage,
                    "offset {offset}, sample y {sample_y}"
                );
            }
        }
    }

    #[test]
    fn leaving_lava_resets_the_interval_and_creative_takes_no_damage() {
        let mut s = joined(GameMode::Survival);
        s.world.set_block(2, 80, 2, blocks::LAVA);
        s.clients.get_mut(&1).unwrap().health.fall_start_y = Some(90.0);
        advance(&mut s, 9);
        assert_eq!(s.clients[&1].health.fall_start_y, None);
        s.world.set_block(2, 80, 2, blocks::AIR);
        s.tick();
        s.world.set_block(2, 80, 2, blocks::LAVA);
        advance(&mut s, 9);
        assert_eq!(vitals(&s).health, MAX_HEALTH);
        s.tick();
        assert_eq!(vitals(&s).health, MAX_HEALTH - LAVA_DAMAGE);

        let mut s = joined(GameMode::Creative);
        s.world.set_block(2, 80, 2, blocks::LAVA);
        s.world.set_block(2, 81, 2, blocks::FALLING_LAVA);
        advance(&mut s, 50);
        assert_eq!(vitals(&s), PlayerVitals::default());
    }

    fn release_and_reconnect(s: &mut Server) {
        s.return_crafting(1);
        let position = s.client_position(1);
        let bytes = s.inventory_data(1).unwrap();
        s.disconnect(1);
        s.connect_at(1, true, position, Some(&bytes), protocol::PlayerSkin::Steve);
    }

    #[test]
    fn state_hash_includes_vitals_fall_and_interval_counters_independently() {
        let mut s = joined(GameMode::Survival);
        let joined_hash = s.state_hash();
        let mutations: [fn(&mut Health); 16] = [
            |h| h.vitals.health -= 1,
            |h| h.vitals.air -= 1,
            |h| h.vitals.dead = true,
            |h| h.vitals.cause = DeathCause::Fall,
            |h| h.fall_start_y = Some(FEET[1]),
            |h| h.fall_damage = 1,
            |h| h.suffocation_ticks = 1,
            |h| h.drowning_ticks = 1,
            |h| h.void_ticks = 1,
            |h| h.lava_ticks = 1,
            |h| h.regen_ticks = 1,
            |h| h.vitals.food -= 1,
            |h| h.exhaustion = 2,
            |h| h.walked = 0.5,
            |h| h.starve_ticks = 1,
            |h| h.eating = Some(EatState { slot: 0, ticks: 0 }),
        ];
        for (index, mutate) in mutations.into_iter().enumerate() {
            let before = std::mem::take(&mut s.clients.get_mut(&1).unwrap().health);
            let baseline = s.state_hash();
            mutate(&mut s.clients.get_mut(&1).unwrap().health);
            assert_ne!(s.state_hash(), baseline, "health mutation {index}");
            s.clients.get_mut(&1).unwrap().health = before;
            assert_eq!(s.state_hash(), joined_hash);
        }
    }
}
