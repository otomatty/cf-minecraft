//! Persistent maps and per-connection surveying and delivery.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use protocol::S2C;
use world::{
    blocks,
    io::{DecodeError, Reader, Writer},
    items::{EMPTY_MAP, FILLED_MAP},
    BlockState, Chunk, Fnv64, MIN_Y,
};

use crate::{ChunkPos, Client, GameMode, Server, Stack};

const SIDE: usize = 128;
const PIXEL_COUNT: usize = SIDE * SIDE;
const CHUNK_SIDE: usize = 8;
const AREA_CHUNKS: i32 = (SIDE / CHUNK_SIDE) as i32;
const RECORD_VERSION: u8 = 1;
const RECORD_LEN: usize = 1 + 2 + 4 + 4 + PIXEL_COUNT;

static SURVEY_OFFSETS: LazyLock<[(i32, i32); 81]> = LazyLock::new(|| {
    let mut offsets = std::array::from_fn(|i| ((i % 9) as i32 - 4, (i / 9) as i32 - 4));
    offsets.sort_unstable_by_key(|&(dx, dz)| (dx.abs().max(dz.abs()), dz, dx));
    offsets
});

static STATE_COLORS: LazyLock<Vec<u8>> = LazyLock::new(|| {
    (0..blocks::COUNT)
        .map(|state| color(blocks::info(state).name))
        .collect()
});

#[derive(Default)]
pub(super) struct Maps {
    records: BTreeMap<u16, MapRecord>,
    areas: BTreeMap<(i32, i32), u16>,
    reserved_max: u16,
}

struct MapRecord {
    ax: i32,
    az: i32,
    pixels: Box<[u8; PIXEL_COUNT]>,
    save_dirty: bool,
}

impl MapRecord {
    fn area(&self) -> (i32, i32) {
        (self.ax, self.az)
    }

    fn packet(&self, number: u16, x0: u8, z0: u8, side: u8, pixels: Vec<u8>) -> S2C {
        S2C::MapData {
            number,
            ax: self.ax,
            az: self.az,
            x0,
            z0,
            w: side,
            h: side,
            pixels,
        }
    }

    fn update_chunk(&mut self, chunk: &Chunk, number: u16) -> Option<S2C> {
        let x0 = chunk.cx.rem_euclid(AREA_CHUNKS) as usize * CHUNK_SIDE;
        let z0 = chunk.cz.rem_euclid(AREA_CHUNKS) as usize * CHUNK_SIDE;
        let pixels = chunk_pixels(chunk);
        let mut changed = false;
        let (rows, _) = pixels.as_chunks::<CHUNK_SIDE>();
        for (z, row) in rows.iter().enumerate() {
            let offset = (z0 + z) * SIDE + x0;
            let target = &mut self.pixels[offset..offset + CHUNK_SIDE];
            if target != row {
                target.copy_from_slice(row);
                changed = true;
            }
        }
        self.save_dirty |= changed;
        changed.then(|| {
            self.packet(
                number,
                x0 as u8,
                z0 as u8,
                CHUNK_SIDE as u8,
                pixels.to_vec(),
            )
        })
    }
}

impl Maps {
    fn number_for(&mut self, area: (i32, i32)) -> Option<u16> {
        if let Some(&number) = self.areas.get(&area) {
            return Some(number);
        }
        let number = self
            .records
            .last_key_value()
            .map_or(0, |(&n, _)| n)
            .max(self.reserved_max)
            .checked_add(1)?;
        let (ax, az) = area;
        self.records.insert(
            number,
            MapRecord {
                ax,
                az,
                pixels: Box::new([0; PIXEL_COUNT]),
                save_dirty: true,
            },
        );
        self.areas.insert(area, number);
        Some(number)
    }

