use std::sync::LazyLock;

use super::*;

const FOOD_MAX: u8 = 12;
const BREED_FOOD: u8 = 6;
const BREED_COOLDOWN: u16 = 9600;
const BREED_INTERVAL: i64 = 40;
const PARTNER_RADIUS: f64 = 16.0;
const PARTNER_HEIGHT: f64 = 4.0;
pub(super) const BREED_DISTANCE_SQUARED: f64 = 2.0 * 2.0;
const BED_RADIUS: f64 = 24.0;
const BED_HEIGHT: f64 = 8.0;
const CROWD_RADIUS: f64 = 48.0;
const CROWD_LIMIT: usize = 24;
const CHILD_GROWTH: u32 = 18000;
const HAS_PLAZA: u8 = 1;
const IS_CHILD: u8 = 2;

pub(in crate::mob) static CHILD_SPEC: MobSpec = MobSpec {
    width: 0.4,
    height: 0.95,
    head_offset: 0.8,
    health: 20,
    walk_forward: 0.6,
    flee_forward: 0.9,
    chase_forward: None,
    max_fall_speed: None,
    takes_fall_damage: true,
    burns_in_sunlight: false,
    loot: &[],
};

fn food_points(item: u16) -> Option<u8> {
    static FOODS: LazyLock<[(Option<u16>, u8); 5]> = LazyLock::new(|| {
        [
            ("bread", 4),
            ("apple", 2),
            ("carrot", 2),
            ("potato", 2),
            ("beetroot", 1),
        ]
        .map(|(name, points)| (items::by_name(name), points))
    });
    FOODS
        .iter()
        .find_map(|&(id, points)| (id == Some(item)).then_some(points))
}

impl Villager {
    fn has_breeding_state(&self) -> bool {
        self.food != 0 || self.breed_cooldown != 0 || self.growth != 0
    }

    pub(in crate::mob) fn write_residence(&self, w: &mut Writer) {
        let breeding = self.has_breeding_state();
        if breeding {
            let flags = (u8::from(self.plaza.is_some()) * HAS_PLAZA)
                | (u8::from(self.growth != 0) * IS_CHILD);
            w.u8(flags);
        }
        if let Some(plaza) = self.plaza {
            for coord in plaza {
                w.i32(coord);
            }
        }
        if breeding {
            w.u8(self.food);
            w.u16(self.breed_cooldown);
            if self.growth != 0 {
                w.i32(self.growth as i32);
            }
        }
    }

    pub(super) fn hash_breeding(&self, w: &mut Writer) {
        w.u8(u8::from(self.plaza.is_some()));
        if let Some(plaza) = self.plaza {
            for coord in plaza {
                w.i32(coord);
            }
        }
        w.u8(self.food);
        w.u16(self.breed_cooldown);
        w.i32(self.growth as i32);
        w.u8(u8::from(self.partner.is_some()));
        if let Some(partner) = self.partner {
            w.i32(partner as i32);
        }
    }

    fn ready(&self) -> bool {
        self.growth == 0 && self.breed_cooldown == 0 && self.food >= BREED_FOOD
    }

    fn accepts_food(&self, points: u8) -> bool {
        self.growth == 0 && self.food + points <= FOOD_MAX
    }
}

impl Mob {
    pub(in crate::mob) fn is_baby_villager(&self) -> bool {
        self.villager.as_ref().is_some_and(|v| v.growth != 0)
    }

    pub(crate) fn has_breeding_state(&self) -> bool {
        self.villager
            .as_ref()
            .is_some_and(Villager::has_breeding_state)
    }

