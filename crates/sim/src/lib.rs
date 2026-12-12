//! The authoritative game simulation ("the server").
//!
//! Sans-IO: this crate never touches a socket, a clock, a file or a thread.
//! A host (browser worker, Durable Object, native process) drives it:
//!
//! ```text
//! host                               core
//!  | -- handle_packet(client, bytes) -> |   queued, applied on the next tick
//!  | -- tick() -----------------------> |   exactly 1/20 s of game time
//!  | <- take_outbox() ----------------- |   packets to deliver
//!  | <- take_requests() --------------- |   chunks the core wants from storage
//!  | -- load_chunk(cx, cz, bytes) ----> |
//!  | <- take_dirty() ------------------ |   chunks to persist
//! ```
//!
//! Given the same seed and the same sequence of calls, every host ends up in
//! the same state. `state_hash` makes that checkable.

mod arrow;
mod bed;
mod door;
mod egg;
pub mod entity;
mod entity_storage;
mod falling_blocks;
mod fishing;
pub mod furnace;
mod health;
pub mod inventory;
mod job_screens;
mod maps;
pub mod mob;
mod random_ticks;
mod saplings;
pub mod scenario;
mod water;
mod weather;
mod workstations;
use inventory::{Inventory, Stack};
use job_screens::JobSite;
pub use random_ticks::RANDOM_TICKS_PER_SECTION;
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum GameMode {
    #[default]
    Creative = 0,
    Survival = 1,
}

use std::collections::{BTreeMap, BTreeSet};

use protocol::{
    ChatKind, DeathCause, ARMOR_SLOT_COUNT, C2S, CHEST_SLOT_COUNT, MAX_FURNACE_DISPLAY_TICKS, S2C,
};
use workstations::{is_barrel, is_storage_container, COMPOST_READY};
use world::{blocks, items, Chunk, Fnv64, World, HEIGHT, MIN_Y};
use world::{io::Reader, smelting::FurnaceKind};
use worldgen::Generator;

pub const TICKS_PER_SECOND: u32 = 20;
/// The game sends the time to clients once per second.
const TIME_UPDATE_INTERVAL: i64 = 20;
/// New chunks sent per tick: a cap per client, and one across all clients
/// that bounds the time a tick can spend generating terrain.
const CHUNK_SENDS_PER_CLIENT: usize = 6;
const CHUNK_SENDS_PER_TICK: usize = 24;
const MAX_VIEW_DISTANCE: i32 = 12;
const DEFAULT_VIEW_DISTANCE: i32 = 6;
/// Chunks further than view distance + this margin from every player are dropped.
const UNLOAD_MARGIN: i32 = 2;
const UNLOAD_INTERVAL: i64 = 100;
const ENTITY_SAVE_INTERVAL: i64 = 600;
// The furnace count is bounded by the number of blocks in a chunk.
const FURNACE_DAMAGE_FLAG: u32 = 1 << 31;
const MAX_DROPPED_ITEMS: usize = 1024;
/// Generous interaction range; real reach rules arrive with survival mode.
const MAX_REACH: f64 = 8.0;

fn within_attack_reach(mut eye: [f64; 3], bounds: physics::Aabb) -> bool {
    eye[1] += physics::EYE_HEIGHT;
    let [dx, dy, dz] =
        std::array::from_fn(|axis| eye[axis] - eye[axis].clamp(bounds.min[axis], bounds.max[axis]));
    dx * dx + dy * dy + dz * dz <= MAX_REACH * MAX_REACH
}

// Creative sprint flight tends to 0.98 * 0.1 / (1 - 0.91) = 1.089;
// gravity tends to 0.08 * 0.98 / (1 - 0.98) = 3.92 blocks/tick.
// Margins cover rounding and timing jitter; reserve up to two seconds.
const HORIZONTAL_PER_TICK: f64 = 1.5;
const VERTICAL_PER_TICK: f64 = 4.5;
const MOVEMENT_RESERVE: f64 = 40.0;
const COLLISION_TOLERANCE: f64 = 0.1;
// Prediction's jump rises about 1.25 blocks. Leave room for rounding.
const MAX_SURVIVAL_RISE: f64 = 1.5;
const AIRBORNE_GRACE_TICKS: i64 = 20;
const MIN_AIRBORNE_DESCENT: f64 = 0.05;

type ChunkPos = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dig {
    pos: [i32; 3],
    state: u16,
    start: i64,
    ticks: u32,
    drops: bool,
    stage: Option<u8>,
}

#[derive(Clone, Copy, Default)]
struct SurvivalMovement {
    jump_base_y: Option<f64>,
    airborne_progress: Option<(i64, f64)>,
}

impl SurvivalMovement {
    fn advance(self, world: &World, from: [f64; 3], to: [f64; 3], tick: i64) -> Option<Self> {
        let y = to[1];
        let blocks = physics::BlockWorld(|x, y, z| world.get_block(x, y, z));
        if physics::in_water(&blocks, to) || physics::Player::new(to).on_ladder(&blocks) {
            return Some(Self {
                jump_base_y: Some(y),
                airborne_progress: None,
            });
        }
        let from_supported =
            physics::in_water(&blocks, from) || physics::Player::new(from).on_ladder(&blocks);
        let jump_base_y = if from_supported || health::grounded(world, from) {
            Some(from[1])
        } else {
            self.jump_base_y
        };
        // The Y sweep can land before the horizontal sweep moves off the edge.
        let grounded = health::grounded(world, to)
            || (y <= from[1] && health::grounded(world, [from[0], y, from[2]]));
        if y > from[1]
            && !(grounded && y - from[1] <= physics::STEP_HEIGHT
                || jump_base_y.is_some_and(|base| y <= base + MAX_SURVIVAL_RISE))
        {
            return None;
        }
        let airborne_progress = if grounded {
            None
        } else if let Some((last_tick, height)) = self.airborne_progress.filter(|_| !from_supported)
        {
            if y <= height - MIN_AIRBORNE_DESCENT {
                Some((tick, y))
            } else if tick - last_tick >= AIRBORNE_GRACE_TICKS && y > from[1] - MIN_AIRBORNE_DESCENT
            {
                return None;
            } else {
                self.airborne_progress
            }
        } else {
            Some((tick, from[1].min(y)))
        };
        Some(Self {
            jump_base_y: if grounded {
                Some(y)
            } else {
                jump_base_y.filter(|&base| y >= base)
            },
            airborne_progress,
        })
    }

    fn hash_into(self, h: &mut Fnv64) {
        health::hash_height(h, self.jump_base_y);
        health::hash_height(h, self.airborne_progress.map(|(_, y)| y));
        if let Some((tick, _)) = self.airborne_progress {
            h.i64(tick);
        }
    }
}

const CHAT_CAPACITY: i64 = 5;
const CHAT_REFILL_TICKS: i64 = 20;
const DEFAULT_DISPLAY_NAME: &str = "プレイヤー";
const DAY_TICKS: i64 = 24_000;
const MAX_CHAT_TEXT_BYTES: usize = 1024;
const TIME_USAGE: &str =
    "使い方: /time set <day|noon|night|midnight|0〜23999> または /time add <1〜24000>";
const PLAYER_HELP: &[&str] = &[
    "/help: コマンドの一覧を表示します",
    "/list: 参加中のプレイヤーを表示します",
    "/me <本文>: 動作を表示します",
    "/msg <名前> <本文>: ほかのプレイヤーにささやきます",
];
const OPERATOR_HELP: &[&str] = &[
    "/time set <day|noon|night|midnight|0〜23999>: 時刻を設定します",
    "/time add <1〜24000>: 時刻を進めます",
    "/weather <clear|rain> [秒数]: 天候を変えます",
    "/seed: シードを表示します",
    "/summon <villager|sheep> [baby]: 村人か羊を出現させます(baby で子供)",
];

struct Client {
    display_name: String,
    operator: bool,
    chat_tokens: i64,
    chat_refill_tick: i64,
    dig: Option<Dig>,
    visible_entities: BTreeMap<u32, ([f64; 3], u8)>,
    visible_mobs: BTreeMap<u32, ([f64; 3], f32)>,
    visible_eggs: BTreeMap<u32, [f64; 3]>,
    egg_cooldown: u8,
    visible_bobbers: BTreeMap<u32, ([f64; 3], bool)>,
    visible_arrows: BTreeMap<u32, arrow::ArrowMotion>,
    /// Connection ids this client has been told about, with the last sent feet and look.
    visible_players: BTreeMap<u32, ([f64; 3], f32, f32)>,
    /// Host-supplied appearance. Not persisted and not part of `state_hash`.
    skin: protocol::PlayerSkin,
    inventory: Inventory,
    synced_armor: [u16; ARMOR_SLOT_COUNT],
    health: health::Health,
    survival_movement: SurvivalMovement,
    inventory_dirty: bool,
    lectern_preview: Option<Stack>,
    cartography_sent: bool,
    map_view: maps::MapView,
    joined: bool,
    view: i32,
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    sent: BTreeSet<ChunkPos>,
    allow_teleport: bool,
    accepted_tick: i64,
    budget_tick: i64,
    horizontal_budget: f64,
    vertical_budget: f64,
    correction_tick: Option<i64>,
    respawn: Option<[i32; 3]>,
    sleep: Option<bed::BedRest>,
    pending_wake: bool,
}

impl Client {
    fn relocate(&mut self, pos: [f64; 3], tick: i64) {
        self.pos = pos;
        self.accepted_tick = tick;
        self.budget_tick = tick;
        self.horizontal_budget = HORIZONTAL_PER_TICK * MOVEMENT_RESERVE;
        self.vertical_budget = VERTICAL_PER_TICK * MOVEMENT_RESERVE;
        self.correction_tick = None;
        self.health.fall_start_y = Some(pos[1]);
        self.survival_movement = SurvivalMovement::default();
    }

    fn center(&self) -> ChunkPos {
        (
            (self.pos[0].floor() as i32) >> 4,
            (self.pos[2].floor() as i32) >> 4,
        )
    }

    fn in_view(&self, c: ChunkPos) -> bool {
        let (cx, cz) = self.center();
        (c.0 - cx).abs() <= self.view && (c.1 - cz).abs() <= self.view
    }
}

fn limit_chat_text(text: &str) -> String {
    const ELLIPSIS: &str = "…";
    if text.len() <= MAX_CHAT_TEXT_BYTES {
        return text.to_owned();
    }
    let mut end = MAX_CHAT_TEXT_BYTES - ELLIPSIS.len();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut limited = String::with_capacity(end + ELLIPSIS.len());
    limited.push_str(&text[..end]);
    limited.push_str(ELLIPSIS);
    limited
}

impl Client {
    fn attack_damage(&self) -> u8 {
        let tool = self
            .inventory
            .selected_stack()
            .and_then(|stack| items::info(stack.item)?.tool);
        tool.map_or(1, |tool| {
            tool.tier
                + match tool.kind {
                    items::ToolKind::Sword => 3,
                    items::ToolKind::Axe => 2,
                    items::ToolKind::Pickaxe => 1,
                    items::ToolKind::Shovel | items::ToolKind::Hoe => 0,
                }
        })
    }
}

fn message_names(args: &str, name: &str) -> bool {
    let Some(rest) = args.strip_prefix(name) else {
        return false;
    };
    rest.is_empty() || rest.chars().next().is_some_and(char::is_whitespace)
}

fn parse_ticks(value: &str, min: i64, max: i64) -> Option<i64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let ticks: i64 = value.parse().ok()?;
    (min..=max).contains(&ticks).then_some(ticks)
}

fn parse_time_of_day(value: &str) -> Option<i64> {
    if value.eq_ignore_ascii_case("day") {
        Some(1000)
    } else if value.eq_ignore_ascii_case("noon") {
        Some(6000)
    } else if value.eq_ignore_ascii_case("night") {
        Some(13_000)
    } else if value.eq_ignore_ascii_case("midnight") {
        Some(18_000)
    } else {
        parse_ticks(value, 0, DAY_TICKS - 1)
    }
}

fn players_keep_chunk(clients: &BTreeMap<u32, Client>, cx: i32, cz: i32) -> bool {
    clients.values().filter(|c| c.joined).any(|c| {
        let (px, pz) = c.center();
        let r = c.view + UNLOAD_MARGIN;
        (cx - px).abs() <= r && (cz - pz).abs() <= r
    })
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    pub packets_rejected: u64,
    pub positions_rejected: u64,
    pub blocks_changed: u64,
    pub edits_corrected: u64,
    pub chunks_generated: u64,
    pub chunks_generated_externally: u64,
    pub chunks_loaded_from_storage: u64,
}

type ChestSlots = [Option<Stack>; CHEST_SLOT_COUNT];

struct SavedChunk {
    chunk: Chunk,
    furnaces: BTreeMap<[i32; 3], furnace::Furnace>,
    chests: BTreeMap<[i32; 3], ChestSlots>,
    scheduled_blocks: Vec<(u16, [i32; 3])>,
    entities: Vec<entity_storage::SavedEntity>,
    workplace_claims: BTreeMap<[i32; 3], mob::WorkplaceClaim>,
}

pub struct Server {
    compost_attempts: u32,
    scheduled_blocks: BTreeSet<(i64, [i32; 3])>,
    scheduled_block_times: BTreeMap<[i32; 3], i64>,
    furnaces: BTreeMap<[i32; 3], furnace::Furnace>,
    chests: BTreeMap<[i32; 3], ChestSlots>,
    entities: BTreeMap<u32, entity::Entity>,
    mobs: BTreeMap<u32, mob::Mob>,
    villager_doors: BTreeMap<[i32; 3], mob::OpenedDoor>,
    workplace_claims: BTreeMap<[i32; 3], mob::WorkplaceClaim>,
    workplace_releases: BTreeMap<[i32; 3], (i64, u32)>,
    arrows: BTreeMap<u32, arrow::Arrow>,
    eggs: BTreeMap<u32, egg::Egg>,
    bobbers: BTreeMap<u32, fishing::Bobber>,
    next_entity_id: u32,
    entity_persistence: bool,
    entity_changes: BTreeSet<ChunkPos>,
    entity_dirty: BTreeSet<ChunkPos>,
    entity_unloads: BTreeSet<ChunkPos>,
    game_mode: GameMode,
    seed: i64,
    generator: Generator,
    terrain: Option<worldgen::TerrainGenerator>,
    spawn: [f64; 3],
    game_time: i64,
    day_time: i64,
    weather: weather::Weather,
    /// Consecutive ticks in which every joined living player is asleep.
    sleep_ticks: u32,
    world: World,
    maps: maps::Maps,
    clients: BTreeMap<u32, Client>,
    pending: Vec<(u32, C2S)>,
    outbox: Vec<(u32, Vec<u8>)>,
    protocol_mismatches: BTreeSet<u32>,
    dig_updates: BTreeMap<(u32, [i32; 3]), u8>,
    /// Chunks the host has in storage.
    stored: BTreeSet<ChunkPos>,
    /// Asked from the host, not yet delivered.
    requested: BTreeSet<ChunkPos>,
    requests: Vec<ChunkPos>,
    max_generation_in_flight: usize,
    generating: BTreeSet<ChunkPos>,
    generation_requests: Vec<ChunkPos>,
    pub stats: Stats,
}

const RIPE_CARROTS: u16 = blocks::CARROTS + blocks::CROP_STAGES - 1;
const RIPE_POTATOES: u16 = blocks::POTATOES + blocks::CROP_STAGES - 1;
const RIPE_BEETROOTS: u16 = blocks::BEETROOTS + blocks::CROP_STAGES - 1;

fn grass_seed_drop(mut random: jmath::JavaRandom) -> Option<u16> {
    if random.next_int_bound(8) != 0 {
        return None;
    }
    let name = match random.next_int_bound(16) {
        0..=7 => "wheat_seeds",
        8..=9 => "carrot",
        10..=11 => "potato",
        12..=13 => "beetroot_seeds",
        14 => "melon_seeds",
        _ => "pumpkin_seeds",
    };
    items::by_name(name)
}

impl Server {
    pub fn new(seed: i64, generator: Generator) -> Self {
        let terrain = worldgen::TerrainGenerator::for_generator(generator, seed);
        let [x, y, z] = worldgen::spawn_point(generator, seed);
        Self {
            compost_attempts: 0,
            scheduled_blocks: BTreeSet::new(),
            scheduled_block_times: BTreeMap::new(),
            furnaces: BTreeMap::new(),
            chests: BTreeMap::new(),
            entities: BTreeMap::new(),
            mobs: BTreeMap::new(),
            villager_doors: BTreeMap::new(),
            workplace_claims: BTreeMap::new(),
            workplace_releases: BTreeMap::new(),
            arrows: BTreeMap::new(),
            eggs: BTreeMap::new(),
            bobbers: BTreeMap::new(),
            next_entity_id: 1,
            entity_persistence: true,
            entity_changes: BTreeSet::new(),
            entity_dirty: BTreeSet::new(),
            entity_unloads: BTreeSet::new(),
            game_mode: GameMode::Creative,
            seed,
            generator,
            terrain,
            spawn: [x as f64 + 0.5, y as f64, z as f64 + 0.5],
            game_time: 0,
            day_time: 0,
            weather: weather::Weather::new(seed, 0, false),
            sleep_ticks: 0,
            // The simulation does not use lighting.
            world: World::with_lighting(false),
            maps: maps::Maps::default(),
            clients: BTreeMap::new(),
            pending: Vec::new(),
            outbox: Vec::new(),
            protocol_mismatches: BTreeSet::new(),
            dig_updates: BTreeMap::new(),
            stored: BTreeSet::new(),
            requested: BTreeSet::new(),
            requests: Vec::new(),
            max_generation_in_flight: 0,
            generating: BTreeSet::new(),
            generation_requests: Vec::new(),
            stats: Stats::default(),
        }
    }

    pub fn set_game_mode(&mut self, mode: GameMode) {
        self.game_mode = mode;
    }
    pub fn inventory_data(&self, id: u32) -> Option<Vec<u8>> {
        self.clients
            .get(&id)
            .map(|c| c.inventory.to_bytes(c.health.vitals, c.respawn))
    }

    fn inventory_screen_id(&self, screen: inventory::Screen) -> u8 {
        match screen {
            inventory::Screen::None => 0,
            inventory::Screen::Trading { .. } => protocol::SCREEN_TRADING,
            inventory::Screen::JobSite { kind, .. } => kind as u8,
            inventory::Screen::CraftingTable { .. } => 1,
            inventory::Screen::Furnace { pos } => match self.furnaces.get(&pos).map(|f| f.kind) {
                Some(FurnaceKind::BlastFurnace) => protocol::SCREEN_BLAST_FURNACE,
                Some(FurnaceKind::Smoker) => protocol::SCREEN_SMOKER,
                _ => 2,
            },
            inventory::Screen::Chest { pos: [x, y, z] } => {
                if self.get_block(x, y, z).is_some_and(is_barrel) {
                    protocol::SCREEN_BARREL
                } else {
                    3
                }
            }
        }
    }

    fn send_inventory(&mut self, id: u32) {
        let active = self.clients[&id].inventory.screen;
        let screen = self.inventory_screen_id(active);
        let result = match active {
            inventory::Screen::Trading { .. } => self.trading_result(&self.clients[&id].inventory),
            inventory::Screen::JobSite { kind, .. } => self.clients[&id].inventory.job_result(
                kind,
                self.game_time,
                self.lectern_bookshelves(active),
            ),
            _ => self.clients[&id].inventory.result(),
        };
        let client = self.clients.get_mut(&id).expect("client");
        client.inventory_dirty = false;
        client.lectern_preview = if screen == protocol::SCREEN_LECTERN {
            result
        } else {
            None
        };
        let f = if let inventory::Screen::Furnace { pos } = client.inventory.screen {
            self.furnaces.get(&pos).cloned().unwrap_or_default()
        } else {
            furnace::Furnace::default()
        };
        let chest = if let inventory::Screen::Chest { pos } = client.inventory.screen {
            self.chests.get(&pos).copied().unwrap_or_default()
        } else {
            ChestSlots::default()
        };
        self.outbox.push((
            id,
            S2C::Inventory {
                armor: client.inventory.armor().map(|slot| slot.map(Stack::wire)),
                chest: Box::new(chest.map(|s| s.map(Stack::wire))),
                furnace: f.slots.map(|s| s.map(Stack::wire)),
                burn: f.burn.min(u32::from(MAX_FURNACE_DISPLAY_TICKS)) as u16,
                total: f.total.min(u32::from(MAX_FURNACE_DISPLAY_TICKS)) as u16,
                progress: f.progress,
                screen,
                table: client.inventory.table_display(),
                crafting: client.inventory.crafting.map(|s| s.map(Stack::wire)),
                result: result.map(Stack::wire),
                cursor: client.inventory.cursor.map(Stack::wire),
                selected: client.inventory.selected(),
                slots: client
                    .inventory
                    .slots()
                    .iter()
                    .map(|s| s.map(Stack::wire))
                    .collect(),
            }
            .encode(),
        ));
        if let (
            inventory::Screen::JobSite {
                kind: JobSite::CartographyTable,
                pos: [x, _, z],
            },
            false,
        ) = (active, client.cartography_sent)
        {
            client.cartography_sent = true;
            self.outbox.push((
                id,
                S2C::CartographyMap {
                    generator: self.generator as u8,
                    x,
                    z,
                }
                .encode(),
            ));
        }
        if let Some(packet) = self.trading_offers(active) {
            self.outbox.push((id, packet.encode()));
        }
    }

    pub fn entities(&self) -> &BTreeMap<u32, entity::Entity> {
        &self.entities
    }

    fn allocate_entity_id(&mut self) -> Option<u32> {
        // Exhaustion never reuses an ID.
        let id = self.next_entity_id;
        if id == 0 {
            return None;
        }
        self.next_entity_id = id.checked_add(1).unwrap_or(0);
        Some(id)
    }

    fn spawn_item(
        &mut self,
        item: u16,
        count: u8,
        pos: [f64; 3],
        velocity: [f64; 3],
        pickup_delay: u32,
    ) {
        self.spawn_item_stack(
            Stack {
                item,
                count,
                damage: 0,
            },
            pos,
            velocity,
            pickup_delay,
        );
    }

    fn spawn_item_stack(
        &mut self,
        stack: Stack,
        pos: [f64; 3],
        velocity: [f64; 3],
        pickup_delay: u32,
    ) {
        let Some(id) = self.allocate_entity_id() else {
            return;
        };
        let entity = entity::Entity {
            kind: entity::EntityKind::Item,
            pos,
            velocity,
            item: stack.item,
            count: stack.count,
            damage: stack.damage,
            age: 0,
            pickup_delay,
            on_ground: false,
        };
        self.dirty_entity_chunk(entity.chunk());
        self.entities.insert(id, entity);
        self.limit_dropped_items();
    }

    fn limit_dropped_items(&mut self) {
        while self.entities.len() > MAX_DROPPED_ITEMS {
            let (_, removed) = self.entities.pop_first().unwrap();
            self.dirty_entity_chunk(removed.chunk());
        }
    }

