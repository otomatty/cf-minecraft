//! Sheep breeding: love mode, partner search, lambs and their growth.
use std::collections::BTreeSet;

use world::io::{DecodeError, Reader, Writer};

use super::*;

pub(super) const LOVE_TICKS: u16 = 600;
pub(super) const BREED_COOLDOWN: u16 = 6000;
pub(super) const LAMB_GROWTH: u32 = 12_000;
const PARTNER_INTERVAL: i64 = 20;
const PARTNER_RADIUS: f64 = 8.0;
const PARTNER_HEIGHT: f64 = 4.0;
const BREED_DISTANCE_SQUARED: f64 = 1.5 * 1.5;
const CROWD_RADIUS: f64 = 16.0;
const CROWD_LIMIT: usize = 16;
const IS_LAMB: u8 = 1;
const LAMB_COLOR_SALT: u64 = 62;

pub(super) static LAMB_SPEC: MobSpec = MobSpec {
    width: 0.45,
    height: 0.85,
    head_offset: 0.65,
    health: 8,
    walk_forward: 0.6,
    flee_forward: 0.9,
    chase_forward: None,
    max_fall_speed: None,
    takes_fall_damage: true,
    burns_in_sunlight: false,
    loot: &[],
};

/// Breeding state of a sheep. `partner` is transient and never saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SheepState {
    pub(super) love: u16,
    pub(super) cooldown: u16,
    pub(super) growth: u32,
    partner: Option<u32>,
}

impl SheepState {
    pub(super) fn is_default(&self) -> bool {
        self.love == 0 && self.cooldown == 0 && self.growth == 0
    }

    pub(super) fn write(&self, w: &mut Writer) {
        if self.is_default() {
            return;
        }
        w.u8(u8::from(self.growth != 0) * IS_LAMB);
        w.u16(self.love);
        w.u16(self.cooldown);
        if self.growth != 0 {
            w.i32(self.growth as i32);
        }
    }

    pub(super) fn hash_into(&self, h: &mut Fnv64) {
        if self.is_default() {
            return;
        }
        h.bytes(b"sheep_breeding");
        h.bytes(&self.love.to_be_bytes());
        h.bytes(&self.cooldown.to_be_bytes());
        h.bytes(&self.growth.to_be_bytes());
        h.u8(u8::from(self.partner.is_some()));
        if let Some(partner) = self.partner {
            h.bytes(&partner.to_be_bytes());
        }
    }
}

fn has_space(world: &World, pos: [f64; 3], spec: &MobSpec) -> bool {
    Player::with_size(pos, spec.width, spec.height).is_clear(&mob_collisions(world))
}

impl Mob {
    pub(super) fn is_lamb(&self) -> bool {
        self.kind == MobKind::Sheep && self.sheep.growth != 0
    }

    pub(crate) fn has_sheep_state(&self) -> bool {
        self.kind == MobKind::Sheep && !self.sheep.is_default()
    }

    pub(crate) fn read_sheep_breeding(&mut self, r: &mut Reader) -> Result<(), DecodeError> {
        let flags = r.u8()?;
        if flags & !IS_LAMB != 0 {
            return Err(DecodeError);
        }
        self.sheep.love = r.u16()?;
        self.sheep.cooldown = r.u16()?;
        if self.sheep.love > LOVE_TICKS || self.sheep.cooldown > BREED_COOLDOWN {
            return Err(DecodeError);
        }
        if flags & IS_LAMB != 0 {
            self.sheep.growth = r.i32()? as u32;
            if !(1..=LAMB_GROWTH).contains(&self.sheep.growth) || self.sheared() {
                return Err(DecodeError);
            }
            self.resize_sheep();
        }
        Ok(())
    }

    fn resize_sheep(&mut self) {
        let spec = self.spec();
        let mut body = Player::with_size(self.pos(), spec.width, spec.height);
        body.velocity = self.body.velocity;
        body.on_ground = self.body.on_ground;
        body.in_water = self.body.in_water;
        self.body = body;
    }