    pub(crate) fn read_breeding(&mut self, r: &mut Reader) -> Result<(), DecodeError> {
        let flags = r.u8()?;
        if flags & !(HAS_PLAZA | IS_CHILD) != 0 {
            return Err(DecodeError);
        }
        if flags & HAS_PLAZA != 0 {
            self.read_village_plaza(r)?;
        }
        let villager = self.villager.as_mut().unwrap();
        villager.food = r.u8()?;
        villager.breed_cooldown = r.u16()?;
        if villager.food > FOOD_MAX || villager.breed_cooldown > BREED_COOLDOWN {
            return Err(DecodeError);
        }
        if flags & IS_CHILD != 0 {
            villager.growth = r.i32()? as u32;
            if !(1..=CHILD_GROWTH).contains(&villager.growth) || villager.workplace.is_some() {
                return Err(DecodeError);
            }
            self.resize_villager();
        }
        Ok(())
    }

    fn resize_villager(&mut self) {
        let spec = self.spec();
        let mut body = Player::with_size(self.pos(), spec.width, spec.height);
        body.velocity = self.body.velocity;
        body.on_ground = self.body.on_ground;
        body.in_water = self.body.in_water;
        self.body = body;
    }

    fn advance_villager_age(&mut self, world: &World) -> bool {
        let villager = self.villager.as_mut().unwrap();
        villager.breed_cooldown = villager.breed_cooldown.saturating_sub(1);
        match villager.growth {
            0 => false,
            1 => {
                if !has_space(world, self.pos(), spec(MobKind::Villager)) {
                    return false;
                }
                self.villager.as_mut().unwrap().growth = 0;
                self.resize_villager();
                true
            }
            _ => {
                villager.growth -= 1;
                false
            }
        }
    }
}

fn has_space(world: &World, pos: [f64; 3], spec: &MobSpec) -> bool {
    Player::with_size(pos, spec.width, spec.height).is_clear(&mob_collisions(world))
}

fn bed_center([x, y, z]: [i32; 3]) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

fn find_free_bed(
    world: &World,
    [x, y, z]: [f64; 3],
    parent: [f64; 3],
    homes: &[[f64; 3]],
) -> Option<[f64; 3]> {
    let x_range = (x - BED_RADIUS - 0.5).ceil() as i32..=(x + BED_RADIUS - 0.5).floor() as i32;
    let z_range = (z - BED_RADIUS - 0.5).ceil() as i32..=(z + BED_RADIUS - 0.5).floor() as i32;
    let min_y = ((y - BED_HEIGHT).ceil() as i32).max(MIN_Y);
    let max_y = ((y + BED_HEIGHT).floor() as i32).min(MIN_Y + HEIGHT - 1);
    let mut best = None;
    for bx in x_range {
        for bz in z_range.clone() {
            if distance_squared(bed_center([bx, 0, bz]), [x, y, z]) > BED_RADIUS * BED_RADIUS {
                continue;
            }
            let Some(chunk) = world.chunks.get(&(bx >> 4, bz >> 4)) else {
                continue;
            };
            for by in min_y..=max_y {
                if !blocks::bed_facing_part(chunk.get((bx & 15) as usize, by, (bz & 15) as usize))
                    .is_some_and(|(_, head)| head)
                {
                    continue;
                }
                let coords = [bx, by, bz];
                let home = bed_center(coords);
                let dy = parent[1] - home[1];
                let distance = distance_squared(parent, home) + dy * dy;
                if best.is_none_or(|old| (distance, coords) < old) && !homes.contains(&home) {
                    best = Some((distance, coords));
                }
            }
        }
    }
    best.map(|(_, coords)| bed_center(coords))
}

impl Server {
    pub(in crate::mob) fn feed_villager(&mut self, player: u32, id: u32) -> bool {
        let client = self.clients.get_mut(&player).unwrap();
        let Some(points) = client
            .inventory
            .selected_stack()
            .and_then(|stack| food_points(stack.item))
        else {
            return false;
        };
        let mob = self.mobs.get_mut(&id).unwrap();
        let villager = mob.villager.as_mut().unwrap();
        if !villager.accepts_food(points) {
            return false;
        }
        villager.food += points;
        let chunk = mob.chunk();
        if self.game_mode != GameMode::Creative {
            client.inventory.take_selected();
            client.inventory_dirty = true;
        }
        self.dirty_entity_chunk(chunk);
        true
    }