    fn tick_entities(&mut self) {
        let held: Vec<_> = self
            .clients
            .iter()
            .filter(|(_, c)| c.dig.is_some())
            .map(|(&id, c)| {
                (
                    id,
                    (
                        c.inventory.selected(),
                        c.inventory.selected_stack().map(|stack| stack.item),
                    ),
                )
            })
            .collect();
        let mut changed = Vec::new();
        self.entities
            .extract_if(.., |_, e| {
                let previous = e.pos;
                let from = e.chunk();
                if self.world.chunks.contains_key(&from) {
                    e.tick(&self.world);
                }
                let to = e.chunk();
                let active = e.age < 6000
                    && e.pos[1] >= health::VOID_Y
                    && !crosses_lava(&self.world, previous, e.pos);
                if self.entity_persistence && (!active || from != to) {
                    changed.extend([from, to]);
                }
                !active
            })
            .for_each(drop);
        if (self.game_time + 1) % 10 == 0 {
            self.merge_entities();
        }
        for e in self.entities.values_mut() {
            if e.pickup_delay != 0 || !self.world.chunks.contains_key(&e.chunk()) {
                continue;
            }
            let count_before = e.count;
            for c in self
                .clients
                .values_mut()
                .filter(|c| c.joined && !c.health.vitals.dead)
            {
                let mut bounds = physics::Player::new(c.pos).bounds();
                for (a, amount) in [1.0, 0.5, 1.0].into_iter().enumerate() {
                    bounds.min[a] -= amount;
                    bounds.max[a] += amount;
                }
                if bounds.intersects(e.bounds()) {
                    let remaining = c.inventory.add_stack(Stack {
                        item: e.item,
                        count: e.count,
                        damage: e.damage,
                    });
                    c.inventory_dirty |= remaining != e.count;
                    e.count = remaining;
                    if remaining == 0 {
                        break;
                    }
                }
            }
            if self.entity_persistence && e.count != count_before {
                changed.push(e.chunk());
            }
        }
        self.entities.retain(|_, e| e.count != 0);
        for chunk in changed {
            self.dirty_entity_chunk(chunk);
        }
        for (id, before) in held {
            if before
                != (
                    self.clients[&id].inventory.selected(),
                    self.clients[&id]
                        .inventory
                        .selected_stack()
                        .map(|stack| stack.item),
                )
            {
                self.abort_dig(id);
            }
        }
    }
    /// Returns the number of candidate pairs compared, also used by budget tests.
    fn merge_entities(&mut self) -> usize {
        const MAX_COMPARISONS: usize = 4096;
        let mut grid: BTreeMap<(u16, i32, i32, i32), Vec<u32>> = BTreeMap::new();
        for (&id, e) in &self.entities {
            if e.count == items::info(e.item).unwrap().max_stack
                || !self.world.chunks.contains_key(&e.chunk())
            {
                continue;
            }
            let [x, y, z] = e.pos.map(|v| v.floor() as i32);
            grid.entry((e.item, x, y, z)).or_default().push(id);
        }
        let ids: Vec<_> = self.entities.keys().copied().collect();
        let mut comparisons = 0;
        for id in ids {
            let Some(a) = self.entities.get(&id) else {
                continue;
            };
            let max_stack = items::info(a.item).unwrap().max_stack;
            if a.count == max_stack || !self.world.chunks.contains_key(&a.chunk()) {
                continue;
            }
            let [x, y, z] = a.pos.map(|v| v.floor() as i32);
            // Merge sorted bucket iterators without copying every nearby ID.
            // The queue holds at most one next candidate per neighboring cell.
            let mut candidates = BTreeMap::new();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(bucket) = grid.get(&(a.item, x + dx, y + dy, z + dz)) {
                            let start = bucket.partition_point(|&other| other <= id);
                            let mut rest = bucket[start..].iter();
                            if let Some(&first) = rest.next() {
                                candidates.insert(first, rest);
                            }
                        }
                    }
                }
            }
            while let Some((other, mut rest)) = candidates.pop_first() {
                if let Some(&next) = rest.next() {
                    candidates.insert(next, rest);
                }
                let a = &self.entities[&id];
                if a.count == max_stack {
                    break;
                }
                let Some(b) = self.entities.get(&other) else {
                    continue;
                };
                if b.count == max_stack {
                    continue;
                }
                if comparisons == MAX_COMPARISONS {
                    return comparisons;
                }
                comparisons += 1;
                if a.damage == b.damage
                    && (0..3).all(|axis| (a.pos[axis] - b.pos[axis]).abs() <= 0.5)
                    && a.count as u16 + b.count as u16 <= max_stack as u16
                {
                    let b = self.entities.remove(&other).unwrap();
                    let a = self.entities.get_mut(&id).unwrap();
                    a.count += b.count;
                    a.age = a.age.max(b.age);
                    a.pickup_delay = a.pickup_delay.max(b.pickup_delay);
                    let chunk = a.chunk();
                    self.dirty_entity_chunk(chunk);
                    self.dirty_entity_chunk(b.chunk());
                }
            }
        }
        comparisons
    }

    fn sync_entities(&mut self) {
        for (&client_id, c) in &mut self.clients {
            if !c.joined {
                continue;
            }
            let visible: BTreeMap<_, _> = self
                .entities
                .iter()
                .filter(|(_, e)| c.sent.contains(&e.chunk()))
                .map(|(&id, e)| (id, (e.pos, e.count)))
                .collect();
            for &id in c
                .visible_entities
                .keys()
                .filter(|id| !visible.contains_key(id))
            {
                self.outbox
                    .push((client_id, S2C::EntityRemove { id }.encode()));
            }
            for (&id, &(pos, count)) in &visible {
                let [x, y, z] = pos;
                if let Some(&(old_pos, old_count)) = c.visible_entities.get(&id) {
                    if old_pos != pos {
                        self.outbox
                            .push((client_id, S2C::EntityMove { id, x, y, z }.encode()));
                    }
                    if old_count != count {
                        self.outbox
                            .push((client_id, S2C::EntityCount { id, count }.encode()));
                    }
                } else {
                    let e = &self.entities[&id];
                    self.outbox.push((
                        client_id,
                        S2C::EntitySpawn {
                            id,
                            kind: e.kind as u8,
                            item: e.item,
                            count,
                            damage: e.damage,
                            x,
                            y,
                            z,
                        }
                        .encode(),
                    ));
                }
            }
            c.visible_entities = visible;
        }
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    pub fn game_time(&self) -> i64 {
        self.game_time
    }

    /// Restores the clock after a restart.
    pub fn set_time(&mut self, game_time: i64, day_time: i64) {
        self.game_time = game_time;
        self.day_time = day_time;
    }

    pub fn day_time(&self) -> i64 {
        self.day_time
    }

    pub fn loaded_chunks(&self) -> usize {
        self.world.chunks.len()
    }

    /// Biome at the last server-accepted player column (spawn before connection).
    pub fn client_biome(&self, id: u32) -> &'static str {
        self.biome_at_position(self.client_position(id).unwrap_or(self.spawn))
    }

    fn biome_at_position(&self, pos: [f64; 3]) -> &'static str {
        let biome =
            Self::biome_id_at_position(self.terrain.as_ref(), self.generator, self.seed, pos);
        world::biomes::BIOMES[biome as usize].name
    }

    fn biome_id_at_position(
        terrain: Option<&worldgen::TerrainGenerator>,
        generator: Generator,
        seed: i64,
        [x, _, z]: [f64; 3],
    ) -> world::biomes::BiomeId {
        let (x, z) = (x.floor() as i32, z.floor() as i32);
        match terrain {
            Some(terrain) => terrain.biome_at(x, z),
            None => worldgen::biome_at(generator, seed, x, z),
        }
    }

    pub fn client_count(&self) -> usize {
        self.clients.len()
    }

    pub fn spawn(&self) -> [f64; 3] {
        self.spawn
    }

    pub fn connect(&mut self, id: u32) {
        self.connect_with_teleport(id, false);
    }

    /// Permission is supplied by the trusted host, never by a wire packet.
    pub fn connect_with_teleport(&mut self, id: u32, allow_teleport: bool) {
        self.connect_at(id, allow_teleport, None, None, protocol::PlayerSkin::Steve);
    }

    /// Restore a trusted host's last accepted feet position on reconnect.
    /// Invalid coordinates fall back to spawn; no chunk load is required here.
    /// `skin` is appearance only. The host sends it on each connection; it is not saved.
    pub fn connect_at(
        &mut self,
        id: u32,
        allow_teleport: bool,
        position: Option<[f64; 3]>,
        inventory: Option<&[u8]>,
        skin: protocol::PlayerSkin,
    ) {
        let pos = position
            .filter(|p| valid_position(*p))
            .unwrap_or_else(|| self.spawn());
        let (inventory, vitals, respawn) = inventory
            .and_then(|bytes| Inventory::from_bytes(bytes).ok())
            .unwrap_or_else(|| {
                let inventory = match self.game_mode {
                    GameMode::Creative => Inventory::creative(),
                    GameMode::Survival => Inventory::default(),
                };
                (inventory, protocol::PlayerVitals::default(), None)
            });
        self.clients.insert(
            id,
            Client {
                display_name: DEFAULT_DISPLAY_NAME.to_owned(),
                operator: false,
                chat_tokens: CHAT_CAPACITY,
                chat_refill_tick: self.game_time,
                dig: None,
                visible_entities: BTreeMap::new(),
                visible_mobs: BTreeMap::new(),
                visible_arrows: BTreeMap::new(),
                visible_eggs: BTreeMap::new(),
                egg_cooldown: 0,
                visible_bobbers: BTreeMap::new(),
                visible_players: BTreeMap::new(),
                synced_armor: inventory
                    .armor()
                    .map(|slot| slot.map_or(0, |stack| stack.item)),
                inventory,
                health: health::Health::new(vitals, pos[1]),
                survival_movement: SurvivalMovement::default(),
                inventory_dirty: false,
                lectern_preview: None,
                cartography_sent: false,
                map_view: maps::MapView::default(),
                joined: false,
                view: DEFAULT_VIEW_DISTANCE,
                pos,
                yaw: 0.0,
                pitch: 0.0,
                sent: BTreeSet::new(),
                allow_teleport,
                accepted_tick: self.game_time,
                budget_tick: self.game_time,
                horizontal_budget: HORIZONTAL_PER_TICK * MOVEMENT_RESERVE,
                vertical_budget: VERTICAL_PER_TICK * MOVEMENT_RESERVE,
                correction_tick: None,
                respawn,
                sleep: None,
                pending_wake: false,
                skin,
            },
        );
        self.return_crafting(id);
    }

    /// Sets whether this connection may use operator commands. The host is trusted;
    /// packets cannot change this flag.
    pub fn set_operator(&mut self, id: u32, operator: bool) {
        if let Some(client) = self.clients.get_mut(&id) {
            client.operator = operator;
        }
    }

    /// Sets the trusted host's display name for this connection.
    pub fn set_display_name(&mut self, id: u32, name: &str) {
        if let Some(client) = self.clients.get_mut(&id) {
            let filtered: String = name.chars().filter(|ch| !ch.is_control()).collect();
            let name: String = filtered.trim().chars().take(16).collect();
            let name = name.trim_end();
            client.display_name = if name.is_empty() {
                DEFAULT_DISPLAY_NAME
            } else {
                name
            }
            .to_owned();
        }
    }

    fn broadcast_chat(
        &mut self,
        kind: ChatKind,
        sender: String,
        text: String,
        exclude: Option<u32>,
    ) {
        let bytes = S2C::Chat { kind, sender, text }.encode();
        for (&id, client) in &self.clients {
            if client.joined && exclude != Some(id) {
                self.outbox.push((id, bytes.clone()));
            }
        }
    }

    fn chat(&mut self, id: u32, text: &str) {
        let trimmed = text.trim();
        let client = self.clients.get_mut(&id).unwrap();
        if !client.joined
            || trimmed.is_empty()
            || trimmed.chars().count() > 256
            || text.chars().any(char::is_control)
        {
            return;
        }
        let refill = self.game_time.saturating_sub(client.chat_refill_tick) / CHAT_REFILL_TICKS;
        if refill > 0 {
            client.chat_tokens = (client.chat_tokens + refill).min(CHAT_CAPACITY);
            client.chat_refill_tick += refill * CHAT_REFILL_TICKS;
        }
        if client.chat_tokens == 0 {
            return;
        }
        client.chat_tokens -= 1;
        let sender = client.display_name.clone();
        let operator = client.operator;
        if trimmed.starts_with('/') {
            self.run_command(id, trimmed, &sender, operator);
        } else {
            self.broadcast_chat(ChatKind::Player, sender, trimmed.to_owned(), None);
        }
    }

    fn reply(&mut self, id: u32, text: impl Into<String>) {
        self.outbox.push((
            id,
            S2C::Chat {
                kind: ChatKind::System,
                sender: String::new(),
                text: text.into(),
            }
            .encode(),
        ));
    }

    fn run_command(&mut self, id: u32, text: &str, sender: &str, operator: bool) {
        let rest = text[1..].trim_start();
        let (name, args) = match rest.find(char::is_whitespace) {
            Some(end) => (&rest[..end], rest[end..].trim_start()),
            None => (rest, ""),
        };
        if name.eq_ignore_ascii_case("help") {
            self.command_help(id, operator);
        } else if name.eq_ignore_ascii_case("list") {
            self.command_list(id);
        } else if name.eq_ignore_ascii_case("me") {
            self.command_me(id, sender, args);
        } else if name.eq_ignore_ascii_case("msg")
            || name.eq_ignore_ascii_case("tell")
            || name.eq_ignore_ascii_case("w")
        {
            self.command_msg(id, sender, args);
        } else if name.eq_ignore_ascii_case("time") {
            if !operator {
                self.reply(id, "このコマンドを使う権限がありません");
                return;
            }
            self.command_time(id, args);
        } else if name.eq_ignore_ascii_case("weather") {
            if !operator {
                self.reply(id, "このコマンドを使う権限がありません");
                return;
            }
            self.command_weather(id, args);
        } else if name.eq_ignore_ascii_case("summon") {
            if !operator || self.game_mode != GameMode::Creative {
                self.reply(id, "このコマンドを使う権限がありません");
                return;
            }
            self.command_summon(id, args);
        } else if name.eq_ignore_ascii_case("seed") {
            if !operator {
                self.reply(id, "このコマンドを使う権限がありません");
                return;
            }
            let seed = self.seed;
            self.reply(id, format!("シード: {seed}"));
        } else {
            self.reply(id, "不明なコマンドです。/help で一覧を表示します");
        }
    }

    fn command_help(&mut self, id: u32, operator: bool) {
        for line in PLAYER_HELP {
            self.reply(id, *line);
        }
        if operator {
            for line in OPERATOR_HELP {
                self.reply(id, *line);
            }
        }
    }

    fn command_list(&mut self, id: u32) {
        let text = {
            let names: Vec<&str> = self
                .clients
                .iter()
                .filter(|(_, client)| client.joined)
                .map(|(_, client)| client.display_name.as_str())
                .collect();
            let count = names.len();
            let list = names.join(", ");
            limit_chat_text(&format!("参加中 {count} 人: {list}"))
        };
        self.reply(id, text);
    }

    fn command_me(&mut self, id: u32, sender: &str, args: &str) {
        let text = args.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            self.reply(id, "使い方: /me <本文>");
            return;
        }
        self.broadcast_chat(ChatKind::Emote, sender.to_owned(), text, None);
    }

    fn command_msg(&mut self, id: u32, sender: &str, args: &str) {
        let mut target: Option<String> = None;
        for client in self
            .clients
            .iter()
            .filter(|(other, client)| **other != id && client.joined)
            .map(|(_, client)| client)
        {
            let name = client.display_name.as_str();
            if target.as_ref().is_some_and(|best| name.len() <= best.len()) {
                continue;
            }
            if message_names(args, name) {
                target = Some(name.to_owned());
            }
        }
        let Some(target) = target else {
            if message_names(args, sender) {
                self.reply(id, "自分にはささやけません");
            } else {
                self.reply(id, "プレイヤーが見つかりません");
            }
            return;
        };
        let body = args[target.len()..]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let recipients: Vec<u32> = self
            .clients
            .iter()
            .filter(|(other, client)| {
                **other != id && client.joined && client.display_name == target
            })
            .map(|(other, _)| *other)
            .collect();
        if recipients.is_empty() {
            self.reply(id, "自分にはささやけません");
            return;
        }
        if body.is_empty() {
            self.reply(id, "本文を入力してください");
            return;
        }
        let from = S2C::Chat {
            kind: ChatKind::WhisperFrom,
            sender: sender.to_owned(),
            text: body.clone(),
        }
        .encode();
        for recipient in recipients {
            self.outbox.push((recipient, from.clone()));
        }
        self.outbox.push((
            id,
            S2C::Chat {
                kind: ChatKind::WhisperTo,
                sender: target,
                text: body,
            }
            .encode(),
        ));
    }

    fn command_time(&mut self, id: u32, args: &str) {
        let mut parts = args.split_whitespace();
        let sub = parts.next().unwrap_or("");
        let value = parts.next().unwrap_or("");
        if parts.next().is_some() {
            self.reply(id, TIME_USAGE);
            return;
        }
        if sub.eq_ignore_ascii_case("set") {
            let Some(time) = parse_time_of_day(value) else {
                self.reply(id, TIME_USAGE);
                return;
            };
            let origin = self.day_time.div_euclid(DAY_TICKS) * DAY_TICKS;
            self.day_time = origin + time;
        } else if sub.eq_ignore_ascii_case("add") {
            let Some(amount) = parse_ticks(value, 1, DAY_TICKS) else {
                self.reply(id, TIME_USAGE);
                return;
            };
            self.day_time += amount;
        } else {
            self.reply(id, TIME_USAGE);
            return;
        }
        let time = self.day_time.rem_euclid(DAY_TICKS);
        self.reply(id, format!("時刻を {time} にしました"));
    }

    /// Last accepted position, never a queued or rejected client report.
    pub fn client_position(&self, id: u32) -> Option<[f64; 3]> {
        self.clients.get(&id).map(|client| client.pos)
    }

    pub fn return_crafting(&mut self, id: u32) {
        let Some(client) = self.clients.get_mut(&id) else {
            return;
        };
        let had_transient = client.inventory.cursor.is_some()
            || client.inventory.crafting.iter().any(Option::is_some)
            || client.inventory.table.iter().any(Option::is_some)
            || client.inventory.screen != inventory::Screen::None;
        let screen = client.inventory.screen;
        let overflow = client.inventory.return_crafting();
        client.inventory_dirty |= had_transient;
        let pos = client.pos;
        self.drop_carried_stacks(overflow, pos);
        self.refresh_barrel(screen);
    }

    fn drop_carried_stacks(&mut self, stacks: impl IntoIterator<Item = Stack>, pos: [f64; 3]) {
        for stack in stacks {
            self.spawn_item_stack(stack, pos, [0.0, 0.1, 0.0], 40);
        }
    }
    pub fn disconnect(&mut self, id: u32) {
        self.bobbers.remove(&id);
        self.return_crafting(id);
        self.abort_dig(id);
        if let Some(client) = self.clients.remove(&id).filter(|client| client.joined) {
            self.broadcast_chat(ChatKind::Leave, client.display_name, String::new(), None);
            for (&viewer, other) in &mut self.clients {
                if other.visible_players.remove(&id).is_some() {
                    self.outbox
                        .push((viewer, S2C::PlayerRemove { id }.encode()));
                }
            }
        }
        self.pending.retain(|(c, _)| *c != id);
        self.outbox.retain(|(c, _)| *c != id);
        self.protocol_mismatches.remove(&id);
    }

    /// Queues a packet. It takes effect at the start of the next tick, in
    /// arrival order, like the game's main-thread packet handling.
    pub fn handle_packet(&mut self, id: u32, bytes: &[u8]) {
        if !self.clients.contains_key(&id) {
            return;
        }
        match C2S::decode(bytes) {
            Ok(p) => self.pending.push((id, p)),
            Err(_) => {
                self.stats.packets_rejected += 1;
                if matches!(
                    bytes.first(),
                    Some(
                        &protocol::id::C2S_CREATIVE_SET_SLOT
                            | &protocol::id::C2S_CLICK_SLOT
                            | &protocol::id::C2S_USE_BLOCK
                    )
                ) {
                    self.clients.get_mut(&id).unwrap().inventory_dirty = true;
                }
            }
        }
    }

    fn sync_players(&mut self) {
        struct Nearby {
            name: String,
            pos: [f64; 3],
            yaw: f32,
            pitch: f32,
            skin: protocol::PlayerSkin,
            armor: [u16; ARMOR_SLOT_COUNT],
            chunk: ChunkPos,
        }
        let mut armor_updates = Vec::new();
        let players: BTreeMap<u32, Nearby> = self
            .clients
            .iter_mut()
            .filter(|(_, client)| client.joined && !client.health.vitals.dead)
            .map(|(&id, client)| {
                let armor = client
                    .inventory
                    .armor()
                    .map(|slot| slot.map_or(0, |stack| stack.item));
                if client.synced_armor != armor {
                    client.synced_armor = armor;
                    armor_updates.push((id, S2C::PlayerArmor { id, items: armor }.encode()));
                }
                (
                    id,
                    Nearby {
                        name: client.display_name.clone(),
                        pos: client.pos,
                        yaw: client.yaw,
                        pitch: client.pitch,
                        skin: client.skin,
                        armor,
                        chunk: client.center(),
                    },
                )
            })
            .collect();
        for (&viewer, client) in self.clients.iter_mut().filter(|(_, client)| client.joined) {
            let visible: BTreeMap<u32, ([f64; 3], f32, f32)> = players
                .iter()
                .filter(|(&id, player)| id != viewer && client.sent.contains(&player.chunk))
                .map(|(&id, player)| (id, (player.pos, player.yaw, player.pitch)))
                .collect();
            for id in client
                .visible_players
                .keys()
                .copied()
                .filter(|id| !visible.contains_key(id))
            {
                self.outbox
                    .push((viewer, S2C::PlayerRemove { id }.encode()));
            }
            for (&id, &(pos, yaw, pitch)) in &visible {
                let packet = match client.visible_players.get(&id) {
                    None => S2C::PlayerSpawn {
                        id,
                        name: players[&id].name.clone(),
                        pos,
                        yaw,
                        pitch,
                        skin: players[&id].skin,
                    },
                    Some(previous) if *previous != (pos, yaw, pitch) => S2C::PlayerMove {
                        id,
                        pos,
                        yaw,
                        pitch,
                    },
                    Some(_) => continue,
                };
                self.outbox.push((viewer, packet.encode()));
                if matches!(packet, S2C::PlayerSpawn { .. }) {
                    self.outbox.push((
                        viewer,
                        S2C::PlayerArmor {
                            id,
                            items: players[&id].armor,
                        }
                        .encode(),
                    ));
                }
            }
            for (id, packet) in &armor_updates {
                // A newly visible player already sent armor immediately after their spawn.
                if visible.contains_key(id) && client.visible_players.contains_key(id) {
                    self.outbox.push((viewer, packet.clone()));
                }
            }
            client.visible_players = visible;
        }
    }

    pub fn tick(&mut self) {
        self.compost_attempts = 0;
        // Expire immunity before processing attacks, so a new hit keeps all ten ticks.
        for mob in self.mobs.values_mut() {
            mob.hurt_ticks = mob.hurt_ticks.saturating_sub(1);
        }
        for client in self.clients.values_mut() {
            client.health.pvp_hurt_ticks = client.health.pvp_hurt_ticks.saturating_sub(1);
        }
        let pending = std::mem::take(&mut self.pending);
        for (id, packet) in pending {
            self.apply(id, packet);
        }
        self.tick_digs();
        self.stream_chunks();
        self.tick_entities();

        self.game_time += 1;
        self.tick_weather();
        self.day_time += 1;
        self.tick_arrows();
        self.tick_mobs();
        self.tick_eggs();
        self.tick_health();
        self.tick_fishing();
        self.tick_screens();
        self.flush_digs();
        if self.game_time % TIME_UPDATE_INTERVAL == 0 {
            let bytes = S2C::TimeUpdate {
                game_time: self.game_time,
                day_time: self.day_time,
            }
            .encode();
            let ids: Vec<u32> = self
                .clients
                .iter()
                .filter(|(_, c)| c.joined)
                .map(|(id, _)| *id)
                .collect();
            for id in ids {
                self.outbox.push((id, bytes.clone()));
            }
        }
        self.mark_entity_chunks();
        if self.game_time % UNLOAD_INTERVAL == 0 {
            self.unload_far_chunks();
        }
        if self.game_time % ENTITY_SAVE_INTERVAL == 0 {
            self.flush_entity_changes();
        }
        self.tick_furnaces();
        self.tick_random_blocks();
        self.tick_scheduled_blocks();
        // Natural block changes can interrupt digs after the regular flush.
        self.flush_digs();
        self.sync_entities();
        self.sync_mobs();
        self.sync_players();
        self.sync_arrows();
        self.sync_eggs();
        self.sync_fishing();
        let changed: Vec<_> = self
            .clients
            .iter()
            .filter(|(_, c)| c.joined && (c.inventory_dirty || self.lectern_preview_changed(c)))
            .map(|(&id, _)| id)
            .collect();
        for id in changed {
            self.send_inventory(id);
        }
        self.tick_maps();
        self.tick_sleep();
    }

    fn apply(&mut self, id: u32, packet: C2S) {
        if self.protocol_mismatches.contains(&id) {
            self.stats.packets_rejected += 1;
            return;
        }
        if let C2S::Chat { text } = packet {
            self.chat(id, &text);
            return;
        }
        if self.clients[&id].health.vitals.dead
            && !matches!(
                packet,
                C2S::Hello { .. }
                    | C2S::Respawn
                    | C2S::UseBucket { .. }
                    | C2S::Attack { .. }
                    | C2S::UseEntity { .. }
            )
        {
            self.stats.packets_rejected += 1;
            return;
        }
        let before = (
            self.clients[&id].inventory.selected(),
            self.clients[&id]
                .inventory
                .selected_stack()
                .map(|stack| stack.item),
        );
        self.apply_packet(id, packet);
        let after = (
            self.clients[&id].inventory.selected(),
            self.clients[&id]
                .inventory
                .selected_stack()
                .map(|stack| stack.item),
        );
        if before != after {
            self.abort_dig(id);
        }
        {
            let client = self.clients.get_mut(&id).unwrap();
            client.update_held_map();
            if before != after || client.inventory.screen != inventory::Screen::None {
                client.health.bow = None;
            }
        }
        self.check_fishing_owner(id);
        self.flush_pending_wakes();
    }

    fn apply_packet(&mut self, id: u32, packet: C2S) {
        match packet {
            C2S::Chat { .. } => unreachable!("chat is handled before gameplay"),
            C2S::Respawn => self.respawn(id),
            C2S::UseItem => {
                if !self.use_map(id) {
                    self.use_item(id);
                }
            }
            C2S::StopUsingItem => self.stop_using_item(id),
            C2S::CancelUsingItem => self
                .clients
                .get_mut(&id)
                .unwrap()
                .health
                .cancel_using_item(),
            C2S::Attack { id: target } => self.attack(id, target),
            C2S::AttackPlayer { id: target } => self.attack_player(id, target),
            C2S::UseEntity { id: target } => self.use_entity(id, target),
            C2S::DigAbort => {
                if self.game_mode != GameMode::Survival || !self.clients[&id].joined {
                    self.stats.packets_rejected += 1;
                } else {
                    self.abort_dig(id);
                }
            }
            C2S::DigStart { x, y, z } => {
                if self.game_mode != GameMode::Survival {
                    self.stats.packets_rejected += 1;
                    return;
                }
                self.abort_dig(id);
                let state = self.world.get_block(x, y, z);
                let mining = state.and_then(|s| {
                    items::mining(
                        s,
                        self.clients[&id]
                            .inventory
                            .selected_stack()
                            .map(|stack| stack.item),
                    )
                });
                if !self.can_edit(id, x, y, z, blocks::AIR) || mining.is_none() {
                    self.stats.packets_rejected += 1;
                    self.correct_block(id, x, y, z);
                    return;
                }
                let (ticks, drops) = mining.unwrap();
                if ticks == 0 {
                    self.change_block(id, [x, y, z], blocks::AIR, drops);
                    self.add_mining_exhaustion(id);
                    self.dig_updates.insert((id, [x, y, z]), 255);
                    return;
                }
                self.clients.get_mut(&id).unwrap().dig = Some(Dig {
                    pos: [x, y, z],
                    state: state.unwrap(),
                    start: self.game_time,
                    ticks,
                    drops,
                    stage: None,
                });
            }

            C2S::ClickSlot {
                slot,
                button,
                shift,
            } => {
                let client = &self.clients[&id];
                if !client.joined {
                    self.stats.packets_rejected += 1;
                    return;
                }
                if !self.container_screen_valid(client) {
                    self.return_crafting(id);
                    self.stats.packets_rejected += 1;
                    return;
                }
                let bookshelves = if slot == 50 {
                    self.lectern_bookshelves(client.inventory.screen)
                } else {
                    0
                };
                let client = self.clients.get_mut(&id).unwrap();
                let result = if let inventory::Screen::Furnace { pos } = client.inventory.screen {
                    let f = self.furnaces.get_mut(&pos).expect("open furnace");
                    let before = f.clone();
                    let result = client.inventory.click_furnace(f, slot, button, shift);
                    if *f != before {
                        self.container_changed(pos, inventory::Screen::Furnace { pos });
                    }
                    result
                } else if let inventory::Screen::Chest { pos } = client.inventory.screen {
                    let chest = self.chests.entry(pos).or_default();
                    let before = *chest;
                    let result = client.inventory.click_chest(chest, slot, button, shift);
                    if *chest != before {
                        self.container_changed(pos, inventory::Screen::Chest { pos });
                    }
                    result
                } else if matches!(client.inventory.screen, inventory::Screen::Trading { .. }) {
                    self.click_trade(id, slot, button, shift)
                } else if let inventory::Screen::JobSite { kind, .. } = client.inventory.screen {
                    if slot == 50
                        && button <= 1
                        && kind == JobSite::Lectern
                        && client
                            .inventory
                            .job_result(kind, self.game_time, bookshelves)
                            != client.lectern_preview
                    {
                        // The inventory update below sends the changed preview.
                        Ok(())
                    } else {
                        client.inventory.click_job_site(
                            slot,
                            button,
                            shift,
                            self.game_time,
                            bookshelves,
                        )
                    }
                } else {
                    client.inventory.click(slot, button, shift)
                };
                if result.is_err() {
                    self.stats.packets_rejected += 1;
                }
                self.clients.get_mut(&id).unwrap().inventory_dirty = true;
                self.abort_dig(id);
            }
            C2S::UseBucket { x, y, z } => self.use_bucket(id, [x, y, z]),
            C2S::UseBlock { x, y, z } => {
                let pos = [x, y, z];
                let (allowed, held) = {
                    let client = &self.clients[&id];
                    let allowed = client.joined
                        && client.inventory.screen == inventory::Screen::None
                        && self.within_reach(client.pos, pos);
                    let held = client
                        .inventory
                        .selected_stack()
                        .and_then(|stack| items::info(stack.item));
                    (allowed, held)
                };
                let target = self.world.get_block(x, y, z);
                if let Some(state) = target.filter(|&state| blocks::is_door(state)) {
                    self.use_door(id, pos, state, allowed);
                    return;
                }
                let target = target.filter(|_| allowed);
                if target.is_some_and(blocks::is_bed) {
                    self.use_bed(id, pos);
                    return;
                }
                let client = self.clients.get_mut(&id).unwrap();
                client.inventory_dirty = true;
                let furnace_kind = target.and_then(FurnaceKind::for_block);
                let job_site = target.and_then(JobSite::for_block);
                let held_tool = held.and_then(|item| item.tool).map(|tool| tool.kind);
                let stripped_log = target
                    .filter(|_| held_tool == Some(items::ToolKind::Axe))
                    .and_then(blocks::stripped_log);
                match target {
                    Some(state) if is_storage_container(state) => {
                        self.chests.entry(pos).or_default();
                        let screen = inventory::Screen::Chest { pos };
                        client.inventory.screen = screen;
                        self.refresh_barrel(screen);
                    }
                    _ if let Some(kind) = furnace_kind => {
                        self.furnaces
                            .entry(pos)
                            .or_insert_with(|| furnace::Furnace {
                                kind,
                                ..furnace::Furnace::default()
                            });
                        client.inventory.screen = inventory::Screen::Furnace { pos };
                    }
                    Some(state @ blocks::COMPOSTER..=COMPOST_READY) => {
                        self.use_composter(
                            id,
                            pos,
                            state,
                            held.and_then(|item| item.compost_chance),
                        );
                    }
                    _ if let Some(kind) = job_site => {
                        client.cartography_sent = false;
                        client.inventory.screen = inventory::Screen::JobSite { pos, kind };
                    }
                    Some(blocks::CRAFTING_TABLE) => {
                        client.inventory.screen = inventory::Screen::CraftingTable { pos };
                    }
                    Some(blocks::GRASS_BLOCK | blocks::DIRT)
                        if held_tool == Some(items::ToolKind::Hoe)
                            && self.world.get_block(x, y + 1, z) == Some(blocks::AIR) =>
                    {
                        self.change_block_naturally(pos, blocks::FARMLAND);
                        self.wear_held_item(id);
                    }
                    _ if let Some(state) = stripped_log => {
                        self.change_block_naturally(pos, state);
                        self.wear_held_item(id);
                    }
                    Some(state)
                        if blocks::is_sweet_berry_bush(state)
                            && state >= blocks::SWEET_BERRY_BUSH + 2
                            && !held.is_some_and(|item| {
                                item.name == "bone_meal" && state < blocks::RIPE_SWEET_BERRY_BUSH
                            }) =>
                    {
                        if self.game_mode == GameMode::Survival {
                            let count = (state - blocks::SWEET_BERRY_BUSH - 1) as u8
                                + self.block_drop_random(pos).next_int_bound(2) as u8;
                            self.spawn_block_drop(
                                items::by_name("sweet_berries").unwrap(),
                                count,
                                pos,
                                0.25,
                            );
                        }
                        self.change_block_naturally(pos, blocks::SWEET_BERRY_BUSH + 1);
                    }
                    Some(state) if held.is_some_and(|item| item.name == "bone_meal") => {
                        if self.fertilize(pos, state) {
                            if self.game_mode == GameMode::Survival {
                                self.clients.get_mut(&id).unwrap().inventory.take_selected();
                            }
                        } else {
                            self.stats.packets_rejected += 1;
                        }
                    }
                    _ => self.stats.packets_rejected += 1,
                }
            }
            C2S::CloseInventory => {
                self.return_crafting(id);
            }
            C2S::DropItem { dir } => {
                let client = self.clients.get_mut(&id).unwrap();
                if !client.joined || !dir.iter().all(|v| v.is_finite()) {
                    self.stats.packets_rejected += 1;
                    return;
                }
                if self.next_entity_id == 0 {
                    return;
                }
                let Some(stack) = client.inventory.take_selected_stack() else {
                    return;
                };
                client.inventory_dirty = true;
                let mut pos = client.pos;
                pos[1] += 1.3;
                let mut velocity = dir.map(f64::from);
                let length = (velocity[0] * velocity[0]
                    + velocity[1] * velocity[1]
                    + velocity[2] * velocity[2])
                    .sqrt();
                for v in &mut velocity {
                    *v = *v / length.max(1.0) * 0.3;
                }
                velocity[1] += 0.1;
                self.spawn_item_stack(stack, pos, velocity, 40);
            }
            C2S::Hello {
                protocol,
                view_distance,
            } => {
                if protocol != protocol::PROTOCOL_VERSION {
                    self.stats.packets_rejected += 1;
                    self.protocol_mismatches.insert(id);
                    return;
                }
                let spawn = self.spawn();
                let Some(client) = self.clients.get_mut(&id) else {
                    return;
                };
                if client.joined {
                    return;
                }
                client.joined = true;
                client.view = (view_distance as i32).clamp(2, MAX_VIEW_DISTANCE);
                let welcome = S2C::Welcome {
                    seed: self.seed,
                    game_time: self.game_time,
                    spawn,
                    view_distance: client.view as u8,
                    game_mode: self.game_mode as u8,
                };
                let sender = client.display_name.clone();
                self.outbox.push((id, welcome.encode()));
                self.send_inventory(id);
                self.outbox.push((id, self.weather.packet().encode()));
                self.broadcast_chat(ChatKind::Join, sender, String::new(), Some(id));
            }
            C2S::SelectSlot { slot } => {
                let client = self.clients.get_mut(&id).unwrap();
                let before = client.inventory.selected();
                if !client.joined || client.inventory.select(slot).is_err() {
                    self.stats.packets_rejected += 1;
                } else {
                    client.inventory_dirty |= before != client.inventory.selected();
                }
            }
            C2S::CreativeSetSlot { slot, item, count } => {
                let client = self.clients.get_mut(&id).unwrap();
                let before = client.inventory.clone();
                let stack = (item != 0).then_some(Stack {
                    item,
                    count,
                    damage: 0,
                });
                if !client.joined
                    || self.game_mode != GameMode::Creative
                    || client.inventory.set(slot, stack).is_err()
                {
                    self.stats.packets_rejected += 1;
                    client.inventory_dirty = true;
                }
                client.inventory_dirty |= before != client.inventory;
            }
            C2S::PlayerPos {
                x,
                y,
                z,
                yaw,
                pitch,
            } => {
                self.move_player(id, [x, y, z], Some([yaw, pitch]));
            }
            C2S::Teleport { x, y, z } => {
                self.move_player(id, [x, y, z], None);
            }
            C2S::StopSleeping => self.stop_sleeping(id),
            C2S::SetBlock { x, y, z, state } => {
                if let Some(face) = protocol::spawn_egg_face(state) {
                    if !self.use_spawn_egg(id, [x, y, z], face) {
                        self.stats.packets_rejected += 1;
                        self.correct_block(id, x, y, z);
                    }
                    return;
                }
                let old = self.world.get_block(x, y, z);
                let tall_plant_lower = blocks::tall_plant_is_upper(state) == Some(false);
                let survival_ok = self.game_mode == GameMode::Creative
                    || if state == blocks::AIR {
                        false
                    } else {
                        old.is_some_and(|old| {
                            matches!(old, blocks::AIR | blocks::SHORT_GRASS)
                                || blocks::is_water(old)
                                || blocks::info(old).name == blocks::info(state).name
                        }) && self.clients[&id]
                            .inventory
                            .selected_stack()
                            .and_then(|stack| items::info(stack.item))
                            .and_then(|item| item.block)
                            .is_some_and(|block| {
                                blocks::info(block).name == blocks::info(state).name
                                    || (block == blocks::TORCH
                                        && blocks::torch_face(state).is_some())
                            })
                    };
                if !self.can_edit(id, x, y, z, state)
                    || !survival_ok
                    || (state == blocks::AIR && old.is_some_and(blocks::is_fluid))
                    || (tall_plant_lower
                        && (y == MIN_Y + HEIGHT - 1
                            || !matches!(
                                self.world.get_block(x, y + 1, z),
                                Some(blocks::AIR | blocks::SHORT_GRASS)
                            )))
                {
                    self.stats.packets_rejected += 1;
                    self.correct_block(id, x, y, z);
                    if tall_plant_lower {
                        self.correct_block(id, x, y.saturating_add(1), z);
                    } else if state == blocks::KELP {
                        self.correct_block(id, x, y.saturating_sub(1), z);
                    } else if state == blocks::cave_vine_head() {
                        // The client turns a head above into a body before the server answers.
                        self.correct_block(id, x, y.saturating_add(1), z);
                    }
                    return;
                }
                if blocks::is_bed(state) {
                    self.place_bed(id, [x, y, z], state);
                    return;
                }
                if blocks::is_door(state) {
                    self.place_door(id, [x, y, z], state);
                    return;
                }
                let facing = bed::facing_from_yaw(self.clients[&id].yaw) ^ 1;
                let state = blocks::workstation_for_facing(state, facing);
                if state == blocks::cave_vine_head()
                    && self.get_block(x, y + 1, z) == Some(blocks::cave_vine_head())
                {
                    self.change_block_naturally([x, y + 1, z], blocks::cave_vine_body());
                }
                self.change_block(id, [x, y, z], state, true);
                if tall_plant_lower {
                    self.edit_block(id, [x, y + 1, z], state + 1, false, false, false);
                } else if state == blocks::KELP && self.get_block(x, y - 1, z) == Some(blocks::KELP)
                {
                    self.change_block_naturally([x, y - 1, z], blocks::KELP_PLANT);
                }
            }
        }
    }

    fn change_block(&mut self, id: u32, pos: [i32; 3], state: u16, drops: bool) {
        self.edit_block(id, pos, state, drops, true, true);
    }

    fn edit_block(
        &mut self,
        id: u32,
        [x, y, z]: [i32; 3],
        state: u16,
        drops: bool,
        consume: bool,
        clear_pair: bool,
    ) {
        let Some(old) = self.world.get_block(x, y, z) else {
            return;
        };
        let removing = state == blocks::AIR;
        let state = blocks::replacement_state(old, state);
        if old != state && self.world.set_block(x, y, z, state).is_some() {
            self.drop_block_contents([x, y, z], old);
            if let Some(kind) = FurnaceKind::for_block(state) {
                self.furnaces.insert(
                    [x, y, z],
                    furnace::Furnace {
                        kind,
                        ..furnace::Furnace::default()
                    },
                );
            } else if is_storage_container(state) {
                self.chests.insert([x, y, z], ChestSlots::default());
            }

            self.abort_digs_at([x, y, z]);
            if self.game_mode == GameMode::Survival {
                if drops && (removing || blocks::tall_plant_is_upper(old).is_some()) {
                    let pickaxe = old == blocks::AMETHYST_CLUSTER
                        && self.clients[&id]
                            .inventory
                            .selected_stack()
                            .and_then(|stack| items::info(stack.item))
                            .and_then(|item| item.tool)
                            .is_some_and(|tool| tool.kind == items::ToolKind::Pickaxe);
                    if pickaxe {
                        self.spawn_block_drop(
                            items::by_name("amethyst_shard").unwrap(),
                            4,
                            [x, y, z],
                            0.25,
                        );
                    } else {
                        self.spawn_mining_drops([x, y, z], old, false);
                    }
                }
                if !removing && consume {
                    let client = self.clients.get_mut(&id).unwrap();
                    client.inventory.take_selected();
                    client.inventory_dirty = true;
                }
            }
            if clear_pair && blocks::is_bed(old) {
                self.on_bed_removed([x, y, z], old, false);
            } else if clear_pair && blocks::is_door(old) {
                self.on_door_removed([x, y, z], old, false);
            }
            self.remove_tall_plant_partner([x, y, z], old, false);
            self.finish_block_change([x, y, z], state, false);
            self.harden_concrete_powder([x, y, z], state);
        }
    }

    fn drop_block_contents(&mut self, pos: [i32; 3], old: u16) {
        let screen = if FurnaceKind::for_block(old).is_some() {
            if let Some(furnace) = self.furnaces.remove(&pos) {
                self.drop_container_slots(pos, furnace.slots);
            }
            inventory::Screen::Furnace { pos }
        } else if is_storage_container(old) {
            if let Some(chest) = self.chests.remove(&pos) {
                self.drop_container_slots(pos, chest);
            }
            inventory::Screen::Chest { pos }
        } else {
            return;
        };
        let viewers: Vec<_> = self
            .clients
            .iter()
            .filter_map(|(&id, client)| (client.inventory.screen == screen).then_some(id))
            .collect();
        for id in viewers {
            self.return_crafting(id);
        }
    }

    fn drop_container_slots(
        &mut self,
        [x, y, z]: [i32; 3],
        slots: impl IntoIterator<Item = Option<Stack>>,
    ) {
        for stack in slots.into_iter().flatten() {
            self.spawn_item_stack(
                stack,
                [x as f64 + 0.5, y as f64 + 0.25, z as f64 + 0.5],
                [0.0, 0.1, 0.0],
                10,
            );
        }
    }

    /// Break a block as a survival dig would, including its container contents,
    /// without taking an item from a player's hand.
    fn break_exploded_block(&mut self, [x, y, z]: [i32; 3], drops: bool) {
        let Some(old) = self
            .world
            .get_block(x, y, z)
            .filter(|&old| old != blocks::AIR)
        else {
            return;
        };
        let state = blocks::replacement_state(old, blocks::AIR);
        self.world.set_block(x, y, z, state);
        self.drop_block_contents([x, y, z], old);
        self.abort_digs_at([x, y, z]);
        // A tall plant uses its usual harvest once when either half is destroyed.
        let drops = if blocks::tall_plant_is_upper(old).is_some() {
            self.game_mode == GameMode::Survival
        } else {
            drops
        };
        if drops {
            self.spawn_mining_drops([x, y, z], old, true);
        }
        if blocks::is_bed(old) {
            self.on_bed_removed([x, y, z], old, true);
        } else if blocks::is_door(old) {
            self.on_door_removed([x, y, z], old, true);
        }
        self.remove_tall_plant_partner([x, y, z], old, true);
        self.finish_block_change([x, y, z], state, true);
    }

    fn remove_tall_plant_partner(&mut self, [x, y, z]: [i32; 3], old: u16, exploded: bool) {
        let Some(upper) = blocks::tall_plant_is_upper(old) else {
            return;
        };
        let (partner_y, partner_state) = if upper {
            (y - 1, old - 1)
        } else {
            (y + 1, old + 1)
        };
        if self.world.get_block(x, partner_y, z) == Some(partner_state) {
            self.world.set_block(x, partner_y, z, blocks::AIR);
            let partner = [x, partner_y, z];
            self.abort_digs_at(partner);
            self.finish_block_change(partner, blocks::AIR, exploded);
        }
    }

    fn finish_block_change(&mut self, [x, y, z]: [i32; 3], state: u16, exploded: bool) {
        self.on_workplace_block_changed([x, y, z], state);
        self.stats.blocks_changed += 1;
        self.broadcast_block(x, y, z, state);
        self.schedule_fluid_neighbors([x, y, z], state);
        self.schedule_falling_blocks([x, y, z], state);
        self.check_plant_above([x, y, z], state, exploded);
        self.check_hanging_below([x, y, z], exploded);
        self.check_vines_supported_by([x, y, z], state, exploded);
        self.check_attachments_supported_by([x, y, z], exploded);
        if let Some(door) = self.world.get_block(x, y + 1, z).filter(|&above| {
            matches!(blocks::door_facing_half_open(above), Some((_, false, _)))
                && !self.world.has_full_face([x, y, z], 1)
        }) {
            self.break_unsupported_block([x, y + 1, z], door, exploded);
        }
        for [dx, _, dz] in blocks::FACE_NORMALS[2..].iter().copied() {
            let neighbor = [x + dx, y, z + dz];
            let neighbor_state = self.world.get_block(x + dx, y, z + dz);
            if blocks::is_solid(state) && neighbor_state == Some(blocks::CACTUS) {
                self.break_unsupported_block(neighbor, blocks::CACTUS, exploded);
            }
            if !blocks::is_water(state)
                && neighbor_state != Some(blocks::SUGAR_CANE)
                && self.world.get_block(x + dx, y + 1, z + dz) == Some(blocks::SUGAR_CANE)
                && self.sugar_cane_water_support(neighbor) == Some(false)
            {
                self.break_unsupported_block([x + dx, y + 1, z + dz], blocks::SUGAR_CANE, exploded);
            }
            // A horizontal neighbor can change a stair's corner geometry.
            if neighbor_state.is_some_and(|s| blocks::info(s).model == blocks::Model::Stairs) {
                self.check_attachments_supported_by(neighbor, exploded);
            }
        }
    }

    fn vine_side_support(&self, [x, y, z]: [i32; 3], face: usize) -> Option<bool> {
        let [dx, _, dz] = blocks::FACE_NORMALS[face];
        self.world
            .get_block(x + dx, y, z + dz)
            .map(blocks::supports_vine)
    }

    fn check_hanging_below(&mut self, [x, y, z]: [i32; 3], exploded: bool) {
        let Some(below) = self.world.get_block(x, y - 1, z) else {
            return;
        };
        let above = self.world.get_block(x, y, z).unwrap_or(blocks::AIR);
        let supported = if below == blocks::pointed_dripstone_down() {
            blocks::pointed_dripstone_supported(below, above)
        } else if blocks::is_cave_vine(below) {
            blocks::cave_vine_supported_by(above)
        } else {
            return;
        };
        if !supported {
            self.break_unsupported_block([x, y - 1, z], below, exploded);
        }
    }

    fn check_vines_supported_by(&mut self, [x, y, z]: [i32; 3], state: u16, exploded: bool) {
        if !blocks::supports_vine(state) {
            for (face, [dx, _, dz]) in blocks::FACE_NORMALS.iter().copied().enumerate().skip(2) {
                let pos = [x - dx, y, z - dz];
                if let Some(vine) = self.world.get_block(pos[0], y, pos[2]) {
                    if blocks::vine_face(vine) == Some(face)
                        && self.world.get_block(pos[0], y + 1, pos[2]) != Some(vine)
                    {
                        self.break_unsupported_block(pos, vine, exploded);
                    }
                }
            }
        }
        if let Some(vine) = self
            .world
            .get_block(x, y - 1, z)
            .filter(|&vine| vine != state)
        {
            let pos = [x, y - 1, z];
            if let Some(face) = blocks::vine_face(vine) {
                // A side support in an unloaded chunk cannot be checked yet.
                if self.vine_side_support(pos, face) == Some(false) {
                    self.break_unsupported_block(pos, vine, exploded);
                }
            }
        }
    }

    fn check_attachments_supported_by(&mut self, [x, y, z]: [i32; 3], exploded: bool) {
        for (face, [dx, dy, dz]) in blocks::FACE_NORMALS.into_iter().enumerate() {
            let pos = [x + dx, y + dy, z + dz];
            let Some(attached) = self.world.get_block(pos[0], pos[1], pos[2]) else {
                continue;
            };
            if blocks::attachment_face(attached) == Some(face)
                && !self.world.has_full_face([x, y, z], face)
            {
                self.break_unsupported_block(pos, attached, exploded);
            }
        }
    }

    fn block_drop_random(&self, pos: [i32; 3]) -> jmath::JavaRandom {
        let mut hash = Fnv64::new();
        hash.bytes(&self.seed.to_be_bytes());
        hash.bytes(&self.game_time.to_be_bytes());
        for axis in pos {
            hash.bytes(&axis.to_be_bytes());
        }
        jmath::JavaRandom::new(jmath::mix_stafford13(hash.finish()) as i64)
    }

    fn spawn_mining_drops(&mut self, pos: [i32; 3], state: u16, exploded: bool) {
        self.spawn_mining_drops_at_height(pos, state, exploded, 0.25);
    }

    fn spawn_mining_drops_at_height(
        &mut self,
        pos: [i32; 3],
        state: u16,
        exploded: bool,
        height: f64,
    ) {
        let mut blast_random = exploded.then(|| self.block_drop_random(pos));
        let loot = items::block_loot(state);
        if blocks::has_grass_seed_drops(state) {
            if let Some(item) = grass_seed_drop(self.block_drop_random(pos)) {
                self.spawn_block_drop_with_random(item, 1, pos, height, blast_random.as_mut());
            }
        } else if !loot.is_empty() {
            let mut random = self.block_drop_random(pos);
            for &(item, min, max) in loot {
                let count = min + random.next_int_bound(i32::from(max) - i32::from(min) + 1) as u8;
                if count != 0 {
                    self.spawn_block_drop_with_random(
                        item,
                        count,
                        pos,
                        height,
                        blast_random.as_mut(),
                    );
                }
            }
        } else if let Some(mut item) = items::mining_drop(state) {
            let count = match state {
                blocks::AMETHYST_CLUSTER => 2,
                state if blocks::is_sweet_berry_bush(state) => {
                    (state - blocks::SWEET_BERRY_BUSH - 1) as u8
                }
                blocks::RIPE_WHEAT | RIPE_BEETROOTS => {
                    let produce = if state == blocks::RIPE_WHEAT {
                        "wheat"
                    } else {
                        "beetroot"
                    };
                    self.spawn_block_drop_with_random(
                        items::by_name(produce).unwrap(),
                        1,
                        pos,
                        height,
                        blast_random.as_mut(),
                    );
                    1 + self.block_drop_random(pos).next_int_bound(2) as u8
                }
                RIPE_CARROTS | RIPE_POTATOES => {
                    2 + self.block_drop_random(pos).next_int_bound(3) as u8
                }
                blocks::MELON => {
                    item = items::by_name("melon_slice").unwrap();
                    3 + self.block_drop_random(pos).next_int_bound(3) as u8
                }
                blocks::OAK_LEAVES
                    if blast_random.as_mut().map_or_else(
                        || self.leaf_drops_apple(),
                        |roll| roll.next_int_bound(10) == 0,
                    ) =>
                {
                    item = items::by_name("apple").unwrap();
                    1
                }
                _ => 1,
            };
            self.spawn_block_drop_with_random(item, count, pos, height, blast_random.as_mut());
        }
    }

    fn leaf_drops_apple(&self) -> bool {
        let mut roll =
            jmath::JavaRandom::new(self.seed ^ 0x0061_7070_6c65 ^ self.next_entity_id as i64);
        roll.next_int_bound(10) == 0
    }

    fn spawn_block_drop(&mut self, item: u16, count: u8, pos: [i32; 3], height: f64) {
        self.spawn_block_drop_with_random(item, count, pos, height, None);
    }

    fn spawn_block_drop_with_random(
        &mut self,
        item: u16,
        count: u8,
        [x, y, z]: [i32; 3],
        height: f64,
        random: Option<&mut jmath::JavaRandom>,
    ) {
        let mut legacy_random;
        let random = match random {
            Some(random) => random,
            None => {
                legacy_random =
                    jmath::JavaRandom::new(self.seed.wrapping_add(self.next_entity_id as i64));
                &mut legacy_random
            }
        };
        let velocity = [
            random.next_double() * 0.1 - 0.05,
            0.1,
            random.next_double() * 0.1 - 0.05,
        ];
        self.spawn_item(
            item,
            count,
            [x as f64 + 0.5, y as f64 + height, z as f64 + 0.5],
            velocity,
            10,
        );
    }

    fn abort_digs_at(&mut self, pos: [i32; 3]) {
        let miners: Vec<_> = self
            .clients
            .iter()
            .filter(|(_, c)| c.dig.is_some_and(|dig| dig.pos == pos))
            .map(|(&id, _)| id)
            .collect();
        for miner in miners {
            self.abort_dig(miner);
        }
    }

    fn abort_dig(&mut self, id: u32) {
        if let Some(dig) = self.clients.get_mut(&id).and_then(|c| c.dig.take()) {
            self.dig_updates.insert((id, dig.pos), 255);
        }
    }

    fn wear_held_item(&mut self, id: u32) {
        if self.game_mode != GameMode::Survival {
            return;
        }
        let client = self.clients.get_mut(&id).unwrap();
        if let Some(broken) = client.inventory.wear_selected() {
            client.inventory_dirty = true;
            if broken {
                client.health.cancel_using_item();
                self.abort_dig(id);
                self.outbox.push((id, S2C::ToolBreak.encode()));
            }
        }
    }

    fn mob_in_reach(&self, player: u32, id: u32) -> Option<&mob::Mob> {
        let client = &self.clients[&player];
        let mob = self.mobs.get(&id)?;
        (client.joined
            && !client.health.vitals.dead
            && self.world.chunks.contains_key(&mob.chunk())
            && mob.within_attack_reach(client.pos))
        .then_some(mob)
    }

    fn attack(&mut self, attacker: u32, id: u32) {
        if self
            .mob_in_reach(attacker, id)
            .is_none_or(|mob| mob.hurt_ticks != 0)
        {
            return;
        }
        let client = self.clients.get_mut(&attacker).unwrap();
        let mob = self.mobs.get_mut(&id).unwrap();

        let damage = client.attack_damage();
        let health_before = mob.health;
        mob.hurt(
            &self.world,
            damage,
            (client.pos, client.yaw),
            self.seed,
            id,
            self.game_time,
        );
        let landed = mob.health < health_before;
        if self.game_mode == GameMode::Survival {
            client.health.add_exhaustion(40);
        }
        if landed {
            self.wear_held_item(attacker);
        }
        self.finish_mob_hit(id);
    }

    fn attack_player(&mut self, attacker: u32, target: u32) {
        let source = &self.clients[&attacker];
        if self.game_mode != GameMode::Survival
            || !source.joined
            || attacker == target
            || !self.clients.get(&target).is_some_and(|victim| {
                victim.joined
                    && !victim.health.vitals.dead
                    && within_attack_reach(source.pos, physics::Player::new(victim.pos).bounds())
            })
        {
            self.stats.packets_rejected += 1;
            return;
        }
        let damage = source.attack_damage();
        let velocity = mob::player_knockback(source.pos, self.clients[&target].pos);
        let victim = self.clients.get_mut(&target).unwrap();
        if victim.damage_from_player(damage, DeathCause::Player, target, &mut self.outbox) {
            let attacker_name = self.clients[&attacker].display_name.clone();
            let dead = self.clients[&target].health.vitals.dead;
            self.finish_pvp_hit(target, &attacker_name, velocity, dead);
            self.clients
                .get_mut(&attacker)
                .unwrap()
                .health
                .add_exhaustion(40);
            self.wear_held_item(attacker);
        }
    }

    fn finish_pvp_hit(&mut self, id: u32, attacker_name: &str, velocity: [f64; 3], dead: bool) {
        if dead {
            let victim_name = &self.clients[&id].display_name;
            self.broadcast_chat(
                ChatKind::System,
                String::new(),
                format!("{victim_name} は {attacker_name} に倒された"),
                None,
            );
            self.finish_player_death(id);
        } else if !self.clients[&id].health.vitals.dead {
            self.outbox
                .push((id, S2C::PlayerKnockback { velocity }.encode()));
        }
    }

    fn finish_mob_hit(&mut self, id: u32) {
        if self.mobs[&id].health == 0 {
            let mob = self.mobs.remove(&id).unwrap();
            self.drop_mob_loot(id, mob, false);
        } else {
            self.send_mob_hurt(id);
        }
    }

    fn send_mob_hurt(&mut self, id: u32) {
        let packet = S2C::MobHurt { id }.encode();
        for (&viewer, client) in &self.clients {
            if client.visible_mobs.contains_key(&id) {
                self.outbox.push((viewer, packet.clone()));
            }
        }
    }

    fn add_mining_exhaustion(&mut self, id: u32) {
        let health = &mut self.clients.get_mut(&id).unwrap().health;
        if self.game_mode == GameMode::Survival && !health.vitals.dead {
            health.add_exhaustion(20);
        }
    }

    fn tick_digs(&mut self) {
        let digs: Vec<_> = self
            .clients
            .iter()
            .filter_map(|(&id, c)| c.dig.map(|d| (id, d)))
            .collect();
        for (id, dig) in digs {
            let [x, y, z] = dig.pos;
            if self.world.get_block(x, y, z) != Some(dig.state)
                || !self.can_edit(id, x, y, z, blocks::AIR)
            {
                self.abort_dig(id);
                continue;
            }
            let elapsed = self.game_time - dig.start;
            if elapsed >= i64::from(dig.ticks) {
                self.change_block(id, [x, y, z], blocks::AIR, dig.drops);
                self.wear_held_item(id);
                self.add_mining_exhaustion(id);
                self.abort_dig(id);
            } else {
                let stage = ((elapsed * 10 / i64::from(dig.ticks)).min(9)) as u8;
                if dig.stage != Some(stage) {
                    self.clients
                        .get_mut(&id)
                        .unwrap()
                        .dig
                        .as_mut()
                        .unwrap()
                        .stage = Some(stage);
                    self.dig_updates.insert((id, dig.pos), stage);
                }
            }
        }
    }

    fn flush_digs(&mut self) {
        for ((player, [x, y, z]), stage) in std::mem::take(&mut self.dig_updates) {
            let bytes = S2C::DigProgress {
                player,
                x,
                y,
                z,
                stage,
            }
            .encode();
            for (&id, c) in &self.clients {
                if id != player && c.joined && c.sent.contains(&(x >> 4, z >> 4)) {
                    self.outbox.push((id, bytes.clone()));
                }
            }
        }
    }

    fn respawn(&mut self, id: u32) {
        if !self
            .clients
            .get(&id)
            .is_some_and(|client| client.joined && client.health.vitals.dead)
        {
            self.stats.packets_rejected += 1;
            return;
        }
        let spawn = self.resolve_respawn(id);
        let client = self.clients.get_mut(&id).unwrap();
        let last_sent = client.health.last_sent;
        client.health = health::Health::new(protocol::PlayerVitals::default(), spawn[1]);
        client.health.last_sent = last_sent;
        client.sleep = None;
        client.pending_wake = false;
        client.relocate(spawn, self.game_time);
        self.correct_position(id);
    }

    fn correct_position(&mut self, id: u32) {
        let [x, y, z] = self.clients[&id].pos;
        self.outbox
            .push((id, S2C::PlayerCorrect { x, y, z }.encode()));
    }

    fn move_player(&mut self, id: u32, pos: [f64; 3], view: Option<[f32; 2]>) {
        let Some(client) = self.clients.get_mut(&id) else {
            return;
        };
        if !client.joined {
            self.stats.packets_rejected += 1;
            return;
        }
        let elapsed = (self.game_time - client.budget_tick).max(0) as f64;
        client.budget_tick = self.game_time;
        client.horizontal_budget = (client.horizontal_budget + elapsed * HORIZONTAL_PER_TICK)
            .min(HORIZONTAL_PER_TICK * MOVEMENT_RESERVE);
        client.vertical_budget = (client.vertical_budget + elapsed * VERTICAL_PER_TICK)
            .min(VERTICAL_PER_TICK * MOVEMENT_RESERVE);
        let delta = std::array::from_fn::<_, 3, _>(|a| pos[a] - client.pos[a]);
        let horizontal = (delta[0] * delta[0] + delta[2] * delta[2]).sqrt();
        let vertical = delta[1].abs();
        // Bound Y too: collision cell iteration must remain finite and bounded.
        let finite = valid_position(pos);
        let survival = self.game_mode == GameMode::Survival;
        if finite && view.is_none() && client.allow_teleport {
            client.relocate(pos, self.game_time);
            if bed::left_bed(client, pos) {
                client.sleep = None;
                client.pending_wake = true;
            }
            return;
        }
        if let Some([yaw, pitch]) = view.filter(|_| {
            finite && horizontal <= client.horizontal_budget && vertical <= client.vertical_budget
        }) {
            let movement = if survival {
                client
                    .survival_movement
                    .advance(&self.world, client.pos, pos, self.game_time)
            } else {
                Some(client.survival_movement)
            };
            if let Some(movement) =
                movement.filter(|_| movement_clear(&self.world, client.pos, pos))
            {
                let prev = client.pos;
                client.pos = pos;
                if yaw.is_finite() {
                    client.yaw = yaw;
                }
                if pitch.is_finite() {
                    client.pitch = pitch.clamp(-90.0, 90.0);
                }
                client.accepted_tick = self.game_time;
                client.horizontal_budget -= horizontal;
                client.vertical_budget -= vertical;
                client.survival_movement = movement;
                if survival {
                    client.health.observe_fall(&self.world, prev, pos);
                    client.health.walk(horizontal);
                }
                if bed::left_bed(client, pos) {
                    client.sleep = None;
                    client.pending_wake = true;
                }
                return;
            }
        }

        self.stats.packets_rejected += 1;
        self.stats.positions_rejected += 1;
        if client.correction_tick != Some(self.game_time) {
            client.correction_tick = Some(self.game_time);
            self.correct_position(id);
        }
    }

    fn within_reach(&self, player: [f64; 3], [x, y, z]: [i32; 3]) -> bool {
        let dx = x as f64 + 0.5 - player[0];
        let dy = y as f64 + 0.5 - player[1];
        let dz = z as f64 + 0.5 - player[2];
        dx * dx + dy * dy + dz * dz <= MAX_REACH * MAX_REACH
    }

    fn container_screen_valid(&self, client: &Client) -> bool {
        match client.inventory.screen {
            inventory::Screen::None => true,
            inventory::Screen::Trading {
                mob, profession, ..
            } => self.trading_valid(client, mob, profession),
            inventory::Screen::Chest { pos: [x, y, z] } => {
                self.world
                    .get_block(x, y, z)
                    .is_some_and(is_storage_container)
                    && self.within_reach(client.pos, [x, y, z])
            }
            inventory::Screen::Furnace { pos: [x, y, z] } => {
                self.furnaces.get(&[x, y, z]).is_some_and(|f| {
                    self.world
                        .get_block(x, y, z)
                        .and_then(FurnaceKind::for_block)
                        == Some(f.kind)
                }) && self.within_reach(client.pos, [x, y, z])
            }
            inventory::Screen::CraftingTable { pos: [x, y, z] } => {
                self.world.get_block(x, y, z) == Some(blocks::CRAFTING_TABLE)
                    && self.within_reach(client.pos, [x, y, z])
            }
            inventory::Screen::JobSite {
                pos: [x, y, z],
                kind,
            } => {
                self.world.get_block(x, y, z).and_then(JobSite::for_block) == Some(kind)
                    && self.within_reach(client.pos, [x, y, z])
            }
        }
    }

    fn lectern_bookshelves(&self, screen: inventory::Screen) -> u16 {
        let inventory::Screen::JobSite {
            kind: JobSite::Lectern,
            pos: [x, y, z],
        } = screen
        else {
            return 0;
        };
        let mut count = 0;
        for dz in -2..=2 {
            for dx in -2..=2 {
                for dy in -2..=2 {
                    if self.get_block(x + dx, y + dy, z + dz) == Some(blocks::BOOKSHELF) {
                        count += 1;
                        if count == 15 {
                            return count;
                        }
                    }
                }
            }
        }
        count
    }

    fn lectern_preview_changed(&self, client: &Client) -> bool {
        let screen = client.inventory.screen;
        matches!(
            screen,
            inventory::Screen::JobSite {
                kind: JobSite::Lectern,
                ..
            }
        ) && client.inventory.table[0].is_some()
            && client.inventory.job_result(
                JobSite::Lectern,
                self.game_time,
                self.lectern_bookshelves(screen),
            ) != client.lectern_preview
    }

    fn container_changed(&mut self, pos: [i32; 3], screen: inventory::Screen) {
        if let Some(c) = self.world.chunks.get_mut(&(pos[0] >> 4, pos[2] >> 4)) {
            c.dirty = true;
        }
        for c in self.clients.values_mut() {
            if c.inventory.screen == screen {
                c.inventory_dirty = true;
            }
        }
    }
    fn tick_furnaces(&mut self) {
        let mut changed = Vec::new();
        let clients = &self.clients;
        for (&pos, f) in &mut self.furnaces {
            if !players_keep_chunk(clients, pos[0] >> 4, pos[2] >> 4) {
                continue;
            }
            let before = f.clone();
            f.tick();
            if *f != before {
                let lit = (f.kind != FurnaceKind::Furnace && (before.burn == 0) != (f.burn == 0))
                    .then_some(f.burn != 0);
                changed.push((pos, lit));
            }
        }
        for (pos @ [x, y, z], lit) in changed {
            self.container_changed(pos, inventory::Screen::Furnace { pos });
            if let Some(lit) = lit {
                if let Some(state) = self.get_block(x, y, z) {
                    self.set_workstation_state(pos, (state & !1) | u16::from(lit));
                }
            }
        }
    }
    fn tick_screens(&mut self) {
        let close: Vec<_> = self
            .clients
            .iter()
            .filter_map(|(&id, c)| (!self.container_screen_valid(c)).then_some(id))
            .collect();
        for id in close {
            self.return_crafting(id);
        }
    }

    fn edit_target(&self, client: &Client, [x, y, z]: [i32; 3]) -> Option<u16> {
        if !client.joined
            || !(MIN_Y..MIN_Y + HEIGHT).contains(&y)
            || !client.sent.contains(&(x >> 4, z >> 4))
            || !self.within_reach(client.pos, [x, y, z])
        {
            return None;
        }
        self.world.get_block(x, y, z)
    }

    fn can_edit(&self, id: u32, x: i32, y: i32, z: i32, state: u16) -> bool {
        let Some(old) = self
            .clients
            .get(&id)
            .filter(|_| blocks::is_valid(state))
            .and_then(|client| self.edit_target(client, [x, y, z]))
        else {
            return false;
        };
        if let Some(face) = blocks::attachment_face(state) {
            let [dx, dy, dz] = blocks::FACE_NORMALS[face];
            return (matches!(old, blocks::AIR | blocks::SHORT_GRASS) || blocks::is_water(old))
                && self.world.has_full_face([x - dx, y - dy, z - dz], face);
        }
        if let Some(face) = blocks::vine_face(state) {
            return old == blocks::AIR
                && (self.world.get_block(x, y + 1, z) == Some(state)
                    || self.vine_side_support([x, y, z], face) == Some(true));
        }
        if state == blocks::pointed_dripstone_down() {
            let above = self.world.get_block(x, y + 1, z).unwrap_or(blocks::AIR);
            return old == blocks::AIR && blocks::pointed_dripstone_supported(state, above);
        }
        if blocks::is_cave_vine(state) {
            let above = self.world.get_block(x, y + 1, z).unwrap_or(blocks::AIR);
            return old == blocks::AIR
                && state == blocks::cave_vine_head()
                && blocks::cave_vine_can_hang_from(above);
        }
        let below = self.world.get_block(x, y - 1, z).unwrap_or(blocks::AIR);
        blocks::can_place(old, state, below) && self.plant_neighbors_allow([x, y, z], state, below)
    }

    // A missing neighbor leaves support unknown unless another neighbor supplies water.
    fn sugar_cane_water_support(&self, [x, y, z]: [i32; 3]) -> Option<bool> {
        let mut support = Some(false);
        for &[dx, _, dz] in &blocks::FACE_NORMALS[2..] {
            match self.world.get_block(x + dx, y, z + dz) {
                Some(state) if blocks::is_water(state) => return Some(true),
                None => support = None,
                _ => {}
            }
        }
        support
    }

    fn plant_neighbors_allow(&self, [x, y, z]: [i32; 3], state: u16, below: u16) -> bool {
        match state {
            blocks::CACTUS => blocks::FACE_NORMALS[2..].iter().all(|&[dx, _, dz]| {
                !self
                    .world
                    .get_block(x + dx, y, z + dz)
                    .is_some_and(blocks::is_solid)
            }),
            blocks::SUGAR_CANE => {
                below == blocks::SUGAR_CANE
                    || self.sugar_cane_water_support([x, y - 1, z]) == Some(true)
            }
            _ => true,
        }
    }

    fn correct_block(&mut self, id: u32, x: i32, y: i32, z: i32) {
        let (joined, sent) = match self.clients.get(&id) {
            Some(client) => (client.joined, client.sent.contains(&(x >> 4, z >> 4))),
            None => return,
        };
        if !joined || !sent || !(MIN_Y..MIN_Y + HEIGHT).contains(&y) {
            return;
        }
        if let Some(state) = self.world.get_block(x, y, z) {
            self.outbox
                .push((id, S2C::BlockUpdate { x, y, z, state }.encode()));
            self.stats.edits_corrected += 1;
        }
    }

    fn broadcast_block(&mut self, x: i32, y: i32, z: i32, state: u16) {
        let bytes = S2C::BlockUpdate { x, y, z, state }.encode();
        let chunk = (x >> 4, z >> 4);
        for (id, client) in &self.clients {
            if client.sent.contains(&chunk) {
                self.outbox.push((*id, bytes.clone()));
            }
        }
    }

    /// Makes sure the chunk is in memory. Returns false while it is still
    /// being fetched from storage or generated by the host.
    fn ensure_chunk(&mut self, c: ChunkPos) -> bool {
        if self.world.chunks.contains_key(&c) {
            return true;
        }
        if self.stored.contains(&c) {
            if self.requested.insert(c) {
                self.requests.push(c);
            }
            return false;
        }
        if self.max_generation_in_flight != 0 {
            if self.generating.len() < self.max_generation_in_flight && self.generating.insert(c) {
                self.generation_requests.push(c);
            }
            return false;
        }
        self.generate_now(c.0, c.1);
        true
    }

    /// Zero disables external generation. Existing requests can still be delivered.
    pub fn set_external_generation(&mut self, max_in_flight: usize) {
        self.max_generation_in_flight = max_in_flight;
    }

    /// Draining the queue does not release in-flight slots.
    pub fn take_generation_requests(&mut self) -> Vec<ChunkPos> {
        std::mem::take(&mut self.generation_requests)
    }

    fn finish_generation_request(&mut self, c: ChunkPos) {
        self.generating.remove(&c);
        self.generation_requests.retain(|&queued| queued != c);
    }

    /// Accept generated bytes, or synchronously regenerate corrupt input.
    /// Unrequested results are ignored; loaded or stored chunks are never overwritten.
    pub fn deliver_generated(&mut self, cx: i32, cz: i32, bytes: &[u8]) -> bool {
        let c = (cx, cz);
        if !self.generating.contains(&c) {
            return false;
        }
        self.finish_generation_request(c);
        if self.world.chunks.contains_key(&c) || self.stored.contains(&c) {
            return false;
        }
        match Self::read_saved_chunk(cx, cz, bytes) {
            Ok(SavedChunk {
                chunk,
                furnaces,
                chests,
                ..
            }) => {
                self.furnaces.extend(furnaces);
                self.chests.extend(chests);
                self.insert_generated_chunk(chunk);
                self.stats.chunks_generated_externally += 1;
                true
            }
            Err(_) => {
                self.generate_now(cx, cz);
                false
            }
        }
    }

    /// Synchronous fallback for unsaved chunks; also completes any external request.
    pub fn generate_now(&mut self, cx: i32, cz: i32) {
        let c = (cx, cz);
        self.finish_generation_request(c);
        if self.world.chunks.contains_key(&c) || self.stored.contains(&c) {
            return;
        }
        let chunk = match &self.terrain {
            Some(terrain) => terrain.generate(c.0, c.1),
            None => worldgen::generate(self.generator, self.seed, c.0, c.1),
        };
        self.insert_generated_chunk(chunk);
    }

    fn insert_generated_chunk(&mut self, chunk: Chunk) {
        let (cx, cz) = (chunk.cx, chunk.cz);
        self.fill_generated_chests(&chunk);
        self.world.insert_chunk(chunk);
        self.spawn_generated_villagers(cx, cz);
        self.stats.chunks_generated += 1;
    }

    fn fill_generated_chests(&mut self, chunk: &Chunk) {
        if !self.generator.has_villages() {
            return;
        }
        let terrain = self.terrain.as_ref().unwrap();
        for (sy, section) in chunk.sections.iter().enumerate() {
            if !section.states.may_contain(blocks::CHEST) {
                continue;
            }
            for index in 0..world::palette::SIZE {
                if section.states.get(index) != blocks::CHEST {
                    continue;
                }
                let pos = [
                    (chunk.cx << 4) | (index as i32 & 15),
                    MIN_Y + (sy * 16 + (index >> 8)) as i32,
                    (chunk.cz << 4) | ((index as i32 >> 4) & 15),
                ];
                self.chests.entry(pos).or_insert_with(|| {
                    let mut slots = ChestSlots::default();
                    for (slot, name, count) in terrain.chest_loot(pos) {
                        let item = items::by_name(name).expect("village loot item must exist");
                        slots[slot] = Some(Stack {
                            item,
                            count,
                            damage: 0,
                        });
                    }
                    slots
                });
            }
        }
    }

    fn stream_chunks(&mut self) {
        let ids: Vec<u32> = self.clients.keys().copied().collect();

        // Forget chunks that left the view.
        for id in &ids {
            let client = self.clients.get_mut(id).unwrap();
            if !client.joined {
                continue;
            }
            let gone: Vec<ChunkPos> = client
                .sent
                .iter()
                .copied()
                .filter(|c| !client.in_view(*c))
                .collect();
            for c in gone {
                client.sent.remove(&c);
                self.outbox
                    .push((*id, S2C::UnloadChunk { cx: c.0, cz: c.1 }.encode()));
            }
        }

        // Send missing chunks, nearest first. The starting client rotates every
        // tick so nobody is starved when the shared budget runs out.
        let mut budget = CHUNK_SENDS_PER_TICK;
        let first = if ids.is_empty() {
            0
        } else {
            self.game_time as usize % ids.len()
        };
        for k in 0..ids.len() {
            if budget == 0 {
                break;
            }
            let id = &ids[(first + k) % ids.len()];
            let client = &self.clients[id];
            if !client.joined {
                continue;
            }
            let (cx, cz) = client.center();
            let view = client.view;
            let mut missing: Vec<(i32, ChunkPos)> = Vec::new();
            for dz in -view..=view {
                for dx in -view..=view {
                    let c = (cx + dx, cz + dz);
                    if !client.sent.contains(&c) {
                        missing.push((dx * dx + dz * dz, c));
                    }
                }
            }
            // The distance ties are broken by coordinate, so the order is total.
            missing.sort();
            let mut sent = 0;
            for (_, c) in missing {
                if budget == 0 || sent == CHUNK_SENDS_PER_CLIENT {
                    break;
                }
                if !self.ensure_chunk(c) {
                    continue;
                }
                let data = self.world.chunks[&c].to_bytes();
                self.outbox.push((
                    *id,
                    S2C::ChunkData {
                        cx: c.0,
                        cz: c.1,
                        data,
                    }
                    .encode(),
                ));
                self.clients.get_mut(id).unwrap().sent.insert(c);
                budget -= 1;
                sent += 1;
            }
        }
    }

    fn unload_far_chunks(&mut self) {
        let mut removed = Vec::new();
        let mut waiting_for_save = Vec::new();
        for (&(cx, cz), chunk) in &self.world.chunks {
            let c = (cx, cz);
            if players_keep_chunk(&self.clients, cx, cz) {
                continue;
            }
            if self.entity_changes.contains(&c) || self.entity_dirty.contains(&c) {
                if self.entity_unloads.insert(c) && !chunk.dirty {
                    waiting_for_save.push(c);
                }
                self.entity_dirty.insert(c);
            } else if !chunk.dirty {
                removed.push(c);
            }
        }
        // Transient entities in otherwise unloadable chunks despawn on schedule.
        if !waiting_for_save.is_empty() {
            self.mobs.retain(|_, mob| {
                mob.is_persistent() || waiting_for_save.binary_search(&mob.chunk()).is_err()
            });
            self.arrows
                .retain(|_, arrow| waiting_for_save.binary_search(&arrow.chunk()).is_err());
            self.eggs
                .retain(|_, egg| waiting_for_save.binary_search(&egg.chunk()).is_err());
            self.bobbers
                .retain(|_, bobber| waiting_for_save.binary_search(&bobber.chunk()).is_err());
        }
        self.unload_chunks(&removed);
    }

    fn unload_chunks(&mut self, removed: &[ChunkPos]) {
        if !removed.is_empty() {
            let keep = |[x, _, z]: [i32; 3]| removed.binary_search(&(x >> 4, z >> 4)).is_err();
            self.scheduled_blocks.retain(|&(_, pos)| keep(pos));
            self.scheduled_block_times.retain(|&pos, _| keep(pos));
        }
        for &(cx, cz) in removed {
            self.forget_villager_chunk((cx, cz));
            self.world.remove_chunk(cx, cz);
            self.furnaces
                .retain(|p, _| (p[0] >> 4, p[2] >> 4) != (cx, cz));
            self.chests
                .retain(|p, _| (p[0] >> 4, p[2] >> 4) != (cx, cz));
            self.entities.retain(|_, e| e.chunk() != (cx, cz));
            self.mobs.retain(|_, mob| mob.chunk() != (cx, cz));
            self.arrows.retain(|_, arrow| arrow.chunk() != (cx, cz));
            self.eggs.retain(|_, egg| egg.chunk() != (cx, cz));
            self.bobbers.retain(|_, bobber| bobber.chunk() != (cx, cz));
        }
    }

    pub fn take_outbox(&mut self) -> Vec<(u32, Vec<u8>)> {
        std::mem::take(&mut self.outbox)
    }

    /// Connection IDs to close for a protocol mismatch, independent of game state.
    pub fn take_protocol_mismatches(&mut self) -> BTreeSet<u32> {
        std::mem::take(&mut self.protocol_mismatches)
    }

    // ---- storage -----------------------------------------------------------

    /// Tells the core which chunks the host has saved. Call once at startup.
    pub fn set_stored(&mut self, coords: impl IntoIterator<Item = ChunkPos>) {
        self.stored = coords.into_iter().collect();
    }

    /// Chunks the core wants loaded. Answer each with `load_chunk`.
    pub fn take_requests(&mut self) -> Vec<ChunkPos> {
        std::mem::take(&mut self.requests)
    }

    /// Delivers a stored chunk. Corrupt data is discarded and the chunk is
    /// regenerated from the seed instead. Returns whether the bytes were used.
    pub fn load_chunk(&mut self, cx: i32, cz: i32, bytes: &[u8]) -> bool {
        let c = (cx, cz);
        self.requested.remove(&c);
        if self.world.chunks.contains_key(&c) {
            return false;
        }
        match Self::read_saved_chunk(cx, cz, bytes) {
            Ok(SavedChunk {
                chunk,
                furnaces,
                chests,
                scheduled_blocks,
                entities,
                workplace_claims,
            }) if entities.len() as u64 <= self.remaining_entity_ids() => {
                for (delay, pos) in scheduled_blocks {
                    self.queue_scheduled_tick(pos, self.game_time.saturating_add(i64::from(delay)));
                }
                self.furnaces.extend(furnaces);
                self.chests.extend(chests);
                self.world.insert_chunk(chunk);
                self.restore_workplace_claims(c, workplace_claims);
                for entity in entities {
                    let id = self.allocate_entity_id().unwrap();
                    match entity {
                        entity_storage::SavedEntity::Animal(mob) => {
                            self.mobs.insert(id, mob);
                        }
                        entity_storage::SavedEntity::Item(item) => {
                            self.entities.insert(id, item);
                        }
                    }
                }
                self.limit_dropped_items();
                self.stats.chunks_loaded_from_storage += 1;
                true
            }
            _ => {
                self.chunk_missing(cx, cz);
                false
            }
        }
    }

    /// The host could not find a chunk it had announced; regenerate it.
    pub fn chunk_missing(&mut self, cx: i32, cz: i32) {
        self.requested.remove(&(cx, cz));
        self.stored.remove(&(cx, cz));
        self.restore_workplace_claims((cx, cz), BTreeMap::new());
    }

    /// Next chunk that needs saving, serialized. The chunk counts as saved
    /// once this returns, so the host must persist it.
    pub fn take_dirty(&mut self) -> Option<(i32, i32, Vec<u8>)> {
        let chunk = self
            .world
            .chunks
            .values_mut()
            .find(|c| c.dirty || self.entity_dirty.contains(&(c.cx, c.cz)))?;
        chunk.dirty = false;
        self.stored.insert((chunk.cx, chunk.cz));
        let (cx, cz) = (chunk.cx, chunk.cz);
        let mut w = world::io::Writer::new();
        self.write_villager_chunk_blocks(&self.world.chunks[&(cx, cz)], &mut w);
        let entries: Vec<_> = self
            .furnaces
            .iter()
            .filter(|(p, _)| (p[0] >> 4, p[2] >> 4) == (cx, cz))
            .collect();
        let with_damage = entries
            .iter()
            .any(|(_, f)| f.slots.iter().flatten().any(|s| s.damage != 0));
        w.varint(entries.len() as u32 | if with_damage { FURNACE_DAMAGE_FLAG } else { 0 });
        for (p, f) in entries {
            w.u8(p[0].rem_euclid(16) as u8);
            w.i32(p[1]);
            w.u8(p[2].rem_euclid(16) as u8);
            f.write(&mut w, with_damage);
        }
        let scheduled: Vec<_> = self
            .scheduled_blocks
            .iter()
            .filter(|(_, [x, _, z])| (x >> 4, z >> 4) == (cx, cz))
            .collect();
        w.varint(scheduled.len() as u32);
        for (time, [x, y, z]) in scheduled {
            w.u8((x & 15) as u8);
            w.i32(*y);
            w.u8((z & 15) as u8);
            w.u16(
                time.saturating_sub(self.game_time)
                    .clamp(0, i64::from(u16::MAX)) as u16,
            );
        }
        let c = (cx, cz);
        self.write_saved_entities(c, &mut w);
        let chests: Vec<_> = self
            .chests
            .iter()
            .filter(|(p, _)| (p[0] >> 4, p[2] >> 4) == c)
            .collect();
        w.varint(chests.len() as u32);
        for (&[x, y, z], slots) in chests {
            w.u8((x & 15) as u8);
            w.i32(y);
            w.u8((z & 15) as u8);
            for &slot in slots {
                Stack::write_slot(slot, &mut w, true);
            }
        }
        self.write_workplace_claims(c, &mut w);
        self.entity_changes.remove(&c);
        self.entity_dirty.remove(&c);
        if self.entity_unloads.remove(&c) && !players_keep_chunk(&self.clients, cx, cz) {
            self.unload_chunks(&[c]);
        }
        Some((cx, cz, w.finish()))
    }

    fn read_saved_chunk(
        cx: i32,
        cz: i32,
        bytes: &[u8],
    ) -> Result<SavedChunk, world::io::DecodeError> {
        use world::io::DecodeError;
        let mut r = Reader::new(bytes);
        // Chunk::read deliberately rejects trailing bytes. Locate its prefix here.
        for _ in 0..world::SECTIONS {
            r.u16()?;
            world::PalettedContainer::read(&mut r, blocks::COUNT)?;
        }
        let prefix = bytes.len() - r.remaining();
        let mut chunk = Chunk::read(cx, cz, &mut Reader::new(&bytes[..prefix]))?;
        let mut furnaces = BTreeMap::new();
        if r.remaining() > 0 {
            let header = r.varint()?;
            let with_damage = header & FURNACE_DAMAGE_FLAG != 0;
            let count = (header & !FURNACE_DAMAGE_FLAG) as usize;
            let record_len = if with_damage { 31 } else { 25 };
            if count > 16 * 16 * HEIGHT as usize || r.remaining() < count * record_len {
                return Err(DecodeError);
            }
            for _ in 0..count {
                let x = r.u8()?;
                let y = r.i32()?;
                let z = r.u8()?;
                if x >= 16 || z >= 16 || !(MIN_Y..MIN_Y + HEIGHT).contains(&y) {
                    return Err(DecodeError);
                }
                let p = [
                    cx.wrapping_mul(16).wrapping_add(x as i32),
                    y,
                    cz.wrapping_mul(16).wrapping_add(z as i32),
                ];
                let kind = FurnaceKind::for_block(chunk.get(x as usize, y, z as usize))
                    .ok_or(DecodeError)?;
                if furnaces
                    .insert(p, furnace::Furnace::read(&mut r, with_damage, kind)?)
                    .is_some()
                {
                    return Err(DecodeError);
                }
            }
        }
        let mut scheduled_blocks = Vec::new();
        if r.remaining() > 0 {
            let count = r.varint()? as usize;
            if count > r.remaining() / 8 {
                return Err(DecodeError);
            }
            for _ in 0..count {
                let x = r.u8()?;
                let y = r.i32()?;
                let z = r.u8()?;
                let delay = r.u16()?;
                if x >= 16 || z >= 16 || !(MIN_Y..MIN_Y + HEIGHT).contains(&y) {
                    return Err(DecodeError);
                }
                let pos = [
                    cx.wrapping_mul(16).wrapping_add(i32::from(x)),
                    y,
                    cz.wrapping_mul(16).wrapping_add(i32::from(z)),
                ];
                scheduled_blocks.push((delay, pos));
            }
        }
        let entities = entity_storage::read_saved_entities((cx, cz), &mut r)?;
        let mut chests = BTreeMap::new();
        if r.remaining() > 0 {
            const RECORD_LEN: usize = 6 + CHEST_SLOT_COUNT * 5;
            let count = r.varint()? as usize;
            if count > 16 * 16 * HEIGHT as usize || r.remaining() < count * RECORD_LEN {
                return Err(DecodeError);
            }
            for _ in 0..count {
                let x = r.u8()?;
                let y = r.i32()?;
                let z = r.u8()?;
                if x >= 16
                    || z >= 16
                    || !(MIN_Y..MIN_Y + HEIGHT).contains(&y)
                    || !is_storage_container(chunk.get(usize::from(x), y, usize::from(z)))
                {
                    return Err(DecodeError);
                }
                let pos = [
                    cx.wrapping_mul(16).wrapping_add(i32::from(x)),
                    y,
                    cz.wrapping_mul(16).wrapping_add(i32::from(z)),
                ];
                let mut slots = ChestSlots::default();
                for slot in &mut slots {
                    *slot = Stack::read_slot(&mut r, true)?;
                }
                if chests.insert(pos, slots).is_some() {
                    return Err(DecodeError);
                }
            }
        }
        let workplace_claims = mob::WorkplaceClaim::read_chunk(&chunk, &mut r)?;
        workstations::close_loaded_barrels(&mut chunk);
        Ok(SavedChunk {
            chunk,
            furnaces,
            scheduled_blocks,
            entities,
            chests,
            workplace_claims,
        })
    }
    pub fn dirty_chunks(&self) -> usize {
        self.world
            .chunks
            .values()
            .filter(|c| c.dirty || self.entity_dirty.contains(&(c.cx, c.cz)))
            .count()
    }

    // ---- inspection --------------------------------------------------------

    pub fn get_block(&self, x: i32, y: i32, z: i32) -> Option<u16> {
        self.world.get_block(x, y, z)
    }

    /// Fingerprint of the clock, weather, mode, connected inventories, and every loaded block.
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv64::new();
        h.i64(self.seed);
        h.i64(self.game_time);
        h.i64(self.day_time);
        h.u8(u8::from(self.weather.raining));
        h.i64(self.weather.ticks);
        h.u8(self.game_mode as u8);
        h.i64(self.clients.len() as i64);
        for (&id, client) in &self.clients {
            h.bytes(&id.to_be_bytes());
            // Keep the state hash independent of inventory persistence versions.
            // The original inventory hash prefix is retained for compatibility.
            h.u8(1);
            h.u8(client.inventory.selected());
            for slot in client
                .inventory
                .slots()
                .iter()
                .copied()
                .chain(client.inventory.crafting)
                .chain([client.inventory.cursor])
                .chain(client.inventory.table)
                .chain(*client.inventory.armor())
            {
                h.bytes(&slot.map_or(0, |s| s.item).to_be_bytes());
                h.u8(slot.map_or(0, |s| s.count));
                h.bytes(&slot.map_or(0, |s| s.damage).to_be_bytes());
            }
            h.u8(self.inventory_screen_id(client.inventory.screen));
            if let inventory::Screen::CraftingTable { pos }
            | inventory::Screen::Furnace { pos }
            | inventory::Screen::Chest { pos }
            | inventory::Screen::JobSite { pos, .. } = client.inventory.screen
            {
                for v in pos {
                    h.bytes(&v.to_be_bytes());
                }
            }
            if let inventory::Screen::Trading {
                mob,
                profession,
                selected,
            } = client.inventory.screen
            {
                h.bytes(&mob.to_be_bytes());
                h.u8(profession as u8);
                h.u8(selected.unwrap_or(u8::MAX));
            }
            if let Some(choice) = client.inventory.stonecutting_choice {
                h.bytes(b"stonecutting");
                h.u8(choice as u8);
            }
            if let Some(tick) = client.inventory.lectern_last_use {
                h.bytes(b"lectern");
                h.i64(tick);
            }
            if !self.mobs.is_empty() {
                h.bytes(&client.yaw.to_bits().to_be_bytes());
            }
            client.health.hash_into(&mut h);
            if let Some(bow) = client.health.bow {
                h.bytes(b"bow");
                h.u8(bow.slot);
                h.u8(bow.ticks);
                h.bytes(&client.yaw.to_bits().to_be_bytes());
                h.bytes(&client.pitch.to_bits().to_be_bytes());
            }
            if client.egg_cooldown != 0 {
                h.bytes(b"egg");
                h.u8(client.egg_cooldown);
            }
            client.survival_movement.hash_into(&mut h);
            h.u8(client.dig.is_some() as u8);
            if let Some(dig) = client.dig {
                for v in dig.pos {
                    h.bytes(&v.to_be_bytes());
                }
                h.bytes(&dig.state.to_be_bytes());
                h.i64(dig.start);
                h.bytes(&dig.ticks.to_be_bytes());
                h.u8(dig.stage.unwrap_or(255));
                h.u8(u8::from(dig.drops));
            }
            h.u8(u8::from(client.respawn.is_some()));
            if let Some(point) = client.respawn {
                for v in point {
                    h.i32(v);
                }
            }
            h.u8(u8::from(client.sleep.is_some()));
            if let Some(rest) = client.sleep {
                for v in rest.foot {
                    h.i32(v);
                }
                for v in rest.origin {
                    h.bytes(&v.to_bits().to_be_bytes());
                }
            }
        }
        h.bytes(&self.sleep_ticks.to_be_bytes());
        h.i64(self.furnaces.len() as i64);
        for (pos, f) in &self.furnaces {
            for v in pos {
                h.bytes(&v.to_be_bytes());
            }
            let mut w = world::io::Writer::new();
            f.write(&mut w, true);
            h.bytes(&w.finish());
        }
        h.i64(self.chests.len() as i64);
        for (pos, slots) in &self.chests {
            for &v in pos {
                h.i32(v);
            }
            let mut w = world::io::Writer::new();
            for &slot in slots {
                Stack::write_slot(slot, &mut w, true);
            }
            h.bytes(&w.finish());
        }
        h.i64(self.scheduled_blocks.len() as i64);
        for (time, pos) in &self.scheduled_blocks {
            h.i64(*time);
            for v in pos {
                h.i32(*v);
            }
        }
        h.bytes(&self.next_entity_id.to_be_bytes());
        h.i64(self.entities.len() as i64);
        for (&id, e) in &self.entities {
            h.bytes(&id.to_be_bytes());
            h.u8(e.kind as u8);
            for v in e.pos.into_iter().chain(e.velocity) {
                h.bytes(&v.to_bits().to_be_bytes());
            }
            h.bytes(&e.item.to_be_bytes());
            h.u8(e.count);
            h.bytes(&e.damage.to_be_bytes());
            h.bytes(&e.age.to_be_bytes());
            h.bytes(&e.pickup_delay.to_be_bytes());
            h.u8(e.on_ground as u8);
        }
        self.hash_mobs(&mut h);
        self.hash_villager_doors(&mut h);
        self.hash_workplaces(&mut h);
        self.hash_arrows(&mut h);
        self.hash_eggs(&mut h);
        self.hash_fishing(&mut h);
        self.world.hash_into(&mut h);
        self.maps.hash_into(&mut h);
        h.finish()
    }
}