    /// Returns true when the lamb became an adult.
    fn advance_sheep_age(&mut self, world: &World) -> bool {
        self.sheep.love = self.sheep.love.saturating_sub(1);
        self.sheep.cooldown = self.sheep.cooldown.saturating_sub(1);
        match self.sheep.growth {
            0 => false,
            1 => {
                if !has_space(world, self.pos(), spec(MobKind::Sheep)) {
                    return false;
                }
                self.sheep.growth = 0;
                self.resize_sheep();
                true
            }
            _ => {
                self.sheep.growth -= 1;
                false
            }
        }
    }

    pub(super) fn steer_sheep(&mut self, partner: [f64; 3]) {
        if matches!(self.ai, Wander::Fleeing { .. }) {
            return;
        }
        let blocked = match self.ai {
            Wander::Walking { blocked, .. } => blocked,
            _ => 0,
        };
        self.ai = Wander::Walking {
            target: [partner[0], partner[2]],
            ticks_left: WALK_TICKS,
            blocked,
        };
    }
}

impl Server {
    /// Hand feeding. Returns true when the sheep accepted the wheat.
    pub(super) fn feed_sheep(&mut self, player: u32, id: u32) -> bool {
        let wheat = items::by_name("wheat");
        let client = self.clients.get_mut(&player).unwrap();
        if wheat.is_none() || client.inventory.selected_stack().map(|s| s.item) != wheat {
            return false;
        }
        let mob = self.mobs.get_mut(&id).unwrap();
        if mob.is_lamb() || mob.sheep.love != 0 || mob.sheep.cooldown != 0 {
            return false;
        }
        mob.sheep.love = LOVE_TICKS;
        let chunk = mob.chunk();
        if self.game_mode != GameMode::Creative {
            client.inventory.take_selected();
            client.inventory_dirty = true;
        }
        self.dirty_entity_chunk(chunk);
        self.send_mob_hearts(id);
        true
    }

    fn send_mob_hearts(&mut self, id: u32) {
        let packet = S2C::MobHearts { id }.encode();
        for (&viewer, client) in &self.clients {
            if client.visible_mobs.contains_key(&id) {
                self.outbox.push((viewer, packet.clone()));
            }
        }
    }

    pub(super) fn spawn_lamb(&mut self, pos: [f64; 3], color: WoolColor) -> Option<u32> {
        let id = self.spawn_mob_at(MobKind::Sheep, pos, None)?;
        let mob = self.mobs.get_mut(&id).unwrap();
        mob.wool_color = color;
        mob.sheep.growth = LAMB_GROWTH;
        mob.resize_sheep();
        Some(id)
    }

    /// Ages sheep, pairs those in love and returns where each should walk.
    pub(super) fn prepare_sheep(&mut self) -> BTreeMap<u32, [f64; 3]> {
        let mut loaded = Vec::new();
        let mut grown = BTreeSet::new();
        for (&id, mob) in &mut self.mobs {
            if mob.kind != MobKind::Sheep {
                continue;
            }
            if self.world.chunks.contains_key(&mob.chunk()) {
                loaded.push(id);
                if mob.advance_sheep_age(&self.world) {
                    grown.insert(id);
                }
            } else {
                mob.sheep.partner = None;
            }
        }
        for &id in &grown {
            let chunk = self.mobs[&id].chunk();
            self.dirty_entity_chunk(chunk);
            self.send_sheep_appearance(id);
        }

        let mut ready = BTreeSet::new();
        for &id in &loaded {
            let mob = self.mobs.get_mut(&id).unwrap();
            if !mob.is_lamb() && mob.sheep.love != 0 && !matches!(mob.ai, Wander::Fleeing { .. }) {
                ready.insert(id);
            } else {
                mob.sheep.partner = None;
            }
        }
        let phase = self.game_time.rem_euclid(PARTNER_INTERVAL);
        let due: Vec<_> = ready
            .iter()
            .copied()
            .filter(|&id| i64::from(id) % PARTNER_INTERVAL == phase)
            .collect();
        for id in due {
            if ready.contains(&id) {
                self.pair_sheep(id, &mut ready, &mut loaded);
            }
        }

        let mut targets = BTreeMap::new();
        for &id in &ready {
            let partner = self.mobs[&id].sheep.partner;
            if let Some(partner) = partner.filter(|partner| ready.contains(partner)) {
                targets.insert(id, self.mobs[&partner].pos());
            } else if partner.is_some() {
                self.mobs.get_mut(&id).unwrap().sheep.partner = None;
            }
        }
        targets
    }