    pub(super) fn spawn_child_villager(
        &mut self,
        pos: [f64; 3],
        home: [f64; 3],
        plaza: Option<[i32; 3]>,
    ) -> Option<u32> {
        let id = self.spawn_mob_at(MobKind::Villager, pos, None)?;
        let mob = self.mobs.get_mut(&id).unwrap();
        let villager = mob.villager.as_mut().unwrap();
        villager.home = home;
        villager.plaza = plaza;
        villager.growth = CHILD_GROWTH;
        mob.resize_villager();
        Some(id)
    }

    fn eat_nearby_food(&mut self, id: u32) {
        let mob = &self.mobs[&id];
        let pos = mob.pos();
        let villager = mob.villager.as_ref().unwrap();
        if villager.food == FOOD_MAX {
            return;
        }
        let Some((item, points)) = self.entities.iter().find_map(|(&id, item)| {
            if item.pickup_delay != 0
                || (item.pos[1] - pos[1]).abs() > 0.5
                || distance_squared(item.pos, pos) > 1.0
                || !self.world.chunks.contains_key(&item.chunk())
            {
                return None;
            }
            food_points(item.item)
                .filter(|&points| villager.accepts_food(points))
                .map(|points| (id, points))
        }) else {
            return;
        };
        let mob_chunk = mob.chunk();
        let drop = self.entities.get_mut(&item).unwrap();
        let item_chunk = drop.chunk();
        drop.count -= 1;
        if drop.count == 0 {
            self.entities.remove(&item);
        }
        self.mobs
            .get_mut(&id)
            .unwrap()
            .villager
            .as_mut()
            .unwrap()
            .food += points;
        self.dirty_entity_chunk(item_chunk);
        self.dirty_entity_chunk(mob_chunk);
    }

    pub(super) fn prepare_breeding(
        &mut self,
        night: bool,
        trading: &BTreeSet<u32>,
        updates: &mut BTreeSet<u32>,
    ) -> BTreeMap<u32, [f64; 3]> {
        let mut residents = Vec::new();
        let mut ready = BTreeSet::new();
        for (&id, mob) in &mut self.mobs {
            let loaded = self.world.chunks.contains_key(&mob.chunk());
            let Some(villager) = &mut mob.villager else {
                continue;
            };
            if loaded {
                residents.push(id);
                if mob.advance_villager_age(&self.world) {
                    updates.insert(id);
                }
            } else {
                villager.partner = None;
            }
        }
        for &id in &residents {
            if !self.mobs[&id].is_baby_villager() {
                self.eat_nearby_food(id);
            }
            let mob = self.mobs.get_mut(&id).unwrap();
            let villager = mob.villager.as_mut().unwrap();
            if !night
                && villager.ready()
                && !trading.contains(&id)
                && !matches!(mob.ai, Wander::Fleeing { .. })
            {
                ready.insert(id);
            } else {
                villager.partner = None;
            }
        }

        let phase = self.game_time.rem_euclid(BREED_INTERVAL);
        let due: Vec<_> = ready
            .iter()
            .copied()
            .filter(|&id| i64::from(id) % BREED_INTERVAL == phase)
            .collect();
        for id in due {
            if ready.contains(&id) {
                self.try_breeding(id, &mut ready, &mut residents);
            }
        }

        let mut targets = BTreeMap::new();
        for &id in &ready {
            let partner = self.mobs[&id].villager.as_ref().unwrap().partner;
            if let Some(partner) = partner.filter(|partner| ready.contains(partner)) {
                targets.insert(id, self.mobs[&partner].pos());
            } else if partner.is_some() {
                self.mobs
                    .get_mut(&id)
                    .unwrap()
                    .villager
                    .as_mut()
                    .unwrap()
                    .partner = None;
            }
        }
        targets
    }