fn lava_bounds(world: &World, x: i32, y: i32, z: i32) -> Option<physics::Aabb> {
    let state = world
        .get_block(x, y, z)
        .filter(|&state| blocks::is_lava(state))?;
    let above = world.get_block(x, y + 1, z).unwrap_or(blocks::AIR);
    let mut bounds = physics::Aabb::block(x, y, z);
    bounds.max[1] = bounds.min[1] + blocks::fluid_surface_height(state, above)?;
    Some(bounds)
}

fn point_in_lava(world: &World, point: [f64; 3]) -> bool {
    let [x, y, z] = point.map(|axis| axis.floor() as i32);
    lava_bounds(world, x, y, z).is_some_and(|bounds| point[1] < bounds.max[1])
}

fn crosses_lava(world: &World, previous: [f64; 3], current: [f64; 3]) -> bool {
    const MAX_CELLS: usize = 64;
    let is_lava = |[x, y, z]: [i32; 3]| {
        (MIN_Y..MIN_Y + HEIGHT).contains(&y)
            && world.get_block(x, y, z).is_some_and(blocks::is_lava)
    };
    let mut cell = previous.map(|v| v.floor() as i32);
    let end = current.map(|v| v.floor() as i32);
    let step: [i32; 3] = std::array::from_fn(|axis| if end[axis] > cell[axis] { 1 } else { -1 });
    let delta: [f64; 3] = std::array::from_fn(|axis| current[axis] - previous[axis]);

    // Endpoints use floor; tied crossings step together, skipping cells only grazed at an edge or corner.
    // Reserve the last check for the endpoint even when the traversal reaches its limit.
    for _ in 0..MAX_CELLS - 1 {
        if is_lava(cell) {
            return true;
        }
        if cell == end {
            return false;
        }

        let next: [f64; 3] = std::array::from_fn(|axis| {
            if cell[axis] == end[axis] {
                f64::INFINITY
            } else {
                let boundary = f64::from(cell[axis]) + f64::from(i32::from(step[axis] > 0));
                (boundary - previous[axis]) / delta[axis]
            }
        });
        let nearest = next
            .into_iter()
            .fold(f64::INFINITY, |best, t| if t < best { t } else { best });
        for axis in 0..3 {
            if next[axis] == nearest {
                cell[axis] += step[axis];
            }
        }
    }
    is_lava(end)
}

