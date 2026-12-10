use std::collections::BTreeSet;

use protocol::{VillagerBiome, VillagerProfession, S2C};
use world::io::{DecodeError, Reader, Writer};
use world::village_professions::{self, PROFESSIONS};

use super::*;

mod breeding;
mod trading;
pub(super) use breeding::CHILD_SPEC;
use trading::Trading;

const JOB_INTERVAL: i64 = 100;
const JOB_RADIUS: f64 = 32.0;
const JOB_HEIGHT: f64 = 8.0;
const WALK_PHASE: i64 = 400;
const PLAZA_DIRECTION_SALT: u64 = 60;
const DETOUR_DIRECTION_SALT: u64 = 61;
const WORK_STOP_RADIUS: f64 = 1.25;
const DETOUR_TICKS: u8 = 12;
const DOOR_HOLD_TICKS: i64 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Workplace {
    pos: [i32; 3],
    profession: VillagerProfession,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Villager {
    pub(super) biome: VillagerBiome,
    pub(super) birth: (i64, u32),
    pub(super) home: [f64; 3],
    pub(super) plaza: Option<[i32; 3]>,
    food: u8,
    breed_cooldown: u16,
    growth: u32,
    partner: Option<u32>,
    workplace: Option<Workplace>,
    trading: Trading,
    last_goal: Option<[f64; 2]>,
    detouring: bool,
}

impl Villager {
    pub(super) fn new(home: [f64; 3]) -> Self {
        Self {
            biome: VillagerBiome::Plains,
            birth: (0, 0),
            home,
            plaza: None,
            food: 0,
            breed_cooldown: 0,
            growth: 0,
            partner: None,
            workplace: None,
            trading: Trading::default(),
            last_goal: None,
            detouring: false,
        }
    }

    fn profession(&self) -> VillagerProfession {
        self.workplace
            .map_or(VillagerProfession::Unemployed, |job| job.profession)
    }

    pub(super) fn appearance(&self, id: u32) -> S2C {
        S2C::VillagerAppearance {
            id,
            profession: self.profession(),
            biome: self.biome,
            baby: self.growth != 0,
        }
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.u8(self.profession() as u8);
        w.u8(self.biome as u8);
        w.i64(self.birth.0);
        w.i32(self.birth.1 as i32);
        for coord in self.home {
            w.f64(coord);
        }
        if let Some(job) = self.workplace {
            for coord in job.pos {
                w.i32(coord);
            }
        }
        self.trading.write(w);
    }

    pub(super) fn read(r: &mut Reader, has_trades: bool) -> Result<Self, DecodeError> {
        let profession = VillagerProfession::from_wire_id(r.u8()?)?;
        let biome = VillagerBiome::from_wire_id(r.u8()?)?;
        let birth = (r.i64()?, r.i32()? as u32);
        let home = [r.f64()?, r.f64()?, r.f64()?];
        if !home.iter().all(|coord| coord.is_finite())
            || home[0].abs().max(home[2].abs()) > 30_000_000.0
            || !(VOID_Y..=f64::from(MIN_Y + HEIGHT + 64)).contains(&home[1])
        {
            return Err(DecodeError);
        }
        let workplace = if profession == VillagerProfession::Unemployed {
            None
        } else {
            let pos = [r.i32()?, r.i32()?, r.i32()?];
            if !(MIN_Y..MIN_Y + HEIGHT).contains(&pos[1])
                || pos[0].unsigned_abs().max(pos[2].unsigned_abs()) > 30_000_000
            {
                return Err(DecodeError);
            }
            Some(Workplace { pos, profession })
        };
        Ok(Self {
            biome,
            birth,
            workplace,
            trading: if has_trades {
                Trading::read(r, profession)?
            } else {
                Trading::for_profession(profession)
            },
            ..Self::new(home)
        })
    }

    pub(super) fn hash_into(&self, h: &mut Fnv64) {
        let mut w = Writer::new();
        self.write(&mut w);
        self.hash_breeding(&mut w);
        h.bytes(&w.finish());
        h.u8(u8::from(self.last_goal.is_some()));
        if let Some(goal) = self.last_goal {
            for coord in goal {
                h.bytes(&coord.to_bits().to_be_bytes());
            }
        }
        h.u8(u8::from(self.detouring));
    }

    fn goal(&self, seed: i64, id: u32, time: i64, night: bool) -> ([f64; 2], f64) {
        let home = [self.home[0], self.home[2]];
        let phase = (time.div_euclid(WALK_PHASE) + i64::from(id & 1)).rem_euclid(2);
        if night {
            return (home, STOP_DISTANCE_SQUARED);
        }
        if let Some([x, _, z]) = self.plaza {
            if phase == 1 || self.workplace.is_none() {
                // Stop at the edge of the fountain in the center.
                return ([f64::from(x) + 0.5, f64::from(z) + 0.5], 9.0);
            }
        } else if phase == 1 {
            return (home, STOP_DISTANCE_SQUARED);
        }
        let Some(job) = self.workplace else {
            let [dx, dz] = direction(sample(
                seed,
                id,
                time.div_euclid(WALK_PHASE),
                PLAZA_DIRECTION_SALT,
            ));
            return (
                [home[0] + dx * 3.0, home[1] + dz * 3.0],
                STOP_DISTANCE_SQUARED,
            );
        };
        let [x, _, z] = job.pos.map(|coord| f64::from(coord) + 0.5);
        ([x, z], WORK_STOP_RADIUS * WORK_STOP_RADIUS)
    }
}

fn profession_for_block(state: u16) -> Option<VillagerProfession> {
    use VillagerProfession::*;
    Some(match blocks::block(state)?.first {
        blocks::BLAST_FURNACE => Armorer,
        blocks::GRINDSTONE => Weaponsmith,
        blocks::SMITHING_TABLE => Toolsmith,
        blocks::SMOKER => Butcher,
        blocks::CARTOGRAPHY_TABLE => Cartographer,
        blocks::FLETCHING_TABLE => Fletcher,
        blocks::LECTERN => Librarian,
        blocks::STONECUTTER => Stonemason,
        blocks::CAULDRON => Leatherworker,
        blocks::BARREL => Fisherman,
        blocks::LOOM => Shepherd,
        blocks::COMPOSTER => Farmer,
        blocks::BREWING_STAND => Cleric,
        _ => return None,
    })
}

pub(super) fn clothing_biome(name: &str) -> VillagerBiome {
    match name {
        "dry_sands" | "dune_waste" => VillagerBiome::Desert,
        "rain_grove" | "verdant_tangle" => VillagerBiome::Jungle,
        "sun_steppe" | "amber_savanna" | "amber_plateau" => VillagerBiome::Savanna,
        "quiet_snow" | "white_crest" | "tundra_flat" | "snowy_spruce" | "frost_tops"
        | "snow_peaks" => VillagerBiome::Snow,
        "reed_mire" | "mire_flats" => VillagerBiome::Swamp,
        "spruce_reach" => VillagerBiome::Taiga,
        _ => VillagerBiome::Plains,
    }
}

fn profession_weight(weights: &[u8; PROFESSIONS], profession: VillagerProfession) -> f64 {
    // The profession IDs follow trade order, starting at 1 for Armorer.
    match profession {
        VillagerProfession::Unemployed => 1.0,
        _ => f64::from(weights[profession as usize - 1]),
    }
}

fn find_workplace(
    world: &World,
    [x, y, z]: [f64; 3],
    claimed: &BTreeMap<[i32; 3], WorkplaceClaim>,
    weights: &[u8; PROFESSIONS],
) -> Option<Workplace> {
    let x_range = (x - JOB_RADIUS - 0.5).ceil() as i32..=(x + JOB_RADIUS - 0.5).floor() as i32;
    let z_range = (z - JOB_RADIUS - 0.5).ceil() as i32..=(z + JOB_RADIUS - 0.5).floor() as i32;
    let min_y = ((y - JOB_HEIGHT).ceil() as i32).max(MIN_Y);
    let max_y = ((y + JOB_HEIGHT).floor() as i32).min(MIN_Y + HEIGHT - 1);
    let mut best: Option<(f64, f64, Workplace)> = None;
    for bx in x_range {
        let dx = f64::from(bx) + 0.5 - x;
        for bz in z_range.clone() {
            let dz = f64::from(bz) + 0.5 - z;
            let horizontal = dx * dx + dz * dz;
            if horizontal > JOB_RADIUS * JOB_RADIUS {
                continue;
            }
            let Some(chunk) = world.chunks.get(&(bx >> 4, bz >> 4)) else {
                continue;
            };
            for by in min_y..=max_y {
                let dy = f64::from(by) - y;
                let distance = horizontal + dy * dy;
                let pos = [bx, by, bz];
                let state = chunk.get((bx & 15) as usize, by, (bz & 15) as usize);
                if let Some(profession) =
                    profession_for_block(state).filter(|_| !claimed.contains_key(&pos))
                {
                    let weight = profession_weight(weights, profession);
                    if best.is_none_or(|(old_distance, old_weight, job)| {
                        let score = distance * old_weight;
                        let old_score = old_distance * weight;
                        score < old_score || (score == old_score && pos < job.pos)
                    }) {
                        best = Some((distance, weight, Workplace { pos, profession }));
                    }
                }
            }
        }
    }
    best.map(|(_, _, workplace)| workplace)
}

impl Mob {
    fn steer_villager(
        &mut self,
        seed: i64,
        id: u32,
        time: i64,
        night: bool,
        partner_pos: Option<[f64; 3]>,
    ) {
        let pos @ [x, y, z] = self.pos();
        let villager = self.villager.as_mut().unwrap();
        if matches!(self.ai, Wander::Fleeing { .. }) {
            villager.last_goal = None;
            return;
        }
        let (goal, stop) = match partner_pos {
            Some([px, py, pz]) => (
                [px, pz],
                breeding::BREED_DISTANCE_SQUARED - (y - py).powi(2),
            ),
            None => villager.goal(seed, id, time, night),
        };
        let distance = distance_squared(pos, [goal[0], 0.0, goal[1]]);
        let same_goal = villager.last_goal == Some(goal);
        if distance <= stop || distance == 0.0 {
            villager.last_goal = None;
            self.stop();
            return;
        }
        villager.last_goal = Some(goal);
        if same_goal {
            if let Wander::Walking { ticks_left, .. } = &mut self.ai {
                if !villager.detouring {
                    *ticks_left = WALK_TICKS;
                }
                return;
            }
        }

        // When the straight route stalls, try a short, seeded turn before trying it again.
        villager.detouring = same_goal && !villager.detouring;
        let (target, ticks_left) = if villager.detouring {
            let roll = sample(seed, id, time, DETOUR_DIRECTION_SALT);
            let angle = ((25 + roll % 31) as f32).to_radians();
            let s = f64::from(sin(angle));
            let c = f64::from(cos(angle));
            let s = if roll & 1 == 0 { s } else { -s };
            let dx = (goal[0] - x) / distance.sqrt();
            let dz = (goal[1] - z) / distance.sqrt();
            (
                [x + 2.0 * (c * dx - s * dz), z + 2.0 * (s * dx + c * dz)],
                DETOUR_TICKS,
            )
        } else {
            (goal, WALK_TICKS)
        };
        self.ai = Wander::Walking {
            target,
            ticks_left,
            blocked: 0,
        };
    }

    fn door_ahead(&self, world: &World) -> Option<([i32; 3], u16)> {
        let (Wander::Walking { target, .. } | Wander::Fleeing { target, .. }) = self.ai else {
            return None;
        };
        let pos @ [x, y, z] = self.pos();
        let dx = target[0] - x;
        let dz = target[1] - z;
        let distance = (dx * dx + dz * dz).sqrt();
        if distance <= STOP_DISTANCE_SQUARED.sqrt() {
            return None;
        }
        let delta = [dx / distance * 0.6, 0.0, dz / distance * 0.6];
        let end = [x + delta[0], y, z + delta[2]];
        let spec = self.spec();
        let [xs, ys, zs] = body_cells(spec, pos);
        let [ahead_xs, _, ahead_zs] = body_cells(spec, end);
        let collisions = mob_collisions(world);
        for bx in (*xs.start()).min(*ahead_xs.start())..=(*xs.end()).max(*ahead_xs.end()) {
            for bz in (*zs.start()).min(*ahead_zs.start())..=(*zs.end()).max(*ahead_zs.end()) {
                for by in ys.clone() {
                    let Some(state) = world.get_block(bx, by, bz) else {
                        continue;
                    };
                    let Some((_, upper, false)) = blocks::door_facing_half_open(state) else {
                        continue;
                    };
                    let mut hit = false;
                    collisions.collision_boxes(bx, by, bz, &mut |mut bounds| {
                        for axis in [0, 2] {
                            bounds.min[axis] -= spec.width / 2.0;
                            bounds.max[axis] += spec.width / 2.0;
                        }
                        bounds.min[1] -= spec.height;
                        hit |= segment_overlaps_aabb(pos, delta, bounds);
                    });
                    if hit {
                        return if upper {
                            blocks::door_partner([bx, by, bz], state)
                        } else {
                            Some(([bx, by, bz], state))
                        };
                    }
                }
            }
        }
        None
    }
}

pub(crate) struct OpenedDoor {
    state: u16,
    deadline: i64,
    entered: bool,
}

impl Server {
    pub(crate) fn command_summon(&mut self, id: u32, args: &str) {
        let mut words = args.split_ascii_whitespace();
        let (sheep, baby) = match (words.next(), words.next(), words.next()) {
            (Some(kind), None, None) if kind.eq_ignore_ascii_case("villager") => (false, false),
            (Some(kind), None, None) if kind.eq_ignore_ascii_case("sheep") => (true, false),
            (Some(kind), Some(age), None)
                if (kind.eq_ignore_ascii_case("villager")
                    || kind.eq_ignore_ascii_case("sheep"))
                    && age.eq_ignore_ascii_case("baby") =>
            {
                (kind.eq_ignore_ascii_case("sheep"), true)
            }
            _ => {
                self.reply(id, "使い方: /summon <villager|sheep> [baby]");
                return;
            }
        };
        let client = &self.clients[&id];
        let yaw = client.yaw.rem_euclid(360.0).to_radians();
        let [x, y, z] = client.pos;
        let pos = [
            x - 2.0 * f64::from(sin(yaw)),
            y,
            z + 2.0 * f64::from(cos(yaw)),
        ];
        let spec = match (sheep, baby) {
            (false, true) => &CHILD_SPEC,
            (false, false) => spec(MobKind::Villager),
            (true, true) => &sheep::LAMB_SPEC,
            (true, false) => spec(MobKind::Sheep),
        };
        let name = if sheep { "羊" } else { "村人" };
        if client.health.vitals.dead
            || !(f64::from(MIN_Y)..f64::from(MIN_Y + HEIGHT - 1)).contains(&y)
            || pos[0].abs().max(pos[2].abs()) > 30_000_000.0
            || !Player::with_size(pos, spec.width, spec.height)
                .is_clear(&mob_collisions(&self.world))
            || self.remaining_entity_ids() == 0
        {
            self.reply(id, format!("{name}を出現させる空間がありません"));
            return;
        }
        if sheep {
            self.summon_sheep(pos, baby);
        } else if baby {
            self.spawn_child_villager(pos, pos, None);
        } else {
            self.spawn_mob(MobKind::Villager, pos);
        }
        let text = if baby {
            format!("子供の{name}を出現させました")
        } else {
            format!("{name}を出現させました")
        };
        self.reply(id, text);
    }

    pub(super) fn prepare_villagers(&mut self, night: bool) {
        self.workplace_claims.retain(|&[x, y, z], claim| {
            self.world.get_block(x, y, z).and_then(profession_for_block) == Some(claim.profession)
        });
        let mut updates = BTreeSet::new();
        let mut assigned = Vec::new();
        for (&id, mob) in &mut self.mobs {
            let Some(villager) = &mut mob.villager else {
                continue;
            };
            if let Some(job) = villager.workplace {
                let [x, y, z] = job.pos;
                if self.world.get_block(x, y, z).is_some_and(|state| {
                    profession_for_block(state) != Some(job.profession)
                        || self
                            .workplace_claims
                            .get(&job.pos)
                            .is_none_or(|claim| claim.birth != villager.birth)
                }) {
                    villager.workplace = None;
                    villager.trading.reset_stock(VillagerProfession::Unemployed);
                    updates.insert(id);
                }
            }
        }
        let trading = self.active_traders();
        let mut grown = BTreeSet::new();
        let partners = self.prepare_breeding(night, &trading, &mut grown);
        let mut restocked = Vec::new();
        let mut doors = Vec::new();
        for (&id, mob) in &mut self.mobs {
            let pos = mob.pos();
            if !self.world.chunks.contains_key(&mob.chunk()) || pos[1] < VOID_Y {
                continue;
            }
            let Some(villager) = &mut mob.villager else {
                continue;
            };
            let offset = i64::from(id) % JOB_INTERVAL;
            if villager.growth == 0
                && villager.workplace.is_none()
                && !updates.contains(&id)
                && self.game_time.rem_euclid(JOB_INTERVAL) == offset
            {
                let weights = if self.generator.has_villages2() {
                    let biome = Self::biome_id_at_position(
                        self.terrain.as_ref(),
                        self.generator,
                        self.seed,
                        pos,
                    );
                    village_professions::weights(biome)
                } else {
                    &[1; PROFESSIONS]
                };
                villager.workplace =
                    find_workplace(&self.world, pos, &self.workplace_claims, weights);
                if let Some(job) = villager.workplace {
                    villager.trading.reset_stock(job.profession);
                    self.workplace_claims.insert(
                        job.pos,
                        WorkplaceClaim {
                            birth: villager.birth,
                            profession: job.profession,
                        },
                    );
                    assigned.push(workplace_chunk(job.pos));
                    updates.insert(id);
                }
            }
            if villager.restock(&self.world, pos, self.day_time) {
                restocked.push(id);
            }
            if trading.contains(&id) {
                mob.stop();
                continue;
            }
            mob.steer_villager(
                self.seed,
                id,
                self.game_time,
                night,
                partners.get(&id).copied(),
            );
            if let Some(door) = mob.door_ahead(&self.world) {
                doors.push(door);
            }
        }
        for id in restocked {
            self.trade_stock_changed(id);
        }
        for chunk in assigned {
            self.dirty_entity_chunk(chunk);
        }
        updates.extend(grown);
        for id in updates {
            let mob = &self.mobs[&id];
            let packet = mob.villager.as_ref().unwrap().appearance(id).encode();
            self.dirty_entity_chunk(mob.chunk());
            for (&viewer, client) in &self.clients {
                if client.visible_mobs.contains_key(&id) {
                    self.outbox.push((viewer, packet.clone()));
                }
            }
        }
        for (pos, state) in doors {
            if self.toggle_door(pos, state) {
                self.villager_doors.insert(
                    pos,
                    OpenedDoor {
                        state: state ^ 1,
                        deadline: self.game_time.saturating_add(DOOR_HOLD_TICKS),
                        entered: false,
                    },
                );
            }
        }
    }

    pub(super) fn close_villager_doors(&mut self) {
        let mut closing = Vec::new();
        self.villager_doors.retain(|&pos @ [x, y, z], door| {
            if self.world.get_block(x, y, z) != Some(door.state) {
                return false;
            }
            let mut opening = physics::Aabb::block(x, y, z);
            opening.max[1] += 1.0;
            let villager_inside = self
                .mobs
                .values()
                .any(|mob| mob.villager.is_some() && opening.intersects(mob.bounds()));
            door.entered |= villager_inside;
            if villager_inside || (!door.entered && self.game_time < door.deadline) {
                return true;
            }
            if self
                .clients
                .values()
                .any(|client| client.joined && opening.intersects(Player::new(client.pos).bounds()))
            {
                return true;
            }
            closing.push((pos, door.state));
            false
        });
        for (pos, state) in closing {
            self.toggle_door(pos, state);
        }
    }

    pub(crate) fn hash_villager_doors(&self, h: &mut Fnv64) {
        if self.villager_doors.is_empty() {
            return;
        }
        h.bytes(b"villager_doors");
        h.bytes(&(self.villager_doors.len() as u64).to_be_bytes());
        for (pos, door) in &self.villager_doors {
            for axis in pos {
                h.bytes(&axis.to_be_bytes());
            }
            h.bytes(&door.state.to_be_bytes());
            h.bytes(&door.deadline.to_be_bytes());
            h.u8(u8::from(door.entered));
        }
    }
}

fn workplace_chunk([x, _, z]: [i32; 3]) -> crate::ChunkPos {
    (x >> 4, z >> 4)
}

// Store a reservation with the block so its owner need not be loaded to keep it.
// Entity IDs are reassigned on load, so the owner is identified by its birth tick and original ID.
#[derive(Clone, Copy)]
pub(crate) struct WorkplaceClaim {
    birth: (i64, u32),
    profession: VillagerProfession,
}

impl WorkplaceClaim {
    pub(crate) fn read_chunk(
        chunk: &world::Chunk,
        r: &mut Reader,
    ) -> Result<BTreeMap<[i32; 3], Self>, DecodeError> {
        if r.remaining() == 0 {
            return Ok(BTreeMap::new());
        }
        let count = r.varint()? as usize;
        const BYTES: usize = 6 + 8 + 4 + 1;
        if count == 0 || !r.remaining().is_multiple_of(BYTES) || count != r.remaining() / BYTES {
            return Err(DecodeError);
        }
        let mut claims = BTreeMap::new();
        for _ in 0..count {
            let x = r.u8()?;
            let y = r.i32()?;
            let z = r.u8()?;
            let birth = (r.i64()?, r.i32()? as u32);
            let profession = VillagerProfession::from_wire_id(r.u8()?)?;
            if x >= 16
                || z >= 16
                || !(MIN_Y..MIN_Y + HEIGHT).contains(&y)
                || birth.1 == 0
                || profession_for_block(chunk.get(usize::from(x), y, usize::from(z)))
                    != Some(profession)
            {
                return Err(DecodeError);
            }
            let pos = [
                chunk.cx.wrapping_mul(16).wrapping_add(i32::from(x)),
                y,
                chunk.cz.wrapping_mul(16).wrapping_add(i32::from(z)),
            ];
            if claims.insert(pos, Self { birth, profession }).is_some() {
                return Err(DecodeError);
            }
        }
        Ok(claims)
    }

    fn write(&self, w: &mut Writer) {
        w.i64(self.birth.0);
        w.i32(self.birth.1 as i32);
        w.u8(self.profession as u8);
    }
}

impl Mob {
    pub(super) fn workplace_release(&self) -> Option<([i32; 3], (i64, u32))> {
        let villager = self.villager.as_ref()?;
        Some((villager.workplace?.pos, villager.birth))
    }
}

impl Server {
    pub(crate) fn on_workplace_block_changed(&mut self, pos: [i32; 3], state: u16) {
        if self
            .workplace_claims
            .get(&pos)
            .is_some_and(|claim| Some(claim.profession) != profession_for_block(state))
        {
            self.workplace_claims.remove(&pos);
        }
    }

    pub(super) fn release_workplace(&mut self, pos: [i32; 3], birth: (i64, u32)) {
        let chunk = workplace_chunk(pos);
        if self.world.chunks.contains_key(&chunk) {
            if self
                .workplace_claims
                .get(&pos)
                .is_some_and(|claim| claim.birth == birth)
            {
                self.workplace_claims.remove(&pos);
                self.dirty_entity_chunk(chunk);
            }
        } else if self.stored.contains(&chunk) {
            self.workplace_releases.insert(pos, birth);
            self.ensure_chunk(chunk);
        }
    }

    pub(crate) fn restore_workplace_claims(
        &mut self,
        chunk: crate::ChunkPos,
        mut claims: BTreeMap<[i32; 3], WorkplaceClaim>,
    ) {
        self.workplace_releases.retain(|&pos, birth| {
            if workplace_chunk(pos) != chunk {
                return true;
            }
            if claims.get(&pos).is_some_and(|claim| claim.birth == *birth) {
                claims.remove(&pos);
                self.entity_dirty.insert(chunk);
            }
            false
        });
        self.workplace_claims.extend(claims);
    }

    pub(crate) fn forget_villager_chunk(&mut self, chunk: crate::ChunkPos) {
        self.workplace_claims
            .retain(|&pos, _| workplace_chunk(pos) != chunk);
        self.villager_doors
            .retain(|&pos, _| workplace_chunk(pos) != chunk);
    }

    pub(crate) fn write_villager_chunk_blocks(&self, chunk: &world::Chunk, w: &mut Writer) {
        let mut snapshot = None;
        for (&pos @ [x, y, z], door) in &self.villager_doors {
            if workplace_chunk(pos) != (chunk.cx, chunk.cz) {
                continue;
            }
            let (x, z) = ((x & 15) as usize, (z & 15) as usize);
            let upper = door.state + 2;
            if chunk.get(x, y, z) == door.state && chunk.get(x, y + 1, z) == upper {
                // A villager can unload mid-crossing. Save the door in its resting state.
                let snapshot = snapshot.get_or_insert_with(|| chunk.clone());
                snapshot.set(x, y, z, door.state ^ 1);
                snapshot.set(x, y + 1, z, upper ^ 1);
            }
        }
        snapshot.as_ref().unwrap_or(chunk).write(w);
    }

    pub(crate) fn write_workplace_claims(&self, chunk: crate::ChunkPos, w: &mut Writer) {
        if !self.entity_persistence {
            return;
        }
        let claims: Vec<_> = self
            .workplace_claims
            .iter()
            .filter(|&(&pos, claim)| {
                workplace_chunk(pos) == chunk
                    && self
                        .world
                        .get_block(pos[0], pos[1], pos[2])
                        .and_then(profession_for_block)
                        == Some(claim.profession)
            })
            .collect();
        if !claims.is_empty() {
            w.varint(claims.len() as u32);
            for (&[x, y, z], claim) in claims {
                w.u8((x & 15) as u8);
                w.i32(y);
                w.u8((z & 15) as u8);
                claim.write(w);
            }
        }
    }

    pub(crate) fn hash_workplaces(&self, h: &mut Fnv64) {
        if self.workplace_claims.is_empty() && self.workplace_releases.is_empty() {
            return;
        }
        let mut w = Writer::new();
        w.varint(self.workplace_claims.len() as u32);
        for (pos, claim) in &self.workplace_claims {
            for &coord in pos {
                w.i32(coord);
            }
            claim.write(&mut w);
        }
        w.varint(self.workplace_releases.len() as u32);
        for (pos, &(time, id)) in &self.workplace_releases {
            for &coord in pos {
                w.i32(coord);
            }
            w.i64(time);
            w.i32(id as i32);
        }
        h.bytes(&w.finish());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use protocol::{C2S, PROTOCOL_VERSION};
    use worldgen::Generator;

    fn flat() -> Server {
        let mut server = Server::new(2026, Generator::Flat);
        server.generate_now(0, 0);
        server
    }

    fn villager(server: &Server, id: u32) -> &Villager {
        server.mobs[&id].villager.as_ref().unwrap()
    }

    fn tick_at(server: &mut Server, time: i64, day: i64) {
        server.set_time(time, day);
        server.tick_mobs();
    }

    #[test]
    fn generated_residents_spawn_once_restore_their_plaza_and_take_jobs() {
        let seed = 2026;
        let mut server = Server::new(seed, Generator::Terrain2VillagesV2);
        let [x, _, z] = [-848_i32, 61, -807_i32];
        let extent = 40;
        let chunks: Vec<_> = ((z - extent) >> 4..=(z + extent) >> 4)
            .flat_map(|cz| (((x - extent) >> 4)..=((x + extent) >> 4)).map(move |cx| (cx, cz)))
            .collect();
        let ((cx, cz), spawns) = chunks
            .iter()
            .find_map(|&(cx, cz)| {
                let spawns = worldgen::village_villagers(seed, cx, cz);
                (!spawns.is_empty()).then_some(((cx, cz), spawns))
            })
            .expect("nearest village has residents");
        server.generate_now(cx, cz);
        server.generate_now(cx, cz);
        let check_residents = |server: &Server| {
            assert_eq!(server.mobs.len(), spawns.len());
            for (mob, spawn) in server.mobs.values().zip(&spawns) {
                let state = mob.villager.as_ref().unwrap();
                let [x, y, z] = spawn.position.map(f64::from);
                assert_eq!(mob.pos(), [x + 0.5, y, z + 0.5]);
                let [x, y, z] = spawn.bed.map(f64::from);
                assert_eq!(state.home, [x + 0.5, y, z + 0.5]);
                assert_eq!(state.plaza, Some(spawn.plaza));
                assert_eq!(state.profession(), VillagerProfession::Unemployed);
            }
        };
        check_residents(&server);

        let raw = server.world.chunks[&(cx, cz)].to_bytes();
        for generator in [Generator::Terrain2, Generator::Terrain2Villages] {
            let mut older = Server::new(seed, generator);
            older.generate_now(cx, cz);
            assert!(older.mobs.is_empty());
            assert!(older
                .terrain
                .as_ref()
                .unwrap()
                .village_villagers(cx, cz)
                .is_empty());

            let mut worker = Server::new(seed, generator);
            worker.set_external_generation(1);
            assert!(!worker.ensure_chunk((cx, cz)));
            assert_eq!(worker.take_generation_requests(), [(cx, cz)]);
            // A worker payload from the redesigned village does not spawn residents here.
            assert!(worker.deliver_generated(cx, cz, &raw));
            assert!(worker.mobs.is_empty());
        }

        let mut worker = Server::new(seed, Generator::Terrain2VillagesV2);
        worker.set_external_generation(1);
        assert!(!worker.ensure_chunk((cx, cz)));
        assert_eq!(worker.take_generation_requests(), [(cx, cz)]);
        assert!(worker.deliver_generated(cx, cz, &raw));
        assert!(!worker.deliver_generated(cx, cz, &raw));
        check_residents(&worker);

        let (saved_cx, saved_cz, saved) = server.take_dirty().unwrap();
        assert_eq!((saved_cx, saved_cz), (cx, cz));
        let mut restored = Server::new(seed, Generator::Terrain2VillagesV2);
        assert!(restored.load_chunk(cx, cz, &saved));
        restored.generate_now(cx, cz);
        check_residents(&restored);
        let mut without_residents = Server::new(seed, Generator::Terrain2VillagesV2);
        assert!(without_residents.load_chunk(cx, cz, &raw));
        assert!(without_residents.mobs.is_empty());

        for (cx, cz) in chunks {
            server.generate_now(cx, cz);
        }
        for time in 1..=JOB_INTERVAL {
            tick_at(&mut server, time, 6000);
        }
        assert!(server.mobs.values().any(|mob| {
            mob.villager.as_ref().is_some_and(|resident| {
                resident.plaza == Some([-848, 61, -807])
                    && resident.profession() != VillagerProfession::Unemployed
            })
        }));
    }

    #[test]
    fn loading_a_deferred_workplace_release_marks_the_reservation_for_saving() {
        let mut server = flat();
        server.generate_now(1, 0);
        server.spawn_mob(MobKind::Villager, [15.5, -60.0, 4.5]);
        let [x, y, z] = [16, -60, 4];
        server.world.set_block(x, y, z, blocks::LECTERN).unwrap();
        tick_at(&mut server, 1, 6000);
        assert_eq!(villager(&server, 1).workplace.unwrap().pos, [x, y, z]);
        let mut saved = BTreeMap::new();
        while let Some((cx, cz, bytes)) = server.take_dirty() {
            saved.insert((cx, cz), bytes);
        }
        server.world.chunks.remove(&(1, 0)).unwrap();
        server.forget_villager_chunk((1, 0));
        let mob = server.mobs.remove(&1).unwrap();
        server.drop_mob_loot(1, mob, false);
        assert_eq!(server.take_requests(), [(1, 0)]);
        assert!(server.load_chunk(1, 0, &saved[&(1, 0)]));
        for _ in 0..2 {
            let (cx, cz, bytes) = server.take_dirty().unwrap();
            saved.insert((cx, cz), bytes);
        }

        let mut restored = Server::new(2026, Generator::Flat);
        for ((cx, cz), bytes) in saved {
            assert!(restored.load_chunk(cx, cz, &bytes));
        }
        assert!(restored.mobs.is_empty());
        assert!(restored.workplace_claims.is_empty());
        assert_eq!(restored.world.get_block(x, y, z), Some(blocks::LECTERN));
    }

    #[test]
    fn villagers_claim_closest_free_workplaces_and_lose_replaced_jobs() {
        let mut server = flat();
        server.spawn_mob(MobKind::Villager, [4.5, -60.0, 4.5]);
        server.spawn_mob(MobKind::Villager, [4.5, -60.0, 4.5]);
        let near = [5, -60, 4];
        let far = [8, -60, 4];
        server
            .world
            .set_block(near[0], near[1], near[2], blocks::BLAST_FURNACE + 4);
        server
            .world
            .set_block(far[0], far[1], far[2], blocks::LECTERN);
        server.world.set_block(4, -51, 4, blocks::BARREL);
        tick_at(&mut server, 1, 6000);
        tick_at(&mut server, 2, 6001);
        assert_eq!(villager(&server, 1).workplace.unwrap().pos, near);
        assert_eq!(
            villager(&server, 1).profession(),
            VillagerProfession::Armorer
        );
        assert_eq!(villager(&server, 2).workplace.unwrap().pos, far);
        assert_eq!(
            villager(&server, 2).profession(),
            VillagerProfession::Librarian
        );

        let hash = server.state_hash();
        let state = server.mobs.get_mut(&1).unwrap().villager.as_mut().unwrap();
        state.workplace.as_mut().unwrap().pos[0] += 1;
        assert_ne!(hash, server.state_hash());
        server
            .mobs
            .get_mut(&1)
            .unwrap()
            .villager
            .as_mut()
            .unwrap()
            .workplace
            .as_mut()
            .unwrap()
            .pos = near;

        // A rotation/lit state is the same workplace.
        server
            .world
            .set_block(near[0], near[1], near[2], blocks::BLAST_FURNACE + 5);
        tick_at(&mut server, 3, 6002);
        assert_eq!(
            villager(&server, 1).profession(),
            VillagerProfession::Armorer
        );
        server
            .world
            .set_block(near[0], near[1], near[2], blocks::AIR);
        tick_at(&mut server, 4, 6003);
        assert_eq!(
            villager(&server, 1).profession(),
            VillagerProfession::Unemployed
        );
        assert!(!server.workplace_claims.contains_key(&near));
    }

    /// A desert column near the origin, where stonemasons outweigh fishermen nine to one.
    fn desert_column() -> [i32; 2] {
        let probe = Server::new(2026, Generator::Terrain2VillagesV2);
        (0..64)
            .flat_map(|i| (0..64).map(move |j| [i * 64 - 2048, j * 64 - 2048]))
            .find(|&[x, z]| {
                probe.biome_at_position([f64::from(x) + 0.5, 0.0, f64::from(z) + 0.5])
                    == "dune_waste"
            })
            .expect("a desert column near the origin")
    }

    /// A village-world server with a barrel next to `[x, 280, z]` and a stonecutter one block farther.
    fn desert_workplaces(generator: Generator, [x, z]: [i32; 2]) -> Server {
        let mut server = Server::new(2026, generator);
        server.generate_now(x >> 4, z >> 4);
        server.generate_now((x + 2) >> 4, z >> 4);
        server.world.set_block(x + 1, 280, z, blocks::BARREL);
        server.world.set_block(x + 2, 280, z, blocks::STONECUTTER);
        server
    }

    #[test]
    fn village_world_villagers_prefer_a_favored_workplace_over_a_closer_one() {
        let [x, z] = desert_column();
        let pos = [f64::from(x) + 0.5, 280.0, f64::from(z) + 0.5];
        let near = [x + 1, 280, z];
        let far = [x + 2, 280, z];
        for (generator, expected) in [
            (Generator::Terrain2VillagesV2, far),
            (Generator::Terrain2Villages, near),
            (Generator::Terrain2, near),
            (Generator::Flat, near),
        ] {
            let mut server = desert_workplaces(generator, [x, z]);
            let id = server.next_entity_id;
            server.spawn_mob(MobKind::Villager, pos);
            tick_at(&mut server, i64::from(id) % JOB_INTERVAL, 6000);
            assert_eq!(
                villager(&server, id).workplace.unwrap().pos,
                expected,
                "{generator:?}"
            );
        }
    }

    #[test]
    fn grown_children_choose_workplaces_by_the_same_weights() {
        let [x, z] = desert_column();
        let pos = [f64::from(x) + 0.5, 280.0, f64::from(z) + 0.5];
        let mut server = desert_workplaces(Generator::Terrain2VillagesV2, [x, z]);
        let id = server.spawn_child_villager(pos, pos, None).unwrap();
        tick_at(&mut server, i64::from(id) % JOB_INTERVAL, 6000);
        assert!(villager(&server, id).workplace.is_none());
        server
            .mobs
            .get_mut(&id)
            .unwrap()
            .villager
            .as_mut()
            .unwrap()
            .growth = 0;
        tick_at(
            &mut server,
            JOB_INTERVAL + i64::from(id) % JOB_INTERVAL,
            6000,
        );
        assert_eq!(
            villager(&server, id).workplace.unwrap().pos,
            [x + 2, 280, z]
        );
    }

    #[test]
    fn villager_visits_work_and_plaza_by_day_and_stays_at_birthplace_at_night() {
        let mut server = flat();
        let home = [3.5, -60.0, 7.5];
        let job = [12.5, -60.0, 7.5];
        server.spawn_mob(MobKind::Villager, home);
        server.world.set_block(12, -60, 7, blocks::BLAST_FURNACE);
        for time in 401..560 {
            tick_at(&mut server, time, 6000);
        }
        assert!(distance_squared(server.mobs[&1].pos(), job) <= 4.0 * 4.0);
        for time in 801..960 {
            tick_at(&mut server, time, 6000);
        }
        assert!(distance_squared(server.mobs[&1].pos(), home) <= STOP_DISTANCE_SQUARED);
        for time in 1201..1360 {
            tick_at(&mut server, time, 6000);
        }
        assert!(distance_squared(server.mobs[&1].pos(), job) <= 4.0 * 4.0);
        for time in 1360..1570 {
            tick_at(&mut server, time, 14000);
        }
        assert!(distance_squared(server.mobs[&1].pos(), home) <= STOP_DISTANCE_SQUARED);
        assert_eq!(server.mobs[&1].velocity()[0], 0.0);
        assert_eq!(server.mobs[&1].velocity()[2], 0.0);
    }

    #[test]
    fn villager_opens_both_door_halves_and_closes_them_after_crossing() {
        let mut server = flat();
        let lower = blocks::door_state(blocks::OAK_DOOR, 2, false, false);
        let upper = lower + 2;
        server.world.set_block(7, -60, 7, lower);
        server.world.set_block(7, -59, 7, upper);
        server.world.set_block(12, -60, 7, blocks::BLAST_FURNACE);
        server.spawn_mob(MobKind::Villager, [4.5, -60.0, 7.5]);
        let mut opened = false;
        for time in 401..560 {
            tick_at(&mut server, time, 6000);
            let bottom = server.world.get_block(7, -60, 7).unwrap();
            let top = server.world.get_block(7, -59, 7).unwrap();
            assert_eq!(top, bottom + 2);
            opened |= bottom == lower ^ 1;
        }
        assert!(opened);
        assert!(server.mobs[&1].pos()[0] > 8.3);
        assert_eq!(server.world.get_block(7, -60, 7), Some(lower));
        assert_eq!(server.world.get_block(7, -59, 7), Some(upper));
    }

    #[test]
    fn save_restores_villager_and_reserves_work_until_its_chunk_is_loaded() {
        let mut source = flat();
        source.generate_now(1, 0);
        source.spawn_mob(MobKind::Villager, [14.5, -60.0, 8.5]);
        source.world.set_block(17, -60, 8, blocks::BLAST_FURNACE);
        tick_at(&mut source, 1, 14000);
        let expected = villager(&source, 1).clone();
        assert_eq!(expected.profession(), VillagerProfession::Armorer);
        let (cx, cz, person_chunk) = source.take_dirty().unwrap();
        assert_eq!((cx, cz), (0, 0));
        let (cx, cz, job_chunk) = source.take_dirty().unwrap();
        assert_eq!((cx, cz), (1, 0));

        let mut restored = Server::new(2026, Generator::Flat);
        assert!(restored.load_chunk(1, 0, &job_chunk));
        restored.spawn_mob(MobKind::Villager, [18.5, -60.0, 8.5]);
        tick_at(&mut restored, 101, 14000);
        assert_eq!(
            villager(&restored, 1).profession(),
            VillagerProfession::Unemployed
        );
        assert!(restored.load_chunk(0, 0, &person_chunk));
        tick_at(&mut restored, 102, 14000);
        let actual = villager(&restored, 2);
        assert_eq!(actual.workplace, expected.workplace);
        assert_eq!(actual.home, expected.home);
        assert_eq!(actual.biome, expected.biome);
    }

    #[test]
    fn creative_operator_summons_passive_villager_and_syncs_its_appearance() {
        let mut server = flat();
        server.connect(1);
        server.handle_packet(
            1,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
        server.tick();
        server.set_operator(1, true);
        server.take_outbox();
        server.handle_packet(
            1,
            &C2S::Chat {
                text: "/summon villager".into(),
            }
            .encode(),
        );
        server.tick();
        let packets: Vec<_> = server
            .take_outbox()
            .iter()
            .filter_map(|(_, bytes)| S2C::decode(bytes).ok())
            .collect();
        let id = packets
            .iter()
            .find_map(|packet| match packet {
                S2C::MobSpawn {
                    id,
                    kind: MobKind::Villager,
                    ..
                } => Some(*id),
                _ => None,
            })
            .unwrap();
        assert!(packets.contains(&S2C::VillagerAppearance {
            id,
            profession: VillagerProfession::Unemployed,
            biome: VillagerBiome::Plains,
            baby: false,
        }));
        let mob = server.mobs.get_mut(&id).unwrap();
        assert_eq!(mob.health, 20);
        assert!(!mob.is_hostile());
        assert!(!mob.is_animal());
        let [x, y, z] = mob.pos();
        mob.hurt(
            &server.world,
            1,
            ([x - 1.0, y, z], 0.0),
            server.seed,
            id,
            server.game_time,
        );
        assert!(matches!(
            mob.ai,
            Wander::Fleeing {
                ticks_left: FLEE_TICKS,
                ..
            }
        ));
        assert!(spec(MobKind::Villager).loot.is_empty());
    }
}