    pub(super) fn hash_into(&self, hash: &mut Fnv64) {
        if !self.records.is_empty() {
            hash.bytes(b"maps");
            for (&number, map) in &self.records {
                hash.bytes(&number.to_be_bytes());
                hash.i32(map.ax);
                hash.i32(map.az);
                hash.bytes(&map.pixels[..]);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct MapView {
    sent: BTreeSet<u16>,
    held: Option<(u8, u16)>,
    next: usize,
}

impl Client {
    pub(super) fn update_held_map(&mut self) {
        let held = self.inventory.selected_stack().and_then(|stack| {
            (stack.item == FILLED_MAP && stack.damage != 0)
                .then_some((self.inventory.selected(), stack.damage))
        });
        if self.map_view.held != held {
            self.map_view.held = held;
            self.map_view.next = 0;
        }
    }
}

impl Server {
    /// Returns whether the selected item was a map and handled this use.
    pub(super) fn use_map(&mut self, id: u32) -> bool {
        let client = self.clients.get_mut(&id).unwrap();
        let Some(stack) = client
            .inventory
            .selected_stack()
            .filter(|stack| client.joined && matches!(stack.item, EMPTY_MAP | FILLED_MAP))
        else {
            return false;
        };
        if stack.item == FILLED_MAP && stack.damage != 0 {
            return true;
        }
        let Some(number) = self.maps.number_for(area_at(client.center())) else {
            return true;
        };
        let slot = client.inventory.selected();
        let result = Stack {
            item: FILLED_MAP,
            count: 1,
            damage: number,
        };
        let overflow = if stack.item == FILLED_MAP {
            client
                .inventory
                .set(
                    slot,
                    Some(Stack {
                        count: stack.count,
                        ..result
                    }),
                )
                .unwrap();
            0
        } else {
            if self.game_mode == GameMode::Survival {
                client.inventory.take_selected_stack();
            }
            if client.inventory.selected_stack().is_none() {
                client.inventory.set(slot, Some(result)).unwrap();
                0
            } else {
                client.inventory.add_stack(result)
            }
        };
        client.inventory_dirty = true;
        let pos = client.pos;
        if overflow != 0 {
            self.drop_carried_stacks(
                [Stack {
                    count: overflow,
                    ..result
                }],
                pos,
            );
        }
        true
    }

    pub(super) fn tick_maps(&mut self) {
        if self.maps.records.is_empty() {
            return;
        }
        // Queue snapshots before surveying so subsequent deltas apply on top of them.
        for (&id, client) in self.clients.iter_mut().filter(|(_, c)| c.joined) {
            client.update_held_map();
            let Some((_, number)) = client.map_view.held else {
                continue;
            };
            let Some(map) = self.maps.records.get(&number) else {
                continue;
            };
            if client.map_view.sent.insert(number) {
                self.outbox.push((
                    id,
                    map.packet(number, 0, 0, SIDE as u8, map.pixels.to_vec())
                        .encode(),
                ));
            }
        }

        let mut updates = Vec::new();
        for client in self.clients.values_mut().filter(|c| c.joined) {
            let Some((_, number)) = client.map_view.held else {
                continue;
            };
            let Some(map) = self.maps.records.get_mut(&number) else {
                continue;
            };
            let (cx, cz) = client.center();
            if area_at((cx, cz)) != map.area() {
                continue;
            }
            let mut surveyed = 0;
            for _ in 0..SURVEY_OFFSETS.len() {
                let (dx, dz) = SURVEY_OFFSETS[client.map_view.next];
                client.map_view.next = (client.map_view.next + 1) % SURVEY_OFFSETS.len();
                let pos = (cx + dx, cz + dz);
                if area_at(pos) != map.area() {
                    continue;
                }
                let Some(chunk) = self.world.chunks.get(&pos) else {
                    continue;
                };
                if let Some(packet) = map.update_chunk(chunk, number) {
                    updates.push((number, packet.encode()));
                }
                surveyed += 1;
                if surveyed == 2 {
                    break;
                }
            }
        }
        for (number, bytes) in updates {
            for (&id, client) in &self.clients {
                if client.map_view.sent.contains(&number) {
                    self.outbox.push((id, bytes.clone()));
                }
            }
        }
    }

    /// Returns changed map records in number order and clears their dirty flags.
    pub fn take_dirty_maps(&mut self) -> Vec<(u16, Vec<u8>)> {
        let mut records = Vec::new();
        for (&number, map) in self
            .maps
            .records
            .iter_mut()
            .filter(|(_, map)| map.save_dirty)
        {
            let mut writer = Writer::with_capacity(RECORD_LEN);
            writer.u8(RECORD_VERSION);
            writer.u16(number);
            writer.i32(map.ax);
            writer.i32(map.az);
            writer.raw(&map.pixels[..]);
            records.push((number, storage::compress_record(&writer.finish())));
            map.save_dirty = false;
        }
        records
    }

    /// Reserves the stored number even if decoding fails. Map numbers and areas must be unique.
    pub fn load_map(&mut self, number: u16, compressed: &[u8]) -> Result<(), DecodeError> {
        if number == 0 {
            return Err(DecodeError);
        }
        self.maps.reserved_max = self.maps.reserved_max.max(number);
        let mut data = vec![0; RECORD_LEN];
        storage::decompress_record(compressed, &mut data).map_err(|_| DecodeError)?;
        let mut reader = Reader::new(&data);
        if reader.u8()? != RECORD_VERSION {
            return Err(DecodeError);
        }
        let (stored_number, ax, az) = (reader.u16()?, reader.i32()?, reader.i32()?);
        if stored_number != number
            || self.maps.records.contains_key(&number)
            || self.maps.areas.contains_key(&(ax, az))
        {
            return Err(DecodeError);
        }
        let mut pixels = Box::new([0; PIXEL_COUNT]);
        pixels.copy_from_slice(reader.rest());
        self.maps.records.insert(
            number,
            MapRecord {
                ax,
                az,
                pixels,
                save_dirty: false,
            },
        );
        self.maps.areas.insert((ax, az), number);
        Ok(())
    }
}

fn area_at((cx, cz): ChunkPos) -> (i32, i32) {
    (cx.div_euclid(AREA_CHUNKS), cz.div_euclid(AREA_CHUNKS))
}

fn surface(chunk: &Chunk, x: usize, z: usize) -> (i32, BlockState) {
    for (index, section) in chunk.sections.iter().enumerate().rev() {
        if section.is_empty() {
            continue;
        }
        for y in (0..16).rev() {
            let state = section.get(x, y, z);
            if state != blocks::AIR {
                return (MIN_Y + (index * 16 + y) as i32, state);
            }
        }
    }
    (MIN_Y - 1, blocks::AIR)
}

fn chunk_pixels(chunk: &Chunk) -> [u8; CHUNK_SIDE * CHUNK_SIDE] {
    std::array::from_fn(|i| {
        let (x, z) = (2 * (i % CHUNK_SIDE), 2 * (i / CHUNK_SIDE));
        let (y, state) = surface(chunk, x, z);
        if state == blocks::AIR {
            return 0;
        }
        let shade = if blocks::is_water(state) {
            let depth = (0..16)
                .take_while(|d| blocks::is_water(chunk.get(x, y - d, z)))
                .count();
            match depth {
                0..=2 => 3,
                3..=5 => 2,
                6..=10 => 1,
                _ => 0,
            }
        } else {
            let (other_y, _) = surface(chunk, x + 1, z + 1);
            match y.cmp(&other_y) {
                std::cmp::Ordering::Greater => 3,
                std::cmp::Ordering::Equal => 2,
                std::cmp::Ordering::Less => 1,
            }
        };
        STATE_COLORS[usize::from(state)] * 4 + shade
    })
}

fn color(name: &str) -> u8 {
    match name {
        "grass_block" | "short_grass" | "short_dry_grass" | "fern" | "moss_block" | "wheat"
        | "carrots" | "potatoes" | "beetroots" | "melon" | "pumpkin" | "melon_vine"
        | "pumpkin_vine" | "mangrove_propagule" | "allium" | "azure_bluet" | "blue_orchid"
        | "cornflower" | "lily_of_the_valley" | "oxeye_daisy" => 1,
        _ if name.ends_with("_flower")
            || name.ends_with("_tulip")
            || name.ends_with("_sapling") =>
        {
            1
        }
        _ if name.ends_with("_leaves") => 2,
        "water" | "flowing_water" => 3,
        "sand" | "sandstone" | "cut_sandstone" | "chiseled_sandstone" | "hay_block"
        | "glowstone" => 4,
        "furnace" | "blast_furnace" | "smoker" => 5,
        "dirt" | "coarse_dirt" | "podzol" | "mud" | "packed_mud" | "mud_bricks" | "farmland"
        | "dirt_path" => 6,
        "bookshelf" | "crafting_table" | "barrel" | "grindstone" | "smithing_table"
        | "stonecutter" | "loom" | "fletching_table" | "cartography_table" | "lectern"
        | "cauldron" | "brewing_stand" | "composter" => 7,
        _ if is_wood(name) => 7,
        "snow_block"
        | "calcite"
        | "quartz_block"
        | "quartz_bricks"
        | "quartz_pillar"
        | "chiseled_quartz_block"
        | "smooth_quartz"
        | "bone_block"
        | "sea_lantern" => 8,
        "ice" | "packed_ice" => 9,
        "lava" | "flowing_lava" => 10,
        "clay" => 11,
        "red_sand"
        | "red_sandstone"
        | "cut_red_sandstone"
        | "chiseled_red_sandstone"
        | "terracotta" => 12,
        "obsidian" | "coal_block" | "bedrock" => 13,
        "iron_block" | "gold_block" | "copper_block" | "diamond_block" | "cut_copper"
        | "chiseled_copper" | "emerald_block" | "anvil" | "bell" | "lantern" | "raw_iron_block"
        | "raw_copper_block" | "raw_gold_block" => 14,
        _ if name.ends_with("_mushroom") => 15,
        _ => dye_color(name).unwrap_or(5),
    }
}

fn is_wood(name: &str) -> bool {
    let Some((wood, shape)) = name.rsplit_once('_') else {
        return false;
    };
    let wood = if shape == "log" {
        wood.strip_prefix("stripped_").unwrap_or(wood)
    } else {
        wood
    };
    matches!(
        shape,
        "log" | "planks" | "stairs" | "slab" | "fence" | "door"
    ) && matches!(
        wood,
        "oak"
            | "spruce"
            | "birch"
            | "jungle"
            | "acacia"
            | "dark_oak"
            | "cherry"
            | "mangrove"
            | "pale_oak"
    )
}

fn dye_color(name: &str) -> Option<u8> {
    let dye = [
        "_wool",
        "_concrete",
        "_concrete_powder",
        "_glazed_terracotta",
        "_terracotta",
        "_stained_glass",
    ]
    .into_iter()
    .find_map(|suffix| name.strip_suffix(suffix))?;
    // Match the entire dye name, including any prefix such as light_.
    let index = [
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
    .iter()
    .position(|&name| name == dye)?;
    Some(16 + index as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inventory::Inventory, ChestSlots};
    use protocol::{PlayerSkin, PlayerVitals, C2S, PROTOCOL_VERSION};
    use world::items;
    use worldgen::Generator;

    const FEET: [f64; 3] = [0.5, -60.0, 0.5];

    fn stack(item: u16, count: u8, damage: u16) -> Stack {
        Stack {
            item,
            count,
            damage,
        }
    }

    fn connect(server: &mut Server, id: u32, pos: [f64; 3]) {
        server.connect_at(id, true, Some(pos), None, PlayerSkin::Steve);
        server.handle_packet(
            id,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
    }

    fn set_slot(server: &mut Server, id: u32, slot: u8, value: Option<Stack>) {
        server
            .clients
            .get_mut(&id)
            .unwrap()
            .inventory
            .set(slot, value)
            .unwrap();
    }

    fn use_item(server: &mut Server, id: u32) {
        server.handle_packet(id, &C2S::UseItem.encode());
        server.tick();
    }

    #[test]
    fn using_maps_creates_reuses_and_binds_area_numbers() {
        let mut server = Server::new(1, Generator::Flat);
        server.set_external_generation(1);
        server.set_game_mode(GameMode::Survival);
        connect(&mut server, 1, FEET);
        set_slot(&mut server, 1, 0, Some(stack(EMPTY_MAP, 2, 0)));
        use_item(&mut server, 1);
        let items = server.clients[&1].inventory.slots();
        assert_eq!(items[0], Some(stack(EMPTY_MAP, 1, 0)));
        assert_eq!(items[1], Some(stack(FILLED_MAP, 1, 1)));
        use_item(&mut server, 1);
        assert_eq!(
            server.clients[&1].inventory.selected_stack(),
            Some(stack(FILLED_MAP, 1, 1))
        );

        server.clients.get_mut(&1).unwrap().pos = [-0.1, FEET[1], FEET[2]];
        set_slot(&mut server, 1, 0, Some(stack(FILLED_MAP, 3, 0)));
        use_item(&mut server, 1);
        assert_eq!(
            server.clients[&1].inventory.selected_stack(),
            Some(stack(FILLED_MAP, 3, 2))
        );
        assert_eq!(
            server.maps.areas,
            BTreeMap::from([((-1, 0), 2), ((0, 0), 1)])
        );
        use_item(&mut server, 1);
        assert_eq!(server.maps.records.len(), 2);

        server.set_game_mode(GameMode::Creative);
        set_slot(&mut server, 1, 0, Some(stack(EMPTY_MAP, 1, 0)));
        use_item(&mut server, 1);
        let items = server.clients[&1].inventory.slots();
        assert_eq!(items[0], Some(stack(EMPTY_MAP, 1, 0)));
        assert_eq!(items[2], Some(stack(FILLED_MAP, 1, 2)));
    }

    #[test]
    fn map_creation_drops_overflow_and_stops_at_max_number() {
        let mut server = Server::new(1, Generator::Flat);
        server.set_external_generation(1);
        server.set_game_mode(GameMode::Survival);
        connect(&mut server, 1, FEET);
        for slot in 0..36 {
            set_slot(&mut server, 1, slot, Some(stack(EMPTY_MAP, 64, 0)));
        }
        use_item(&mut server, 1);
        assert_eq!(
            server.clients[&1].inventory.selected_stack(),
            Some(stack(EMPTY_MAP, 63, 0))
        );
        let drop = server.entities.values().next().unwrap();
        assert_eq!(
            (drop.item, drop.count, drop.damage, drop.chunk()),
            (FILLED_MAP, 1, 1, (0, 0))
        );

        server
            .load_map(u16::MAX, &saved_record(1, u16::MAX, (9, 9), &[]))
            .unwrap();
        server.clients.get_mut(&1).unwrap().pos[0] = 256.5;
        use_item(&mut server, 1);
        assert_eq!(
            server.clients[&1].inventory.selected_stack(),
            Some(stack(EMPTY_MAP, 63, 0))
        );
        assert_eq!(server.maps.areas.get(&(1, 0)), None);
        assert_eq!(server.maps.number_for((9, 9)), Some(u16::MAX));
    }

    #[test]
    fn scans_loaded_chunks_only_and_pauses_outside_the_area() {
        let mut server = Server::new(1, Generator::Flat);
        server.set_external_generation(1);
        server
            .world
            .insert_chunk(worldgen::generate(Generator::Flat, 1, 0, 0));
        server
            .world
            .insert_chunk(worldgen::generate(Generator::Flat, 1, 1, 0));
        server
            .world
            .insert_chunk(worldgen::generate(Generator::Flat, 1, 0, 1));
        connect(&mut server, 1, FEET);
        set_slot(&mut server, 1, 0, Some(stack(EMPTY_MAP, 1, 0)));
        server.set_game_mode(GameMode::Survival);
        use_item(&mut server, 1);
        let map = &server.maps.records[&1];
        assert_eq!(map.pixels[0], 6);
        assert_eq!(map.pixels[8], 6);
        assert_eq!(map.pixels[8 * SIDE], 0);
        for _ in 0..42 {
            server.tick();
        }
        assert_eq!(server.maps.records[&1].pixels[8 * SIDE], 6);
        let cursor = server.clients[&1].map_view.next;
        let pixels = server.maps.records[&1].pixels.clone();
        server.world.set_block(0, -60, 0, blocks::STONE).unwrap();
        server.clients.get_mut(&1).unwrap().pos[0] = -0.5;
        for _ in 0..42 {
            server.tick();
        }
        assert_eq!(server.clients[&1].map_view.next, cursor);
        assert_eq!(server.maps.records[&1].pixels, pixels);

        // Moving to another hotbar slot and back resets the cursor even when
        // both packets are processed within the same tick.
        for slot in [1, 0] {
            server.handle_packet(1, &C2S::SelectSlot { slot }.encode());
        }
        server.tick();
        assert_eq!(server.clients[&1].map_view.next, 0);
    }

    #[test]
    fn chunk_pixels_are_independent_of_chunk_load_order() {
        let mut target = worldgen::generate(Generator::Flat, 1, -1, -1);
        target.set(15, 80, 15, blocks::STONE);
        let mut neighbor = Chunk::empty(0, -1);
        neighbor.set(0, 120, 15, blocks::STONE);
        let mut other = Chunk::empty(-1, 0);
        other.set(15, 100, 0, blocks::STONE);
        let snapshots = [
            [target.clone(), neighbor.clone(), other.clone()],
            [other, neighbor, target],
        ]
        .map(|chunks| {
            let mut server = Server::new(1, Generator::Flat);
            for chunk in chunks {
                let (cx, cz) = (chunk.cx, chunk.cz);
                assert!(server.load_chunk(cx, cz, &chunk.to_bytes()));
            }
            chunk_pixels(&server.world.chunks[&(-1, -1)])
        });
        assert_eq!(snapshots[0], snapshots[1]);
        assert_eq!(snapshots[0][63], 5);
    }

    #[test]
    fn pixel_shades_follow_water_depth_and_local_height() {
        let mut chunk = Chunk::empty(0, 0);
        for (i, depth) in [1, 2, 3, 5, 6, 10, 11, 17].into_iter().enumerate() {
            for y in (1 - depth)..=0 {
                chunk.set(
                    i * 2,
                    y,
                    0,
                    if y == 0 {
                        blocks::FLOWING_WATER
                    } else {
                        blocks::WATER
                    },
                );
            }
        }
        for (i, height) in [-1, 0, 1].into_iter().enumerate() {
            chunk.set(2 * i, 0, 2, blocks::GRASS_BLOCK);
            chunk.set(2 * i + 1, height, 3, blocks::STONE);
        }
        // A block in another column of the same pixel is not the representative.
        chunk.set(7, 10, 2, blocks::TORCH);
        let pixels = chunk_pixels(&chunk);
        assert_eq!(pixels[..8], [15, 15, 14, 14, 13, 13, 12, 12]);
        assert_eq!(pixels[8..12], [7, 6, 5, 0]);
    }

    #[test]
    fn block_colors_distinguish_dye_names_from_material_colors() {
        for (name, expected) in [
            ("white_wool", 16),
            ("gray_terracotta", 23),
            ("light_gray_stained_glass", 24),
            ("light_blue_concrete_powder", 19),
            ("red_concrete", 30),
            ("black_wool", 31),
            ("placed_oak_leaves", 2),
            ("red_sandstone", 12),
            ("terracotta", 12),
            ("dark_oak_stairs", 7),
            ("cobblestone_stairs", 5),
            ("red_tulip", 1),
            ("blue_orchid", 1),
            ("red_mushroom", 15),
            ("flowing_water", 3),
            ("lantern", 14),
            ("blast_furnace", 5),
            ("polished_deepslate", 5),
            ("deepslate_bricks", 5),
            ("deepslate_tiles", 5),
            ("cracked_deepslate_bricks", 5),
            ("cracked_deepslate_tiles", 5),
            ("chiseled_deepslate", 5),
            ("polished_tuff", 5),
            ("tuff_bricks", 5),
            ("chiseled_tuff", 5),
            ("chiseled_tuff_bricks", 5),
            ("packed_mud", 6),
            ("mud_bricks", 6),
            ("cut_sandstone", 4),
            ("chiseled_sandstone", 4),
            ("cut_red_sandstone", 12),
            ("chiseled_red_sandstone", 12),
            ("quartz_block", 8),
            ("quartz_bricks", 8),
            ("quartz_pillar", 8),
            ("chiseled_quartz_block", 8),
            ("smooth_quartz", 8),
            ("prismarine", 5),
            ("prismarine_bricks", 5),
            ("dark_prismarine", 5),
            ("glowstone", 4),
            ("sea_lantern", 8),
            ("cut_copper", 14),
            ("raw_iron_block", 14),
            ("raw_copper_block", 14),
            ("raw_gold_block", 14),
            ("chiseled_copper", 14),
            ("emerald_block", 14),
            ("bone_block", 8),
            ("hay_block", 4),
        ] {
            let state = blocks::registry()
                .find(|block| block.name == name)
                .unwrap()
                .first;
            assert_eq!(STATE_COLORS[usize::from(state)], expected, "{name}");
        }
    }

    #[test]
    fn stripped_logs_use_the_wood_color() {
        for state in blocks::STRIPPED_OAK_LOG..=blocks::STRIPPED_PALE_OAK_LOG {
            assert_eq!(STATE_COLORS[usize::from(state)], 7);
        }
    }

    #[test]
    fn glazed_terracotta_uses_each_dye_color() {
        for (index, dye) in [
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
        .into_iter()
        .enumerate()
        {
            let name = format!("{dye}_glazed_terracotta");
            let state = blocks::registry()
                .find(|block| block.name == name)
                .unwrap()
                .first;
            assert_eq!(STATE_COLORS[usize::from(state)], 16 + index as u8, "{name}");
        }
    }

    fn map_packets(server: &mut Server) -> Vec<(u32, S2C)> {
        server
            .take_outbox()
            .into_iter()
            .filter_map(|(id, bytes)| {
                if bytes[0] != protocol::id::S2C_MAP_DATA {
                    return None;
                }
                let packet = S2C::decode(&bytes).unwrap();
                assert_eq!(packet.encode(), bytes);
                Some((id, packet))
            })
            .collect()
    }

    #[test]
    fn sends_full_maps_once_per_connection_then_only_changed_pixels_to_viewers() {
        let mut server = Server::new(1, Generator::Flat);
        server.set_external_generation(1);
        server
            .world
            .insert_chunk(worldgen::generate(Generator::Flat, 1, 0, 0));
        let number = server.maps.number_for((0, 0)).unwrap();
        for id in 1..=2 {
            connect(&mut server, id, FEET);
        }
        set_slot(&mut server, 1, 0, Some(stack(FILLED_MAP, 1, number)));
        server.tick();
        let packets = map_packets(&mut server);
        assert!(matches!(
            &packets[..],
            [
                (
                    1,
                    S2C::MapData {
                        number: 1,
                        ax: 0,
                        az: 0,
                        x0: 0,
                        z0: 0,
                        w: 128,
                        h: 128,
                        ..
                    }
                ),
                (
                    1,
                    S2C::MapData {
                        number: 1,
                        w: 8,
                        h: 8,
                        ..
                    }
                )
            ]
        ));

        set_slot(&mut server, 2, 0, Some(stack(FILLED_MAP, 1, number)));
        server.tick();
        assert!(matches!(&map_packets(&mut server)[..],
            [(2, S2C::MapData { w: 128, h: 128, pixels, .. })] if pixels[0] == 6
        ));
        set_slot(&mut server, 2, 0, None);
        server.world.set_block(0, -60, 0, blocks::STONE).unwrap();
        server.tick();
        let packets = map_packets(&mut server);
        assert!(matches!(&packets[..],
            [(1, S2C::MapData { x0: 0, z0: 0, w: 8, h: 8, pixels, .. }), (2, _)] if pixels[0] == 23
        ));
        assert_eq!(packets[0].1, packets[1].1);

        server.tick();
        assert!(map_packets(&mut server).is_empty());
        server.disconnect(2);
        connect(&mut server, 2, FEET);
        set_slot(&mut server, 2, 0, Some(stack(FILLED_MAP, 1, number)));
        server.tick();
        assert!(matches!(
            &map_packets(&mut server)[..],
            [(2, S2C::MapData { w: 128, .. })]
        ));
    }

    fn saved_record(version: u8, number: u16, (ax, az): (i32, i32), extra: &[u8]) -> Vec<u8> {
        let mut writer = Writer::new();
        writer.u8(version);
        writer.u16(number);
        writer.i32(ax);
        writer.i32(az);
        writer.raw(&[0; PIXEL_COUNT]);
        writer.raw(extra);
        storage::compress_record(&writer.finish())
    }

    #[test]
    fn saving_maps_preserves_pixels_and_hash_and_rejects_invalid_records() {
        let mut original = Server::new(1, Generator::Flat);
        assert!(original.set_weather_data(200));
        // State hash for this empty server before adding maps.
        assert_eq!(original.state_hash(), 0xf63f_fd3a_acf5_b0eb);
        original.maps.number_for((-1, 2)).unwrap();
        original.maps.number_for((3, -4)).unwrap();
        assert_ne!(original.state_hash(), 0xf63f_fd3a_acf5_b0eb);
        let chunk = worldgen::generate(Generator::Flat, 1, -1, 32);
        original
            .maps
            .records
            .get_mut(&1)
            .unwrap()
            .update_chunk(&chunk, 1)
            .unwrap();
        let records = original.take_dirty_maps();
        assert_eq!(records.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 2]);
        assert!(original.take_dirty_maps().is_empty());

        let mut restored = Server::new(1, Generator::Flat);
        assert!(restored.set_weather_data(200));
        for (number, record) in records.iter().rev() {
            restored.load_map(*number, record).unwrap();
        }
        assert_eq!(restored.maps.areas, original.maps.areas);
        assert_eq!(restored.maps.records[&1].area(), (-1, 2));
        assert_eq!(
            restored.maps.records[&1].pixels,
            original.maps.records[&1].pixels
        );
        assert_eq!(restored.state_hash(), original.state_hash());
        assert!(restored.take_dirty_maps().is_empty());
        assert_eq!(restored.maps.number_for((0, 0)), Some(3));

        let valid = &records[0].1;
        let mut trailing = valid.clone();
        trailing.push(0);
        let mut bad_checksum = valid.clone();
        *bad_checksum.last_mut().unwrap() ^= 1;
        for (number, invalid) in [
            (1, valid.clone()),
            (1, valid[..valid.len() - 1].to_vec()),
            (1, trailing),
            (1, bad_checksum),
            (7, saved_record(2, 7, (7, 8), &[])),
            (0, saved_record(1, 0, (7, 8), &[])),
            (7, saved_record(1, 7, (-1, 2), &[])),
            (2, saved_record(1, 2, (7, 8), &[])),
            (7, saved_record(1, 7, (7, 8), &[0])),
            (7, storage::compress_record(&[1])),
        ] {
            let hash = restored.state_hash();
            assert!(restored.load_map(number, &invalid).is_err());
            assert_eq!(restored.state_hash(), hash);
        }
    }

    #[test]
    fn failed_map_loads_reserve_the_storage_number() {
        let mut server = Server::new(1, Generator::Flat);
        server
            .load_map(1, &saved_record(1, 1, (0, 0), &[]))
            .unwrap();
        let hash = server.state_hash();
        assert!(server.load_map(2, &[1]).is_err());
        assert_eq!(server.state_hash(), hash);
        assert!(server.take_dirty_maps().is_empty());
        assert_eq!(server.maps.number_for((1, 0)), Some(3));

        let hash = server.state_hash();
        assert!(server
            .load_map(4, &saved_record(1, 9, (2, 0), &[]))
            .is_err());
        assert_eq!(server.state_hash(), hash);
        assert_eq!(server.maps.number_for((2, 0)), Some(5));
    }

    #[test]
    fn map_numbers_survive_inventory_chest_and_item_saves() {
        let mut inventory = Inventory::default();
        let first = stack(FILLED_MAP, 1, u16::MAX);
        let second = stack(FILLED_MAP, 1, 1);
        assert_eq!(inventory.add_stack(first), 0);
        assert_eq!(inventory.add_stack(second), 0);
        assert_eq!(inventory.add_stack(first), 0);
        assert_eq!(
            &inventory.slots()[..2],
            &[Some(stack(FILLED_MAP, 2, u16::MAX)), Some(second)]
        );
        assert_eq!(inventory.wear_selected(), None);
        inventory.crafting[0] = Some(second);
        inventory.cursor = Some(first);
        let bytes = inventory.to_bytes(PlayerVitals::default(), None);
        assert_eq!(bytes[0], 9);
        assert_eq!(Inventory::from_bytes(&bytes).unwrap().0, inventory);

        let mut server = Server::new(1, Generator::Flat);
        let mut chunk = Chunk::empty(0, 0);
        chunk.set(0, -60, 0, blocks::CHEST);
        chunk.dirty = true;
        server.world.insert_chunk(chunk);
        let mut chest = ChestSlots::default();
        chest[4] = Some(first);
        server.chests.insert([0, -60, 0], chest);
        server.spawn_item_stack(second, FEET, [0.0; 3], 40);
        let (cx, cz, saved) = server.take_dirty().unwrap();
        let mut restored = Server::new(1, Generator::Flat);
        assert!(restored.load_chunk(cx, cz, &saved));
        assert_eq!(restored.chests[&[0, -60, 0]][4], Some(first));
        assert_eq!(
            restored.entities.values().next().unwrap().damage,
            second.damage
        );
    }

    #[test]
    fn cartographers_sell_three_blank_maps_in_the_second_offer() {
        let offer = &world::trades::CARTOGRAPHER[1];
        let emerald = items::by_name("emerald").unwrap();
        assert_eq!(offer.stage, 1);
        assert_eq!(offer.payment, [Some((emerald, 1)), None]);
        assert_eq!(offer.result, (EMPTY_MAP, 3));
        assert_eq!(offer.max_uses, 8);
    }

    #[test]
    fn blank_maps_craft_in_a_two_by_two_grid() {
        let wheat = items::by_name("wheat").unwrap();
        let coal = items::by_name("coal").unwrap();
        let mut inventory = Inventory::default();
        for coal_slot in 0..4 {
            inventory.crafting = std::array::from_fn(|i| {
                Some(stack(if i == coal_slot { coal } else { wheat }, 1, 0))
            });
            assert_eq!(inventory.result(), Some(stack(EMPTY_MAP, 1, 0)));
        }
    }
}