    fn try_breeding(&mut self, id: u32, ready: &mut BTreeSet<u32>, residents: &mut Vec<u32>) {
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

        self.mobs
            .get_mut(&id)
            .unwrap()
            .villager
            .as_mut()
            .unwrap()
            .partner = None;
        let Some((distance, other)) = nearest else {
            return;
        };
        let (a, b) = (id.min(other), id.max(other));
        let origin = self.mobs[&a].pos();
        let other_pos = self.mobs[&other].pos();
        let midpoint = std::array::from_fn(|axis| (pos[axis] + other_pos[axis]) * 0.5);
        let homes: Vec<_> = residents
            .iter()
            .map(|id| self.mobs[id].villager.as_ref().unwrap().home)
            .collect();
        let Some(home) = find_free_bed(&self.world, midpoint, origin, &homes) else {
            return;
        };
        self.mobs
            .get_mut(&id)
            .unwrap()
            .villager
            .as_mut()
            .unwrap()
            .partner = Some(other);

        if distance > BREED_DISTANCE_SQUARED
            || residents
                .iter()
                .filter(|id| {
                    distance_squared(self.mobs[id].pos(), midpoint) <= CROWD_RADIUS * CROWD_RADIUS
                })
                .take(CROWD_LIMIT)
                .count()
                == CROWD_LIMIT
            || !has_space(&self.world, origin, &CHILD_SPEC)
        {
            return;
        }
        let plaza = self.mobs[&a]
            .village_plaza()
            .or_else(|| self.mobs[&b].village_plaza());
        let Some(child) = self.spawn_child_villager(origin, home, plaza) else {
            return;
        };
        residents.push(child);
        for parent in [a, b] {
            ready.remove(&parent);
            let mob = self.mobs.get_mut(&parent).unwrap();
            let villager = mob.villager.as_mut().unwrap();
            villager.food -= BREED_FOOD;
            villager.breed_cooldown = BREED_COOLDOWN;
            villager.partner = None;
            let chunk = mob.chunk();
            self.dirty_entity_chunk(chunk);
            let packet = S2C::VillagerHearts { id: parent }.encode();
            for (&viewer, client) in &self.clients {
                if client.visible_mobs.contains_key(&parent) {
                    self.outbox.push((viewer, packet.clone()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity_storage::{read_saved_entities, SavedEntity};
    use crate::inventory::Screen;
    use worldgen::Generator;

    const A: [f64; 3] = [5.5, -60.0, 5.5];
    const B: [f64; 3] = [7.0, -60.0, 5.5];
    const BED: [f64; 3] = [5.5, -60.0, 8.5];

    fn flat() -> Server {
        let mut server = Server::new(2026, Generator::Flat);
        server.generate_now(0, 0);
        server
    }

    fn villager(server: &Server, id: u32) -> &Villager {
        server.mobs[&id].villager.as_ref().unwrap()
    }

    fn villager_mut(server: &mut Server, id: u32) -> &mut Villager {
        server.mobs.get_mut(&id).unwrap().villager.as_mut().unwrap()
    }

    fn bed(server: &mut Server) {
        server
            .world
            .set_block(5, -60, 7, blocks::bed_state(1, false));
        server
            .world
            .set_block(5, -60, 8, blocks::bed_state(1, true));
    }

    fn parents() -> Server {
        let mut server = flat();
        server.spawn_mob(MobKind::Villager, A);
        server.spawn_mob(MobKind::Villager, B);
        for id in [1, 2] {
            villager_mut(&mut server, id).food = BREED_FOOD;
        }
        server
    }

    fn prepare(server: &mut Server, time: i64, day: i64) {
        server.set_time(time, day);
        server.prepare_villagers((13000..23000).contains(&day));
    }

    fn viewer(server: &mut Server, id: u32, pos: [f64; 3]) {
        server.connect(id);
        let client = server.clients.get_mut(&id).unwrap();
        client.joined = true;
        client.pos = pos;
        client.sent.insert((0, 0));
    }

    #[test]
    fn birth_consumes_food_reserves_bed_and_syncs_child_and_hearts() {
        let mut server = parents();
        bed(&mut server);
        villager_mut(&mut server, 2).plaza = Some([9, -60, 9]);
        viewer(&mut server, 10, A);
        server.sync_mobs();
        server.connect(11);
        server
            .clients
            .get_mut(&11)
            .unwrap()
            .visible_mobs
            .insert(2, (B, 0.0));
        server.take_outbox();

        // The higher ID can initiate the birth, but the lower ID sets its origin.
        prepare(&mut server, 2, 6000);
        assert_eq!(server.mobs.len(), 3);
        for id in [1, 2] {
            let parent = villager(&server, id);
            assert_eq!(
                (parent.food, parent.breed_cooldown, parent.partner),
                (0, BREED_COOLDOWN, None)
            );
        }
        let child = villager(&server, 3);
        assert_eq!(server.mobs[&3].pos(), A);
        assert_eq!(
            (child.home, child.growth, child.birth, child.plaza),
            (BED, CHILD_GROWTH, (2, 3), Some([9, -60, 9]))
        );
        assert_eq!(child.biome, clothing_biome(server.biome_at_position(A)));
        let hearts: Vec<_> = server
            .take_outbox()
            .into_iter()
            .map(|(viewer, bytes)| (viewer, S2C::decode(&bytes).unwrap()))
            .collect();
        assert_eq!(
            hearts,
            [
                (10, S2C::VillagerHearts { id: 1 }),
                (10, S2C::VillagerHearts { id: 2 }),
                (11, S2C::VillagerHearts { id: 2 })
            ]
        );
        server.sync_mobs();
        let packets: Vec<_> = server
            .take_outbox()
            .into_iter()
            .map(|(_, bytes)| S2C::decode(&bytes).unwrap())
            .collect();
        assert!(matches!(
            packets.as_slice(),
            [
                S2C::MobSpawn {
                    id: 3,
                    kind: MobKind::Villager,
                    ..
                },
                S2C::VillagerAppearance {
                    id: 3,
                    baby: true,
                    ..
                }
            ]
        ));
    }

    #[test]
    fn breeding_requires_bed_food_day_and_no_cooldown() {
        for reason in [
            "no bed",
            "occupied",
            "hungry",
            "night",
            "cooldown",
            "fleeing",
            "unloaded",
            "crowded",
            "blocked birth",
            "trading",
        ] {
            let mut server = parents();
            if reason != "no bed" {
                bed(&mut server);
            }
            let mut day = 6000;
            match reason {
                "occupied" => {
                    let id = server
                        .spawn_child_villager([11.5, -60.0, 9.5], BED, None)
                        .unwrap();
                    assert_eq!(id, 3);
                }
                "hungry" => villager_mut(&mut server, 2).food = 5,
                "night" => day = 13000,
                "cooldown" => villager_mut(&mut server, 2).breed_cooldown = 2,
                "fleeing" => {
                    server.mobs.get_mut(&2).unwrap().ai = Wander::Fleeing {
                        target: [8.0, 8.0],
                        ticks_left: 10,
                        blocked: 0,
                    }
                }
                "unloaded" => server.mobs.get_mut(&2).unwrap().body.position[0] = 16.0,
                "blocked birth" => {
                    server.world.set_block(5, -60, 5, blocks::STONE);
                }
                "trading" => {
                    server.world.set_block(7, -60, 6, blocks::COMPOSTER);
                    prepare(&mut server, 102, day);
                    viewer(&mut server, 10, B);
                    server.use_entity(10, 2);
                    assert!(matches!(
                        server.clients[&10].inventory.screen,
                        Screen::Trading { mob: 2, .. }
                    ));
                }
                "crowded" => {
                    for _ in 2..CROWD_LIMIT {
                        server.spawn_child_villager([11.5, -60.0, 9.5], [11.5, -60.0, 9.5], None);
                    }
                }
                _ => {}
            }
            let before = server.mobs.len();
            prepare(&mut server, 1, day);
            assert_eq!(server.mobs.len(), before, "{reason}");
            assert_eq!(villager(&server, 1).food, BREED_FOOD, "{reason}");
        }
    }

    #[test]
    fn partners_keep_approaching_until_their_three_dimensional_distance_is_close_enough() {
        let mut server = parents();
        bed(&mut server);
        server.mobs.get_mut(&2).unwrap().body.position[1] += 1.5;
        prepare(&mut server, 1, 6000);
        assert_eq!(server.mobs.len(), 2);
        assert!(matches!(
            server.mobs[&1].ai,
            Wander::Walking {
                target: [7.0, 5.5],
                ..
            }
        ));

        server.mobs.get_mut(&2).unwrap().body.position[1] -= 0.5;
        prepare(&mut server, 2, 6000);
        assert_eq!(server.mobs.len(), 3);
    }

    #[test]
    fn closest_partner_controls_daytime_goal_and_night_clears_it() {
        let mut server = parents();
        bed(&mut server);
        server.mobs.get_mut(&2).unwrap().body.position = [9.5, -60.0, 5.5];
        server.spawn_mob(MobKind::Villager, [5.5, -60.0, 9.5]);
        villager_mut(&mut server, 3).food = BREED_FOOD;
        prepare(&mut server, 1, 6000);
        assert_eq!(villager(&server, 1).partner, Some(2));
        assert!(matches!(
            server.mobs[&1].ai,
            Wander::Walking {
                target: [9.5, 5.5],
                ..
            }
        ));
        prepare(&mut server, 2, 13000);
        assert_eq!(villager(&server, 1).partner, None);
    }

    #[test]
    fn hand_feeding_works_with_jobs_and_respects_inventory_and_capacity() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            let mut server = flat();
            server.game_mode = mode;
            server.spawn_mob(MobKind::Villager, A);
            server.world.set_block(6, -60, 5, blocks::COMPOSTER);
            prepare(&mut server, 1, 6000);
            assert_eq!(
                villager(&server, 1).profession(),
                VillagerProfession::Farmer
            );
            viewer(&mut server, 10, [4.5, -60.0, 5.5]);
            let client = server.clients.get_mut(&10).unwrap();
            client
                .inventory
                .set(
                    0,
                    Some(crate::Stack {
                        item: items::by_name("bread").unwrap(),
                        count: 2,
                        damage: 0,
                    }),
                )
                .unwrap();
            client.inventory_dirty = false;

            server.use_entity(10, 1);
            let client = &server.clients[&10];
            let remaining = if mode == GameMode::Survival { 1 } else { 2 };
            assert_eq!(villager(&server, 1).food, 4);
            assert_eq!(client.inventory.selected_stack().unwrap().count, remaining);
            assert_eq!(client.inventory.screen, Screen::None);
            assert_eq!(client.inventory_dirty, mode == GameMode::Survival);

            let child = server.spawn_child_villager(B, B, None).unwrap();
            server.use_entity(10, child);
            assert_eq!(villager(&server, child).food, 0);
            assert_eq!(server.clients[&10].inventory.screen, Screen::None);

            villager_mut(&mut server, 1).food = 9;
            server.use_entity(10, 1);
            assert_eq!(villager(&server, 1).food, 9);
            assert_eq!(
                server.clients[&10]
                    .inventory
                    .selected_stack()
                    .unwrap()
                    .count,
                remaining
            );
            assert!(matches!(
                server.clients[&10].inventory.screen,
                Screen::Trading { mob: 1, .. }
            ));
        }
    }

    #[test]
    fn pickup_is_ordered_and_limited_to_one_item_per_adult() {
        let mut server = parents();
        server.mobs.get_mut(&2).unwrap().body.position = A;
        let child = server.spawn_child_villager(A, A, None).unwrap();
        let bread = items::by_name("bread").unwrap();
        let apple = items::by_name("apple").unwrap();
        for (item, count, pos, delay) in [
            (bread, 1, A, 1),
            (bread, 1, [5.5, -59.49, 5.5], 0),
            (bread, 1, [6.51, -60.0, 5.5], 0),
            (apple, 1, A, 0),
            (bread, 2, A, 0),
        ] {
            server.spawn_item(item, count, pos, [0.0; 3], delay);
        }
        server.entity_dirty.clear();
        prepare(&mut server, 1, 13000);
        assert_eq!(
            (
                villager(&server, 1).food,
                villager(&server, 2).food,
                villager(&server, child).food
            ),
            (8, 10, 0)
        );
        assert_eq!(
            server.entities.keys().copied().collect::<Vec<_>>(),
            [4, 5, 6, 8]
        );
        assert_eq!(server.entities[&8].count, 1);
        assert!(server.entity_dirty.contains(&(0, 0)));

        prepare(&mut server, 2, 13000);
        assert_eq!(villager(&server, 1).food, FOOD_MAX);
        assert_eq!(villager(&server, 2).food, 10);
        assert!(!server.entities.contains_key(&8));
    }

    #[test]
    fn child_waits_for_space_then_grows_and_can_take_a_job() {
        let mut server = flat();
        let id = server.spawn_child_villager(A, A, None).unwrap();
        viewer(&mut server, 10, B);
        server.sync_mobs();
        server.take_outbox();
        server.world.set_block(6, -60, 5, blocks::COMPOSTER);
        villager_mut(&mut server, id).growth = 2;
        prepare(&mut server, 1, 6000);
        assert_eq!(villager(&server, id).growth, 1);
        assert!(villager(&server, id).workplace.is_none());
        assert_eq!(server.mobs[&id].spec().height, CHILD_SPEC.height);

        server.world.set_block(5, -59, 5, blocks::STONE);
        prepare(&mut server, 101, 6000);
        assert_eq!(villager(&server, id).growth, 1);
        assert!(villager(&server, id).workplace.is_none());
        assert!(server.take_outbox().is_empty());

        server.world.set_block(5, -59, 5, blocks::AIR);
        server.entity_dirty.clear();
        prepare(&mut server, 102, 6000);
        assert_eq!(villager(&server, id).growth, 0);
        assert_eq!(server.mobs[&id].spec().height, 1.95);
        assert!(server.entity_dirty.contains(&(0, 0)));
        assert!(server.take_outbox().iter().any(|(_, bytes)| {
            matches!(
                S2C::decode(bytes),
                Ok(S2C::VillagerAppearance {
                    id: 1,
                    baby: false,
                    ..
                })
            )
        }));
        prepare(&mut server, 201, 6000);
        assert_eq!(
            villager(&server, id).profession(),
            VillagerProfession::Farmer
        );
    }

    #[test]
    fn unloaded_villagers_keep_their_timers() {
        let mut server = flat();
        let pos = [16.5, -60.0, 5.5];
        let id = server.spawn_child_villager(pos, pos, None).unwrap();
        villager_mut(&mut server, id).breed_cooldown = 2;
        prepare(&mut server, 1, 6000);
        assert_eq!(
            (
                villager(&server, id).growth,
                villager(&server, id).breed_cooldown
            ),
            (CHILD_GROWTH, 2)
        );
        server.generate_now(1, 0);
        prepare(&mut server, 2, 6000);
        assert_eq!(
            (
                villager(&server, id).growth,
                villager(&server, id).breed_cooldown
            ),
            (CHILD_GROWTH - 1, 1)
        );
    }

    #[test]
    fn breeding_records_round_trip_and_default_villagers_keep_old_tags() {
        for plaza in [None, Some([4, -60, 6])] {
            for (food, cooldown, growth) in [(0, 0, 0), (12, 9600, 0), (0, 0, 4321), (5, 23, 6789)]
            {
                let mut server = flat();
                server.spawn_mob(MobKind::Villager, A);
                let mob = server.mobs.get_mut(&1).unwrap();
                let resident = mob.villager.as_mut().unwrap();
                resident.plaza = plaza;
                resident.food = food;
                resident.breed_cooldown = cooldown;
                resident.growth = growth;
                resident.partner = Some(25);
                mob.resize_villager();
                mob.body.velocity = [0.1, 0.0, -0.1];
                mob.body.on_ground = true;
                let mut writer = Writer::new();
                server.write_saved_entities((0, 0), &mut writer);
                let bytes = writer.finish();
                let tag = if food != 0 || cooldown != 0 || growth != 0 {
                    7
                } else if plaza.is_some() {
                    6
                } else {
                    5
                };
                assert_eq!(&bytes[..2], &[1, tag]);
                let mut reader = Reader::new(&bytes);
                let records = read_saved_entities((0, 0), &mut reader).unwrap();
                assert_eq!(reader.remaining(), 0);
                let [SavedEntity::Animal(restored)] = records.as_slice() else {
                    panic!("missing village resident")
                };
                let resident = restored.villager.as_ref().unwrap();
                assert_eq!(
                    (
                        resident.food,
                        resident.breed_cooldown,
                        resident.growth,
                        resident.plaza,
                        resident.partner
                    ),
                    (food, cooldown, growth, plaza, None)
                );
                assert_eq!(restored.bounds(), server.mobs[&1].bounds());
                assert_eq!(restored.velocity(), [0.1, 0.0, -0.1]);
                assert!(restored.body.on_ground);
            }
        }
    }

    #[test]
    fn invalid_breeding_records_are_rejected() {
        let mut server = flat();
        server.spawn_mob(MobKind::Villager, A);
        server.spawn_mob(MobKind::Villager, B);
        server.world.set_block(6, -60, 5, blocks::COMPOSTER);
        prepare(&mut server, 1, 6000);
        assert!(villager(&server, 1).workplace.is_some());
        for (id, flags, food, cooldown, growth) in [
            (2, 4, 0, 0, 0),
            (2, 0, 13, 0, 0),
            (2, 0, 0, 9601, 0),
            (2, IS_CHILD, 0, 0, 0),
            (2, IS_CHILD, 0, 0, 18001),
            (2, HAS_PLAZA, 0, 0, 0),
            (1, IS_CHILD, 0, 0, 1),
        ] {
            let mut writer = Writer::new();
            writer.varint(1);
            writer.u8(7);
            server.mobs[&id].write_saved(&mut writer);
            writer.u8(flags);
            if flags & HAS_PLAZA != 0 {
                for value in [0, MIN_Y - 1, 0] {
                    writer.i32(value);
                }
            }
            writer.u8(food);
            writer.u16(cooldown);
            if flags & IS_CHILD != 0 {
                writer.i32(growth);
            }
            let bytes = writer.finish();
            assert!(matches!(
                read_saved_entities((0, 0), &mut Reader::new(&bytes)),
                Err(DecodeError)
            ));
        }
    }

    #[test]
    fn summon_baby_accepts_mixed_case_and_uses_child_clearance() {
        let mut server = flat();
        viewer(&mut server, 10, A);
        server.set_operator(10, true);
        server.clients.get_mut(&10).unwrap().yaw = 0.0;
        server.world.set_block(5, -59, 7, blocks::STONE);
        server.apply(
            10,
            protocol::C2S::Chat {
                text: "/summon villager".into(),
            },
        );
        assert!(server.mobs.is_empty());
        server.apply(
            10,
            protocol::C2S::Chat {
                text: "/summon ViLLager BaBy".into(),
            },
        );
        let mob = &server.mobs[&1];
        assert_eq!(mob.pos(), [5.5, -60.0, 7.5]);
        assert_eq!(villager(&server, 1).growth, CHILD_GROWTH);
        assert_eq!(mob.spec().height, 0.95);
        assert!(server.take_outbox().iter().any(|(_, bytes)| {
            matches!(S2C::decode(bytes), Ok(S2C::Chat { text, .. }) if text == "子供の村人を出現させました")
        }));
    }
}