    fn pair_sheep(&mut self, id: u32, ready: &mut BTreeSet<u32>, loaded: &mut Vec<u32>) {
        let pos = self.mobs[&id].pos();
        let nearest = ready
            .iter()
            .copied()
            .filter(|&other| other != id)
            .filter_map(|other| {
                let other_pos = self.mobs[&other].pos();
                let dy = pos[1] - other_pos[1];
                let horizontal = distance_squared(pos, other_pos);
                (dy.abs() <= PARTNER_HEIGHT && horizontal <= PARTNER_RADIUS * PARTNER_RADIUS)
                    .then_some((horizontal + dy * dy, other))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        self.mobs.get_mut(&id).unwrap().sheep.partner = None;
        let Some((distance, other)) = nearest else {
            return;
        };
        self.mobs.get_mut(&id).unwrap().sheep.partner = Some(other);
        if distance > BREED_DISTANCE_SQUARED {
            return;
        }
        let (a, b) = (id.min(other), id.max(other));
        let origin = self.mobs[&a].pos();
        let other_pos = self.mobs[&other].pos();
        let midpoint = std::array::from_fn(|axis| (pos[axis] + other_pos[axis]) * 0.5);
        let crowd = loaded
            .iter()
            .filter(|id| {
                distance_squared(self.mobs[id].pos(), midpoint) <= CROWD_RADIUS * CROWD_RADIUS
            })
            .take(CROWD_LIMIT)
            .count();
        if crowd >= CROWD_LIMIT || !has_space(&self.world, origin, &LAMB_SPEC) {
            return;
        }
        let (color_a, color_b) = (self.mobs[&a].wool_color, self.mobs[&b].wool_color);
        let color = if color_a == color_b
            || sample(self.seed, a, self.game_time, LAMB_COLOR_SALT).is_multiple_of(2)
        {
            color_a
        } else {
            color_b
        };
        let Some(lamb) = self.spawn_lamb(origin, color) else {
            return;
        };
        // Later pairs in this tick must count the newborn against the limit.
        loaded.push(lamb);
        for parent in [a, b] {
            ready.remove(&parent);
            let mob = self.mobs.get_mut(&parent).unwrap();
            mob.sheep.love = 0;
            mob.sheep.cooldown = BREED_COOLDOWN;
            mob.sheep.partner = None;
            let chunk = mob.chunk();
            self.dirty_entity_chunk(chunk);
            self.send_mob_hearts(parent);
        }
    }

    pub(super) fn summon_sheep(&mut self, pos: [f64; 3], baby: bool) {
        if baby {
            self.spawn_lamb(pos, WoolColor::White);
        } else if let Some(id) = self.spawn_mob_at(MobKind::Sheep, pos, None) {
            self.mobs.get_mut(&id).unwrap().wool_color = WoolColor::White;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity_storage::{read_saved_entities, SavedEntity};
    use crate::{Stack, C2S};
    use worldgen::Generator;

    const A: [f64; 3] = [5.5, -60.0, 5.5];
    const B: [f64; 3] = [6.5, -60.0, 5.5];

    fn flat() -> Server {
        let mut server = Server::new(2026, Generator::Flat);
        server.generate_now(0, 0);
        server
    }

    fn viewer(server: &mut Server, id: u32, pos: [f64; 3]) {
        server.connect(id);
        let client = server.clients.get_mut(&id).unwrap();
        client.joined = true;
        client.pos = pos;
        client.sent.insert((0, 0));
    }

    fn hold(server: &mut Server, item: &str, count: u8) {
        server
            .clients
            .get_mut(&10)
            .unwrap()
            .inventory
            .set(
                0,
                Some(Stack {
                    item: items::by_name(item).unwrap(),
                    count,
                    damage: 0,
                }),
            )
            .unwrap();
    }

    fn held(server: &Server) -> u8 {
        server.clients[&10]
            .inventory
            .selected_stack()
            .map_or(0, |stack| stack.count)
    }

    fn decoded(server: &mut Server) -> Vec<(u32, S2C)> {
        server
            .take_outbox()
            .into_iter()
            .map(|(client, bytes)| (client, S2C::decode(&bytes).unwrap()))
            .collect()
    }

    fn pair(a: [f64; 3], b: [f64; 3]) -> Server {
        let mut server = flat();
        server.spawn_mob(MobKind::Sheep, a);
        server.spawn_mob(MobKind::Sheep, b);
        for id in [1, 2] {
            server.mobs.get_mut(&id).unwrap().sheep.love = LOVE_TICKS;
            server.mobs.get_mut(&id).unwrap().wool_color = WoolColor::White;
        }
        server
    }

    fn sheep_at(server: &mut Server, id: u32) -> &mut Mob {
        server.mobs.get_mut(&id).unwrap()
    }

    #[test]
    fn wheat_puts_adults_in_love_and_is_refused_by_lambs_cooldown_and_love() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            let mut server = flat();
            server.game_mode = mode;
            viewer(&mut server, 10, A);
            server.spawn_mob(MobKind::Sheep, B);
            server.sync_mobs();
            hold(&mut server, "wheat", 3);
            server.take_outbox();
            server.apply(10, C2S::UseEntity { id: 1 });
            assert_eq!(server.mobs[&1].sheep.love, LOVE_TICKS);
            assert_eq!(
                held(&server),
                if mode == GameMode::Survival { 2 } else { 3 }
            );
            assert!(decoded(&mut server).contains(&(10, S2C::MobHearts { id: 1 })));
            // Already in love: wheat stays in the hand.
            server.apply(10, C2S::UseEntity { id: 1 });
            assert_eq!(
                held(&server),
                if mode == GameMode::Survival { 2 } else { 3 }
            );
            assert!(decoded(&mut server).is_empty());
            // Cooldown refuses it too.
            let sheep = sheep_at(&mut server, 1);
            sheep.sheep.love = 0;
            sheep.sheep.cooldown = 5;
            server.apply(10, C2S::UseEntity { id: 1 });
            assert_eq!(server.mobs[&1].sheep.love, 0);
            assert!(decoded(&mut server).is_empty());
            // Lambs never accept wheat.
            server.spawn_lamb(B, WoolColor::White);
            let before = held(&server);
            server.apply(10, C2S::UseEntity { id: 2 });
            assert_eq!(server.mobs[&2].sheep.love, 0);
            assert_eq!(held(&server), before);
        }
    }

    #[test]
    fn two_sheep_in_love_meet_and_a_lamb_is_born_with_hearts() {
        let mut server = pair(A, B);
        sheep_at(&mut server, 2).wool_color = WoolColor::Red;
        viewer(&mut server, 10, A);
        server.sync_mobs();
        server.take_outbox();
        // Id 2 is due at game time 2 (mod 20); they are 1.0 apart.
        server.set_time(2, 6000);
        let targets = server.prepare_sheep();
        assert_eq!(server.mobs.len(), 3);
        assert_eq!(targets, BTreeMap::new());
        for id in [1, 2] {
            let parent = &server.mobs[&id].sheep;
            assert_eq!((parent.love, parent.cooldown), (0, BREED_COOLDOWN));
        }
        let lamb = &server.mobs[&3];
        assert_eq!(lamb.pos(), A);
        assert_eq!((lamb.sheep.growth, lamb.sheared()), (LAMB_GROWTH, false));
        assert!(matches!(lamb.wool_color, WoolColor::White | WoolColor::Red));
        let bounds = lamb.bounds();
        assert!((bounds.max[0] - bounds.min[0] - 0.45).abs() < 1e-9);
        assert!((bounds.max[1] - bounds.min[1] - 0.85).abs() < 1e-9);
        assert_eq!(lamb.spec().height, 0.85);
        let packets = decoded(&mut server);
        assert!(packets.contains(&(10, S2C::MobHearts { id: 1 })));
        assert!(packets.contains(&(10, S2C::MobHearts { id: 2 })));
        server.sync_mobs();
        assert!(decoded(&mut server).contains(&(
            10,
            S2C::SheepAppearance {
                id: 3,
                color: lamb_color(&server),
                sheared: false,
                baby: true,
            }
        )));
    }

    fn lamb_color(server: &Server) -> WoolColor {
        server.mobs[&3].wool_color
    }

    #[test]
    fn lamb_color_matches_equal_parents_and_picks_either_parent_otherwise() {
        let mut seen = BTreeSet::new();
        for seed in 0..40 {
            let mut server = pair(A, B);
            server.seed = seed;
            sheep_at(&mut server, 1).wool_color = WoolColor::Blue;
            sheep_at(&mut server, 2).wool_color = WoolColor::Blue;
            server.set_time(2, 6000);
            server.prepare_sheep();
            assert_eq!(lamb_color(&server), WoolColor::Blue);
            let mut server = pair(A, B);
            server.seed = seed;
            sheep_at(&mut server, 1).wool_color = WoolColor::Blue;
            sheep_at(&mut server, 2).wool_color = WoolColor::Green;
            server.set_time(2, 6000);
            server.prepare_sheep();
            seen.insert(lamb_color(&server) as u8);
        }
        assert_eq!(
            seen,
            BTreeSet::from([WoolColor::Blue as u8, WoolColor::Green as u8])
        );
    }

    #[test]
    fn distant_partners_walk_together_and_breed_over_time() {
        let mut server = pair([2.5, -60.0, 5.5], [9.5, -60.0, 5.5]);
        for _ in 0..600 {
            server.tick();
            if server.mobs.len() == 3 {
                break;
            }
        }
        assert_eq!(server.mobs.len(), 3);
        assert!(server.mobs[&3].is_lamb());
        assert!(server.mobs[&1].sheep.cooldown > 0);
    }

    #[test]
    fn full_crowd_or_blocked_space_prevent_birth_but_keep_love() {
        let mut server = pair(A, B);
        for _ in 0..14 {
            server.spawn_mob(MobKind::Sheep, [10.5, -60.0, 10.5]);
        }
        server.set_time(2, 6000);
        server.prepare_sheep();
        assert_eq!(server.mobs.len(), 16);
        assert_eq!(server.mobs[&1].sheep.love, LOVE_TICKS - 1);
        server.mobs.remove(&3);
        server.set_time(22, 6000);
        server.prepare_sheep();
        assert_eq!(server.mobs.len(), 16 - 1 + 1);

        let mut server = pair(A, B);
        server.world.set_block(5, -60, 5, blocks::STONE);
        server.set_time(2, 6000);
        server.prepare_sheep();
        assert_eq!(server.mobs.len(), 2);
        assert_eq!(server.mobs[&2].sheep.love, LOVE_TICKS - 1);
    }

    #[test]
    fn lambs_born_in_the_same_tick_count_toward_the_crowd_limit() {
        let mut server = flat();
        for _ in 0..22 {
            server.spawn_mob(MobKind::Sheep, [10.5, -60.0, 10.5]);
        }
        // Keep 15 sheep: both pairs (1, 2) and (21, 22) plus 11 others.
        for id in 3..=9 {
            server.mobs.remove(&id);
        }
        assert_eq!(server.mobs.len(), 15);
        server.mobs.get_mut(&1).unwrap().body.position = A;
        server.mobs.get_mut(&2).unwrap().body.position = B;
        for id in [1, 2, 21, 22] {
            let mob = server.mobs.get_mut(&id).unwrap();
            mob.sheep.love = LOVE_TICKS;
            mob.wool_color = WoolColor::White;
        }
        // Ids 2 and 22 share the phase, so both pairs are judged this tick.
        server.set_time(2, 6000);
        server.prepare_sheep();
        assert_eq!(server.mobs.len(), 16);
        assert_eq!(server.mobs.values().filter(|m| m.is_lamb()).count(), 1);
        assert_eq!(server.mobs[&22].sheep.love, LOVE_TICKS - 1);
    }

    #[test]
    fn lamb_grows_after_its_timer_waits_for_space_and_resends_appearance() {
        let mut server = flat();
        viewer(&mut server, 10, A);
        server.spawn_lamb(A, WoolColor::Pink).unwrap();
        server.sync_mobs();
        server.take_outbox();
        sheep_at(&mut server, 1).sheep.growth = 2;
        server.world.set_block(5, -59, 5, blocks::STONE);
        server.prepare_sheep();
        assert_eq!(server.mobs[&1].sheep.growth, 1);
        for _ in 0..3 {
            server.prepare_sheep();
            assert_eq!(server.mobs[&1].sheep.growth, 1);
        }
        assert!(decoded(&mut server).is_empty());
        server.world.set_block(5, -59, 5, blocks::AIR);
        server.prepare_sheep();
        let mob = &server.mobs[&1];
        assert_eq!((mob.sheep.growth, mob.spec().height), (0, 1.3));
        assert!(decoded(&mut server).contains(&(
            10,
            S2C::SheepAppearance {
                id: 1,
                color: WoolColor::Pink,
                sheared: false,
                baby: false,
            }
        )));
    }

    #[test]
    fn lamb_cannot_be_sheared_and_drops_nothing() {
        let mut server = flat();
        server.game_mode = GameMode::Creative;
        viewer(&mut server, 10, A);
        server.spawn_lamb(B, WoolColor::White).unwrap();
        hold(&mut server, "shears", 1);
        server.apply(10, C2S::UseEntity { id: 1 });
        assert_eq!(server.mobs[&1].wool_ticks, 0);
        assert!(server.entities.is_empty());
        let mob = server.mobs.remove(&1).unwrap();
        server.drop_mob_loot(1, mob, false);
        assert!(server.entities.is_empty());
    }

    #[test]
    fn saved_records_round_trip_and_default_sheep_keep_tag_three() {
        for (color, love, cooldown, growth) in [
            (WoolColor::Red, 0, 0, 0),
            (WoolColor::White, 600, 0, 0),
            (WoolColor::Cyan, 0, 6000, 0),
            (WoolColor::Lime, 0, 17, 4321),
            (WoolColor::Pink, 12, 3, LAMB_GROWTH),
        ] {
            let mut server = flat();
            server.spawn_mob(MobKind::Sheep, A);
            let mob = server.mobs.get_mut(&1).unwrap();
            mob.wool_color = color;
            mob.sheep.love = love;
            mob.sheep.cooldown = cooldown;
            mob.sheep.growth = growth;
            mob.sheep.partner = Some(9);
            mob.resize_sheep();
            let mut writer = Writer::new();
            server.write_saved_entities((0, 0), &mut writer);
            let bytes = writer.finish();
            let tag = if love != 0 || cooldown != 0 || growth != 0 {
                8
            } else {
                3
            };
            assert_eq!(&bytes[..2], &[1, tag]);
            let mut reader = Reader::new(&bytes);
            let records = read_saved_entities((0, 0), &mut reader).unwrap();
            assert_eq!(reader.remaining(), 0);
            let [SavedEntity::Animal(restored)] = records.as_slice() else {
                panic!("missing sheep")
            };
            assert_eq!(restored.wool_color, color);
            assert_eq!(
                (
                    restored.sheep.love,
                    restored.sheep.cooldown,
                    restored.sheep.growth
                ),
                (love, cooldown, growth)
            );
            assert_eq!(restored.sheep.partner, None);
            assert_eq!(restored.bounds(), server.mobs[&1].bounds());
        }
    }

    #[test]
    fn invalid_sheep_records_are_rejected() {
        // Tail layout: wool ticks u16, flags u8, love u16, cooldown u16, [growth i32].
        let record = |lamb: bool| {
            let mut server = flat();
            server.spawn_mob(MobKind::Sheep, A);
            let mob = server.mobs.get_mut(&1).unwrap();
            mob.sheep.love = 1;
            if lamb {
                mob.sheep.growth = 1;
                mob.resize_sheep();
            }
            let mut writer = Writer::new();
            server.write_saved_entities((0, 0), &mut writer);
            writer.finish()
        };
        let decodes = |bytes: &[u8]| read_saved_entities((0, 0), &mut Reader::new(bytes)).is_ok();
        let adult = record(false);
        assert!(decodes(&adult));
        let flags = adult.len() - 5;
        let patched = |base: &[u8], at: usize, bytes: &[u8]| {
            let mut bad = base.to_vec();
            bad[at..at + bytes.len()].copy_from_slice(bytes);
            bad
        };
        assert!(!decodes(&patched(&adult, flags, &[2])));
        assert!(!decodes(&patched(&adult, flags + 1, &601u16.to_be_bytes())));
        assert!(!decodes(&patched(
            &adult,
            flags + 3,
            &6001u16.to_be_bytes()
        )));
        assert!(decodes(&patched(&adult, flags + 1, &600u16.to_be_bytes())));
        assert!(decodes(&patched(&adult, flags + 3, &6000u16.to_be_bytes())));
        let lamb = record(true);
        assert!(decodes(&lamb));
        let growth = lamb.len() - 4;
        for bad in [0i32, LAMB_GROWTH as i32 + 1, -1] {
            assert!(!decodes(&patched(&lamb, growth, &bad.to_be_bytes())));
        }
        assert!(decodes(&patched(
            &lamb,
            growth,
            &(LAMB_GROWTH as i32).to_be_bytes()
        )));
        // A sheared lamb is invalid: the wool ticks sit just before the flags byte.
        let wool = lamb.len() - 9 - 2;
        assert!(!decodes(&patched(&lamb, wool, &1u16.to_be_bytes())));
    }

    #[test]
    fn summon_sheep_and_baby_use_the_villager_position_and_lamb_clearance() {
        let mut server = flat();
        viewer(&mut server, 10, A);
        server.set_operator(10, true);
        server.clients.get_mut(&10).unwrap().yaw = 0.0;
        server.world.set_block(5, -59, 7, blocks::STONE);
        server.apply(
            10,
            C2S::Chat {
                text: "/summon sheep".into(),
            },
        );
        assert!(server.mobs.is_empty());
        server.apply(
            10,
            C2S::Chat {
                text: "/summon SHEEP Baby".into(),
            },
        );
        let mob = &server.mobs[&1];
        assert_eq!(mob.pos(), [5.5, -60.0, 7.5]);
        assert_eq!(
            (mob.sheep.growth, mob.wool_color),
            (LAMB_GROWTH, WoolColor::White)
        );
        assert_eq!(mob.spec().height, 0.85);
        assert!(decoded(&mut server).iter().any(|(_, packet)| {
            matches!(packet, S2C::Chat { text, .. } if text == "子供の羊を出現させました")
        }));
        server.world.set_block(5, -59, 7, blocks::AIR);
        server.apply(
            10,
            C2S::Chat {
                text: "/summon sheep".into(),
            },
        );
        assert_eq!(server.mobs[&2].spec().height, 1.3);
    }
}