fn valid_position(pos: [f64; 3]) -> bool {
    pos.iter().all(|v| v.is_finite() && v.abs() < 2.9999984e7)
}

// Unknown chunks are solid, just as in client prediction. No terrain is
// generated on demand by a movement packet (including stored chunks in flight).
fn movement_clear(world: &World, from: [f64; 3], to: [f64; 3]) -> bool {
    let origin = physics::Player::new(from).bounds();
    struct MovementWorld<'a>(&'a World, physics::Aabb);
    impl physics::CollisionWorld for MovementWorld<'_> {
        fn collision_boxes(&self, x: i32, y: i32, z: i32, visit: &mut dyn FnMut(physics::Aabb)) {
            let unknown = self.0.get_block(x, y, z).is_none();
            physics::BlockWorld(|x, y, z| self.0.get_block(x, y, z)).collision_boxes(
                x,
                y,
                z,
                &mut |b| {
                    if unknown || !self.1.intersects(b) {
                        visit(b);
                    }
                },
            );
        }
    }
    let collisions = MovementWorld(world, origin);
    let target = physics::Player::new(to);
    if !target.is_clear(&collisions) {
        return false;
    }
    let delta = std::array::from_fn::<_, 3, _>(|a| to[a] - from[a]);
    // Split only within each axis: a full-reserve report has bounded broad
    // phases without turning the path into a diagonal staircase through solids.
    let sweep = |mut player: physics::Player, destination: [f64; 3], axes: &[usize]| {
        let start = player.position;
        for &axis in axes {
            let steps = (destination[axis] - start[axis]).abs().ceil().max(1.0) as usize;
            for i in 1..=steps {
                let mut desired = [0.0; 3];
                desired[axis] = start[axis]
                    + (destination[axis] - start[axis]) * i as f64 / steps as f64
                    - player.position[axis];
                let actual = physics::resolve(&collisions, player.bounds(), desired);
                if (actual[axis] - desired[axis]).abs() >= COLLISION_TOLERANCE {
                    return None;
                }
                player.position[axis] += actual[axis];
            }
        }
        Some(player)
    };
    // Prefer prediction's ordinary Y/X/Z path.
    if sweep(physics::Player::new(from), to, &[1, 0, 2]).is_some() {
        return true;
    }
    // Validate only the step route's geometry. Inferring ground/landing state
    // from endpoints can reject valid prediction; tracking velocity is future
    // work. This also permits a modified client to use a step while airborne.
    // Prediction can also step up, move X/Z, then descend. Resolve the upward
    // leg first so low ceilings limit the rise exactly as in Player::tick.
    let up = physics::resolve(&collisions, origin, [0.0, physics::STEP_HEIGHT, 0.0])[1];
    if up <= 0.0 || delta[1] > up {
        return false;
    }
    let raised = physics::Player::new([from[0], from[1] + up, from[2]]);
    if !raised.is_clear(&collisions) {
        return false;
    }
    let Some(across) = sweep(raised, [to[0], raised.position[1], to[2]], &[0, 2]) else {
        return false;
    };
    if !across.is_clear(&collisions) {
        return false;
    }
    sweep(across, to, &[1]).is_some_and(|landed| landed.is_clear(&collisions))
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::PROTOCOL_VERSION;

    fn joined(view: u8) -> Server {
        let mut s = Server::new(1, Generator::DebugHills);
        s.connect(1);
        s.handle_packet(
            1,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: view,
            }
            .encode(),
        );
        s
    }

    #[test]
    fn mismatched_hello_is_reported_once_without_joining_or_changing_state_hash() {
        let mut server = Server::new(1, Generator::DebugHills);
        let mut reference = Server::new(1, Generator::DebugHills);
        server.connect(1);
        reference.connect(1);
        let mismatched = C2S::Hello {
            protocol: PROTOCOL_VERSION - 1,
            view_distance: 2,
        }
        .encode();
        let matching = C2S::Hello {
            protocol: PROTOCOL_VERSION,
            view_distance: 2,
        }
        .encode();
        server.handle_packet(1, &mismatched);
        server.handle_packet(1, &mismatched);
        server.handle_packet(1, &matching);
        server.tick();
        reference.tick();
        assert!(!server.clients[&1].joined);
        assert!(server.take_outbox().is_empty());
        assert_eq!(server.state_hash(), reference.state_hash());
        assert_eq!(server.take_protocol_mismatches(), BTreeSet::from([1]));
        assert!(server.take_protocol_mismatches().is_empty());

        server.connect(2);
        server.handle_packet(2, &matching);
        server.tick();
        assert!(server.clients[&2].joined);
        assert!(server.take_protocol_mismatches().is_empty());
    }

    fn chat_outbox(server: &mut Server) -> Vec<(u32, S2C)> {
        server
            .take_outbox()
            .into_iter()
            .filter_map(|(id, bytes)| {
                let packet = S2C::decode(&bytes).unwrap();
                matches!(packet, S2C::Chat { .. }).then_some((id, packet))
            })
            .collect()
    }

    fn chat_packet(kind: ChatKind, sender: &str, text: &str) -> S2C {
        S2C::Chat {
            kind,
            sender: sender.to_owned(),
            text: text.to_owned(),
        }
    }

    fn queue_chat(server: &mut Server, id: u32, text: &str) {
        server.handle_packet(
            id,
            &C2S::Chat {
                text: text.to_owned(),
            }
            .encode(),
        );
    }

    #[test]
    fn chat_notifies_joined_players_and_uses_sanitized_names() {
        let mut s = joined(2);
        s.connect(2);
        s.connect(3);
        s.set_display_name(1, " 　\n\t ");
        s.set_display_name(2, "　空\0\u{85}\t🙂あいうえおかきくけこさしすせそ　");
        let hello = C2S::Hello {
            protocol: PROTOCOL_VERSION,
            view_distance: 2,
        }
        .encode();
        queue_chat(&mut s, 3, "先走り");
        s.handle_packet(2, &hello);
        s.handle_packet(2, &hello);
        s.tick();
        let name = "空🙂あいうえおかきくけこさしすせ";
        assert_eq!(
            chat_outbox(&mut s),
            [(1, chat_packet(ChatKind::Join, name, ""))]
        );

        s.clients.get_mut(&2).unwrap().health.vitals = protocol::PlayerVitals {
            health: 0,
            dead: true,
            cause: protocol::DeathCause::Fall,
            ..Default::default()
        };
        queue_chat(&mut s, 2, "　こんにちは🙂  ");
        queue_chat(&mut s, 1, "ようこそ");
        s.tick();
        assert_eq!(
            chat_outbox(&mut s),
            [
                (1, chat_packet(ChatKind::Player, name, "こんにちは🙂")),
                (2, chat_packet(ChatKind::Player, name, "こんにちは🙂")),
                (
                    1,
                    chat_packet(ChatKind::Player, DEFAULT_DISPLAY_NAME, "ようこそ")
                ),
                (
                    2,
                    chat_packet(ChatKind::Player, DEFAULT_DISPLAY_NAME, "ようこそ")
                ),
            ]
        );

        s.connect(4);
        s.disconnect(4);
        assert!(chat_outbox(&mut s).is_empty());
        s.disconnect(2);
        assert_eq!(
            chat_outbox(&mut s),
            [(1, chat_packet(ChatKind::Leave, name, ""))]
        );
    }

    #[test]
    fn chat_validates_text_and_refills_each_connection_at_integer_ticks() {
        let mut s = joined(2);
        s.connect(2);
        s.handle_packet(
            2,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
        for text in ["", "　 ", "a\nb", "\tabc", "a\u{85}b", &"あ".repeat(257)] {
            queue_chat(&mut s, 1, text);
        }
        let max_text = "🙂".repeat(256);
        for _ in 0..6 {
            queue_chat(&mut s, 1, &max_text);
        }
        queue_chat(&mut s, 2, "別の接続");
        s.tick();
        let received = chat_outbox(&mut s);
        let mut expected = vec![(1, chat_packet(ChatKind::Join, DEFAULT_DISPLAY_NAME, ""))];
        for text in std::iter::repeat_n(max_text.as_str(), 5).chain(["別の接続"]) {
            for id in [1, 2] {
                expected.push((
                    id,
                    chat_packet(ChatKind::Player, DEFAULT_DISPLAY_NAME, text),
                ));
            }
        }
        assert_eq!(received, expected);
        while s.game_time() < 19 {
            s.tick();
        }
        queue_chat(&mut s, 1, "19");
        s.tick();
        assert!(chat_outbox(&mut s).is_empty());

        queue_chat(&mut s, 1, "20");
        queue_chat(&mut s, 1, "21");
        s.tick();
        assert_eq!(
            chat_outbox(&mut s),
            [
                (1, chat_packet(ChatKind::Player, DEFAULT_DISPLAY_NAME, "20")),
                (2, chat_packet(ChatKind::Player, DEFAULT_DISPLAY_NAME, "20")),
            ]
        );
    }

    fn join_named(server: &mut Server, id: u32, name: &str) {
        server.connect(id);
        server.set_display_name(id, name);
        server.handle_packet(
            id,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
    }

    fn fill_chat(server: &mut Server, id: u32) {
        let game_time = server.game_time;
        let client = server.clients.get_mut(&id).unwrap();
        client.chat_tokens = CHAT_CAPACITY;
        client.chat_refill_tick = game_time;
    }

    fn system_lines(server: &mut Server) -> Vec<(u32, String)> {
        chat_outbox(server)
            .into_iter()
            .map(|(id, packet)| match packet {
                S2C::Chat {
                    kind: ChatKind::System,
                    sender,
                    text,
                } => {
                    assert!(sender.is_empty());
                    (id, text)
                }
                other => panic!("unexpected chat {other:?}"),
            })
            .collect()
    }

    #[test]
    fn slash_commands_stay_private_and_spend_chat_tokens() {
        let mut s = joined(2);
        join_named(&mut s, 2, "ボブ");
        s.tick();
        assert!(!chat_outbox(&mut s).is_empty());

        s.connect(3);
        queue_chat(&mut s, 1, "/\nhelp");
        queue_chat(&mut s, 1, &format!("/{}", "あ".repeat(256)));
        queue_chat(&mut s, 3, "/help");
        for _ in 0..5 {
            queue_chat(&mut s, 1, "/nope");
        }
        queue_chat(&mut s, 1, "/help");
        queue_chat(&mut s, 1, "まだ届く？");
        s.tick();
        let lines = system_lines(&mut s);
        assert_eq!(lines.len(), 5);
        assert!(lines
            .iter()
            .all(|(id, text)| *id == 1 && text == "不明なコマンドです。/help で一覧を表示します"));

        while s.game_time() < 40 {
            s.tick();
        }
        queue_chat(&mut s, 1, "hello");
        queue_chat(&mut s, 1, "/list");
        s.tick();
        let chats = chat_outbox(&mut s);
        assert_eq!(
            chats[0],
            (
                1,
                chat_packet(ChatKind::Player, DEFAULT_DISPLAY_NAME, "hello")
            )
        );
        assert_eq!(
            chats[1],
            (
                2,
                chat_packet(ChatKind::Player, DEFAULT_DISPLAY_NAME, "hello")
            )
        );
        assert!(matches!(
            &chats[2],
            (1, S2C::Chat { kind: ChatKind::System, sender, text })
                if sender.is_empty() && text.starts_with("参加中 2 人:")
        ));
        assert_eq!(chats.len(), 3);
    }

    #[test]
    fn help_list_me_and_msg_follow_permission_names_and_length() {
        let mut s = joined(2);
        s.set_display_name(1, "花子");
        join_named(&mut s, 2, "太郎");
        join_named(&mut s, 3, "太郎 次郎");
        join_named(&mut s, 4, "太郎");
        s.connect(5);
        s.set_display_name(5, "未参加");
        s.tick();
        let _ = chat_outbox(&mut s);

        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/HELP extra");
        s.tick();
        assert_eq!(
            system_lines(&mut s),
            PLAYER_HELP
                .iter()
                .map(|line| (1, (*line).to_owned()))
                .collect::<Vec<_>>()
        );

        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/LiSt");
        s.tick();
        assert_eq!(
            system_lines(&mut s),
            [(1, "参加中 4 人: 花子, 太郎, 太郎 次郎, 太郎".to_owned())]
        );

        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/ME   こんにちは    世界");
        queue_chat(&mut s, 1, "/me");
        queue_chat(&mut s, 1, "/me   ");
        s.tick();
        let chats = chat_outbox(&mut s);
        let emote = chat_packet(ChatKind::Emote, "花子", "こんにちは 世界");
        assert_eq!(
            chats,
            [
                (1, emote.clone()),
                (2, emote.clone()),
                (3, emote.clone()),
                (4, emote),
                (1, chat_packet(ChatKind::System, "", "使い方: /me <本文>")),
                (1, chat_packet(ChatKind::System, "", "使い方: /me <本文>")),
            ]
        );

        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/msg 太郎 次郎 こんにちは   世界");
        s.tick();
        assert_eq!(
            chat_outbox(&mut s),
            [
                (
                    3,
                    chat_packet(ChatKind::WhisperFrom, "花子", "こんにちは 世界")
                ),
                (
                    1,
                    chat_packet(ChatKind::WhisperTo, "太郎 次郎", "こんにちは 世界")
                ),
            ]
        );

        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/tell 太郎 やあ");
        s.tick();
        assert_eq!(
            chat_outbox(&mut s),
            [
                (2, chat_packet(ChatKind::WhisperFrom, "花子", "やあ")),
                (4, chat_packet(ChatKind::WhisperFrom, "花子", "やあ")),
                (1, chat_packet(ChatKind::WhisperTo, "太郎", "やあ")),
            ]
        );

        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/w 太郎 次郎");
        queue_chat(&mut s, 1, "/msg 花子 自分宛");
        queue_chat(&mut s, 1, "/msg いない 人");
        queue_chat(&mut s, 1, "/msg");
        s.tick();
        assert_eq!(
            system_lines(&mut s),
            [
                (1, "本文を入力してください".to_owned()),
                (1, "自分にはささやけません".to_owned()),
                (1, "プレイヤーが見つかりません".to_owned()),
                (1, "プレイヤーが見つかりません".to_owned()),
            ]
        );

        // A longer name of the sender does not beat a shorter other player.
        s.set_display_name(1, "太郎 次郎 花");
        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/msg 太郎 次郎 花 こんにちは");
        s.tick();
        assert_eq!(
            chat_outbox(&mut s),
            vec![
                (
                    3,
                    S2C::Chat {
                        kind: ChatKind::WhisperFrom,
                        sender: "太郎 次郎 花".to_owned(),
                        text: "花 こんにちは".to_owned(),
                    },
                ),
                (
                    1,
                    S2C::Chat {
                        kind: ChatKind::WhisperTo,
                        sender: "太郎 次郎".to_owned(),
                        text: "花 こんにちは".to_owned(),
                    },
                ),
            ]
        );
        s.set_display_name(1, "花子");

        for id in 2..=4 {
            s.disconnect(id);
        }
        for id in 0..24 {
            let name = "🙂".repeat(16);
            join_named(&mut s, 10 + id, &name);
        }
        s.tick();
        let _ = chat_outbox(&mut s);
        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/list");
        s.tick();
        let lines = system_lines(&mut s);
        assert_eq!(lines.len(), 1);
        let text = &lines[0].1;
        let full_count = 1 + 24;
        assert!(text.starts_with(&format!("参加中 {full_count} 人: 花子, ")));
        assert!(text.len() > 3);
        assert!(text.len() <= 1024);
        assert!(text.ends_with('…'));
        assert_ne!(text.chars().last(), Some('🙂'));
        let decoded = S2C::decode(
            &S2C::Chat {
                kind: ChatKind::System,
                sender: String::new(),
                text: text.clone(),
            }
            .encode(),
        );
        assert!(decoded.is_ok());
    }

    #[test]
    fn operator_commands_keep_the_day_and_refuse_everyone_else() {
        let mut quiet = joined(2);
        let mut s = joined(2);
        s.set_operator(1, true);
        queue_chat(&mut s, 1, "/help");
        quiet.tick();
        s.tick();
        assert_eq!(quiet.state_hash(), s.state_hash());
        assert_eq!(s.day_time(), quiet.day_time());
        let help = system_lines(&mut s);
        assert_eq!(
            help.iter()
                .map(|(_, line)| line.as_str())
                .collect::<Vec<_>>(),
            PLAYER_HELP
                .iter()
                .chain(OPERATOR_HELP)
                .copied()
                .collect::<Vec<_>>()
        );
        assert!(help.iter().all(|(id, _)| *id == 1));

        s.set_operator(1, false);
        s.set_time(40, 50_000);
        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/time set day");
        queue_chat(&mut s, 1, "/SEED");
        s.tick();
        assert_eq!(s.game_time(), 41);
        assert_eq!(s.day_time(), 50_001);
        assert_eq!(
            system_lines(&mut s),
            [
                (1, "このコマンドを使う権限がありません".to_owned()),
                (1, "このコマンドを使う権限がありません".to_owned()),
            ]
        );

        s.set_operator(1, true);
        s.set_time(40, 50_000);
        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/time SET noon extra");
        queue_chat(&mut s, 1, "/time set 24000");
        queue_chat(&mut s, 1, "/time add 0");
        queue_chat(&mut s, 1, "/time add 24001");
        queue_chat(&mut s, 1, "/time");
        s.tick();
        assert_eq!(s.game_time(), 41);
        assert_eq!(s.day_time(), 50_001);
        let usage = system_lines(&mut s);
        assert_eq!(usage.len(), 5);
        assert!(usage.iter().all(|(_, text)| text == TIME_USAGE));

        s.set_time(40, 50_000);
        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/TiMe SeT NoOn");
        s.tick();
        assert_eq!(s.game_time(), 41);
        assert_eq!(s.day_time(), 48_000 + 6000 + 1);
        assert_eq!(
            system_lines(&mut s),
            [(1, "時刻を 6000 にしました".to_owned())]
        );

        s.set_time(7, -100);
        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/time set day");
        s.tick();
        assert_eq!(s.game_time(), 8);
        assert_eq!(s.day_time(), -23_000 + 1);
        assert_eq!(
            system_lines(&mut s),
            [(1, "時刻を 1000 にしました".to_owned())]
        );

        s.set_time(8, 23_990);
        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/time add 20");
        s.tick();
        assert_eq!(s.game_time(), 9);
        assert_eq!(s.day_time(), 24_011);
        assert_eq!(
            system_lines(&mut s),
            [(1, "時刻を 10 にしました".to_owned())]
        );

        s.set_time(2, 1_000);
        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/time add 24000");
        s.tick();
        assert_eq!(s.game_time(), 3);
        assert_eq!(s.day_time(), 25_001);
        assert_eq!(
            system_lines(&mut s),
            [(1, "時刻を 1000 にしました".to_owned())]
        );

        s.set_time(2, 48_000);
        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/time set 0");
        queue_chat(&mut s, 1, "/time add 5");
        s.tick();
        assert_eq!(s.game_time(), 3);
        assert_eq!(s.day_time(), 48_006);
        assert_eq!(
            system_lines(&mut s),
            [
                (1, "時刻を 0 にしました".to_owned()),
                (1, "時刻を 5 にしました".to_owned()),
            ]
        );

        fill_chat(&mut s, 1);
        queue_chat(&mut s, 1, "/seed");
        s.tick();
        assert_eq!(system_lines(&mut s), [(1, "シード: 1".to_owned())]);
        assert_eq!(s.game_time(), 4);
    }

    fn player_packets(server: &mut Server) -> Vec<(u32, S2C)> {
        server
            .take_outbox()
            .into_iter()
            .filter_map(|(id, bytes)| {
                let packet = S2C::decode(&bytes).unwrap();
                matches!(
                    packet,
                    S2C::PlayerSpawn { .. } | S2C::PlayerMove { .. } | S2C::PlayerRemove { .. }
                )
                .then_some((id, packet))
            })
            .collect()
    }

    fn sync_players_preserving_hash(server: &mut Server) -> Vec<(u32, S2C)> {
        let hash = server.state_hash();
        server.sync_players();
        assert_eq!(server.state_hash(), hash);
        player_packets(server)
    }

    #[test]
    fn nearby_players_sync_appearance_without_changing_state_hash() {
        let mut s = Server::new(1, Generator::Flat);
        s.connect(1);
        s.connect(2);
        s.connect(3);
        s.set_display_name(1, "アリス");
        s.set_display_name(2, "ボブ");
        let hello = C2S::Hello {
            protocol: PROTOCOL_VERSION,
            view_distance: 2,
        }
        .encode();
        s.handle_packet(1, &hello);
        s.handle_packet(2, &hello);
        s.tick();

        let pos = s.clients[&1].pos;
        assert_eq!(s.clients[&2].pos, pos);
        let spawned = player_packets(&mut s);
        assert_eq!(
            spawned,
            [
                (
                    1,
                    S2C::PlayerSpawn {
                        id: 2,
                        name: "ボブ".to_owned(),
                        pos,
                        yaw: 0.0,
                        pitch: 0.0,
                        skin: protocol::PlayerSkin::Steve,
                    }
                ),
                (
                    2,
                    S2C::PlayerSpawn {
                        id: 1,
                        name: "アリス".to_owned(),
                        pos,
                        yaw: 0.0,
                        pitch: 0.0,
                        skin: protocol::PlayerSkin::Steve,
                    }
                ),
            ]
        );
        assert!(s.clients[&3].visible_players.is_empty());
        assert!(spawned.iter().all(|(viewer, _)| *viewer != 3));

        s.tick();
        assert!(player_packets(&mut s).is_empty());

        let mut pos2 = pos;
        pos2[0] += 0.5;
        s.clients.get_mut(&2).unwrap().pos = pos2;
        s.clients.get_mut(&2).unwrap().yaw = 30.0;
        assert_eq!(
            sync_players_preserving_hash(&mut s),
            [(
                1,
                S2C::PlayerMove {
                    id: 2,
                    pos: pos2,
                    yaw: 30.0,
                    pitch: 0.0,
                }
            )]
        );
        s.clients.get_mut(&2).unwrap().pitch = -12.5;
        assert_eq!(
            sync_players_preserving_hash(&mut s),
            [(
                1,
                S2C::PlayerMove {
                    id: 2,
                    pos: pos2,
                    yaw: 30.0,
                    pitch: -12.5,
                }
            )]
        );
        assert!(sync_players_preserving_hash(&mut s).is_empty());

        let far = [pos[0] + 80.0, pos[1], pos[2]];
        let far_chunk = ((far[0].floor() as i32) >> 4, (far[2].floor() as i32) >> 4);
        assert!(!s.clients[&1].sent.contains(&far_chunk));
        s.clients.get_mut(&2).unwrap().pos = far;
        assert_eq!(
            sync_players_preserving_hash(&mut s),
            [(1, S2C::PlayerRemove { id: 2 })]
        );
        assert!(!s.clients[&1].visible_players.contains_key(&2));

        s.clients.get_mut(&2).unwrap().pos = pos2;
        assert_eq!(
            sync_players_preserving_hash(&mut s),
            [(
                1,
                S2C::PlayerSpawn {
                    id: 2,
                    name: "ボブ".to_owned(),
                    pos: pos2,
                    yaw: 30.0,
                    pitch: -12.5,
                    skin: protocol::PlayerSkin::Steve,
                }
            )]
        );

        s.clients.get_mut(&2).unwrap().health.vitals = protocol::PlayerVitals {
            health: 0,
            dead: true,
            cause: protocol::DeathCause::Fall,
            ..Default::default()
        };
        assert_eq!(
            sync_players_preserving_hash(&mut s),
            [(1, S2C::PlayerRemove { id: 2 })]
        );
        s.clients.get_mut(&1).unwrap().yaw = 45.0;
        assert_eq!(
            sync_players_preserving_hash(&mut s),
            [(
                2,
                S2C::PlayerMove {
                    id: 1,
                    pos,
                    yaw: 45.0,
                    pitch: 0.0,
                }
            )]
        );

        s.respawn(2);
        let respawned = s.clients[&2].pos;
        assert!(!s.clients[&2].health.vitals.dead);
        assert_eq!(
            sync_players_preserving_hash(&mut s),
            [(
                1,
                S2C::PlayerSpawn {
                    id: 2,
                    name: "ボブ".to_owned(),
                    pos: respawned,
                    yaw: 30.0,
                    pitch: -12.5,
                    skin: protocol::PlayerSkin::Steve,
                }
            )]
        );

        s.disconnect(2);
        assert_eq!(player_packets(&mut s), [(1, S2C::PlayerRemove { id: 2 })]);
        assert!(!s.clients.contains_key(&2));
        assert!(s.clients[&1].visible_players.is_empty());
        assert!(sync_players_preserving_hash(&mut s).is_empty());

        s.connect(2);
        s.set_display_name(2, "ボブ");
        s.handle_packet(2, &hello);
        s.tick();
        let pos = s.clients[&1].pos;
        let rejoined = s.clients[&2].pos;
        assert_eq!(
            player_packets(&mut s),
            [
                (
                    1,
                    S2C::PlayerSpawn {
                        id: 2,
                        name: "ボブ".to_owned(),
                        pos: rejoined,
                        yaw: 0.0,
                        pitch: 0.0,
                        skin: protocol::PlayerSkin::Steve,
                    }
                ),
                (
                    2,
                    S2C::PlayerSpawn {
                        id: 1,
                        name: "アリス".to_owned(),
                        pos,
                        yaw: 45.0,
                        pitch: 0.0,
                        skin: protocol::PlayerSkin::Steve,
                    }
                ),
            ]
        );
        assert!(s.clients[&3].visible_players.is_empty());
    }

    fn queue_helmet(s: &mut Server, id: u32, item: u16) {
        s.clients.get_mut(&id).unwrap().inventory.cursor = Some(Stack {
            item,
            count: 1,
            damage: 0,
        });
        s.handle_packet(
            id,
            &C2S::ClickSlot {
                slot: protocol::ARMOR_SLOT_START,
                button: 0,
                shift: false,
            }
            .encode(),
        );
    }

    fn armor_packets(s: &mut Server) -> Vec<(u32, S2C)> {
        s.take_outbox()
            .into_iter()
            .filter_map(|(viewer, bytes)| match S2C::decode(&bytes).unwrap() {
                packet @ S2C::PlayerArmor { .. } => Some((viewer, packet)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn armor_wear_does_not_sync_an_unchanged_item_id() {
        let mut s = Server::new(1, Generator::Flat);
        join_named(&mut s, 1, "Alice");
        join_named(&mut s, 2, "Bob");
        s.tick();
        s.take_outbox();

        let helmet = items::by_name("iron_helmet").unwrap();
        queue_helmet(&mut s, 2, helmet);
        s.tick();
        assert_eq!(
            armor_packets(&mut s),
            [(
                1,
                S2C::PlayerArmor {
                    id: 2,
                    items: [helmet, 0, 0, 0]
                }
            )]
        );

        let inventory = &mut s.clients.get_mut(&2).unwrap().inventory;
        assert_eq!(inventory.wear_armor(), 0);
        assert_eq!(inventory.armor()[0].unwrap().damage, 1);
        s.tick();
        assert!(armor_packets(&mut s).is_empty());
    }

    #[test]
    fn armor_changes_sync_only_to_viewers_who_can_see_the_player() {
        let mut s = Server::new(1, Generator::Flat);
        join_named(&mut s, 1, "Alice");
        join_named(&mut s, 2, "Bob");
        s.tick();
        s.take_outbox();

        let near = s.clients[&1].pos;
        s.clients.get_mut(&1).unwrap().pos[0] += 80.0;
        s.tick();
        assert!(!s.clients[&1].in_view(s.clients[&2].center()));
        assert!(!s.clients[&1].visible_players.contains_key(&2));
        s.take_outbox();

        let leather = items::by_name("leather_helmet").unwrap();
        queue_helmet(&mut s, 2, leather);
        s.tick();
        assert_eq!(s.clients[&2].inventory.armor()[0].unwrap().item, leather);
        assert!(armor_packets(&mut s).is_empty());

        s.clients.get_mut(&1).unwrap().pos = near;
        s.tick();
        assert!(s.clients[&1].visible_players.contains_key(&2));
        let armor = S2C::PlayerArmor {
            id: 2,
            items: [leather, 0, 0, 0],
        }
        .encode();
        assert!(s.take_outbox().windows(2).any(|pair| {
            pair[0].0 == 1
                && matches!(S2C::decode(&pair[0].1), Ok(S2C::PlayerSpawn { id: 2, .. }))
                && pair[1].0 == 1
                && pair[1].1 == armor
        }));

        let iron = items::by_name("iron_helmet").unwrap();
        queue_helmet(&mut s, 2, iron);
        s.tick();
        assert_eq!(
            armor_packets(&mut s),
            [(
                1,
                S2C::PlayerArmor {
                    id: 2,
                    items: [iron, 0, 0, 0]
                }
            )]
        );
    }

    #[test]
    fn client_skins_are_spawned_and_omitted_from_the_state_hash() {
        let hash_of = |skins: [protocol::PlayerSkin; 2]| {
            let mut server = Server::new(1, Generator::Flat);
            server.connect_at(1, false, None, None, skins[0]);
            server.connect_at(2, false, None, None, skins[1]);
            server.state_hash()
        };
        let steve = protocol::PlayerSkin::Steve;
        let alex = protocol::PlayerSkin::Alex;
        let classic = protocol::PlayerSkin::Custom {
            model: protocol::SkinModel::Classic,
            hash: [0xab; 32],
        };
        let slim = protocol::PlayerSkin::Custom {
            model: protocol::SkinModel::Slim,
            hash: [0xcd; 32],
        };
        let reference = hash_of([steve, steve]);
        assert_eq!(hash_of([alex, classic]), reference);
        assert_eq!(hash_of([slim, alex]), reference);

        let mut server = Server::new(1, Generator::Flat);
        server.connect_at(1, false, None, None, alex);
        server.connect_at(2, false, None, None, slim);
        server.set_display_name(1, "アリス");
        server.set_display_name(2, "ボブ");
        let hello = C2S::Hello {
            protocol: PROTOCOL_VERSION,
            view_distance: 2,
        }
        .encode();
        server.handle_packet(1, &hello);
        server.handle_packet(2, &hello);
        server.tick();
        let pos1 = server.clients[&1].pos;
        let pos2 = server.clients[&2].pos;
        assert_eq!(
            player_packets(&mut server),
            [
                (
                    1,
                    S2C::PlayerSpawn {
                        id: 2,
                        name: "ボブ".to_owned(),
                        pos: pos2,
                        yaw: 0.0,
                        pitch: 0.0,
                        skin: slim,
                    }
                ),
                (
                    2,
                    S2C::PlayerSpawn {
                        id: 1,
                        name: "アリス".to_owned(),
                        pos: pos1,
                        yaw: 0.0,
                        pitch: 0.0,
                        skin: alex,
                    }
                ),
            ]
        );
        let hash = server.state_hash();
        server.sync_players();
        assert_eq!(server.state_hash(), hash);
    }

    #[test]
    fn item_spawned_in_lava_is_removed_even_if_it_moves_out_on_its_first_tick() {
        let mut s = Server::new(1, Generator::Flat);
        s.world.insert_chunk(world::Chunk::empty(0, 0));
        s.world.set_block(2, 80, 2, blocks::LAVA);

        let id = s.next_entity_id;
        s.spawn_item(1, 1, [2.5, 80.9, 2.5], [0.0, 0.3, 0.0], 40);
        let mut item = s.entities[&id].clone();
        item.tick(&s.world);
        assert!(item.pos[1] >= 81.0);

        s.tick_entities();
        assert!(!s.entities.contains_key(&id));
    }

    #[test]
    fn item_falling_through_lava_in_one_tick_is_removed() {
        let mut s = Server::new(1, Generator::Flat);
        s.world.insert_chunk(world::Chunk::empty(0, 0));
        s.world.set_block(2, 80, 2, blocks::OAK_SLAB);
        s.world.set_block(2, 81, 2, blocks::LAVA);

        let id = s.next_entity_id;
        s.spawn_item(1, 1, [2.5, 82.25, 2.5], [0.0, -2.0, 0.0], 40);
        let mut item = s.entities[&id].clone();
        item.tick(&s.world);
        assert!(item.on_ground);
        assert_eq!(item.pos[1], 80.5);

        s.tick_entities();
        assert!(!s.entities.contains_key(&id));
    }

    #[test]
    fn item_falling_diagonally_past_lava_is_not_removed() {
        let mut s = Server::new(1, Generator::Flat);
        s.world.insert_chunk(Chunk::empty(0, 0));
        s.world.set_block(3, 82, 2, blocks::LAVA);

        let id = s.next_entity_id;
        s.spawn_item(1, 1, [2.8, 82.25, 2.5], [0.3, -2.0, 0.0], 40);
        s.tick_entities();

        assert_eq!(s.entities[&id].pos.map(|v| v.floor() as i32), [3, 80, 2]);
    }

    #[test]
    fn lava_path_checks_endpoints_and_skips_cells_only_grazed_at_a_corner() {
        let mut world = World::with_lighting(false);
        world.insert_chunk(Chunk::empty(0, 0));
        let start = [2.5, 80.5, 2.5];
        let corner = [3.0, 81.0, 3.0];
        let end = [3.5, 81.5, 3.5];
        world.set_block(3, 80, 2, blocks::LAVA);
        assert!(!crosses_lava(&world, start, end));
        assert!(!crosses_lava(&world, end, start));
        assert!(!crosses_lava(&world, start, start));

        world.set_block(3, 81, 3, blocks::LAVA);
        assert!(crosses_lava(&world, start, corner));
        assert!(crosses_lava(&world, corner, start));
        assert!(crosses_lava(&world, corner, corner));
    }

    #[test]
    fn crowded_unmergeable_items_respect_comparison_budget() {
        let mut s = Server::new(1, Generator::Flat);
        s.generate_now(0, 0);
        for _ in 0..1024 {
            s.spawn_item(1, 40, [2.5, 80.0, 2.5], [0.0; 3], 40);
        }
        assert_eq!(s.merge_entities(), 4096);
        assert_eq!(s.entities.len(), 1024);
        assert!(s.entities.values().all(|e| e.count == 40));
        assert_eq!(s.merge_entities(), 4096);
    }

    #[test]
    fn merge_grid_filters_full_distant_and_other_items_and_orders_neighbor_ids() {
        let mut s = Server::new(1, Generator::Flat);
        s.generate_now(0, 0);
        // Both neighboring cells are visited before comparing, in global ID order.
        s.spawn_item(1, 40, [2.0, 80.0, 2.5], [0.0; 3], 40);
        s.spawn_item(1, 24, [2.5, 80.0, 2.5], [0.0; 3], 40);
        s.spawn_item(1, 24, [1.5, 80.0, 2.5], [0.0; 3], 40);
        assert_eq!(s.merge_entities(), 1);
        assert_eq!(s.entities[&1].count, 64);
        assert!(!s.entities.contains_key(&2));
        assert_eq!(s.entities[&3].count, 24);
        s.entities.clear();
        for _ in 0..1024 {
            s.spawn_item(1, 64, [2.5, 80.0, 2.5], [0.0; 3], 40);
        }
        assert_eq!(s.merge_entities(), 0);
        s.entities.clear();
        s.spawn_item(1, 40, [2.5, 80.0, 2.5], [0.0; 3], 40);
        s.spawn_item(2, 40, [2.5, 80.0, 2.5], [0.0; 3], 40);
        s.spawn_item(1, 40, [8.5, 80.0, 2.5], [0.0; 3], 40);
        assert_eq!(s.merge_entities(), 0);
    }

    fn survival() -> (Server, [i32; 3]) {
        let mut s = Server::new(1, Generator::Flat);
        s.set_game_mode(GameMode::Survival);
        s.connect(1);
        s.handle_packet(
            1,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
        s.tick();
        let [x, y, z] = s.spawn();
        s.take_outbox();
        (s, [x.floor() as i32, y as i32, z.floor() as i32])
    }
    fn dig_start(s: &mut Server, id: u32, [x, y, z]: [i32; 3]) {
        s.handle_packet(id, &C2S::DigStart { x, y, z }.encode());
    }
    fn edit(s: &mut Server, [x, y, z]: [i32; 3], state: u16) {
        s.handle_packet(1, &C2S::SetBlock { x, y, z, state }.encode());
    }
    fn inventories(s: &mut Server) -> Vec<S2C> {
        decode_all(s.take_outbox())
            .into_iter()
            .filter_map(|(_, p)| matches!(p, S2C::Inventory { .. }).then_some(p))
            .collect()
    }

    #[test]
    fn doors_face_the_player_and_place_only_with_room_for_both_halves() {
        let (mut s, [x, y, z]) = survival();
        let pos = [x, y, z + 1];
        let item = items::for_block(blocks::OAK_DOOR).unwrap();
        let stack = Stack {
            item,
            count: 1,
            damage: 0,
        };
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, Some(stack))
            .unwrap();
        for (yaw, facing) in [(0.0, 0), (90.0, 3), (180.0, 1), (270.0, 2)] {
            s.clients.get_mut(&1).unwrap().yaw = yaw;
            let lower = blocks::door_state(blocks::OAK_DOOR, facing, false, false);
            for blocked in [blocks::STONE, blocks::WATER] {
                s.world.set_block(x, y + 1, z + 1, blocked);
                edit(&mut s, pos, lower);
                s.tick();
                assert_eq!(s.get_block(x, y, z + 1), Some(blocks::AIR));
                assert_eq!(s.get_block(x, y + 1, z + 1), Some(blocked));
                assert_eq!(s.clients[&1].inventory.selected_stack(), Some(stack));
            }
            s.world.set_block(x, y + 1, z + 1, blocks::AIR);
            for invalid in [lower ^ 1, lower + 2] {
                edit(&mut s, pos, invalid);
                s.tick();
                assert_eq!(s.get_block(x, y, z + 1), Some(blocks::AIR));
                assert_eq!(s.get_block(x, y + 1, z + 1), Some(blocks::AIR));
            }
            edit(&mut s, pos, blocks::OAK_DOOR);
            s.tick();
            assert_eq!(s.get_block(x, y, z + 1), Some(lower));
            assert_eq!(s.get_block(x, y + 1, z + 1), Some(lower + 2));
            assert!(s.clients[&1].inventory.selected_stack().is_none());
            s.world.set_block(x, y, z + 1, blocks::AIR);
            s.world.set_block(x, y + 1, z + 1, blocks::AIR);
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .set(0, Some(stack))
                .unwrap();
        }
    }

    #[test]
    fn door_placement_at_the_build_ceiling_requires_space_for_both_halves() {
        let (mut server, [x, _, z]) = survival();
        let stack = Stack {
            item: items::for_block(blocks::OAK_DOOR).unwrap(),
            count: 1,
            damage: 0,
        };
        let top = MIN_Y + HEIGHT - 1;
        let client = server.clients.get_mut(&1).unwrap();
        client.pos[1] = f64::from(top - 2);
        client.inventory.set(0, Some(stack)).unwrap();

        server
            .world
            .set_block(x, top - 1, z + 1, blocks::STONE)
            .unwrap();
        edit(&mut server, [x, top, z + 1], blocks::OAK_DOOR);
        server.tick();
        assert_eq!(server.get_block(x, top, z + 1), Some(blocks::AIR));
        assert_eq!(server.clients[&1].inventory.selected_stack(), Some(stack));

        server
            .world
            .set_block(x, top - 1, z + 1, blocks::AIR)
            .unwrap();
        server
            .world
            .set_block(x, top - 2, z + 1, blocks::STONE)
            .unwrap();
        edit(&mut server, [x, top - 1, z + 1], blocks::OAK_DOOR);
        server.tick();
        let lower = server.get_block(x, top - 1, z + 1).unwrap();
        assert!(matches!(
            blocks::door_facing_half_open(lower),
            Some((_, false, false))
        ));
        assert_eq!(server.get_block(x, top, z + 1), Some(lower + 2));
        assert_eq!(server.clients[&1].inventory.selected_stack(), None);
    }

    #[test]
    fn same_tick_container_replacement_closes_all_old_viewers() {
        for (old, replacement) in [
            (blocks::BLAST_FURNACE, blocks::SMOKER),
            (blocks::CHEST, blocks::BARREL),
        ] {
            let (mut server, [x, y, z]) = survival();
            let pos = [x + 1, y, z];
            server.edit_block(1, pos, old, false, false, true);
            for id in [1, 2] {
                if id == 2 {
                    server.connect(2);
                    let pos = server.clients[&1].pos;
                    let viewer = server.clients.get_mut(&2).unwrap();
                    viewer.joined = true;
                    viewer.pos = pos;
                }
                server.apply(id, C2S::UseBlock { x: x + 1, y, z });
            }
            let furnace = old == blocks::BLAST_FURNACE;
            let screen = if furnace {
                inventory::Screen::Furnace { pos }
            } else {
                inventory::Screen::Chest { pos }
            };
            if furnace {
                server.set_workstation_state(pos, old + 1);
            }
            for id in [1, 2] {
                assert_eq!(server.clients[&id].inventory.screen, screen);
            }
            server.break_exploded_block(pos, false);
            server.edit_block(1, pos, replacement, false, false, true);
            for id in [1, 2] {
                assert_eq!(
                    server.clients[&id].inventory.screen,
                    inventory::Screen::None
                );
                assert!(server.clients[&id].inventory_dirty);
            }
        }
    }

    #[test]
    fn workstations_place_inactive_and_face_the_player_or_the_clicked_side() {
        let (mut s, [x, y, z]) = survival();
        let pos = [x, y, z + 1];
        for (selected, invalid, placed) in [
            (
                blocks::BLAST_FURNACE,
                Some(blocks::BLAST_FURNACE + 1),
                blocks::BLAST_FURNACE + 6,
            ),
            (blocks::SMOKER, Some(blocks::SMOKER + 1), blocks::SMOKER + 6),
            (blocks::GRINDSTONE, None, blocks::GRINDSTONE + 3),
            (blocks::STONECUTTER, None, blocks::STONECUTTER + 3),
            (blocks::LOOM, None, blocks::LOOM + 3),
            (blocks::LECTERN, None, blocks::LECTERN + 3),
            (
                blocks::CAULDRON,
                Some(blocks::CAULDRON + 3),
                blocks::CAULDRON,
            ),
            (
                blocks::COMPOSTER,
                Some(blocks::COMPOSTER + 8),
                blocks::COMPOSTER,
            ),
            (
                blocks::BARREL + 2,
                Some(blocks::BARREL + 3),
                blocks::BARREL + 2,
            ),
        ] {
            let client = s.clients.get_mut(&1).unwrap();
            client.yaw = 90.0;
            let stack = Some(Stack {
                item: items::for_block(selected).unwrap(),
                count: 1,
                damage: 0,
            });
            client.inventory.set(0, stack).unwrap();
            if let Some(state) = invalid {
                edit(&mut s, pos, state);
                s.tick();
                assert_eq!(s.get_block(x, y, z + 1), Some(blocks::AIR));
                assert_eq!(s.clients[&1].inventory.selected_stack(), stack);
            }
            edit(&mut s, pos, selected);
            s.tick();
            assert_eq!(s.get_block(x, y, z + 1), Some(placed));
            assert!(s.clients[&1].inventory.selected_stack().is_none());
            s.world.set_block(x, y, z + 1, blocks::AIR);
        }
    }

    #[test]
    fn using_either_door_half_swings_both_and_changes_player_clearance() {
        let (mut s, [x, y, z]) = survival();
        let z = z + 1;
        let lower = blocks::OAK_DOOR;
        s.world.set_block(x, y, z, lower);
        s.world.set_block(x, y + 1, z, lower + 2);
        let start = [f64::from(x) + 0.5, f64::from(y), f64::from(z) - 0.5];
        let end = [start[0], start[1], start[2] + 2.0];
        assert!(!movement_clear(&s.world, start, end));
        for (clicked_y, open) in [(y + 1, 1), (y, 0)] {
            s.handle_packet(1, &C2S::UseBlock { x, y: clicked_y, z }.encode());
            s.tick();
            assert_eq!(s.get_block(x, y, z), Some(lower + open));
            assert_eq!(s.get_block(x, y + 1, z), Some(lower + 2 + open));
            assert_eq!(movement_clear(&s.world, start, end), open == 1);
        }
    }

    #[test]
    fn mining_either_door_half_or_its_support_drops_one_door() {
        for offset in [-1, 0, 1] {
            let (mut s, [x, y, z]) = survival();
            let z = z + 1;
            let lower = blocks::BIRCH_DOOR + 1;
            s.world.set_block(x, y - 1, z, blocks::OAK_PLANKS);
            s.world.set_block(x, y, z, lower);
            s.world.set_block(x, y + 1, z, lower + 2);
            dig_start(&mut s, 1, [x, y + offset, z]);
            for _ in 0..=items::mining(lower, None).unwrap().0 {
                s.tick();
            }
            assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
            assert_eq!(s.get_block(x, y + 1, z), Some(blocks::AIR));
            let door_item = items::for_block(lower).unwrap();
            assert_eq!(
                s.entities
                    .values()
                    .filter(|drop| drop.item == door_item)
                    .map(|drop| u32::from(drop.count))
                    .sum::<u32>(),
                1
            );
            assert_eq!(s.entities.len(), if offset == -1 { 2 } else { 1 });
        }
    }

    #[test]
    fn lanterns_and_ladders_need_their_support_and_drop_their_item() {
        for state in [
            blocks::LANTERN,
            blocks::LANTERN + 1,
            blocks::LADDER,
            blocks::LADDER + 1,
            blocks::LADDER + 2,
            blocks::LADDER + 3,
        ] {
            let (mut s, [x, y, z]) = survival();
            let pos = [x + 2, y + 2, z + 2];
            let face = blocks::attachment_face(state).unwrap();
            let support = std::array::from_fn(|axis| pos[axis] - blocks::FACE_NORMALS[face][axis]);
            let [sx, sy, sz] = support;
            let item = items::for_block(state).unwrap();
            let stack = Stack {
                item,
                count: 1,
                damage: 0,
            };
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .set(0, Some(stack))
                .unwrap();

            edit(&mut s, pos, state);
            s.tick();
            assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(blocks::AIR));
            assert_eq!(s.clients[&1].inventory.selected_stack(), Some(stack));

            s.world.set_block(sx, sy, sz, blocks::STONE);
            edit(&mut s, pos, state);
            s.tick();
            assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(state));
            assert!(s.clients[&1].inventory.selected_stack().is_none());

            s.change_block(1, support, blocks::AIR, false);
            assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(blocks::AIR));
            assert_eq!(s.entities.len(), 1);
            let drop = s.entities.values().next().unwrap();
            assert_eq!((drop.item, drop.count), (item, 1));
        }
    }

    #[test]
    fn lily_pads_need_source_water_and_drop_when_broken_or_unsupported() {
        let pad = blocks::parse_state("lily_pad").unwrap();
        let item = items::by_name("lily_pad").unwrap();
        for (old, below, places) in [
            (blocks::AIR, blocks::WATER, true),
            (blocks::AIR, blocks::FLOWING_WATER, false),
            (blocks::AIR, blocks::ICE, false),
            (blocks::AIR, blocks::SEAGRASS, false),
            (blocks::SHORT_GRASS, blocks::WATER, false),
            (blocks::WATER, blocks::WATER, false),
        ] {
            let (mut server, [x, y, z]) = survival();
            let pos = [x + 2, y + 1, z];
            server.world.set_block(x + 2, y, z, below);
            server.world.set_block(pos[0], pos[1], pos[2], old);
            server.clients.get_mut(&1).unwrap().inventory.add(item, 1);
            edit(&mut server, pos, pad);
            server.tick();
            assert_eq!(
                server.get_block(pos[0], pos[1], pos[2]),
                Some(if places { pad } else { old })
            );
            if places {
                let collisions = physics::BlockWorld(|x, y, z| server.get_block(x, y, z));
                let player =
                    physics::Player::new([x as f64 + 2.5, y as f64 + 1.0625, z as f64 + 0.5]);
                assert!(player.is_clear(&collisions) && player.is_grounded(&collisions));

                dig_start(&mut server, 1, pos);
                server.tick();
                assert_eq!(server.get_block(pos[0], pos[1], pos[2]), Some(blocks::AIR));
                assert_eq!(server.entities.len(), 1);
                assert_eq!(server.entities.values().next().unwrap().item, item);
                server.entities.clear();

                server.world.set_block(pos[0], pos[1], pos[2], pad);
                server.change_block_naturally([x + 2, y, z], blocks::AIR);
                assert_eq!(server.get_block(pos[0], pos[1], pos[2]), Some(blocks::AIR));
                assert_eq!(server.entities.len(), 1);
                assert_eq!(server.entities.values().next().unwrap().item, item);
            }
        }
    }

    #[test]
    fn sugar_cane_needs_water_beside_its_base_and_loses_the_whole_column() {
        for water in [blocks::WATER, blocks::FLOWING_WATER] {
            let (mut server, [x, y, z]) = survival();
            let pos = [x + 2, y + 1, z];
            let item = items::for_block(blocks::SUGAR_CANE).unwrap();
            server.clients.get_mut(&1).unwrap().inventory.add(item, 2);
            server.world.set_block(x + 2, y, z, blocks::DIRT);
            edit(&mut server, pos, blocks::SUGAR_CANE);
            server.tick();
            assert_eq!(server.get_block(x + 2, y + 1, z), Some(blocks::AIR));
            server.world.set_block(x + 2, y, z + 1, water);
            edit(&mut server, pos, blocks::SUGAR_CANE);
            edit(&mut server, [x + 2, y + 2, z], blocks::SUGAR_CANE);
            server.tick();
            assert_eq!(server.get_block(x + 2, y + 2, z), Some(blocks::SUGAR_CANE));
            server.change_block_naturally([x + 2, y, z + 1], blocks::AIR);
            assert_eq!(server.get_block(x + 2, y + 1, z), Some(blocks::AIR));
            assert_eq!(server.get_block(x + 2, y + 2, z), Some(blocks::AIR));
            assert_eq!(
                server
                    .entities
                    .values()
                    .map(|drop| (drop.item, drop.count))
                    .collect::<Vec<_>>(),
                [(item, 1); 2]
            );
        }
    }

    #[test]
    fn berry_bushes_grow_with_random_ticks_and_bone_meal_then_reset_on_use() {
        for age in [2_u8, 3] {
            let (mut server, [x, y, z]) = survival();
            let z = z + 2;
            let pos = [x, y, z];
            let berries = items::by_name("sweet_berries").unwrap();
            server
                .clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .add(berries, 1);
            server.world.set_block(x, y - 1, z, blocks::MOSS_BLOCK);
            edit(&mut server, pos, blocks::SWEET_BERRY_BUSH);
            server.tick();
            assert_eq!(server.get_block(x, y, z), Some(blocks::SWEET_BERRY_BUSH));
            let win = (0..)
                .find(|&seed| jmath::JavaRandom::new(seed).next_int_bound(5) == 0)
                .unwrap();
            server.random_tick_at(pos, (win as u64) << 12);
            assert_eq!(
                server.get_block(x, y, z),
                Some(blocks::SWEET_BERRY_BUSH + 1)
            );

            let meal = items::by_name("bone_meal").unwrap();
            server
                .clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .add(meal, u32::from(age - 1));
            let use_block = C2S::UseBlock { x, y, z }.encode();
            for _ in 1..age {
                server.handle_packet(1, &use_block);
            }
            server.tick();
            assert_eq!(
                server.get_block(x, y, z),
                Some(blocks::SWEET_BERRY_BUSH + u16::from(age))
            );
            assert!(server.clients[&1].inventory.selected_stack().is_none());
            server.handle_packet(1, &use_block);
            server.tick();
            assert_eq!(
                server.get_block(x, y, z),
                Some(blocks::SWEET_BERRY_BUSH + 1)
            );
            assert_eq!(server.entities.len(), 1);
            let drop = server.entities.values().next().unwrap();
            assert_eq!(drop.item, berries);
            assert!((age - 1..=age).contains(&drop.count));
        }
    }

    #[test]
    fn ground_cover_requires_soil_and_drops_when_support_breaks() {
        for cover in [
            blocks::PINK_PETALS,
            blocks::WILDFLOWERS,
            blocks::LEAF_LITTER,
        ] {
            let (mut server, [x, y, z]) = survival();
            let pos = [x + 2, y + 1, z];
            let item = items::for_block(cover).unwrap();
            server.clients.get_mut(&1).unwrap().inventory.add(item, 1);
            for invalid in [blocks::AIR, blocks::WATER] {
                server.world.set_block(x + 2, y, z, invalid);
                edit(&mut server, pos, cover);
                server.tick();
                assert_eq!(server.get_block(x + 2, y + 1, z), Some(blocks::AIR));
            }
            server.world.set_block(x + 2, y, z, blocks::MUD);
            edit(&mut server, pos, cover);
            server.tick();
            assert_eq!(server.get_block(x + 2, y + 1, z), Some(cover));
            server.change_block_naturally([x + 2, y, z], blocks::AIR);
            assert_eq!(server.get_block(x + 2, y + 1, z), Some(blocks::AIR));
            assert_eq!(
                server
                    .entities
                    .values()
                    .map(|drop| (drop.item, drop.count))
                    .collect::<Vec<_>>(),
                [(item, 1)]
            );
        }
    }

    #[test]
    fn amethyst_cluster_drops_more_shards_when_mined_with_a_pickaxe() {
        for (held, count) in [(None, 2), (Some("wooden_pickaxe"), 4)] {
            let (mut server, [x, y, z]) = survival();
            let z = z + 2;
            if let Some(name) = held {
                server
                    .clients
                    .get_mut(&1)
                    .unwrap()
                    .inventory
                    .add(items::by_name(name).unwrap(), 1);
            }
            server.world.set_block(x, y, z, blocks::AMETHYST_CLUSTER);
            dig_start(&mut server, 1, [x, y, z]);
            server.tick();
            assert_eq!(server.get_block(x, y, z), Some(blocks::AIR));
            assert_eq!(server.entities.len(), 1);
            let drop = server.entities.values().next().unwrap();
            assert_eq!(
                (Some(drop.item), drop.count),
                (items::by_name("amethyst_shard"), count)
            );
        }
    }

    #[test]
    fn bamboo_stands_on_soil_or_bamboo_and_falls_as_a_column() {
        let stalk = blocks::parse_state("bamboo[leaves=none]").unwrap();
        let leafy = blocks::parse_state("bamboo[leaves=yes]").unwrap();
        let item = items::by_name("bamboo").unwrap();
        assert_eq!(items::for_block(leafy), Some(item));
        for (below, places) in [
            (blocks::GRASS_BLOCK, true),
            (blocks::SAND, true),
            (stalk, true),
            (blocks::STONE, false),
            (blocks::WATER, false),
        ] {
            let (mut server, [x, y, z]) = survival();
            let pos = [x + 2, y + 1, z];
            server.world.set_block(x + 2, y, z, below);
            server.world.set_block(pos[0], pos[1], pos[2], blocks::AIR);
            server.clients.get_mut(&1).unwrap().inventory.add(item, 1);
            edit(&mut server, pos, stalk);
            server.tick();
            let expected = if places { stalk } else { blocks::AIR };
            assert_eq!(
                server.get_block(pos[0], pos[1], pos[2]),
                Some(expected),
                "{below}"
            );
        }
        // A column falls apart when its soil goes, dropping one item per segment.
        let (mut server, [x, y, z]) = survival();
        server.world.set_block(x + 2, y, z, blocks::DIRT);
        for (dy, state) in [(1, stalk), (2, stalk), (3, leafy)] {
            server.world.set_block(x + 2, y + dy, z, state);
        }
        let collisions = physics::BlockWorld(|x, y, z| server.get_block(x, y, z));
        // The pole is thin: a player beside its center does not touch it.
        let player = physics::Player::new([x as f64 + 2.5, y as f64 + 1.0, z as f64 + 1.3]);
        assert!(player.is_clear(&collisions));
        server.change_block_naturally([x + 2, y, z], blocks::AIR);
        for dy in 1..=3 {
            assert_eq!(server.get_block(x + 2, y + dy, z), Some(blocks::AIR));
        }
        let drops: u32 = server.entities.values().map(|e| u32::from(e.count)).sum();
        assert_eq!(drops, 3);
        assert!(server.entities.values().all(|e| e.item == item));
    }

    #[test]
    fn vines_hang_from_matching_vines_and_fall_when_their_support_is_gone() {
        let north = blocks::parse_state("vine[facing=north]").unwrap();
        let south = blocks::parse_state("vine[facing=south]").unwrap();
        let item = items::by_name("vine").unwrap();
        for support in [
            blocks::STONE,
            blocks::parse_state("jungle_leaves[persistent=true]").unwrap(),
        ] {
            let (mut server, [sx, y, z]) = survival();
            let x = sx + 2;
            let top = [x, y + 2, z];
            let middle = [x, y + 1, z];
            let bottom = [x, y, z];
            server.clients.get_mut(&1).unwrap().inventory.add(item, 4);
            edit(&mut server, top, north);
            server.tick();
            assert_eq!(server.get_block(x, y + 2, z), Some(blocks::AIR));
            server.world.set_block(x, y + 2, z - 1, support);
            edit(&mut server, top, south);
            server.tick();
            assert_eq!(server.get_block(x, y + 2, z), Some(blocks::AIR));
            edit(&mut server, top, north);
            server.tick();
            assert_eq!(server.get_block(x, y + 2, z), Some(north));
            edit(&mut server, middle, south);
            server.tick();
            assert_eq!(server.get_block(x, y + 1, z), Some(blocks::AIR));
            edit(&mut server, middle, north);
            edit(&mut server, bottom, north);
            server.tick();
            assert_eq!(server.get_block(x, y + 1, z), Some(north));
            assert_eq!(server.get_block(x, y, z), Some(north));
            assert!(movement_clear(
                &server.world,
                [x as f64 + 0.5, y as f64, z as f64 + 1.5],
                [x as f64 + 0.5, y as f64, z as f64 + 0.3],
            ));

            server.change_block_naturally([x, y + 2, z - 1], blocks::AIR);
            for vy in y..=y + 2 {
                assert_eq!(server.get_block(x, vy, z), Some(blocks::AIR));
            }
            assert!(server.entities.is_empty());

            server.world.set_block(x, y + 2, z - 1, blocks::STONE);
            edit(&mut server, top, north);
            dig_start(&mut server, 1, top);
            server.tick();
            assert_eq!(server.get_block(x, y + 2, z), Some(blocks::AIR));
            assert!(server.entities.is_empty());
        }
    }

    #[test]
    fn rejected_cave_vine_also_corrects_the_head_above() {
        let head = blocks::cave_vine_head();
        let (mut s, [sx, y, z]) = survival();
        let x = sx + 2;
        s.world.set_block(x, y + 4, z, blocks::STONE);
        s.world.set_block(x, y + 3, z, head);
        s.take_outbox();
        // No cave vines in the inventory: the server rejects the placement.
        edit(&mut s, [x, y + 2, z], head);
        s.tick();
        let mut updates: Vec<_> = decode_all(s.take_outbox())
            .into_iter()
            .filter_map(|(to, p)| match p {
                S2C::BlockUpdate { x, y, z, state } => Some((to, [x, y, z], state)),
                _ => None,
            })
            .collect();
        updates.sort();
        assert_eq!(
            updates,
            vec![(1, [x, y + 2, z], blocks::AIR), (1, [x, y + 3, z], head)]
        );
        assert_eq!(s.get_block(x, y + 3, z), Some(head));
    }

    #[test]
    fn cave_blocks_place_on_their_supports_and_fall_in_a_chain() {
        let down = blocks::parse_state("pointed_dripstone[direction=down]").unwrap();
        let up = blocks::parse_state("pointed_dripstone[direction=up]").unwrap();
        let body = blocks::parse_state("cave_vines[part=body]").unwrap();
        let head = blocks::parse_state("cave_vines[part=head]").unwrap();
        let carpet = blocks::parse_state("moss_carpet").unwrap();
        let drip_item = items::by_name("pointed_dripstone").unwrap();
        let carpet_item = items::by_name("moss_carpet").unwrap();

        let (mut s, [sx, y, z]) = survival();
        let x = sx + 2;
        s.clients.get_mut(&1).unwrap().inventory.add(drip_item, 16);
        s.world.set_block(x, y + 3, z, blocks::STONE);
        edit(&mut s, [x, y + 2, z + 1], down);
        s.tick();
        assert_eq!(s.get_block(x, y + 2, z + 1), Some(blocks::AIR));
        for dy in [2, 1, 0] {
            edit(&mut s, [x, y + dy, z], down);
            s.tick();
            assert_eq!(s.get_block(x, y + dy, z), Some(down));
        }
        s.world.set_block(x, y, z + 2, blocks::STONE);
        edit(&mut s, [x, y + 1, z + 3], up);
        s.tick();
        assert_eq!(s.get_block(x, y + 1, z + 3), Some(blocks::AIR));
        for dy in [1, 2, 3] {
            edit(&mut s, [x, y + dy, z + 2], up);
            s.tick();
            assert_eq!(s.get_block(x, y + dy, z + 2), Some(up));
        }
        s.entities.clear();
        s.change_block_naturally([x, y + 3, z], blocks::AIR);
        for dy in 0..=2 {
            assert_eq!(s.get_block(x, y + dy, z), Some(blocks::AIR));
        }
        assert_eq!(s.entities.len(), 3);
        assert!(s
            .entities
            .values()
            .all(|e| e.item == drip_item && e.count == 1));
        s.entities.clear();
        s.change_block_naturally([x, y, z + 2], blocks::AIR);
        for dy in 1..=3 {
            assert_eq!(s.get_block(x, y + dy, z + 2), Some(blocks::AIR));
        }
        assert_eq!(s.entities.len(), 3);
        assert!(s
            .entities
            .values()
            .all(|e| e.item == drip_item && e.count == 1));

        s.world.set_block(x, y, z + 4, blocks::GLASS);
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(
                0,
                Some(Stack {
                    item: carpet_item,
                    count: 2,
                    damage: 0,
                }),
            )
            .unwrap();
        edit(&mut s, [x, y + 1, z + 4], carpet);
        s.tick();
        assert_eq!(s.get_block(x, y + 1, z + 4), Some(blocks::AIR));
        s.world.set_block(x, y, z + 4, blocks::STONE);
        edit(&mut s, [x, y + 1, z + 4], carpet);
        s.tick();
        assert_eq!(s.get_block(x, y + 1, z + 4), Some(carpet));
        s.entities.clear();
        s.change_block_naturally([x, y, z + 4], blocks::AIR);
        assert_eq!(s.get_block(x, y + 1, z + 4), Some(blocks::AIR));
        assert_eq!(s.entities.len(), 1);
        assert_eq!(s.entities.values().next().unwrap().item, carpet_item);

        s.set_game_mode(GameMode::Creative);
        s.world.set_block(x, y + 3, z + 5, blocks::STONE);
        edit(&mut s, [x, y + 2, z + 5], body);
        s.tick();
        assert_eq!(s.get_block(x, y + 2, z + 5), Some(blocks::AIR));
        s.world.set_block(x, y + 3, z + 6, blocks::GLASS);
        edit(&mut s, [x, y + 2, z + 6], head);
        s.tick();
        assert_eq!(s.get_block(x, y + 2, z + 6), Some(blocks::AIR));
        for dy in [2, 1, 0] {
            edit(&mut s, [x, y + dy, z + 5], head);
            s.tick();
        }
        assert_eq!(s.get_block(x, y + 2, z + 5), Some(body));
        assert_eq!(s.get_block(x, y + 1, z + 5), Some(body));
        assert_eq!(s.get_block(x, y, z + 5), Some(head));
        s.set_game_mode(GameMode::Survival);
        s.entities.clear();
        s.change_block_naturally([x, y + 3, z + 5], blocks::AIR);
        for dy in 0..=2 {
            assert_eq!(s.get_block(x, y + dy, z + 5), Some(blocks::AIR));
        }
        assert!(s.entities.is_empty());

        s.set_game_mode(GameMode::Creative);
        s.world.set_block(x, y + 3, z + 5, blocks::STONE);
        for dy in [2, 1, 0] {
            edit(&mut s, [x, y + dy, z + 5], head);
            s.tick();
        }
        s.set_game_mode(GameMode::Survival);
        s.entities.clear();
        s.change_block_naturally([x, y + 1, z + 5], blocks::AIR);
        assert_eq!(s.get_block(x, y + 2, z + 5), Some(body));
        assert_eq!(s.get_block(x, y + 1, z + 5), Some(blocks::AIR));
        assert_eq!(s.get_block(x, y, z + 5), Some(blocks::AIR));
        assert!(s.entities.is_empty());
    }

    #[test]
    fn torches_place_only_against_full_faces_and_consume_the_held_item() {
        let torch = items::by_name("torch").unwrap();
        let run = || {
            let (mut s, [x, y, z]) = survival();
            let pos @ [x, y, z] = [x + 2, y + 1, z + 2];
            let mut stack = Stack {
                item: torch,
                count: 8,
                damage: 0,
            };
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .set(0, Some(stack))
                .unwrap();
            for (face, [dx, dy, dz]) in blocks::FACE_NORMALS.into_iter().enumerate() {
                let state = blocks::torch_for_face(face).unwrap_or(blocks::TORCH);
                let [sx, sy, sz] = [x - dx, y - dy, z - dz];
                s.world.set_block(x, y, z, blocks::AIR);
                s.world.set_block(sx, sy, sz, blocks::OAK_FENCE);
                edit(&mut s, pos, state);
                s.tick();
                assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
                assert_eq!(s.clients[&1].inventory.selected_stack(), Some(stack));

                // A transparent cube, a top slab, and solid cube sides can all support torches.
                let support = match face {
                    1 => blocks::OAK_SLAB + 1,
                    3 => blocks::GLASS,
                    _ => blocks::STONE,
                };
                s.world.set_block(sx, sy, sz, support);
                if face == 0 {
                    // None of the supported states can attach to the underside.
                    for state in blocks::TORCH..blocks::COUNT {
                        edit(&mut s, pos, state);
                    }
                    s.tick();
                    assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
                    assert_eq!(s.clients[&1].inventory.selected_stack(), Some(stack));
                } else {
                    s.world.set_block(x, y, z, blocks::DIRT);
                    edit(&mut s, pos, state);
                    s.tick();
                    assert_eq!(s.get_block(x, y, z), Some(blocks::DIRT));
                    assert_eq!(s.clients[&1].inventory.selected_stack(), Some(stack));
                    s.world.set_block(x, y, z, blocks::SHORT_GRASS);
                    edit(&mut s, pos, state);
                    s.tick();
                    stack.count -= 1;
                    assert_eq!(s.get_block(x, y, z), Some(state));
                    assert_eq!(s.clients[&1].inventory.selected_stack(), Some(stack));
                }
                s.world.set_block(sx, sy, sz, blocks::AIR);
            }
            s.state_hash()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn mining_a_floor_or_wall_support_drops_one_torch() {
        for (face, [dx, dy, dz]) in blocks::FACE_NORMALS.into_iter().enumerate().skip(1) {
            let (mut s, [x, y, z]) = survival();
            let support @ [x, y, z] = [x + 2, y + 1, z + 2];
            let target = [x + dx, y + dy, z + dz];
            let torch = items::by_name("torch").unwrap();
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .set(
                    0,
                    Some(Stack {
                        item: torch,
                        count: 1,
                        damage: 0,
                    }),
                )
                .unwrap();
            s.world.set_block(x, y, z, blocks::DIRT);
            edit(&mut s, target, blocks::torch_for_face(face).unwrap());
            dig_start(&mut s, 1, support);
            for _ in 0..=12 {
                s.tick();
            }
            assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
            assert_eq!(
                s.world.get_block(target[0], target[1], target[2]),
                Some(blocks::AIR)
            );
            let drops: Vec<_> = s
                .entities
                .values()
                .filter(|entity| entity.item == torch)
                .collect();
            assert_eq!(drops.len(), 1);
            assert_eq!(drops[0].count, 1);
        }
    }

    #[test]
    fn a_stair_corner_can_remove_a_wall_torch_support() {
        let (mut s, [x, y, z]) = survival();
        let [x, y, z] = [x + 2, y + 1, z + 2];
        s.set_game_mode(GameMode::Creative);
        s.world.set_block(x, y, z, blocks::OAK_STAIRS);
        edit(&mut s, [x, y, z - 1], blocks::WALL_TORCH);
        s.tick();
        assert_eq!(s.get_block(x, y, z - 1), Some(blocks::WALL_TORCH));
        // The rear neighbor creates an inner corner with a full west face.
        edit(&mut s, [x, y, z + 1], blocks::OAK_STAIRS + 4);
        edit(&mut s, [x - 1, y, z], blocks::WALL_TORCH + 2);
        s.tick();
        assert_eq!(s.get_block(x - 1, y, z), Some(blocks::WALL_TORCH + 2));
        edit(&mut s, [x, y, z + 1], blocks::AIR);
        s.tick();
        assert_eq!(s.get_block(x - 1, y, z), Some(blocks::AIR));
        assert_eq!(s.get_block(x, y, z - 1), Some(blocks::WALL_TORCH));
        assert!(s.entities.is_empty());
    }

    #[test]
    fn survival_breaks_collect_and_placements_consume_all_block_states() {
        let (mut s, pos) = survival();
        assert_eq!(s.clients[&1].inventory, Inventory::default());
        for (state, placed) in [
            (blocks::STONE, blocks::COBBLESTONE),
            (blocks::OAK_SLAB + 1, blocks::OAK_SLAB + 1),
            (blocks::OAK_STAIRS + 7, blocks::OAK_STAIRS + 7),
        ] {
            s.world.set_block(pos[0], pos[1], pos[2], state);
            if state == blocks::STONE {
                let inv = &mut s.clients.get_mut(&1).unwrap().inventory;
                inv.set(
                    8,
                    Some(Stack {
                        item: items::by_name("wooden_pickaxe").unwrap(),
                        count: 1,
                        damage: 0,
                    }),
                )
                .unwrap();
                inv.select(8).unwrap();
            }
            let ticks = items::mining(
                state,
                s.clients[&1]
                    .inventory
                    .selected_stack()
                    .map(|stack| stack.item),
            )
            .unwrap()
            .0;
            dig_start(&mut s, 1, pos);
            for _ in 0..=ticks {
                s.tick();
            }
            let wear_updates = inventories(&mut s);
            assert_eq!(wear_updates.len(), usize::from(state == blocks::STONE));
            if state == blocks::STONE {
                assert!(matches!(&wear_updates[0], S2C::Inventory { slots, .. }
                    if slots[8] == Some((items::by_name("wooden_pickaxe").unwrap(), 1, 1))));
            }
            assert_eq!(s.entities.len(), 1);
            s.clients.get_mut(&1).unwrap().inventory.select(0).unwrap();
            assert!(s.clients[&1].inventory.selected_stack().is_none());
            for _ in 0..9 {
                s.tick();
            }
            assert!(s.entities.is_empty());
            assert_eq!(
                s.clients[&1].inventory.selected_stack(),
                Some(Stack {
                    item: items::for_block(placed).unwrap(),
                    count: 1,
                    damage: 0,
                })
            );
            assert_eq!(inventories(&mut s).len(), 1);
            edit(&mut s, pos, placed);
            s.tick();
            assert!(s.clients[&1].inventory.selected_stack().is_none());
            assert_eq!(inventories(&mut s).len(), 1);
            assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(placed));
        }
        // A stone item still places stone, independently of the mining override.
        s.world.set_block(pos[0], pos[1], pos[2], blocks::AIR);
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(
                0,
                Some(Stack {
                    item: items::by_name("stone").unwrap(),
                    count: 1,
                    damage: 0,
                }),
            )
            .unwrap();
        edit(&mut s, pos, blocks::STONE);
        s.tick();
        assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(blocks::STONE));
        assert!(s.clients[&1].inventory.selected_stack().is_none());
        assert_eq!(s.stats.packets_rejected, 0);
    }
    #[test]
    fn survival_places_persistent_leaves_and_mines_them_without_an_apple_roll() {
        let (mut s, [x, y, z]) = survival();
        s.seed = 5; // The first terrain-leaf drop at this seed would be an apple.
        assert!(s.leaf_drops_apple());
        let pos = [x + 1, y, z];
        let leaves = items::by_name("oak_leaves").unwrap();
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(
                0,
                Some(Stack {
                    item: leaves,
                    count: 1,
                    damage: 0,
                }),
            )
            .unwrap();
        edit(&mut s, pos, blocks::OAK_LEAVES);
        s.tick();
        assert_eq!(s.get_block(pos[0], y, z), Some(blocks::AIR));

        let placed = items::info(leaves).unwrap().block.unwrap();
        edit(&mut s, pos, placed);
        s.tick();
        assert_eq!(s.get_block(pos[0], y, z), Some(blocks::PLACED_OAK_LEAVES));
        assert!(s.clients[&1].inventory.selected_stack().is_none());

        dig_start(&mut s, 1, pos);
        let ticks = items::mining(placed, None).unwrap().0;
        for _ in 0..=ticks {
            s.tick();
        }
        assert_eq!(s.get_block(pos[0], y, z), Some(blocks::AIR));
        assert_eq!(s.entities.len(), 1);
        let drop = s.entities.values().next().unwrap();
        assert_eq!((drop.item, drop.count), (leaves, 1));
    }

    #[test]
    fn saplings_place_at_stage_zero_and_drop_when_their_support_breaks() {
        for first in (blocks::SPRUCE_SAPLING..blocks::ALLIUM)
            .filter(|&state| blocks::properties(state) == [("stage", "0")])
        {
            for support in [
                blocks::GRASS_BLOCK,
                blocks::DIRT,
                blocks::COARSE_DIRT,
                blocks::FARMLAND,
                blocks::MOIST_FARMLAND,
            ] {
                let (mut s, [x, y, z]) = survival();
                let pos = [x + 1, y, z];
                let below = [x + 1, y - 1, z];
                let item = items::for_block(first).unwrap();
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
                s.world
                    .set_block(below[0], below[1], below[2], blocks::STONE);
                edit(&mut s, pos, first);
                s.tick();
                assert_eq!(s.get_block(pos[0], y, z), Some(blocks::AIR));

                s.world.set_block(below[0], below[1], below[2], support);
                edit(&mut s, pos, first + 1);
                s.tick();
                assert_eq!(s.get_block(pos[0], y, z), Some(blocks::AIR));
                edit(&mut s, pos, first);
                s.tick();
                assert_eq!(s.get_block(pos[0], y, z), Some(first));
                assert!(s.clients[&1].inventory.selected_stack().is_none());

                s.change_block_naturally(below, blocks::COARSE_DIRT);
                assert_eq!(s.get_block(pos[0], y, z), Some(first));
                s.change_block_naturally(below, blocks::AIR);
                assert_eq!(s.get_block(pos[0], y, z), Some(blocks::AIR));
                assert_eq!(s.entities.len(), 1);
                let drop = s.entities.values().next().unwrap();
                assert_eq!((drop.item, drop.count), (item, 1));
            }
        }
    }

    #[test]
    fn survival_rejects_empty_wrong_items_and_unbreakable_blocks_with_correction() {
        let (mut s, pos) = survival();
        s.world.set_block(pos[0], pos[1], pos[2], blocks::AIR);
        edit(&mut s, pos, blocks::STONE);
        s.tick();
        assert_eq!(s.stats.packets_rejected, 1);
        assert_eq!(s.stats.edits_corrected, 1);
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .add(items::for_block(blocks::DIRT).unwrap(), 1);
        edit(&mut s, pos, blocks::STONE);
        s.tick();
        assert_eq!(s.stats.packets_rejected, 2);
        assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(blocks::AIR));
        for state in [blocks::BEDROCK, blocks::WATER] {
            s.world.set_block(pos[0], pos[1], pos[2], state);
            edit(&mut s, pos, blocks::AIR);
            s.tick();
            assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(state));
        }
        assert_eq!(s.stats.packets_rejected, 4);
        assert_eq!(s.stats.edits_corrected, 4);
        assert_eq!(s.clients[&1].inventory.selected_stack().unwrap().count, 1);
    }
    #[test]
    fn survival_placement_rejects_overwriting_bedrock_and_other_blocks() {
        for old in [blocks::BEDROCK, blocks::STONE] {
            let (mut s, [x, y, z]) = survival();
            s.world.set_block(x, y, z, old);
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .add(items::for_block(blocks::DIRT).unwrap(), 2);
            let before = s.inventory_data(1);
            edit(&mut s, [x, y, z], blocks::DIRT);
            s.tick();
            assert_eq!(s.get_block(x, y, z), Some(old));
            assert_eq!(s.inventory_data(1), before);
            assert_eq!(s.stats.blocks_changed, 0);
            assert_eq!(s.stats.packets_rejected, 1);
            assert_eq!(s.stats.edits_corrected, 1);
            let updates: Vec<_> = decode_all(s.take_outbox())
                .into_iter()
                .filter(|(_, p)| matches!(p, S2C::BlockUpdate { .. } | S2C::Inventory { .. }))
                .collect();
            assert_eq!(
                updates,
                vec![(
                    1,
                    S2C::BlockUpdate {
                        x,
                        y,
                        z,
                        state: old
                    }
                )]
            );
        }
    }

    #[test]
    fn survival_placement_allows_replaceable_blocks_and_slab_state_changes() {
        for (old, new) in [
            (blocks::AIR, blocks::DIRT),
            (blocks::WATER, blocks::DIRT),
            (blocks::SHORT_GRASS, blocks::DIRT),
            (blocks::OAK_SLAB, blocks::OAK_SLAB + 2),
        ] {
            let (mut s, [x, y, z]) = survival();
            s.world.set_block(x, y, z, old);
            let item = items::for_block(new).unwrap();
            s.clients.get_mut(&1).unwrap().inventory.add(item, 2);
            edit(&mut s, [x, y, z], new);
            s.tick();
            assert_eq!(s.get_block(x, y, z), Some(new));
            assert_eq!(
                s.clients[&1].inventory.selected_stack(),
                Some(Stack {
                    item,
                    count: 1,
                    damage: 0
                })
            );
            assert_eq!(s.stats.blocks_changed, 1);
            assert_eq!(s.stats.packets_rejected, 0);
            assert_eq!(s.stats.edits_corrected, 0);
            assert_eq!(inventories(&mut s).len(), 1);
        }
    }

    #[test]
    fn full_survival_inventory_preserves_dropped_overflow() {
        let (mut s, pos) = survival();
        let inv = &mut s.clients.get_mut(&1).unwrap().inventory;
        assert_eq!(inv.add(1, 36 * 64), 0);
        let before = inv.clone();
        s.world.set_block(pos[0], pos[1], pos[2], blocks::DIRT);
        dig_start(&mut s, 1, pos);
        for _ in 0..=12 {
            s.tick();
        }
        for _ in 0..10 {
            s.tick();
        }
        assert_eq!(s.entities.len(), 1);
        assert_eq!(s.clients[&1].inventory, before);
        assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(blocks::AIR));
        assert!(inventories(&mut s).is_empty());
    }
    #[test]
    fn slots_validate_permissions_ranges_and_resend_authoritative_inventory() {
        let (mut s, _) = survival();
        s.handle_packet(
            1,
            &C2S::CreativeSetSlot {
                slot: 0,
                item: 1,
                count: 1,
            }
            .encode(),
        );
        s.handle_packet(1, &C2S::SelectSlot { slot: 9 }.encode());
        s.tick();
        assert_eq!(s.stats.packets_rejected, 2);
        assert_eq!(s.clients[&1].inventory, Inventory::default());
        assert_eq!(inventories(&mut s).len(), 1);
        s.handle_packet(1, &C2S::SelectSlot { slot: 8 }.encode());
        s.tick();
        assert_eq!(s.clients[&1].inventory.selected(), 8);
        assert_eq!(inventories(&mut s).len(), 1);
        s.set_game_mode(GameMode::Creative);
        for packet in [
            C2S::CreativeSetSlot {
                slot: 36,
                item: 1,
                count: 1,
            },
            C2S::CreativeSetSlot {
                slot: 0,
                item: u16::MAX,
                count: 1,
            },
            C2S::CreativeSetSlot {
                slot: 0,
                item: 1,
                count: 65,
            },
            C2S::CreativeSetSlot {
                slot: 0,
                item: 1,
                count: 0,
            },
        ] {
            s.handle_packet(1, &packet.encode());
        }
        s.tick();
        assert_eq!(s.stats.packets_rejected, 6);
        assert_eq!(inventories(&mut s).len(), 1);
    }
    #[test]
    fn creative_defaults_edit_rules_and_inventory_batching() {
        let mut s = joined(2);
        s.tick();
        let packets = decode_all(s.take_outbox());
        assert!(matches!(packets[0].1, S2C::Welcome { game_mode: 0, .. }));
        assert!(matches!(packets[1].1, S2C::Inventory { selected: 0, .. }));
        assert_eq!(s.clients[&1].inventory, Inventory::creative());
        let [x, y, z] = s.spawn();
        let pos = [x.floor() as i32, y as i32, z.floor() as i32];
        let before = s.inventory_data(1);
        edit(&mut s, pos, blocks::WATER);
        edit(&mut s, pos, blocks::AIR);
        s.tick();
        assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(blocks::WATER));
        assert_eq!(s.stats.packets_rejected, 1);
        assert_eq!(s.stats.edits_corrected, 1);
        for state in [blocks::BEDROCK, blocks::AIR, blocks::OAK_STAIRS + 6] {
            edit(&mut s, pos, state);
        }
        s.tick();
        assert_eq!(s.stats.packets_rejected, 1);
        assert_eq!(
            s.get_block(pos[0], pos[1], pos[2]),
            Some(blocks::OAK_STAIRS + 6)
        );
        assert_eq!(s.inventory_data(1), before);
        assert!(inventories(&mut s).is_empty());
        for slot in [1, 2, 8] {
            s.handle_packet(1, &C2S::SelectSlot { slot }.encode());
        }
        s.handle_packet(
            1,
            &C2S::CreativeSetSlot {
                slot: 35,
                item: 1,
                count: 64,
            }
            .encode(),
        );
        s.tick();
        assert_eq!(inventories(&mut s).len(), 1);
        assert_eq!(s.clients[&1].inventory.selected(), 8);
        s.tick();
        assert!(inventories(&mut s).is_empty());
        s.handle_packet(
            1,
            &C2S::CreativeSetSlot {
                slot: 35,
                item: 0,
                count: 0,
            }
            .encode(),
        );
        s.tick();
        assert_eq!(s.clients[&1].inventory.slots()[35], None);
    }
    #[test]
    fn inventory_reconnect_and_hash_include_mode_and_client_order() {
        let (mut s, _) = survival();
        s.clients.get_mut(&1).unwrap().inventory.add(1, 70);
        s.clients.get_mut(&1).unwrap().inventory.select(5).unwrap();
        let bytes = s.inventory_data(1).unwrap();
        s.disconnect(1);
        assert_eq!(s.inventory_data(1), None);
        s.connect_at(1, false, None, Some(&bytes), protocol::PlayerSkin::Steve);
        assert_eq!(s.inventory_data(1), Some(bytes));
        let hash = s.state_hash();
        s.set_game_mode(GameMode::Creative);
        assert_ne!(s.state_hash(), hash);
        s.set_game_mode(GameMode::Survival);
        s.connect_at(
            1,
            false,
            None,
            Some(&[1, 2, 3]),
            protocol::PlayerSkin::Steve,
        );
        assert_eq!(s.clients[&1].inventory, Inventory::default());
        assert_ne!(s.state_hash(), hash);
        s.set_game_mode(GameMode::Creative);
        s.connect_at(1, false, None, Some(&[0]), protocol::PlayerSkin::Steve);
        assert_eq!(s.clients[&1].inventory, Inventory::creative());
        let mut a = Server::new(1, Generator::Flat);
        let mut b = Server::new(1, Generator::Flat);
        for id in [1, 2] {
            a.connect(id);
        }
        for id in [2, 1] {
            b.connect(id);
        }
        assert_eq!(a.state_hash(), b.state_hash());
    }

    fn position_packet(pos: [f64; 3]) -> Vec<u8> {
        C2S::PlayerPos {
            x: pos[0],
            y: pos[1],
            z: pos[2],
            yaw: 0.0,
            pitch: 0.0,
        }
        .encode()
    }

    #[test]
    fn terrain_spawn_and_prepared_chunks_match_worldgen() {
        for generator in [
            Generator::Terrain,
            Generator::Terrain2,
            Generator::Terrain2Villages,
            Generator::Terrain2VillagesV2,
            Generator::Terrain2Wild,
            Generator::Terrain2Flora,
        ] {
            for seed in [0, 2026, -71] {
                let mut server = Server::new(seed, generator);
                let [x, y, z] = worldgen::spawn_point(generator, seed);
                assert_eq!(server.spawn(), [x as f64 + 0.5, y as f64, z as f64 + 0.5]);
                assert!(y > worldgen::SEA_LEVEL + 1);
                let coords = (x.div_euclid(16), z.div_euclid(16));
                assert!(server.ensure_chunk(coords));
                assert_eq!(
                    server.world.chunks[&coords],
                    worldgen::generate(generator, seed, coords.0, coords.1)
                );
                assert_eq!(server.spawn(), server.spawn);
                assert_eq!(server.terrain.as_ref().unwrap().generator(), generator);
            }
        }
        assert!(Server::new(2026, Generator::DebugHills).terrain.is_none());
    }

    #[test]
    fn registry_shape_prediction_paths_are_accepted_by_server() {
        for (obstacle, roof, passes) in [
            (blocks::OAK_SLAB, false, true),
            (blocks::OAK_SLAB + 2, false, false),
            (blocks::OAK_SLAB + 1, true, true),
            (blocks::OAK_SLAB, true, false),
            (blocks::RED_FLOWER, false, true),
            (blocks::YELLOW_FLOWER, false, true),
            (blocks::SHORT_GRASS, false, true),
            (blocks::OAK_STAIRS + 6, false, true),
            (blocks::COBBLESTONE_STAIRS + 6, false, true),
            (blocks::OAK_FENCE, false, true),
        ] {
            let floor = if roof { 63.5 } else { 64.0 };
            let mut s = joined_at([0.5, floor, 1.5]);
            for x in 0..16 {
                for z in 0..16 {
                    s.world.set_block(
                        x,
                        63,
                        z,
                        if roof {
                            blocks::OAK_SLAB
                        } else {
                            blocks::STONE
                        },
                    );
                }
            }
            s.world
                .set_block(1, if roof { 65 } else { 64 }, 1, obstacle);
            let mut player = physics::Player::new([0.5, floor, 1.5]);
            let mut highest = floor;
            for _ in 0..18 {
                let before = player.position;
                player.tick(
                    physics::Input {
                        strafe: -1.0,
                        ..Default::default()
                    },
                    &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                );
                highest = highest.max(player.position[1]);
                assert!(movement_clear(&s.world, before, player.position));
                s.handle_packet(1, &position_packet(player.position));
                s.tick();
                assert_eq!(s.client_position(1), Some(player.position));
            }
            assert_eq!(s.stats.positions_rejected, 0);
            assert_eq!(
                player.position[0] > 1.0,
                passes,
                "state {obstacle}, roof {roof}"
            );
            if obstacle == blocks::OAK_FENCE {
                assert!(player.position[0] < 1.1);
            }
            if obstacle == blocks::OAK_SLAB && !roof {
                assert_eq!(highest, 64.5);
            }
        }
    }

    #[test]
    fn fence_jump_prediction_stays_blocked_but_airborne_step_routes_are_accepted() {
        let mut s = joined_at([0.5, 64.0, 1.5]);
        for x in 0..16 {
            for z in 0..16 {
                s.world.set_block(x, 63, z, blocks::STONE);
                if x == 1 {
                    s.world.set_block(x, 64, z, blocks::OAK_FENCE);
                }
            }
        }
        let mut player = physics::Player::new([0.5, 64.0, 1.5]);
        let mut highest = 64.0_f64;
        for _ in 0..60 {
            let before = player.position;
            player.tick(
                physics::Input {
                    strafe: -1.0,
                    jump: true,
                    ..Default::default()
                },
                &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
            );
            highest = highest.max(player.position[1]);
            assert!(player.position[0] < 1.1);
            assert!(movement_clear(&s.world, before, player.position));
            s.handle_packet(1, &position_packet(player.position));
            s.tick();
            assert_eq!(s.client_position(1), Some(player.position));
        }
        assert!(highest > 65.25 && highest < 65.26);
        assert_eq!(s.stats.positions_rejected, 0);
        // Normal prediction above cannot jump the 1.5-high fence. The server
        // deliberately validates only space, so its extra up/across/down route
        // accepts these airborne crossings without inferring velocity/support.
        assert!(movement_clear(&s.world, [0.5, 65.1, 1.5], [2.5, 65.1, 1.5]));
        for target_y in [65.1, 65.2522, 65.35] {
            // The spatial step route is clear for downward, horizontal and
            // upward reports from the jump apex alike.
            assert!(movement_clear(
                &s.world,
                [0.5, 65.2522, 1.5],
                [2.5, target_y, 1.5]
            ));
        }
        // A clear descent onto support is accepted even with nothing close
        // beneath the origin; support is not a prerequisite for this route.
        s.world.set_block(2, 64, 1, blocks::STONE);
        assert!(movement_clear(&s.world, [0.5, 65.7, 1.5], [2.5, 65.0, 1.5]));
        assert!(movement_clear(&s.world, [0.5, 65.5, 1.5], [2.5, 65.5, 1.5]));
    }

    #[test]
    fn water_is_passable_and_replaceable_but_glass_and_leaves_are_solid() {
        let mut s = flat_server();
        let from = [0.5, 70.0, 0.5];
        let to = [2.5, 70.0, 0.5];
        for material in [blocks::WATER, blocks::GLASS, blocks::OAK_LEAVES] {
            s.world.set_block(2, 70, 0, material);
            assert_eq!(
                movement_clear(&s.world, from, to),
                material == blocks::WATER
            );
        }
        let pos = s.clients[&1].pos;
        let (x, y, z) = (
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        );
        for material in [
            blocks::WATER,
            blocks::GLASS,
            blocks::OAK_LEAVES,
            blocks::STONE,
        ] {
            assert!(s.can_edit(1, x, y, z, material));
            s.handle_packet(
                1,
                &C2S::SetBlock {
                    x,
                    y,
                    z,
                    state: material,
                }
                .encode(),
            );
            s.tick();
            assert_eq!(s.get_block(x, y, z), Some(material));
        }
    }

    fn flat_server() -> Server {
        let mut s = Server::new(1, Generator::Flat);
        s.connect(1);
        s.handle_packet(
            1,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 3,
            }
            .encode(),
        );
        for _ in 0..20 {
            s.tick();
        }
        s.take_outbox();
        s
    }

    fn joined_at(position: [f64; 3]) -> Server {
        let mut s = Server::new(1, Generator::Flat);
        s.connect_at(1, false, Some(position), None, protocol::PlayerSkin::Steve);
        s.handle_packet(
            1,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 3,
            }
            .encode(),
        );
        for _ in 0..20 {
            s.tick();
        }
        s.take_outbox();
        s
    }

    #[test]
    fn diagonal_slab_corner_step_accepts_each_prediction_tick() {
        let start = [0.69, 64.0, 1.2];
        for batched in [false, true] {
            let mut s = joined_at(start);
            for x in 0..4 {
                for z in 0..4 {
                    s.world.set_block(x, 63, z, blocks::STONE);
                }
            }
            s.world.set_block(1, 64, 0, blocks::OAK_SLAB);
            let mut player = physics::Player::new(start);
            for _ in 0..2 {
                player.tick(
                    physics::Input::default(),
                    &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                );
            }
            assert!(player.on_ground);
            player.velocity = [0.15, -0.0784, 0.15];
            let ordinary = physics::resolve(
                &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                player.bounds(),
                player.velocity,
            );
            assert!(player.velocity[0] - ordinary[0] > COLLISION_TOLERANCE);
            for tick in 0..8 {
                player.tick(
                    physics::Input::default(),
                    &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                );
                if tick == 0 {
                    for (actual, expected) in player.position.into_iter().zip([0.84, 64.0, 1.35]) {
                        assert!((actual - expected).abs() < 1e-12);
                    }
                    assert!(player.on_ground);
                }
                s.handle_packet(1, &position_packet(player.position));
                if !batched {
                    s.tick();
                    assert_eq!(s.client_position(1), Some(player.position));
                    assert_eq!(s.stats.positions_rejected, 0, "tick {tick}");
                }
            }
            if batched {
                s.tick();
            }
            assert_eq!(s.stats.positions_rejected, 0);
            assert_eq!(s.client_position(1), Some(player.position));
        }
    }

    #[test]
    fn diagonal_slab_corner_landing_accepts_each_prediction_tick() {
        for floor in [0.0, 64.0] {
            let start = [0.69, floor + 0.8, 1.2];
            let mut s = joined_at(start);
            for x in 0..4 {
                for z in 0..4 {
                    s.world.set_block(x, floor as i32 - 1, z, blocks::STONE);
                    for y in floor as i32..floor as i32 + 4 {
                        s.world.set_block(x, y, z, blocks::AIR);
                    }
                }
            }
            s.world.set_block(1, floor as i32, 0, blocks::OAK_SLAB);
            let mut player = physics::Player::new(start);
            player.velocity = [0.15, -0.9, 0.15];
            assert!(!player.on_ground);
            let ordinary = physics::resolve(
                &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                player.bounds(),
                player.velocity,
            );
            assert!(player.velocity[0] - ordinary[0] > COLLISION_TOLERANCE);
            for tick in 0..8 {
                player.tick(
                    physics::Input::default(),
                    &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                );
                if tick == 0 {
                    // The landing route clears the corner and finishes exactly
                    // on the floor, despite starting airborne with vy=-0.9.
                    for (actual, expected) in player.position.into_iter().zip([0.84, floor, 1.35]) {
                        assert!((actual - expected).abs() < 1e-12);
                    }
                    assert!(player.on_ground);
                }
                s.handle_packet(1, &position_packet(player.position));
                s.tick();
                assert_eq!(s.stats.positions_rejected, 0, "floor {floor}, tick {tick}");
                assert_eq!(s.client_position(1), Some(player.position));
            }
        }
    }

    #[test]
    fn falling_around_stone_corner_onto_slab_accepts_each_prediction_tick() {
        for (start_y, velocity_y) in [(65.2, -1.3), (64.4, -0.5)] {
            let start = [0.69, start_y, 1.2];
            let mut s = joined_at(start);
            for x in 0..4 {
                for z in 0..4 {
                    s.world.set_block(x, 63, z, blocks::STONE);
                }
            }
            s.world.set_block(1, 64, 0, blocks::STONE);
            s.world.set_block(1, 64, 1, blocks::OAK_SLAB);
            let mut player = physics::Player::new(start);
            player.velocity = [0.15, velocity_y, 0.15];
            assert!(!player.on_ground);
            let ordinary = physics::resolve(
                &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                player.bounds(),
                player.velocity,
            );
            assert!(player.velocity[0] - ordinary[0] > COLLISION_TOLERANCE);
            for tick in 0..8 {
                player.tick(
                    physics::Input::default(),
                    &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                );
                if tick == 0 {
                    for (actual, expected) in player.position.into_iter().zip([0.84, 64.5, 1.35]) {
                        assert!((actual - expected).abs() < 1e-12);
                    }
                    assert!(player.on_ground);
                }
                s.handle_packet(1, &position_packet(player.position));
                s.tick();
                assert_eq!(
                    s.stats.positions_rejected, 0,
                    "start_y {start_y}, tick {tick}"
                );
                assert_eq!(s.client_position(1), Some(player.position));
            }
        }
    }

    #[test]
    fn survival_accepts_upward_slab_landings_with_individual_and_batched_packets() {
        let start = [0.69, 65.0, 0.5];
        for batched in [false, true] {
            let mut s = joined_at(start);
            s.set_game_mode(GameMode::Survival);
            for x in 0..4 {
                for z in 0..4 {
                    s.world.set_block(x, 63, z, blocks::STONE);
                }
            }
            s.world.set_block(1, 64, 0, blocks::OAK_SLAB);
            let mut player = physics::Player::new(start);
            for tick in 0..6 {
                if tick == 5 {
                    assert!(!player.on_ground);
                    assert!((player.position[1] - 64.23152379758702).abs() < 1e-12);
                    player.velocity[0] = 0.15;
                }
                player.tick(
                    physics::Input::default(),
                    &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                );
                s.handle_packet(1, &position_packet(player.position));
                if !batched {
                    s.tick();
                    assert_eq!(s.stats.packets_rejected, 0, "tick {tick}");
                    assert_eq!(s.client_position(1), Some(player.position));
                }
            }
            assert!(player.on_ground);
            for (actual, expected) in player.position.into_iter().zip([0.84, 64.5, 0.5]) {
                assert!((actual - expected).abs() < 1e-12);
            }
            if batched {
                s.tick();
                assert_eq!(s.stats.packets_rejected, 0);
                assert_eq!(s.client_position(1), Some(player.position));
            }
        }
    }

    #[test]
    fn survival_accepts_swimming_and_climbing_ashore_with_batched_or_individual_reports() {
        let start = [0.5, 64.0, 0.5];
        for batch_size in [1, 4] {
            let mut s = joined_at(start);
            s.set_game_mode(GameMode::Survival);
            for x in 0..8 {
                for y in 64..67 {
                    let state = if x >= 2 || (x == 1 && y < 66) {
                        blocks::STONE
                    } else {
                        blocks::WATER
                    };
                    s.world.set_block(x, y, 0, state);
                }
                s.world.set_block(x, 63, 0, blocks::STONE);
            }
            let mut player = physics::Player::new(start);
            let mut bobbed = false;
            let mut kicked = false;
            for tick in 0..132 {
                let before = player.position;
                player.tick(
                    physics::Input {
                        jump: tick < 120,
                        strafe: if (80..120).contains(&tick) { -1.0 } else { 0.0 },
                        ..Default::default()
                    },
                    &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
                );
                bobbed |= tick < 80 && before[1] > 66.6 && player.position[1] < 66.6;
                kicked |= player.in_water && player.velocity[1] == 0.3;
                s.handle_packet(1, &position_packet(player.position));
                if (tick + 1) % batch_size == 0 {
                    s.tick();
                    assert_eq!(s.stats.packets_rejected, 0, "tick {tick}, {player:?}");
                    assert_eq!(s.stats.positions_rejected, 0, "tick {tick}");
                    assert_eq!(s.client_position(1), Some(player.position));
                }
            }
            assert!(bobbed && kicked);
            assert!(
                player.position[0] > 2.0 && player.position[1] >= 67.0,
                "{player:?}"
            );
        }
    }

    #[test]
    fn survival_accepts_rising_in_lava_and_climbing_ashore() {
        let start = [0.5, 65.0, 0.5];
        let mut s = joined_at(start);
        s.set_game_mode(GameMode::Survival);
        for y in 64..67 {
            s.world.set_block(0, y, 0, blocks::LAVA);
            s.world.set_block(1, y, 0, blocks::STONE);
            s.world.set_block(2, y, 0, blocks::STONE);
        }
        s.world.set_block(0, 63, 0, blocks::STONE);
        let mut player = physics::Player::new(start);
        let mut kicked = false;
        for tick in 0..45 {
            player.tick(
                physics::Input {
                    jump: true,
                    strafe: -1.0,
                    ..Default::default()
                },
                &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
            );
            kicked |= player.in_water && player.velocity[1] == 0.3;
            s.handle_packet(1, &position_packet(player.position));
            s.tick();
            assert_eq!(s.stats.positions_rejected, 0, "tick {tick}, {player:?}");
            assert_eq!(s.client_position(1), Some(player.position));
            if player.on_ground && player.position[0] >= 1.0 && player.position[1] >= 67.0 {
                assert!(kicked);
                return;
            }
        }
        panic!("player did not climb ashore: {player:?}");
    }

    #[test]
    fn survival_checks_water_exit_rise_with_batched_or_individual_reports() {
        let from = [0.5, 66.25, 0.5];
        for batched in [false, true] {
            let start = if batched { [0.5, 66.5, 0.5] } else { from };
            let mut s = joined_at(start);
            s.set_game_mode(GameMode::Survival);
            s.world.set_block(0, 66, 0, blocks::WATER);
            let too_high = [0.5, from[1] + MAX_SURVIVAL_RISE + 0.125, 0.5];
            assert!(movement_clear(&s.world, from, too_high));

            if batched {
                // Descend in water before immediately reporting the exit.
                s.handle_packet(1, &position_packet(from));
            }
            s.handle_packet(1, &position_packet(too_high));
            s.tick();
            assert_eq!(s.client_position(1), Some(from));
            assert_eq!(s.stats.packets_rejected, 1);
            assert_eq!(s.stats.positions_rejected, 1);
            if batched {
                let movement = s.clients[&1].survival_movement;
                assert_eq!(movement.jump_base_y, Some(from[1]));
                assert!(movement.airborne_progress.is_none());
            }

            let exit = [0.5, from[1] + MAX_SURVIVAL_RISE, 0.5];
            s.handle_packet(1, &position_packet(exit));
            s.tick();
            assert_eq!(s.client_position(1), Some(exit));
            assert_eq!(s.stats.packets_rejected, 1);
            assert_eq!(s.stats.positions_rejected, 1);
            let movement = s.clients[&1].survival_movement;
            assert_eq!(movement.jump_base_y, Some(from[1]));
            assert!(movement.airborne_progress.is_some());
        }
    }

    #[test]
    fn survival_rejects_excessive_dry_rise_after_leaving_water() {
        let start = [0.5, 66.5, 0.5];
        let mut s = joined_at(start);
        s.set_game_mode(GameMode::Survival);
        s.world.set_block(0, 66, 0, blocks::WATER);
        let exit = [0.5, 66.7, 0.5];
        s.handle_packet(1, &position_packet(exit));
        s.tick();
        assert_eq!(s.client_position(1), Some(exit));
        assert_eq!(s.stats.positions_rejected, 0);

        s.handle_packet(1, &position_packet([0.5, 68.3, 0.5]));
        s.tick();
        assert_eq!(s.client_position(1), Some(exit));
        assert_eq!(s.stats.packets_rejected, 1);
        assert_eq!(s.stats.positions_rejected, 1);
    }

    #[test]
    fn survival_accepts_jumping_after_landing_and_moving_off_the_edge() {
        let start = [1.2, 65.1, 0.5];
        let mut s = joined_at(start);
        s.set_game_mode(GameMode::Survival);
        s.world.set_block(0, 64, 0, blocks::STONE);
        let mut player = physics::Player::new(start);
        player.velocity = [0.2, -0.2, 0.0];
        player.tick(
            physics::Input::default(),
            &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
        );
        assert!(player.on_ground);
        assert_eq!(player.position, [1.4, 65.0, 0.5]);
        assert!(!health::grounded(&s.world, player.position));
        s.handle_packet(1, &position_packet(player.position));
        s.tick();
        assert_eq!(s.client_position(1), Some(player.position));

        player.tick(
            physics::Input {
                jump: true,
                ..Default::default()
            },
            &physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z)),
        );
        assert_eq!(player.position[1], 65.0 + 0.42_f32 as f64);
        s.handle_packet(1, &position_packet(player.position));
        s.tick();
        assert_eq!(s.client_position(1), Some(player.position));
        assert_eq!(s.stats.packets_rejected, 0);
        assert_eq!(s.stats.positions_rejected, 0);
    }

    #[test]
    fn survival_rejects_unsupported_rise_within_step_height() {
        let from = [0.69, 64.23152379758702, 0.5];
        let to = [0.69, 64.5, 0.5];
        let mut s = joined_at(from);
        s.set_game_mode(GameMode::Survival);
        s.world.set_block(0, 63, 0, blocks::STONE);
        s.world.set_block(1, 64, 0, blocks::OAK_SLAB);
        assert!(!health::grounded(&s.world, from));
        assert!(!health::grounded(&s.world, to));
        assert!(movement_clear(&s.world, from, to));
        s.handle_packet(1, &position_packet(to));
        s.tick();
        assert_eq!(s.stats.packets_rejected, 1);
        assert_eq!(s.client_position(1), Some(from));
    }

    #[test]
    fn step_route_cannot_cross_full_walls_low_ceilings_or_unknown_chunks() {
        let start = [0.69, 64.0, 1.2];
        for obstacle in ["wall", "ceiling", "unknown"] {
            let mut s = joined_at(start);
            for x in 0..4 {
                for z in 0..4 {
                    s.world.set_block(x, 63, z, blocks::STONE);
                }
            }
            let target = match obstacle {
                "wall" => {
                    for z in 0..4 {
                        s.world.set_block(1, 64, z, blocks::STONE);
                    }
                    [2.5, 64.0, 1.35]
                }
                "ceiling" => {
                    s.world.set_block(1, 64, 0, blocks::OAK_SLAB);
                    s.world.set_block(0, 66, 1, blocks::STONE);
                    [0.84, 64.0, 1.35]
                }
                _ => {
                    s.world.chunks.remove(&(1, 0));
                    [32.5, 64.0, 1.35]
                }
            };
            // The endpoint itself is empty: the intermediate route must fail.
            assert!(
                physics::Player::new(target)
                    .is_clear(&physics::BlockWorld(|x, y, z| s.world.get_block(x, y, z))),
                "{obstacle}"
            );
            assert!(!movement_clear(&s.world, start, target), "{obstacle}");
            s.handle_packet(1, &position_packet(target));
            s.tick();
            assert_eq!(s.stats.positions_rejected, 1, "{obstacle}");
            assert_eq!(s.client_position(1), Some(start));
        }
    }

    #[test]
    fn descending_corner_accepts_each_physics_tick_including_batched_arrival() {
        let start = [0.69, 66.2, 0.5];
        for batched in [false, true] {
            let mut s = joined_at(start);
            s.world.set_block(0, 65, 0, blocks::BRICKS);
            let mut player = physics::Player::new(start);
            player.velocity = [0.8, -0.2, 0.0];
            for tick in 0..2 {
                let collisions = |x, y, z| {
                    s.world
                        .get_block(x, y, z)
                        .is_none_or(blocks::is_solid)
                        .then(|| physics::Aabb::block(x, y, z))
                };
                player.tick(
                    physics::Input {
                        flying: true,
                        ..Default::default()
                    },
                    &collisions,
                );
                assert!(player.is_clear(&collisions));
                if tick == 0 {
                    assert_eq!(player.position, [1.49, 66.0, 0.5]);
                }
                s.handle_packet(1, &position_packet(player.position));
                if !batched {
                    s.tick();
                }
            }
            assert!((player.position[0] - 2.218).abs() < 1e-6);
            assert!(player.position[1] < 65.9);
            if batched {
                s.tick();
            }
            assert_eq!(s.stats.positions_rejected, 0);
            assert_eq!(s.client_position(1), Some(player.position));

            // Omitting the intermediate report blocks the normal Y-first path,
            // but the spatial up/across/down route is still clear. Airborne
            // endpoints do not prevent the server from trying that route.
            let mut skipped = joined_at(start);
            skipped.world.set_block(0, 65, 0, blocks::BRICKS);
            skipped.handle_packet(1, &position_packet(player.position));
            skipped.tick();
            assert_eq!(skipped.stats.positions_rejected, 0);
            assert_eq!(skipped.client_position(1), Some(player.position));

            // A wall on the horizontal leg blocks both routes even though the
            // destination beyond it is clear.
            let mut blocked = joined_at(start);
            blocked.world.set_block(0, 65, 0, blocks::BRICKS);
            blocked.world.set_block(1, 66, 0, blocks::BRICKS);
            blocked.handle_packet(1, &position_packet(player.position));
            blocked.tick();
            assert_eq!(blocked.stats.positions_rejected, 1);
            assert_eq!(blocked.client_position(1), Some(start));
        }
    }

    #[test]
    fn rising_corner_reports_resolved_physics_not_interpolated_positions() {
        let start = [0.69, 64.9, 0.5];
        let mut s = joined_at(start);
        s.world.set_block(1, 64, 0, blocks::BRICKS);
        let mut player = physics::Player::new(start);
        player.velocity = [0.21, 0.4, 0.0];
        for tick in 0..5 {
            let collisions = |x, y, z| {
                s.world
                    .get_block(x, y, z)
                    .is_none_or(blocks::is_solid)
                    .then(|| physics::Aabb::block(x, y, z))
            };
            player.tick(
                physics::Input {
                    flying: true,
                    ..Default::default()
                },
                &collisions,
            );
            assert!(player.is_clear(&collisions));
            if tick == 0 {
                let rendered =
                    std::array::from_fn(|a| start[a] + (player.position[a] - start[a]) * 0.1);
                // Both physics endpoints are safe, but the camera's straight
                // interpolation crosses the corner. It must never be reported.
                assert!(!physics::Player::new(rendered).is_clear(&collisions));
            }
            s.handle_packet(1, &position_packet(player.position));
            s.tick();
            assert_eq!(s.stats.positions_rejected, 0, "tick {tick}");
            assert_eq!(s.client_position(1), Some(player.position));
        }
    }

    #[test]
    fn overlapping_placement_allows_gradual_escape_but_not_reentry_or_other_solids() {
        let start = [0.5, 65.0, 0.5];
        let mut s = joined_at(start);
        s.handle_packet(
            1,
            &C2S::SetBlock {
                x: 0,
                y: 65,
                z: 0,
                state: blocks::BRICKS,
            }
            .encode(),
        );
        s.tick();
        assert_eq!(s.get_block(0, 65, 0), Some(blocks::BRICKS));
        // A separate obstacle must still block movement while embedded.
        s.world.set_block(0, 65, 1, blocks::BRICKS);
        s.handle_packet(1, &position_packet([0.5, 65.0, 1.1]));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 1);
        assert_eq!(s.client_position(1), Some(start));
        let mut player = physics::Player::new(start);
        for _ in 0..12 {
            let collisions = |x, y, z| {
                s.world
                    .get_block(x, y, z)
                    .is_none_or(blocks::is_solid)
                    .then(|| physics::Aabb::block(x, y, z))
            };
            player.tick(
                physics::Input {
                    strafe: -1.0,
                    flying: true,
                    ..Default::default()
                },
                &collisions,
            );
            s.handle_packet(1, &position_packet(player.position));
            s.tick();
            assert_eq!(s.stats.positions_rejected, 1);
            assert_eq!(s.client_position(1), Some(player.position));
        }
        assert!(player.position[0] - physics::WIDTH / 2.0 > 1.0);
        s.handle_packet(1, &position_packet(start));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 2);
        assert_eq!(s.client_position(1), Some(player.position));
    }

    #[test]
    fn falling_motion_completes_y_before_x() {
        let start = [0.65, 68.0, 0.5];
        let mut s = joined_at(start);
        s.world.set_block(1, 67, 0, blocks::BRICKS);
        let mut player = physics::Player::new(start);
        player.velocity = [0.28, -3.0, 0.0];
        let collisions = |x, y, z| {
            s.world
                .get_block(x, y, z)
                .is_none_or(blocks::is_solid)
                .then(|| physics::Aabb::block(x, y, z))
        };
        player.tick(physics::Input::default(), &collisions);
        assert_eq!(player.position, [0.93, 65.0, 0.5]);
        s.handle_packet(1, &position_packet(player.position));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 0);
        assert_eq!(s.client_position(1), Some(player.position));
    }

    #[test]
    fn fast_diagonal_motion_completes_x_before_z_and_cannot_tunnel() {
        let start = [0.5, 65.0, 0.5];
        let mut s = joined_at(start);
        // The X-then-Z path goes around this obstacle; a diagonal crosses it.
        s.world.set_block(1, 65, 1, blocks::BRICKS);
        let mut player = physics::Player::new(start);
        player.velocity = [3.0, 0.0, 3.0];
        let collisions = |x, y, z| {
            s.world
                .get_block(x, y, z)
                .is_none_or(blocks::is_solid)
                .then(|| physics::Aabb::block(x, y, z))
        };
        player.tick(
            physics::Input {
                flying: true,
                ..Default::default()
            },
            &collisions,
        );
        assert_eq!(player.position, [3.5, 65.0, 3.5]);
        s.handle_packet(1, &position_packet(player.position));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 0);
        assert_eq!(s.client_position(1), Some(player.position));
        // A thin wall directly on the next X leg must clip even a fast report.
        s.world.set_block(5, 65, 3, blocks::BRICKS);
        s.handle_packet(1, &position_packet([8.5, 65.0, 8.5]));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 1);
        assert_eq!(s.client_position(1), Some(player.position));
    }

    #[test]
    fn reconnect_at_accepted_position_allows_nearby_movement_without_teleport() {
        let mut s = Server::new(1, Generator::Flat);
        let start = [3000.5, 100.0, -3000.5];
        s.connect_at(7, false, Some(start), None, protocol::PlayerSkin::Steve);
        assert_eq!(s.client_position(7), Some(start));
        s.handle_packet(
            7,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
        s.tick(); // Stream the restored position's chunks before moving.
        let next = [start[0] + 0.2, start[1], start[2]];
        s.handle_packet(7, &position_packet(next));
        assert_eq!(s.client_position(7), Some(start)); // Pending is not accepted.
        s.tick();
        assert_eq!(s.client_position(7), Some(next));
        assert_eq!(s.stats.positions_rejected, 0);
        s.handle_packet(
            7,
            &C2S::Teleport {
                x: 0.5,
                y: 100.0,
                z: 0.5,
            }
            .encode(),
        );
        s.tick();
        assert_eq!(s.client_position(7), Some(next)); // Permission is still false.
        s.disconnect(7);
        assert_eq!(s.client_position(7), None);
    }

    #[test]
    fn invalid_initial_positions_fall_back_to_spawn() {
        let mut s = Server::new(1, Generator::Flat);
        s.connect_at(1, false, None, None, protocol::PlayerSkin::Steve);
        assert_eq!(s.client_position(1), Some(s.spawn()));
        for axis in 0..3 {
            for value in [
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                29_999_984.0,
                -29_999_984.0,
            ] {
                let mut position = [0.5, 100.0, 0.5];
                position[axis] = value;
                s.connect_at(1, false, Some(position), None, protocol::PlayerSkin::Steve);
                assert_eq!(s.client_position(1), Some(s.spawn()));
            }
        }
    }

    #[test]
    fn physics_trajectories_and_batched_packets_are_accepted() {
        for mode in 0..4 {
            for batch in [1, 8, 40] {
                let mut s = flat_server();
                let mut start = s.spawn();
                if mode == 3 {
                    start[1] += 1000.0;
                    s.clients.get_mut(&1).unwrap().allow_teleport = true;
                    s.handle_packet(
                        1,
                        &C2S::Teleport {
                            x: start[0],
                            y: start[1],
                            z: start[2],
                        }
                        .encode(),
                    );
                    s.tick();
                }
                let mut player = physics::Player::new(start);
                let mut packets = Vec::new();
                for t in 0..400 {
                    let collisions = |x, y, z| {
                        s.world
                            .get_block(x, y, z)
                            .is_none_or(blocks::is_solid)
                            .then(|| physics::Aabb::block(x, y, z))
                    };
                    player.tick(
                        physics::Input {
                            forward: if mode == 3 { 0.0 } else { 1.0 },
                            sprint: mode == 1 || mode == 2,
                            flying: mode == 2,
                            jump: mode != 3 && t % 40 == 10,
                            ..Default::default()
                        },
                        &collisions,
                    );
                    packets.push(position_packet(player.position));
                    if (t + 1) % batch == 0 {
                        for packet in packets.drain(..) {
                            s.handle_packet(1, &packet);
                        }
                    }
                    s.tick();
                    s.take_outbox();
                    assert_eq!(
                        s.stats.positions_rejected, 0,
                        "mode {mode}, batch {batch}, tick {t}"
                    );
                }
                assert_eq!(s.clients[&1].pos, player.position);
            }
        }
    }

    #[test]
    fn speed_budget_is_bounded_consumed_and_corrections_are_throttled() {
        let mut s = flat_server();
        let start = s.spawn();
        for _ in 0..100 {
            s.handle_packet(1, &position_packet([10000.0, start[1], 0.5]));
        }
        s.tick();
        assert_eq!(s.clients[&1].pos, start);
        assert_eq!(s.stats.positions_rejected, 100);
        let corrections: Vec<_> = decode_all(s.take_outbox())
            .into_iter()
            .filter(|(_, p)| matches!(p, S2C::PlayerCorrect { .. }))
            .collect();
        assert_eq!(
            corrections,
            vec![(
                1,
                S2C::PlayerCorrect {
                    x: start[0],
                    y: start[1],
                    z: start[2]
                }
            )]
        );
        s.handle_packet(1, &position_packet([start[0], start[1] + 181.0, start[2]]));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 101);
        assert_eq!(
            decode_all(s.take_outbox())
                .iter()
                .filter(|(_, p)| matches!(p, S2C::PlayerCorrect { .. }))
                .count(),
            1
        );
        // Many individually short packets in one tick cannot refill the bucket.
        // Keep the whole route loaded so only the speed budget can stop it.
        for cx in 0..=5 {
            assert!(s.ensure_chunk((cx, 0)));
        }
        for n in 1..=70 {
            s.handle_packet(
                1,
                &position_packet([start[0] + n as f64, start[1] + 3.0, start[2]]),
            );
        }
        s.tick();
        assert_eq!(s.clients[&1].pos[0], start[0] + 60.0);
        assert!(s.stats.positions_rejected > 101);
    }

    #[test]
    fn walls_overlap_and_unknown_chunks_are_rejected_but_prediction_support_is_optional() {
        let mut s = flat_server();
        let [x, y, z] = s.spawn();
        for by in y as i32..y as i32 + 4 {
            s.world.set_block(2, by, 0, blocks::BRICKS);
        }
        for target in [[4.5, y, z], [2.5, y, z]] {
            s.handle_packet(1, &position_packet(target));
            s.tick();
            assert_eq!(s.clients[&1].pos, [x, y, z]);
        }
        // A step up onto a predicted block that the server refused is valid air.
        s.handle_packet(1, &position_packet([x, y + 1.0, z + 1.0]));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 2);
        s.world.chunks.remove(&(0, 0));
        s.handle_packet(1, &position_packet([x, y + 1.0, z + 2.0]));
        s.tick();
        assert_eq!(s.stats.positions_rejected, 3);
    }

    #[test]
    fn teleport_permission_is_host_only_and_resets_movement_origin() {
        for allowed in [false, true] {
            let mut s = flat_server();
            s.clients.get_mut(&1).unwrap().allow_teleport = allowed;
            let start = s.clients[&1].pos;
            let dest = [300.5, 100.0, 0.5];
            s.handle_packet(
                1,
                &C2S::Teleport {
                    x: dest[0],
                    y: dest[1],
                    z: dest[2],
                }
                .encode(),
            );
            s.tick();
            assert_eq!(s.clients[&1].pos, if allowed { dest } else { start });
            if allowed {
                s.handle_packet(1, &position_packet([301.0, 100.0, 0.5]));
                s.tick();
                assert_eq!(s.stats.positions_rejected, 0);
                assert_eq!(s.clients[&1].accepted_tick, s.game_time - 1);
            }
            s.handle_packet(
                1,
                &C2S::Teleport {
                    x: f64::NAN,
                    y: 100.0,
                    z: 0.5,
                }
                .encode(),
            );
            s.tick();
            assert!(s.stats.positions_rejected > 0);
        }
    }

    fn decode_all(out: Vec<(u32, Vec<u8>)>) -> Vec<(u32, S2C)> {
        out.into_iter()
            .map(|(id, b)| (id, S2C::decode(&b).unwrap()))
            .collect()
    }

    #[test]
    fn normal_ticks_do_not_allocate_lighting() {
        let mut s = Server::new(2026, Generator::DebugHills);
        s.connect(1);
        s.handle_packet(
            1,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
        s.tick();
        assert!(!s.world.chunks.is_empty());
        assert!(!s.world.lighting_enabled());
        assert!(s.world.chunks.values().all(|c| c.lighting.is_none()));
    }

    #[test]
    fn join_streams_every_chunk_in_view_exactly_once() {
        let mut s = joined(3);
        let mut chunks = BTreeSet::new();
        let mut welcomes = 0;
        for _ in 0..40 {
            s.tick();
            for (_, p) in decode_all(s.take_outbox()) {
                match p {
                    S2C::Welcome { view_distance, .. } => {
                        welcomes += 1;
                        assert_eq!(view_distance, 3);
                    }
                    S2C::ChunkData { cx, cz, data } => {
                        assert!(chunks.insert((cx, cz)), "chunk {cx},{cz} sent twice");
                        assert!(Chunk::read(cx, cz, &mut Reader::new(&data)).is_ok());
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(welcomes, 1);
        assert_eq!(chunks.len(), 7 * 7);
        assert!(chunks.contains(&(-3, -3)) && chunks.contains(&(3, 3)));
    }

    #[test]
    fn time_update_once_per_second() {
        let mut s = joined(2);
        let mut times = Vec::new();
        for _ in 0..100 {
            s.tick();
            for (_, p) in decode_all(s.take_outbox()) {
                if let S2C::TimeUpdate { game_time, .. } = p {
                    times.push(game_time);
                }
            }
        }
        assert_eq!(times, vec![20, 40, 60, 80, 100]);
    }

    #[test]
    fn placement_allows_overwrites_but_validates_state_and_plant_support() {
        let mut s = joined(2);
        for _ in 0..20 {
            s.tick();
        }
        let [sx, sy, sz] = s.spawn();
        let (x, y, z) = (sx.floor() as i32, sy as i32 + 2, sz.floor() as i32);
        s.world.set_block(x, y - 1, z, blocks::AIR);
        for state in [
            blocks::STONE,
            blocks::OAK_SLAB,
            blocks::OAK_SLAB + 1,
            blocks::OAK_SLAB + 2,
            blocks::WATER,
        ] {
            s.handle_packet(1, &C2S::SetBlock { x, y, z, state }.encode());
            s.tick();
            assert_eq!(s.get_block(x, y, z), Some(state));
        }
        for state in (0..blocks::COUNT)
            .filter(|&state| blocks::is_flower(state))
            .chain([blocks::COUNT, u16::MAX, blocks::SHORT_GRASS])
        {
            s.handle_packet(1, &C2S::SetBlock { x, y, z, state }.encode());
            s.tick();
            assert_eq!(s.get_block(x, y, z), Some(blocks::WATER));
        }
        for below in [blocks::OAK_SLAB, blocks::GLASS, blocks::WATER] {
            s.world.set_block(x, y - 1, z, below);
            for flower in (0..blocks::COUNT).filter(|&state| blocks::is_flower(state)) {
                assert!(!s.can_edit(1, x, y, z, flower));
            }
        }
        for state in (0..blocks::COUNT)
            .filter(|&state| blocks::is_flower(state) || state == blocks::SHORT_GRASS)
        {
            s.world.set_block(x, y - 1, z, blocks::OAK_SLAB + 2);
            s.handle_packet(1, &C2S::SetBlock { x, y, z, state }.encode());
            s.tick();
            assert_eq!(s.get_block(x, y, z), Some(state));
            if blocks::is_flower(state) {
                s.change_block_naturally([x, y - 1, z], blocks::AIR);
                assert_eq!(s.get_block(x, y, z), Some(state));
            }
        }
    }

    #[test]
    fn block_edits_are_validated_and_broadcast() {
        let mut s = joined(2);
        s.connect(2);
        s.handle_packet(
            2,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
        for _ in 0..20 {
            s.tick();
        }
        s.take_outbox();
        let [sx, sy, sz] = s.spawn();
        let (bx, by, bz) = (sx.floor() as i32, sy as i32 + 2, sz.floor() as i32);

        let distant_before = s.get_block(bx + 30, by, bz).unwrap();

        // In reach: applied and sent to both players.
        s.handle_packet(
            1,
            &C2S::SetBlock {
                x: bx,
                y: by,
                z: bz,
                state: blocks::BRICKS,
            }
            .encode(),
        );
        // Out of reach, unknown block id, outside build height: all refused.
        s.handle_packet(
            1,
            &C2S::SetBlock {
                x: bx + 30,
                y: by,
                z: bz,
                state: blocks::BRICKS,
            }
            .encode(),
        );
        s.handle_packet(
            1,
            &C2S::SetBlock {
                x: bx,
                y: by + 1,
                z: bz,
                state: 999,
            }
            .encode(),
        );
        s.handle_packet(
            1,
            &C2S::SetBlock {
                x: bx,
                y: 320,
                z: bz,
                state: blocks::BRICKS,
            }
            .encode(),
        );
        s.handle_packet(1, &[0xEE, 1, 2]);
        s.tick();

        let updates: Vec<(u32, S2C)> = decode_all(s.take_outbox())
            .into_iter()
            .filter(|(_, p)| matches!(p, S2C::BlockUpdate { .. }))
            .collect();
        let expected = S2C::BlockUpdate {
            x: bx,
            y: by,
            z: bz,
            state: blocks::BRICKS,
        };
        assert_eq!(
            updates,
            vec![
                (1, expected.clone()),
                (2, expected),
                (
                    1,
                    S2C::BlockUpdate {
                        x: bx + 30,
                        y: by,
                        z: bz,
                        state: distant_before
                    }
                ),
                (
                    1,
                    S2C::BlockUpdate {
                        x: bx,
                        y: by + 1,
                        z: bz,
                        state: blocks::AIR
                    }
                ),
            ]
        );
        assert_eq!(s.get_block(bx + 30, by, bz), Some(distant_before));
        assert_eq!(s.stats.edits_corrected, 2);
        assert_eq!(s.get_block(bx, by, bz), Some(blocks::BRICKS));
        assert_eq!(s.get_block(bx, by + 1, bz), Some(blocks::AIR));
        assert_eq!(s.stats.blocks_changed, 1);
        assert_eq!(s.stats.packets_rejected, 4);
    }

    #[test]
    fn rejected_edits_correct_only_the_sender() {
        let mut s = joined(2);
        s.connect(2);
        s.handle_packet(
            2,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
        for _ in 0..20 {
            s.tick();
        }
        s.take_outbox();
        let [sx, sy, sz] = s.spawn();
        let (x, y, z) = (sx.floor() as i32, sy as i32 + 2, sz.floor() as i32);
        for (bx, state) in [(x + 20, blocks::BRICKS), (x, 999)] {
            let before = s.get_block(bx, y, z).unwrap();
            assert!(s.clients[&1].sent.contains(&(bx >> 4, z >> 4)));
            s.handle_packet(1, &C2S::SetBlock { x: bx, y, z, state }.encode());
            s.tick();
            let updates: Vec<_> = decode_all(s.take_outbox())
                .into_iter()
                .filter(|(_, p)| matches!(p, S2C::BlockUpdate { .. }))
                .collect();
            assert_eq!(
                updates,
                vec![(
                    1,
                    S2C::BlockUpdate {
                        x: bx,
                        y,
                        z,
                        state: before
                    }
                )]
            );
            assert_eq!(s.get_block(bx, y, z), Some(before));
        }
        assert_eq!(s.stats.blocks_changed, 0);
        assert_eq!(s.stats.packets_rejected, 2);
        assert_eq!(s.stats.edits_corrected, 2);
    }

    #[test]
    fn rejected_edits_without_client_chunk_are_not_corrected() {
        let mut s = Server::new(1, Generator::DebugHills);
        s.connect(1);
        let y = s.spawn()[1] as i32 + 2;
        s.handle_packet(
            1,
            &C2S::SetBlock {
                x: 0,
                y,
                z: 0,
                state: blocks::BRICKS,
            }
            .encode(),
        );
        s.tick();
        assert!(s.take_outbox().is_empty());
        s.handle_packet(
            1,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
        s.tick();
        assert_eq!(s.clients[&1].sent.len(), 6);
        assert!(!s.clients[&1].sent.contains(&(2, 2)));
        let before = s.get_block(32, y, 32);
        s.handle_packet(
            1,
            &C2S::SetBlock {
                x: 32,
                y,
                z: 32,
                state: blocks::BRICKS,
            }
            .encode(),
        );
        s.tick();
        assert!(decode_all(s.take_outbox())
            .iter()
            .all(|(_, p)| !matches!(p, S2C::BlockUpdate { .. })));
        assert_eq!(s.get_block(32, y, 32), before);
        assert_eq!(s.stats.blocks_changed, 0);
        assert_eq!(s.stats.packets_rejected, 2);
        assert_eq!(s.stats.edits_corrected, 0);
    }

    #[test]
    fn rejected_edits_without_server_chunk_are_not_corrected() {
        let mut s = joined(2);
        for _ in 0..20 {
            s.tick();
        }
        s.take_outbox();
        let y = s.spawn()[1] as i32 + 2;
        assert!(s.clients[&1].sent.contains(&(0, 0)));
        s.world.remove_chunk(0, 0);
        s.handle_packet(
            1,
            &C2S::SetBlock {
                x: 0,
                y,
                z: 0,
                state: 999,
            }
            .encode(),
        );
        s.tick();
        assert_eq!(s.get_block(0, y, 0), None);
        assert!(decode_all(s.take_outbox())
            .iter()
            .all(|(_, p)| !matches!(p, S2C::BlockUpdate { .. })));
        assert_eq!(s.stats.edits_corrected, 0);
    }

    #[test]
    fn predicted_edits_converge_in_different_arrival_orders() {
        fn deliver(s: &mut Server, copies: &mut [World; 2]) {
            for (id, packet) in decode_all(s.take_outbox()) {
                let copy = &mut copies[id as usize - 1];
                match packet {
                    S2C::ChunkData { cx, cz, data } => {
                        copy.insert_chunk(Chunk::read(cx, cz, &mut Reader::new(&data)).unwrap());
                    }
                    S2C::BlockUpdate { x, y, z, state } => {
                        assert!(copy.set_block(x, y, z, state).is_some());
                    }
                    _ => {}
                }
            }
        }

        // 0: A accepted, 1: B accepted, 2: A rejected. Each inner slice is one tick.
        let schedules: &[&[&[usize]]] = &[
            &[&[0], &[1], &[2]],
            &[&[0], &[2], &[1]],
            &[&[1], &[0], &[2]],
            &[&[1], &[2], &[0]],
            &[&[2], &[0], &[1]],
            &[&[2], &[1], &[0]],
            &[&[0], &[2, 1]],
            &[&[0], &[1, 2]],
        ];
        for schedule in schedules {
            let mut s = joined(3);
            s.clients.get_mut(&1).unwrap().allow_teleport = true;
            s.connect_with_teleport(2, true);
            s.handle_packet(
                2,
                &C2S::Hello {
                    protocol: PROTOCOL_VERSION,
                    view_distance: 3,
                }
                .encode(),
            );
            let mut copies = [World::new(), World::new()];
            for _ in 0..20 {
                s.tick();
                deliver(&mut s, &mut copies);
            }
            let [sx, sy, sz] = s.spawn();
            let (x, y, z) = (sx.floor() as i32, sy as i32 + 2, sz.floor() as i32);
            let mut expected = s.get_block(x, y, z).unwrap();
            let mut accepted = 0;
            let mut rejected = 0;
            for actions in *schedule {
                for &action in *actions {
                    let (id, state) = match action {
                        0 => (1, blocks::BRICKS),
                        1 => (2, blocks::OAK_PLANKS),
                        2 => (1, blocks::OAK_LOG),
                        _ => unreachable!(),
                    };
                    s.handle_packet(
                        id,
                        &C2S::Teleport {
                            x: sx + if action == 2 { 20.0 } else { 0.0 },
                            y: sy,
                            z: sz,
                        }
                        .encode(),
                    );
                    assert_ne!(
                        copies[id as usize - 1].set_block(x, y, z, state),
                        Some(state)
                    );
                    s.handle_packet(id, &C2S::SetBlock { x, y, z, state }.encode());
                    if action == 2 {
                        rejected += 1;
                    } else {
                        expected = state;
                        accepted += 1;
                    }
                }
                s.tick();
                // A rejection never replaces the last accepted state with its prediction.
                assert_eq!(s.get_block(x, y, z), Some(expected));
                assert_eq!(s.stats.blocks_changed, accepted);
                assert_eq!(s.stats.edits_corrected, rejected);
                assert!(s.clients[&1].sent.contains(&(x >> 4, z >> 4)));
                deliver(&mut s, &mut copies);
                for copy in &copies {
                    assert_eq!(copy.get_block(x, y, z), s.get_block(x, y, z));
                }
            }
        }
    }

    #[test]
    fn unjoined_connection_does_not_keep_a_chunk_loaded() {
        let mut s = Server::new(1, Generator::Flat);
        s.connect(1);
        let chunk = s.clients[&1].center();
        assert!(s.ensure_chunk(chunk));

        s.unload_far_chunks();

        assert!(!s.world.chunks.contains_key(&chunk));
    }

    #[test]
    fn moving_unloads_old_chunks_and_loads_new_ones() {
        let mut s = joined(2);
        s.clients.get_mut(&1).unwrap().allow_teleport = true;
        for _ in 0..20 {
            s.tick();
        }
        s.take_outbox();
        s.handle_packet(
            1,
            &C2S::Teleport {
                x: 160.5,
                y: 80.0,
                z: 0.5,
            }
            .encode(),
        );
        let (mut loaded, mut unloaded) = (BTreeSet::new(), BTreeSet::new());
        for _ in 0..20 {
            s.tick();
            for (_, p) in decode_all(s.take_outbox()) {
                match p {
                    S2C::ChunkData { cx, cz, .. } => {
                        loaded.insert((cx, cz));
                    }
                    S2C::UnloadChunk { cx, cz } => {
                        unloaded.insert((cx, cz));
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(unloaded.len(), 25);
        assert_eq!(loaded.len(), 25);
        assert!(loaded
            .iter()
            .all(|&(cx, cz)| (8..=12).contains(&cx) && (-2..=2).contains(&cz)));
    }

    #[test]
    fn edits_survive_save_unload_and_reload() {
        let mut s = joined(2);
        s.clients.get_mut(&1).unwrap().allow_teleport = true;
        for _ in 0..20 {
            s.tick();
        }
        let [sx, sy, sz] = s.spawn();
        let (bx, by, bz) = (sx.floor() as i32, sy as i32 + 1, sz.floor() as i32);
        s.handle_packet(
            1,
            &C2S::SetBlock {
                x: bx,
                y: by,
                z: bz,
                state: blocks::OAK_PLANKS,
            }
            .encode(),
        );
        s.tick();

        // Host saves.
        let mut disk = BTreeMap::new();
        while let Some((cx, cz, bytes)) = s.take_dirty() {
            disk.insert((cx, cz), bytes);
        }
        assert_eq!(disk.len(), 1);
        assert_eq!(s.dirty_chunks(), 0);

        // Teleport far away until the chunk is dropped from memory.
        s.handle_packet(
            1,
            &C2S::Teleport {
                x: 1000.5,
                y: 80.0,
                z: 0.5,
            }
            .encode(),
        );
        for _ in 0..200 {
            s.tick();
        }
        s.take_outbox();
        assert_eq!(s.get_block(bx, by, bz), None, "chunk should be unloaded");

        // Come back: the core asks the host instead of regenerating.
        s.handle_packet(
            1,
            &C2S::Teleport {
                x: sx,
                y: sy,
                z: sz,
            }
            .encode(),
        );
        let mut asked = Vec::new();
        for _ in 0..40 {
            s.tick();
            for (cx, cz) in s.take_requests() {
                asked.push((cx, cz));
                assert!(s.load_chunk(cx, cz, &disk[&(cx, cz)]));
            }
        }
        assert_eq!(asked, vec![(bx >> 4, bz >> 4)]);
        assert_eq!(s.get_block(bx, by, bz), Some(blocks::OAK_PLANKS));
        assert_eq!(s.stats.chunks_loaded_from_storage, 1);
    }

    #[test]
    fn external_stream_matches_synchronous_chunk_bytes() {
        for generator in [
            Generator::Flat,
            Generator::DebugHills,
            Generator::Terrain,
            Generator::Terrain2,
            Generator::Terrain2Villages,
            Generator::Terrain2VillagesV2,
            Generator::Terrain2Wild,
            Generator::Terrain2Flora,
        ] {
            let mut synchronous = Server::new(2026, generator);
            let mut external = Server::new(2026, generator);
            external.set_external_generation(4);
            for server in [&mut synchronous, &mut external] {
                server.connect(1);
                server.apply(
                    1,
                    C2S::Hello {
                        protocol: PROTOCOL_VERSION,
                        view_distance: 2,
                    },
                );
            }
            let collect = |server: &mut Server, chunks: &mut BTreeMap<ChunkPos, Vec<u8>>| {
                for (_, packet) in decode_all(server.take_outbox()) {
                    if let S2C::ChunkData { cx, cz, data } = packet {
                        chunks.insert((cx, cz), data);
                    }
                }
            };
            let mut expected = BTreeMap::new();
            let mut actual = BTreeMap::new();
            // Compare generation and streaming before random ticks affect chunks
            // that became available at different times on the two paths.
            for _ in 0..20 {
                synchronous.stream_chunks();
                external.stream_chunks();
                collect(&mut synchronous, &mut expected);
                collect(&mut external, &mut actual);
                for (cx, cz) in external.take_generation_requests() {
                    let bytes = worldgen::generate(generator, 2026, cx, cz).to_bytes();
                    assert!(external.deliver_generated(cx, cz, &bytes));
                }
            }
            assert_eq!(expected.len(), 25);
            assert_eq!(actual, expected);
            assert_eq!(external.stats.chunks_generated, 25);
            assert_eq!(external.stats.chunks_generated_externally, 25);
            assert_eq!(synchronous.stats.chunks_generated_externally, 0);
            assert_eq!(external.dirty_chunks(), 0);
            assert!(external.take_dirty().is_none());
        }
    }

    #[test]
    fn external_requests_are_nearest_first_unique_and_bounded() {
        let mut s = joined(2);
        s.set_external_generation(3);
        s.set_stored([(0, 0)]);
        s.tick();
        assert_eq!(s.take_requests(), vec![(0, 0)]);
        let requests = s.take_generation_requests();
        assert_eq!(requests, vec![(-1, 0), (0, -1), (0, 1)]);
        for _ in 0..3 {
            s.tick();
            assert!(s.take_generation_requests().is_empty());
            assert_eq!(s.generating.len(), 3);
        }
        s.generate_now(-1, 0);
        assert!(!s.generating.contains(&(-1, 0)));
        s.tick();
        assert_eq!(s.take_generation_requests(), vec![(1, 0)]);
        assert_eq!(s.generating.len(), 3);
    }

    #[test]
    fn external_delivery_fallback_and_chunk_state_match_local_generation() {
        for generator in [
            Generator::Flat,
            Generator::DebugHills,
            Generator::Terrain,
            Generator::Terrain2,
            Generator::Terrain2Villages,
            Generator::Terrain2VillagesV2,
        ] {
            let mut s = Server::new(2026, generator);
            s.set_external_generation(1);
            assert!(!s.ensure_chunk((-2, 3)));
            let expected = worldgen::generate(generator, 2026, -2, 3);
            assert!(!s.deliver_generated(-2, 3, &[1, 2, 3]));
            assert_eq!(s.world.chunks[&(-2, 3)], expected);
            assert!(s.generating.is_empty());
            assert!(s.take_generation_requests().is_empty());
            assert_eq!(s.stats.chunks_generated, 1);
            assert_eq!(s.stats.chunks_generated_externally, 0);
            assert!(!s.deliver_generated(-2, 3, &expected.to_bytes()));
            assert_eq!(s.stats.chunks_generated, 1);

            assert!(!s.ensure_chunk((4, -5)));
            let expected = worldgen::generate(generator, 2026, 4, -5);
            assert!(s.deliver_generated(4, -5, &expected.to_bytes()));
            assert_eq!(s.world.chunks[&(4, -5)], expected);
            assert_eq!(s.stats.chunks_generated_externally, 1);
            assert!(s.take_dirty().is_none());

            assert!(!s.ensure_chunk((6, 7)));
            s.generate_now(6, 7);
            assert!(s.generating.is_empty());
            assert!(s.take_generation_requests().is_empty());
            assert_eq!(
                s.world.chunks[&(6, 7)],
                worldgen::generate(generator, 2026, 6, 7)
            );
        }
    }

    #[test]
    fn disabling_external_generation_resumes_synchronous_generation() {
        let mut s = Server::new(1, Generator::Flat);
        s.set_external_generation(1);
        assert!(!s.ensure_chunk((0, 0)));
        s.set_external_generation(0);
        assert!(s.ensure_chunk((0, 0)));
        assert!(s.generating.is_empty());
        assert!(s.take_generation_requests().is_empty());
        assert!(s.ensure_chunk((1, 0)));
        assert_eq!(s.stats.chunks_generated, 2);
    }

    #[test]
    fn unsolicited_generated_chunks_are_ignored() {
        let mut s = Server::new(1, Generator::Flat);
        s.set_external_generation(1);
        assert!(!s.ensure_chunk((0, 0)));
        let bytes = worldgen::generate(Generator::Flat, 1, 4, 5).to_bytes();
        for bytes in [bytes.as_slice(), &[1, 2, 3]] {
            assert!(!s.deliver_generated(4, 5, bytes));
        }
        assert!(!s.world.chunks.contains_key(&(4, 5)));
        assert_eq!(s.stats.chunks_generated, 0);
        assert_eq!(s.take_generation_requests(), vec![(0, 0)]);
        assert!(s.generating.contains(&(0, 0)));
    }

    #[test]
    fn stored_chunks_are_not_generated_by_fallback_or_late_delivery() {
        let mut s = Server::new(1, Generator::Flat);
        s.set_external_generation(2);
        assert!(!s.ensure_chunk((0, 0)));
        assert!(!s.ensure_chunk((1, 0)));
        s.set_stored([(0, 0), (1, 0)]);
        s.generate_now(0, 0);
        let bytes = worldgen::generate(Generator::Flat, 1, 1, 0).to_bytes();
        assert!(!s.deliver_generated(1, 0, &bytes));
        assert!(s.generating.is_empty());
        assert!(s.take_generation_requests().is_empty());
        assert!(!s.ensure_chunk((0, 0)));
        assert!(!s.ensure_chunk((1, 0)));
        assert_eq!(s.take_requests(), vec![(0, 0), (1, 0)]);
        assert!(s.world.chunks.is_empty());
        assert_eq!(s.stats.chunks_generated, 0);
    }

    #[test]
    fn disabling_generation_and_late_results_preserve_unloaded_saved_edits() {
        let mut s = Server::new(1, Generator::Flat);
        s.set_external_generation(1);
        assert!(!s.ensure_chunk((0, 0)));
        let late = worldgen::generate(Generator::Flat, 1, 0, 0).to_bytes();
        s.set_external_generation(0);
        assert!(s.ensure_chunk((0, 0)));
        s.world.set_block(1, 80, 1, blocks::OAK_PLANKS);
        let (cx, cz, saved) = s.take_dirty().unwrap();
        assert_eq!((cx, cz), (0, 0));
        assert!(s.stored.contains(&(0, 0)));
        s.world.chunks.remove(&(0, 0)); // The saved chunk is unloaded.
        assert!(!s.deliver_generated(0, 0, &late));
        s.generate_now(0, 0);
        assert!(!s.world.chunks.contains_key(&(0, 0)));
        assert_eq!(s.stats.chunks_generated, 1);
        assert!(!s.ensure_chunk((0, 0)));
        assert_eq!(s.take_requests(), vec![(0, 0)]);
        assert!(s.load_chunk(0, 0, &saved));
        assert_eq!(s.get_block(1, 80, 1), Some(blocks::OAK_PLANKS));
        assert_eq!(s.stats.chunks_loaded_from_storage, 1);
    }

    #[test]
    fn corrupt_storage_falls_back_to_generation() {
        let mut s = Server::new(1, Generator::DebugHills);
        s.set_stored([(0, 0)]);
        s.connect(1);
        s.handle_packet(
            1,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
        s.tick();
        assert_eq!(s.take_requests(), vec![(0, 0)]);
        assert!(!s.load_chunk(0, 0, &[1, 2, 3]));
        for _ in 0..10 {
            s.tick();
        }
        assert!(s.get_block(0, -64, 0) == Some(blocks::BEDROCK));
    }

    #[test]
    fn wrong_protocol_version_never_joins() {
        let mut s = Server::new(1, Generator::Flat);
        s.connect(1);
        s.handle_packet(
            1,
            &C2S::Hello {
                protocol: 999,
                view_distance: 4,
            }
            .encode(),
        );
        for _ in 0..25 {
            s.tick();
        }
        assert!(s.take_outbox().is_empty());
    }
}

#[cfg(test)]
mod mining;

#[cfg(test)]
mod crafting_server_tests {
    use super::*;
    fn server() -> Server {
        let mut s = Server::new(2026, Generator::Flat);
        s.connect_with_teleport(1, true);
        s.handle_packet(
            1,
            &C2S::Hello {
                protocol: protocol::PROTOCOL_VERSION,
                view_distance: 0,
            }
            .encode(),
        );
        s.tick();
        s.take_outbox();
        s
    }
    fn table(s: &mut Server) -> [i32; 3] {
        let p = s.clients[&1].pos;
        let pos = [
            p[0].floor() as i32 + 1,
            p[1].floor() as i32,
            p[2].floor() as i32,
        ];
        assert!(s
            .world
            .set_block(pos[0], pos[1], pos[2], blocks::CRAFTING_TABLE)
            .is_some());
        pos
    }
    fn use_table(s: &mut Server, [x, y, z]: [i32; 3]) {
        s.handle_packet(1, &C2S::UseBlock { x, y, z }.encode());
        s.tick();
    }
    #[test]
    fn armor_clicks_in_container_screens_are_rejected_and_resynced() {
        let mut s = server();
        let pos = table(&mut s);
        let helmet = Some(Stack {
            item: 210,
            count: 1,
            damage: 31,
        });
        s.clients.get_mut(&1).unwrap().inventory.cursor = helmet;
        for (block, screen) in [
            (blocks::CRAFTING_TABLE, 1),
            (blocks::FURNACE, 2),
            (blocks::CHEST, 3),
        ] {
            s.world.set_block(pos[0], pos[1], pos[2], block);
            use_table(&mut s, pos);
            s.take_outbox();
            let rejected = s.stats.packets_rejected;
            s.handle_packet(
                1,
                &C2S::ClickSlot {
                    slot: 81,
                    button: 0,
                    shift: false,
                }
                .encode(),
            );
            s.tick();
            assert_eq!(s.stats.packets_rejected, rejected + 1);
            assert_eq!(s.clients[&1].inventory.cursor, helmet);
            assert_eq!(s.clients[&1].inventory.armor(), &[None; ARMOR_SLOT_COUNT]);
            assert!(s.take_outbox().iter().any(|(_, bytes)| {
                matches!(S2C::decode(bytes), Ok(S2C::Inventory { screen: actual, .. }) if actual == screen)
            }));
            s.handle_packet(1, &C2S::CloseInventory.encode());
            s.tick();
            s.clients.get_mut(&1).unwrap().inventory.cursor = helmet;
        }
    }

    #[test]
    fn opens_only_reachable_tables_and_rejects_inactive_grid_slots() {
        let mut s = server();
        let pos = table(&mut s);
        for slot in 41..=50 {
            s.handle_packet(
                1,
                &C2S::ClickSlot {
                    slot,
                    button: 0,
                    shift: false,
                }
                .encode(),
            );
        }
        s.tick();
        assert_eq!(s.stats.packets_rejected, 10);
        assert!(s
            .take_outbox()
            .iter()
            .any(|(_, p)| matches!(S2C::decode(p), Ok(S2C::Inventory { screen: 0, .. }))));
        use_table(&mut s, [pos[0], pos[1] + 1, pos[2]]);
        s.world
            .set_block(pos[0] + 10, pos[1], pos[2], blocks::CRAFTING_TABLE);
        use_table(&mut s, [pos[0] + 10, pos[1], pos[2]]);
        assert_eq!(s.stats.packets_rejected, 12);
        use_table(&mut s, pos);
        assert_eq!(
            s.clients[&1].inventory.screen,
            inventory::Screen::CraftingTable { pos }
        );
        assert!(s
            .take_outbox()
            .iter()
            .any(|(_, p)| matches!(S2C::decode(p), Ok(S2C::Inventory { screen: 1, .. }))));
        use_table(&mut s, pos);
        for slot in 36..=40 {
            s.handle_packet(
                1,
                &C2S::ClickSlot {
                    slot,
                    button: 0,
                    shift: false,
                }
                .encode(),
            );
        }
        s.tick();
        assert_eq!(s.stats.packets_rejected, 18);
    }
    #[test]
    fn log_to_wooden_pickaxe_through_packet_clicks() {
        let mut s = server();
        let pos = table(&mut s);
        s.clients.get_mut(&1).unwrap().inventory = Inventory::default();
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(
                0,
                Some(Stack {
                    item: 8,
                    count: 3,
                    damage: 0,
                }),
            )
            .unwrap();
        for (slot, button, shift) in [
            (0, 0, false),
            (36, 0, false),
            (40, 0, true),
            (0, 0, false),
            (36, 1, false),
            (38, 1, false),
            (1, 0, false),
            (40, 0, false),
            (2, 0, false),
        ] {
            s.handle_packet(
                1,
                &C2S::ClickSlot {
                    slot,
                    button,
                    shift,
                }
                .encode(),
            );
        }
        s.handle_packet(1, &C2S::CloseInventory.encode());
        use_table(&mut s, pos);
        for (slot, button) in [
            (1, 0),
            (41, 1),
            (42, 1),
            (43, 1),
            (1, 0),
            (2, 0),
            (45, 1),
            (48, 1),
            (2, 0),
            (50, 0),
            (3, 0),
        ] {
            s.handle_packet(
                1,
                &C2S::ClickSlot {
                    slot,
                    button,
                    shift: false,
                }
                .encode(),
            );
        }
        s.tick();
        let inv = &s.clients[&1].inventory;
        assert_eq!(
            inv.slots()[3],
            Some(Stack {
                item: items::by_name("wooden_pickaxe").unwrap(),
                count: 1,
                damage: 0,
            })
        );
        assert_eq!(inv.table, [None; 9]);
        assert_eq!(s.stats.packets_rejected, 0);
    }
    #[test]
    fn mined_stone_to_stone_pickaxe_through_packet_clicks() {
        let mut s = server();
        s.set_game_mode(GameMode::Survival);
        let table_pos = table(&mut s);
        let [x, y, z] = s.clients[&1].pos.map(|v| v.floor() as i32);
        let wooden_pickaxe = items::by_name("wooden_pickaxe").unwrap();
        let cobblestone = items::by_name("cobblestone").unwrap();
        let stick = items::by_name("stick").unwrap();
        let inv = &mut s.clients.get_mut(&1).unwrap().inventory;
        *inv = Inventory::default();
        inv.set(
            0,
            Some(Stack {
                item: wooden_pickaxe,
                count: 1,
                damage: 0,
            }),
        )
        .unwrap();
        inv.set(
            1,
            Some(Stack {
                item: stick,
                count: 2,
                damage: 0,
            }),
        )
        .unwrap();

        for dz in 0..3 {
            let z = z + dz;
            s.world.set_block(x, y, z, blocks::STONE).unwrap();
            s.handle_packet(1, &C2S::DigStart { x, y, z }.encode());
            s.tick(); // Start tick has elapsed time zero.
            for _ in 0..35 {
                s.tick();
            }
            assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
            assert_eq!(s.entities.len(), 1);
            let entity = s.entities.values().next().unwrap();
            assert_eq!((entity.item, entity.count), (cobblestone, 1));
            assert!(s.take_outbox().iter().any(|(_, packet)| matches!(
                S2C::decode(packet),
                Ok(S2C::EntitySpawn { item, count: 1, .. }) if item == cobblestone
            )));
            s.handle_packet(
                1,
                &C2S::Teleport {
                    x: x as f64 + 0.5,
                    y: y as f64,
                    z: z as f64 + 0.5,
                }
                .encode(),
            );
            for _ in 0..30 {
                s.tick();
            }
            assert!(s.entities.is_empty());
            assert_eq!(
                s.clients[&1].inventory.slots()[2],
                Some(Stack {
                    item: cobblestone,
                    count: (dz + 1) as u8,
                    damage: 0,
                })
            );
        }

        use_table(&mut s, table_pos);
        for (slot, button) in [(2, 0), (41, 1), (42, 1), (43, 1), (1, 0), (45, 1), (48, 1)] {
            s.handle_packet(
                1,
                &C2S::ClickSlot {
                    slot,
                    button,
                    shift: false,
                }
                .encode(),
            );
        }
        s.tick();
        assert_eq!(
            s.clients[&1].inventory.result(),
            Some(Stack {
                item: items::by_name("stone_pickaxe").unwrap(),
                count: 1,
                damage: 0,
            })
        );
        for slot in [50, 3] {
            s.handle_packet(
                1,
                &C2S::ClickSlot {
                    slot,
                    button: 0,
                    shift: false,
                }
                .encode(),
            );
        }
        s.tick();
        let inv = &s.clients[&1].inventory;
        assert_eq!(
            inv.slots()[3],
            Some(Stack {
                item: items::by_name("stone_pickaxe").unwrap(),
                count: 1,
                damage: 0,
            })
        );
        assert_eq!(
            inv.slots()[0],
            Some(Stack {
                item: wooden_pickaxe,
                count: 1,
                damage: 3,
            })
        );
        assert_eq!(&inv.slots()[1..3], &[None, None]);
        assert_eq!(inv.table, [None; 9]);
        assert_eq!(inv.cursor, None);
        assert_eq!(s.stats.packets_rejected, 0);
    }

    #[test]
    fn result_click_rechecks_table_before_crafting_in_the_same_tick() {
        for broken in [false, true] {
            for full in [false, true] {
                let mut s = server();
                let pos = table(&mut s);
                // A small accepted PlayerPos movement will cross the reach boundary.
                let start = [
                    pos[0] as f64 + 0.5 - 7.9,
                    s.clients[&1].pos[1],
                    pos[2] as f64 + 0.5,
                ];
                s.handle_packet(
                    1,
                    &C2S::Teleport {
                        x: start[0],
                        y: start[1],
                        z: start[2],
                    }
                    .encode(),
                );
                s.tick();
                let planks = items::by_name("oak_planks").unwrap();
                let stick = items::by_name("stick").unwrap();
                let pickaxe = items::by_name("wooden_pickaxe").unwrap();
                let inv = &mut s.clients.get_mut(&1).unwrap().inventory;
                *inv = Inventory::default();
                if full {
                    for slot in 0..36 {
                        inv.set(
                            slot,
                            Some(Stack {
                                item: items::by_name("stone").unwrap(),
                                count: 64,
                                damage: 0,
                            }),
                        )
                        .unwrap();
                    }
                }
                for slot in [0, 1, 2] {
                    inv.table[slot] = Some(Stack {
                        item: planks,
                        count: 1,
                        damage: 0,
                    });
                }
                for slot in [4, 7] {
                    inv.table[slot] = Some(Stack {
                        item: stick,
                        count: 1,
                        damage: 0,
                    });
                }
                use_table(&mut s, pos);
                assert_eq!(
                    s.clients[&1].inventory.result(),
                    Some(Stack {
                        item: pickaxe,
                        count: 1,
                        damage: 0,
                    })
                );
                assert!(matches!(
                    s.clients[&1].inventory.screen,
                    inventory::Screen::CraftingTable { .. }
                ));
                s.take_outbox();
                let rejected = s.stats.packets_rejected;
                if broken {
                    s.world.set_block(pos[0], pos[1], pos[2], blocks::AIR);
                } else {
                    s.handle_packet(
                        1,
                        &C2S::PlayerPos {
                            x: start[0] - 0.3,
                            y: start[1],
                            z: start[2],
                            yaw: 0.0,
                            pitch: 0.0,
                        }
                        .encode(),
                    );
                }
                s.handle_packet(
                    1,
                    &C2S::ClickSlot {
                        slot: 50,
                        button: 0,
                        shift: false,
                    }
                    .encode(),
                );
                s.tick();
                assert_eq!(s.stats.positions_rejected, 0);
                if !broken {
                    assert_eq!(s.clients[&1].pos, [start[0] - 0.3, start[1], start[2]]);
                }
                assert_eq!(s.stats.packets_rejected, rejected + 1);
                let inv = &s.clients[&1].inventory;
                assert_eq!(inv.screen, inventory::Screen::None);
                assert_eq!(inv.table, [None; 9]);
                assert_eq!(inv.cursor, None);
                assert_eq!(inv.result(), None);
                let count = |item| {
                    inv.slots()
                        .iter()
                        .flatten()
                        .filter(|s| s.item == item)
                        .map(|s| u32::from(s.count))
                        .sum::<u32>()
                        + s.entities
                            .values()
                            .filter(|e| e.item == item)
                            .map(|e| u32::from(e.count))
                            .sum::<u32>()
                };
                assert_eq!(count(planks), 3);
                assert_eq!(count(stick), 2);
                assert_eq!(count(pickaxe), 0);
                if full {
                    assert_eq!(s.entities.len(), 5);
                    assert!(s.entities.values().all(|e| e.pos[0] == s.clients[&1].pos[0]
                        && e.pos[2] == s.clients[&1].pos[2]
                        && (e.pos[1] - s.clients[&1].pos[1]).abs() < 0.2
                        && e.pickup_delay > 0));
                } else {
                    assert!(s.entities.is_empty());
                }
                assert!(s.take_outbox().iter().any(|(_, p)| matches!(
                    S2C::decode(p),
                    Ok(S2C::Inventory {
                        screen: 0,
                        result: None,
                        ..
                    })
                )));
            }
        }
    }

    #[test]
    fn destroying_table_or_leaving_reach_returns_or_drops_contents() {
        for broken in [false, true] {
            for full in [false, true] {
                let mut s = server();
                fill(&mut s, full);
                let pos = table(&mut s);
                use_table(&mut s, pos);
                if broken {
                    s.world.set_block(pos[0], pos[1], pos[2], blocks::AIR);
                } else {
                    s.handle_packet(
                        1,
                        &C2S::Teleport {
                            x: 100.0,
                            y: 80.0,
                            z: 100.0,
                        }
                        .encode(),
                    );
                }
                s.tick();
                let inv = &s.clients[&1].inventory;
                assert_eq!(inv.screen, inventory::Screen::None);
                assert_eq!(inv.table, [None; 9]);
                assert_eq!(inv.crafting, [None; 4]);
                assert_eq!(inv.cursor, None);
                let returned = inv
                    .slots()
                    .iter()
                    .flatten()
                    .filter(|s| s.item != 1)
                    .map(|s| u32::from(s.count))
                    .sum::<u32>()
                    + s.entities.values().map(|e| u32::from(e.count)).sum::<u32>();
                assert_eq!(returned, 12);
                assert_eq!(s.entities.len(), if full { 3 } else { 0 });
                assert!(s
                    .take_outbox()
                    .iter()
                    .any(|(_, p)| matches!(S2C::decode(p), Ok(S2C::Inventory { screen: 0, .. }))));
            }
        }
    }
    fn fill(s: &mut Server, full: bool) {
        let inv = &mut s.clients.get_mut(&1).unwrap().inventory;
        *inv = Inventory::default();
        if full {
            for i in 0..36 {
                inv.set(
                    i,
                    Some(Stack {
                        item: 1,
                        count: 64,
                        damage: 0,
                    }),
                )
                .unwrap();
            }
        }
        inv.crafting[0] = Some(Stack {
            item: 8,
            count: 2,
            damage: 0,
        });
        inv.cursor = Some(Stack {
            item: 43,
            count: 3,
            damage: 0,
        });
        inv.table[8] = Some(Stack {
            item: 5,
            count: 7,
            damage: 0,
        });
    }
    #[test]
    fn close_save_disconnect_return_and_drop_overflow() {
        let mut s = server();
        fill(&mut s, false);
        s.handle_packet(1, &C2S::CloseInventory.encode());
        s.tick();
        assert_eq!(
            s.clients[&1].inventory.slots()[0],
            Some(Stack {
                item: 8,
                count: 2,
                damage: 0
            })
        );
        assert_eq!(
            s.clients[&1].inventory.slots()[1],
            Some(Stack {
                item: 5,
                count: 7,
                damage: 0
            })
        );
        assert_eq!(
            s.clients[&1].inventory.slots()[2],
            Some(Stack {
                item: 43,
                count: 3,
                damage: 0
            })
        );
        fill(&mut s, true);
        let bytes = s.inventory_data(1).unwrap();
        assert_eq!(
            Inventory::from_bytes(&bytes).unwrap().0,
            s.clients[&1].inventory
        );
        assert!(s.entities.is_empty());
        s.handle_packet(1, &C2S::CloseInventory.encode());
        s.tick();
        assert_eq!(s.entities.len(), 3);
        assert_eq!(
            s.entities.values().map(|e| u32::from(e.count)).sum::<u32>(),
            12
        );
        fill(&mut s, true);
        s.disconnect(1);
        assert!(!s.clients.contains_key(&1));
        assert_eq!(s.entities.len(), 6);
        // The same return operation used by disconnect also inserts into non-full inventories.
        let mut inv = Inventory::default();
        inv.crafting[0] = Some(Stack {
            item: 8,
            count: 2,
            damage: 0,
        });
        assert!(inv.return_crafting().is_empty());
        assert_eq!(
            inv.slots()[0],
            Some(Stack {
                item: 8,
                count: 2,
                damage: 0
            })
        );
    }
    #[test]
    fn inventory_snapshot_returns_transient_items_without_changing_live_state() {
        for full in [false, true] {
            let mut s = server();
            fill(&mut s, full);
            let before = s.clients[&1].inventory.clone();
            let hash = s.state_hash();
            let dirty = s.clients[&1].inventory_dirty;
            let (snapshot, vitals, _) =
                Inventory::from_bytes(&s.inventory_data(1).unwrap()).unwrap();
            assert_eq!(s.clients[&1].inventory, before);
            assert_eq!(s.state_hash(), hash);
            assert_eq!(s.clients[&1].inventory_dirty, dirty);
            assert!(s.entities.is_empty());
            assert_eq!(snapshot, before);
            assert_eq!(s.inventory_data(1), Some(snapshot.to_bytes(vitals, None)));
        }
    }
    #[test]
    fn reconnect_preserves_every_item_when_transient_stacks_do_not_fit() {
        let mut original = server();
        fill(&mut original, true);
        original
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(
                35,
                Some(Stack {
                    item: 8,
                    count: 63,
                    damage: 0,
                }),
            )
            .unwrap();
        let before = original.clients[&1].inventory.clone();
        let mut expected = BTreeMap::<u16, u32>::new();
        for stack in before
            .slots()
            .iter()
            .copied()
            .chain(before.crafting)
            .chain(before.table)
            .chain([before.cursor])
            .flatten()
        {
            *expected.entry(stack.item).or_default() += u32::from(stack.count);
        }
        let bytes = original.inventory_data(1).unwrap();
        assert_eq!(original.clients[&1].inventory, before);
        let mut restored = Server::new(2026, Generator::Flat);
        let pos = [2.5, 80.0, 3.5];
        restored.connect_at(
            1,
            false,
            Some(pos),
            Some(&bytes),
            protocol::PlayerSkin::Steve,
        );
        let inv = &restored.clients[&1].inventory;
        assert_eq!(inv.crafting, [None; 4]);
        assert_eq!(inv.cursor, None);
        assert_eq!(
            inv.slots()[35],
            Some(Stack {
                item: 8,
                count: 64,
                damage: 0
            })
        );
        let mut actual = BTreeMap::<u16, u32>::new();
        for stack in inv.slots().iter().flatten() {
            *actual.entry(stack.item).or_default() += u32::from(stack.count);
        }
        for entity in restored.entities.values() {
            *actual.entry(entity.item).or_default() += u32::from(entity.count);
            assert_eq!(entity.pos, pos);
            assert_eq!(entity.velocity, [0.0, 0.1, 0.0]);
            assert_eq!(entity.pickup_delay, 40);
        }
        assert_eq!(actual, expected);
        assert_eq!(restored.entities.len(), 3);
        // A subsequent snapshot and reconnect must not restore transient items twice.
        let saved = restored.inventory_data(1).unwrap();
        let mut again = Server::new(2026, Generator::Flat);
        again.connect_at(
            1,
            false,
            Some(pos),
            Some(&saved),
            protocol::PlayerSkin::Steve,
        );
        assert!(again.entities.is_empty());
        assert_eq!(again.clients[&1].inventory, restored.clients[&1].inventory);
    }
    #[test]
    fn multiplayer_release_then_reconnect_preserves_inventory_and_world_totals() {
        fn totals(s: &Server) -> BTreeMap<u16, u32> {
            let inv = &s.clients[&1].inventory;
            let mut totals = BTreeMap::new();
            for (item, count) in inv
                .slots()
                .iter()
                .copied()
                .chain(inv.crafting)
                .chain(inv.table)
                .chain([inv.cursor])
                .flatten()
                .map(|s| (s.item, s.count))
                .chain(s.entities.values().map(|e| (e.item, e.count)))
            {
                *totals.entry(item).or_default() += u32::from(count);
            }
            totals
        }
        let mut s = server();
        fill(&mut s, true);
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(
                35,
                Some(Stack {
                    item: 8,
                    count: 63,
                    damage: 0,
                }),
            )
            .unwrap();
        let before = totals(&s);
        // Same order as WorldDO: return, remember position/inventory, disconnect.
        s.return_crafting(1);
        let position = s.client_position(1);
        let saved = s.inventory_data(1).unwrap();
        let (inv, _, _) = Inventory::from_bytes(&saved).unwrap();
        assert_eq!(inv.crafting, [None; 4]);
        assert_eq!(inv.cursor, None);
        assert_eq!(s.entities.len(), 3);
        assert_eq!(totals(&s), before);
        s.disconnect(1);
        s.connect_at(1, true, position, Some(&saved), protocol::PlayerSkin::Steve);
        assert_eq!(totals(&s), before);
        assert_eq!(s.entities.len(), 3);
        assert_eq!(s.clients[&1].inventory, inv);
    }
    #[test]
    fn rejects_and_resends_and_hashes_transient_state_deterministically() {
        let (mut a, mut b) = (server(), server());
        fill(&mut a, false);
        fill(&mut b, false);
        assert_eq!(a.state_hash(), b.state_hash());
        b.clients.get_mut(&1).unwrap().inventory.table[0] = Some(Stack {
            item: 5,
            count: 1,
            damage: 0,
        });
        assert_ne!(a.state_hash(), b.state_hash());
        fill(&mut b, false);
        b.clients.get_mut(&1).unwrap().inventory.screen =
            inventory::Screen::CraftingTable { pos: [0, 80, 0] };
        assert_ne!(a.state_hash(), b.state_hash());
        let open_hash = b.state_hash();
        b.clients.get_mut(&1).unwrap().inventory.screen =
            inventory::Screen::CraftingTable { pos: [1, 80, 0] };
        assert_ne!(b.state_hash(), open_hash);
        fill(&mut b, false);
        b.clients.get_mut(&1).unwrap().inventory.cursor = None;
        assert_ne!(a.state_hash(), b.state_hash());
        fill(&mut b, false);
        for (slot, button, shift) in [
            (36, 1, false),
            (0, 0, false),
            (40, 0, true),
            (99, 0, false),
            (0, 2, false),
        ] {
            let packet = C2S::ClickSlot {
                slot,
                button,
                shift,
            }
            .encode();
            a.handle_packet(1, &packet);
            b.handle_packet(1, &packet);
            a.tick();
            b.tick();
            assert_eq!(a.state_hash(), b.state_hash());
        }
        assert_eq!(a.stats.packets_rejected, 2);
        assert!(a
            .take_outbox()
            .iter()
            .any(|(_, p)| matches!(S2C::decode(p), Ok(S2C::Inventory { .. }))));
    }
}

#[cfg(test)]
mod furnace_server_tests {
    use super::*;
    fn stack(name: &str, count: u8) -> Option<Stack> {
        Some(Stack {
            item: items::by_name(name).unwrap(),
            count,
            damage: 0,
        })
    }
    fn setup() -> (Server, [i32; 3]) {
        let mut s = Server::new(2026, Generator::Flat);
        for id in 1..=2 {
            s.connect_with_teleport(id, true);
            s.handle_packet(
                id,
                &C2S::Hello {
                    protocol: protocol::PROTOCOL_VERSION,
                    view_distance: 0,
                }
                .encode(),
            );
        }
        s.tick();
        let p = s.clients[&1].pos;
        let pos = [
            p[0].floor() as i32 + 1,
            p[1].floor() as i32,
            p[2].floor() as i32,
        ];
        s.change_block(1, pos, blocks::FURNACE, true);
        for c in s.clients.values_mut() {
            c.inventory = Inventory::default();
        }
        s.take_outbox();
        (s, pos)
    }
    fn open(s: &mut Server, id: u32, [x, y, z]: [i32; 3]) {
        s.handle_packet(id, &C2S::UseBlock { x, y, z }.encode());
        s.tick();
    }
    fn click(s: &mut Server, slot: u8, shift: bool) {
        s.handle_packet(
            1,
            &C2S::ClickSlot {
                slot,
                button: 0,
                shift,
            }
            .encode(),
        );
        s.tick();
    }
    #[test]
    fn shared_screen_routes_clicks_rejects_invalid_slots_and_closes() {
        let (mut s, pos) = setup();
        for slot in 51..=53 {
            click(&mut s, slot, false);
        }
        assert_eq!(s.stats.packets_rejected, 3);
        open(&mut s, 1, [pos[0] + 20, pos[1], pos[2]]);
        assert_eq!(s.stats.packets_rejected, 4);
        open(&mut s, 1, pos);
        open(&mut s, 1, pos);
        assert_eq!(s.stats.packets_rejected, 5);
        open(&mut s, 2, pos);
        for slot in 36..=50 {
            click(&mut s, slot, false);
        }
        assert_eq!(s.stats.packets_rejected, 20);
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, stack("iron_ore", 3))
            .unwrap();
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(1, stack("coal", 1))
            .unwrap();
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(2, stack("dirt", 2))
            .unwrap();
        click(&mut s, 0, true);
        s.take_outbox();
        click(&mut s, 1, true);
        let packets = s.take_outbox();
        for id in 1..=2 {
            assert!(packets.iter().any(|(to, p)| *to == id
                && matches!(
                    S2C::decode(p),
                    Ok(S2C::Inventory {
                        screen: 2,
                        burn: 1599,
                        ..
                    })
                )));
        }
        assert_eq!(s.furnaces[&pos].slots[0], stack("iron_ore", 3));
        click(&mut s, 2, true);
        assert_eq!(s.clients[&1].inventory.slots()[9], stack("dirt", 2));
        s.clients.get_mut(&1).unwrap().inventory.cursor = stack("dirt", 1);
        click(&mut s, 52, false);
        assert_eq!(s.furnaces[&pos].slots[1], None);
        click(&mut s, 53, false);
        assert_eq!(s.furnaces[&pos].slots[2], None);
        s.handle_packet(1, &C2S::CloseInventory.encode());
        s.tick();
        assert_eq!(s.furnaces[&pos].slots[0], stack("iron_ore", 3));
        assert_eq!(s.clients[&1].inventory.cursor, None);
        s.clients.get_mut(&2).unwrap().pos[0] += 30.0;
        s.tick();
        assert_eq!(s.clients[&2].inventory.screen, inventory::Screen::None);
        // Validate before clicking, too.
        s.clients.get_mut(&1).unwrap().inventory.screen = inventory::Screen::Furnace { pos };
        s.clients.get_mut(&1).unwrap().pos[0] += 30.0;
        let before = s.furnaces[&pos].slots;
        click(&mut s, 51, true);
        assert_eq!(s.furnaces[&pos].slots, before);
        assert_eq!(s.clients[&1].inventory.screen, inventory::Screen::None);
    }
    #[test]
    fn opens_furnace_without_a_saved_entry_as_empty() {
        for empty_tail in [false, true] {
            let (mut s, pos) = setup();
            let c = (pos[0] >> 4, pos[2] >> 4);
            let mut bytes = s.world.chunks[&c].to_bytes();
            if empty_tail {
                bytes.push(0);
            }
            s.world.remove_chunk(c.0, c.1);
            s.furnaces.clear();
            assert!(s.load_chunk(c.0, c.1, &bytes));
            assert_eq!(
                s.world.get_block(pos[0], pos[1], pos[2]),
                Some(blocks::FURNACE)
            );
            s.tick();
            assert!(!s.furnaces.contains_key(&pos));

            open(&mut s, 1, pos);
            assert_eq!(
                s.clients[&1].inventory.screen,
                inventory::Screen::Furnace { pos }
            );
            assert_eq!(s.furnaces[&pos], furnace::Furnace::default());
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .set(0, stack("iron_ore", 3))
                .unwrap();
            click(&mut s, 0, true);
            assert_eq!(s.furnaces[&pos].slots[0], stack("iron_ore", 3));
        }
    }
    #[test]
    fn burning_furnace_outside_keep_range_pauses_unloads_and_resumes() {
        let (mut s, pos) = setup();
        let (cx, cz) = (pos[0] >> 4, pos[2] >> 4);
        assert!(s
            .clients
            .values()
            .all(|c| c.inventory.screen == inventory::Screen::None));
        s.furnaces.get_mut(&pos).unwrap().slots = [stack("iron_ore", 3), stack("coal", 1), None];
        for _ in 0..30 {
            s.tick();
        }
        let paused = s.furnaces[&pos].clone();
        assert!(paused.burn > 0 && paused.progress > 0);

        let center = pos.map(|coord| f64::from(coord) + 0.5);
        for c in s.clients.values_mut() {
            let far_cx = cx + c.view + UNLOAD_MARGIN + 1;
            c.pos = [f64::from(far_cx * 16) + 0.5, center[1], center[2]];
        }
        for _ in 0..10 {
            s.tick();
        }
        assert_eq!(s.furnaces[&pos], paused);
        assert!(s.world.chunks[&(cx, cz)].dirty);
        s.unload_far_chunks();
        assert!(s.world.chunks.contains_key(&(cx, cz)));

        let bytes = loop {
            let (x, z, bytes) = s.take_dirty().unwrap();
            if (x, z) == (cx, cz) {
                break bytes;
            }
        };
        s.unload_far_chunks();
        assert!(!s.world.chunks.contains_key(&(cx, cz)));
        assert!(!s.furnaces.contains_key(&pos));

        assert!(s.load_chunk(cx, cz, &bytes));
        assert_eq!(s.furnaces[&pos], paused);
        s.tick();
        assert_eq!(s.furnaces[&pos], paused);
        assert!(!s.world.chunks[&(cx, cz)].dirty);

        for c in s.clients.values_mut() {
            c.pos = center;
        }
        let mut resumed = paused.clone();
        resumed.tick();
        s.tick();
        assert_eq!(s.furnaces[&pos], resumed);
    }
    #[test]
    fn worn_tools_in_furnaces_are_saved_hashed_and_dropped() {
        let (mut s, pos) = setup();
        let item = items::by_name("wooden_pickaxe").unwrap();
        let tool = Stack {
            item,
            count: 1,
            damage: 16,
        };
        s.furnaces.get_mut(&pos).unwrap().slots[0] = Some(Stack { damage: 0, ..tool });
        let fresh = s.state_hash();
        s.furnaces.get_mut(&pos).unwrap().slots[0] = Some(tool);
        assert_ne!(s.state_hash(), fresh);
        let chunk = (pos[0] >> 4, pos[2] >> 4);
        let bytes = loop {
            let (cx, cz, bytes) = s.take_dirty().unwrap();
            if (cx, cz) == chunk {
                break bytes;
            }
        };
        let mut restored = Server::new(5, Generator::Flat);
        assert!(restored.load_chunk(chunk.0, chunk.1, &bytes));
        assert_eq!(restored.furnaces[&pos].slots[0], Some(tool));
        restored.drop_block_contents(pos, blocks::FURNACE);
        let entity = restored.entities.values().next().unwrap();
        assert_eq!((entity.item, entity.count, entity.damage), tool.wire());
    }

    #[test]
    fn persists_unopened_furnaces_and_rejects_corrupt_tails() {
        let (mut s, pos) = setup();
        s.furnaces.get_mut(&pos).unwrap().slots = [stack("iron_ore", 3), stack("coal", 1), None];
        for _ in 0..213 {
            s.tick();
        }
        let f = s.furnaces[&pos].clone();
        assert_eq!(f.slots[2], stack("iron_ingot", 1));
        assert_eq!(f.progress, 53);
        let hash = s.state_hash();
        s.furnaces.get_mut(&pos).unwrap().progress += 1;
        assert_ne!(s.state_hash(), hash);
        s.furnaces.insert(pos, f.clone());
        let c = (pos[0] >> 4, pos[2] >> 4);
        let bytes = loop {
            let (x, z, b) = s.take_dirty().unwrap();
            if (x, z) == c {
                break b;
            }
        };
        let prefix = s.world.chunks[&c].to_bytes();
        assert!(Chunk::read(c.0, c.1, &mut Reader::new(&prefix)).is_ok());
        s.clients.clear();
        s.unload_far_chunks();
        assert!(!s.furnaces.contains_key(&pos));
        assert!(s.load_chunk(c.0, c.1, &bytes));
        assert_eq!(s.furnaces[&pos], f);
        s.world.remove_chunk(c.0, c.1);
        s.furnaces.clear();
        assert!(s.load_chunk(c.0, c.1, &prefix));
        assert!(!s.furnaces.contains_key(&pos));
        let old_end = prefix.len() + 1 + 25;
        let old = Server::read_saved_chunk(c.0, c.1, &bytes[..old_end]).unwrap();
        assert_eq!(old.furnaces[&pos], f);
        assert!(old.scheduled_blocks.is_empty());
        for end in prefix.len() + 1..old_end {
            assert!(Server::read_saved_chunk(c.0, c.1, &bytes[..end]).is_err());
        }
        let old = Server::read_saved_chunk(c.0, c.1, &bytes[..old_end + 1]).unwrap();
        assert_eq!(old.furnaces[&pos], f);
        assert!(old.entities.is_empty());
        for (offset, value) in [(0, 2), (1, 16), (6, 16), (7, 255), (9, 0)] {
            let mut bad = bytes.clone();
            bad[prefix.len() + offset] = value;
            assert!(
                Server::read_saved_chunk(c.0, c.1, &bad).is_err(),
                "offset {offset}"
            );
        }
        let mut bad = bytes.clone();
        bad.push(0);
        assert!(Server::read_saved_chunk(c.0, c.1, &bad).is_err());
        let mut bad = bytes.clone();
        bad[prefix.len() + 1] = (pos[0] + 1).rem_euclid(16) as u8;
        assert!(Server::read_saved_chunk(c.0, c.1, &bad).is_err());
    }
    #[test]
    fn wooden_pickaxe_mines_coal_instead_of_the_ore() {
        let (mut s, pos) = setup();
        s.set_game_mode(GameMode::Survival);
        s.change_block(1, pos, blocks::COAL_ORE, false);
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, stack("wooden_pickaxe", 1))
            .unwrap();
        s.handle_packet(
            1,
            &C2S::DigStart {
                x: pos[0],
                y: pos[1],
                z: pos[2],
            }
            .encode(),
        );
        let (ticks, drops) =
            items::mining(blocks::COAL_ORE, items::by_name("wooden_pickaxe")).unwrap();
        assert!(drops);
        for _ in 0..=ticks {
            s.tick();
        }
        assert_eq!(s.get_block(pos[0], pos[1], pos[2]), Some(blocks::AIR));
        assert!(s
            .entities
            .values()
            .any(|e| Some(e.item) == items::by_name("coal")));
        assert!(!s
            .entities
            .values()
            .any(|e| Some(e.item) == items::by_name("coal_ore")));
    }
    #[test]
    fn destruction_drops_contents_in_both_modes() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            let (mut s, pos) = setup();
            s.set_game_mode(mode);
            s.furnaces.get_mut(&pos).unwrap().slots = [
                stack("iron_ore", 3),
                stack("coal", 1),
                stack("iron_ingot", 2),
            ];
            s.change_block(1, pos, blocks::AIR, false);
            assert!(!s.furnaces.contains_key(&pos));
            let mut contents: Vec<_> = s.entities.values().map(|e| (e.item, e.count)).collect();
            contents.sort();
            let mut expected: Vec<_> = [
                stack("iron_ore", 3),
                stack("coal", 1),
                stack("iron_ingot", 2),
            ]
            .into_iter()
            .flatten()
            .map(|s| (s.item, s.count))
            .collect();
            expected.sort();
            assert_eq!(contents, expected);
        }
    }
}

#[cfg(test)]
mod chest_server_tests {
    use super::*;
    use crate::inventory::Screen;
    use protocol::CHEST_SLOT_START;

    const POS: [i32; 3] = [3, 80, 2];

    fn setup() -> Server {
        let mut server = Server::new(2026, Generator::Flat);
        server.world.insert_chunk(Chunk::empty(0, 0));
        for id in 1..=2 {
            server.connect_at(
                id,
                true,
                Some([2.5, 80.0, 2.5]),
                None,
                protocol::PlayerSkin::Steve,
            );
            server.handle_packet(
                id,
                &C2S::Hello {
                    protocol: protocol::PROTOCOL_VERSION,
                    view_distance: 0,
                }
                .encode(),
            );
        }
        server.tick();
        for client in server.clients.values_mut() {
            client.inventory = Inventory::default();
        }
        server.change_block(1, POS, blocks::CHEST, false);
        server.take_outbox();
        server
    }

    fn use_block([x, y, z]: [i32; 3]) -> C2S {
        C2S::UseBlock { x, y, z }
    }

    fn click(slot: u8, shift: bool) -> C2S {
        C2S::ClickSlot {
            slot,
            button: 0,
            shift,
        }
    }

    fn inventory_updates(server: &mut Server) -> Vec<(u32, u8, ChestSlots)> {
        server
            .take_outbox()
            .into_iter()
            .filter_map(|(id, bytes)| match S2C::decode(&bytes).unwrap() {
                S2C::Inventory { screen, chest, .. } => Some((
                    id,
                    screen,
                    chest.map(|slot| {
                        slot.map(|(item, count, damage)| Stack {
                            item,
                            count,
                            damage,
                        })
                    }),
                )),
                _ => None,
            })
            .collect()
    }

    fn send(server: &mut Server, id: u32, packet: C2S) -> Vec<(u32, u8, ChestSlots)> {
        server.handle_packet(id, &packet.encode());
        server.tick();
        inventory_updates(server)
    }

    fn tool() -> Stack {
        Stack {
            item: items::by_name("wooden_pickaxe").unwrap(),
            count: 1,
            damage: 28,
        }
    }

    #[test]
    fn shares_same_tick_updates_closes_and_resends_after_rejection() {
        let mut server = setup();
        let empty = ChestSlots::default();
        let mut contents = empty;
        contents[0] = Some(tool());
        assert_eq!(server.chests[&POS], empty);
        server.chests.remove(&POS); // A legacy chunk can have no saved entry.
        let far = [POS[0] + 30, POS[1], POS[2]];
        assert_eq!(send(&mut server, 1, use_block(far)), [(1, 0, empty)]);
        assert_eq!(server.stats.packets_rejected, 1);
        assert_eq!(send(&mut server, 1, use_block(POS)), [(1, 3, empty)]);
        assert_eq!(send(&mut server, 2, use_block(POS)), [(2, 3, empty)]);

        let adjacent = [POS[0], POS[1], POS[2] + 1];
        server.change_block(1, adjacent, blocks::CHEST, false);
        while server.take_dirty().is_some() {}
        server
            .clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, Some(tool()))
            .unwrap();
        assert_eq!(
            send(&mut server, 1, click(0, true)),
            [(1, 3, contents), (2, 3, contents)]
        );
        assert_eq!(server.chests[&adjacent], empty);
        assert!(server.world.chunks[&(0, 0)].dirty);

        for slot in 36..CHEST_SLOT_START {
            assert_eq!(send(&mut server, 1, click(slot, true)), [(1, 3, contents)]);
        }
        assert_eq!(server.stats.packets_rejected, 19);
        server.clients.get_mut(&1).unwrap().inventory.cursor = Some(tool());
        assert_eq!(send(&mut server, 1, C2S::CloseInventory), [(1, 0, empty)]);
        let inv = &server.clients[&1].inventory;
        assert_eq!(inv.slots()[0], Some(tool()));
        assert_eq!(inv.cursor, None);
        assert_eq!(server.chests[&POS], contents);

        let pos = server.clients[&2].pos;
        server.clients.get_mut(&2).unwrap().pos[0] += 30.0;
        server.tick();
        assert_eq!(inventory_updates(&mut server), [(2, 0, empty)]);
        server.clients.get_mut(&2).unwrap().pos = pos;
        assert_eq!(send(&mut server, 2, use_block(POS)), [(2, 3, contents)]);
        server.clients.get_mut(&2).unwrap().pos[0] += 30.0;
        assert_eq!(
            send(&mut server, 2, click(CHEST_SLOT_START, true)),
            [(2, 0, empty)]
        );
        assert_eq!(server.stats.packets_rejected, 20);
        assert_eq!(server.chests[&POS], contents);

        assert_eq!(send(&mut server, 1, use_block(POS)), [(1, 3, contents)]);
        server.change_block(1, POS, blocks::AIR, false);
        assert_eq!(
            send(&mut server, 1, click(CHEST_SLOT_START, true)),
            [(1, 0, empty)]
        );
        assert_eq!(server.stats.packets_rejected, 21);
        assert!(!server.chests.contains_key(&POS));
    }

    #[test]
    fn chest_slots_are_rejected_on_other_screens() {
        let mut server = setup();
        for (block, screen) in [
            (blocks::AIR, 0),
            (blocks::CRAFTING_TABLE, 1),
            (blocks::FURNACE, 2),
        ] {
            server.change_block(1, POS, block, false);
            if screen != 0 {
                send(&mut server, 1, use_block(POS));
            }
            for slot in CHEST_SLOT_START..CHEST_SLOT_START + CHEST_SLOT_COUNT as u8 {
                assert_eq!(
                    send(&mut server, 1, click(slot, false)),
                    [(1, screen, ChestSlots::default())]
                );
            }
            send(&mut server, 1, C2S::CloseInventory);
        }
        assert_eq!(server.stats.packets_rejected, 3 * CHEST_SLOT_COUNT as u64);
    }

    #[test]
    fn breaking_drops_contents_in_both_modes() {
        for mode in [GameMode::Survival, GameMode::Creative] {
            let mut server = setup();
            server.set_game_mode(mode);
            server.chests.get_mut(&POS).unwrap()[26] = Some(tool());
            let [x, y, z] = POS;
            if mode == GameMode::Survival {
                server.handle_packet(1, &C2S::DigStart { x, y, z }.encode());
                let (ticks, _) = items::mining(blocks::CHEST, None).unwrap();
                for _ in 0..=ticks {
                    server.tick();
                }
            } else {
                server.handle_packet(
                    1,
                    &C2S::SetBlock {
                        x,
                        y,
                        z,
                        state: blocks::AIR,
                    }
                    .encode(),
                );
                server.tick();
            }
            assert_eq!(server.get_block(x, y, z), Some(blocks::AIR));
            assert!(!server.chests.contains_key(&POS));
            assert!(server
                .entities
                .values()
                .any(|drop| { (drop.item, drop.count, drop.damage) == tool().wire() }));
        }
    }

    #[test]
    fn death_drops_carried_items_and_leaves_chest_contents() {
        let mut server = setup();
        server.set_game_mode(GameMode::Survival);
        server.chests.get_mut(&POS).unwrap()[26] = Some(tool());
        send(&mut server, 1, use_block(POS));
        let client = server.clients.get_mut(&1).unwrap();
        assert_eq!(client.inventory.screen, Screen::Chest { pos: POS });
        client
            .inventory
            .set(
                0,
                Some(Stack {
                    damage: 1,
                    ..tool()
                }),
            )
            .unwrap();
        server.finish_player_death(1);
        assert_eq!(server.clients[&1].inventory, Inventory::default());
        assert_eq!(server.chests[&POS][26], Some(tool()));
        assert_eq!(server.entities.len(), 1);
        assert_eq!(server.entities.values().next().unwrap().damage, 1);
    }

    #[test]
    fn village_chests_are_filled_on_generation_and_restored_from_storage() {
        for (generator, center, extent) in [
            (Generator::Terrain2Villages, [469, 65, -626], 36),
            (Generator::Terrain2VillagesV2, [-848, 61, -807], 40),
        ] {
            check_village_chests(generator, center, extent);
        }
    }

    fn check_village_chests(generator: Generator, [x, _, z]: [i32; 3], extent: i32) {
        let seed = 2026;
        let mut server = Server::new(seed, generator);
        let (cx, cz) = ((z - extent).div_euclid(16)..=(z + extent).div_euclid(16))
            .flat_map(|cz| {
                ((x - extent).div_euclid(16)..=(x + extent).div_euclid(16)).map(move |cx| (cx, cz))
            })
            .find(|&(cx, cz)| {
                server.generate_now(cx, cz);
                !server.chests.is_empty()
            })
            .expect("nearest village must have a chest");
        let (&pos, slots) = server.chests.first_key_value().unwrap();
        assert_eq!(
            server.get_block(pos[0], pos[1], pos[2]),
            Some(blocks::CHEST)
        );
        let loot = server.terrain.as_ref().unwrap().chest_loot(pos);
        if generator == Generator::Terrain2Villages {
            assert_eq!(pos, [460, 64, -644]);
            assert_eq!(
                loot,
                [
                    (0, "wheat", 7),
                    (1, "apple", 1),
                    (3, "bread", 1),
                    (15, "torch", 2),
                    (24, "wheat_seeds", 2),
                    (26, "carrot", 2),
                ]
            );
            assert!(blocks::is_bed(server.get_block(460, 64, -645).unwrap()));
            assert!(server.mobs.is_empty());
        } else {
            assert_eq!(pos, [-813, 63, -835]);
            assert_eq!(
                loot,
                [(2, "feather", 2), (6, "arrow", 12), (22, "stick", 8)]
            );
        }
        assert!((3..=6).contains(&loot.len()));
        assert_eq!(slots.iter().flatten().count(), loot.len());
        for (slot, name, count) in loot {
            assert_eq!(
                slots[slot],
                Some(Stack {
                    item: items::by_name(name).unwrap(),
                    count,
                    damage: 0,
                })
            );
        }

        let raw = server.world.chunks[&(cx, cz)].to_bytes();
        let mut worker_host = Server::new(seed, generator);
        worker_host.set_external_generation(1);
        assert!(!worker_host.ensure_chunk((cx, cz)));
        assert_eq!(worker_host.take_generation_requests(), vec![(cx, cz)]);
        assert!(worker_host.deliver_generated(cx, cz, &raw));
        assert_eq!(worker_host.chests, server.chests);
        if generator == Generator::Terrain2Villages {
            assert!(worker_host.mobs.is_empty());
        }

        server.container_changed(pos, Screen::Chest { pos });
        let (saved_cx, saved_cz, saved) = server.take_dirty().unwrap();
        assert_eq!((saved_cx, saved_cz), (cx, cz));
        let mut restored = Server::new(seed, generator);
        assert!(restored.load_chunk(cx, cz, &saved));
        assert_eq!(restored.chests, server.chests);

        let mut without_saved_loot = Server::new(seed, generator);
        assert!(without_saved_loot.load_chunk(cx, cz, &raw));
        assert!(without_saved_loot.chests.is_empty());

        for generator in [Generator::Terrain, Generator::Terrain2] {
            let mut terrain = Server::new(seed, generator);
            terrain.generate_now(cx, cz);
            assert_ne!(
                terrain.get_block(pos[0], pos[1], pos[2]),
                Some(blocks::CHEST)
            );
            assert!(terrain.chests.is_empty());
            // Even a worker payload containing a chest receives no village loot.
            terrain.fill_generated_chests(&server.world.chunks[&(cx, cz)]);
            assert!(terrain.chests.is_empty());
        }
    }

    #[test]
    fn saves_restores_and_unloads_contents_and_rejects_corrupt_records() {
        let mut server = Server::new(2026, Generator::Flat);
        let (cx, cz) = (-2, -3);
        let pos = [cx * 16 + 3, 80, cz * 16 + 2];
        let [x, y, z] = pos;
        server.world.insert_chunk(Chunk::empty(cx, cz));
        server.change_block(1, pos, blocks::CHEST, false);
        let before = server.state_hash();
        server.chests.get_mut(&pos).unwrap()[0] = Some(tool());
        assert_ne!(server.state_hash(), before);
        let expected = server.chests[&pos];
        let prefix_len = server.world.chunks[&(cx, cz)].to_bytes().len();
        let (_, _, bytes) = server.take_dirty().unwrap();
        let tail = prefix_len + 3; // Empty furnace, scheduled block and entity counts.
        assert_eq!(&bytes[tail..tail + 7], &[1, 3, 0, 0, 0, 80, 2]);
        let record_len = 6 + CHEST_SLOT_COUNT * 5;
        assert_eq!(bytes.len(), tail + 1 + record_len);

        server.unload_far_chunks();
        assert!(server.chests.is_empty());
        assert!(server.load_chunk(cx, cz, &bytes));
        assert_eq!(server.chests[&pos], expected);
        let mut legacy = Server::new(2026, Generator::Flat);
        assert!(legacy.load_chunk(cx, cz, &bytes[..tail]));
        assert_eq!(legacy.get_block(x, y, z), Some(blocks::CHEST));
        assert!(legacy.chests.is_empty());

        let reject = |bytes: &[u8]| {
            let mut target = Server::new(2026, Generator::Flat);
            target.set_stored([(cx, cz)]);
            assert!(!target.load_chunk(cx, cz, bytes));
            assert!(target.world.chunks.is_empty());
            assert!(target.chests.is_empty());
            assert!(target.ensure_chunk((cx, cz)));
            assert_eq!(target.get_block(x, y, z), Some(blocks::AIR));
        };
        for (offset, value) in [
            (0, 2), // Count/length mismatch.
            (1, 16),
            (1, 4), // Valid coordinate without a chest block.
            (2, 127),
            (6, 16),
            (7, 255), // Unknown item.
            (9, 0),
            (9, 2), // A tool cannot have a stack count greater than one.
        ] {
            let mut bad = bytes.clone();
            bad[tail + offset] = value;
            reject(&bad);
        }
        reject(&bytes[..bytes.len() - 1]);
        let mut duplicate = bytes.clone();
        duplicate[tail] = 2;
        duplicate.extend_from_slice(&bytes[tail + 1..]);
        reject(&duplicate);
        let mut extra = bytes;
        extra.push(0);
        reject(&extra);
    }
}
