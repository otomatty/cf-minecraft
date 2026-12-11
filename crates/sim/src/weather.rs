use protocol::S2C;
use world::biomes::{Precipitation, BIOMES};
use world::{blocks, World, HEIGHT, MIN_Y};
use worldgen::TerrainGenerator;

use crate::{mob::sample, Server, TICKS_PER_SECOND};

const WEATHER_SALT: u64 = 0x0057_4541_5448_4552;
const MIN_TICKS: i64 = 12_000;
const MAX_CLEAR_TICKS: i64 = 180_000;
const MAX_RAIN_TICKS: i64 = 24_000;
const MAX_SECONDS: i64 = 1_000_000;
const MAX_SAVED_TICKS: i64 = MAX_SECONDS * TICKS_PER_SECOND as i64;
const USAGE: &str = "使い方: /weather <clear|rain> [秒数 1〜1000000]";

pub(super) struct Weather {
    pub(super) raining: bool,
    pub(super) ticks: i64,
}

impl Weather {
    pub(super) fn new(seed: i64, game_time: i64, raining: bool) -> Self {
        let max = if raining {
            MAX_RAIN_TICKS
        } else {
            MAX_CLEAR_TICKS
        };
        let width = (max - MIN_TICKS + 1) as u64;
        let limit = u64::MAX - u64::MAX % width;
        // Discard the incomplete bucket so each possible duration has equal weight.
        let roll = (0..=u32::MAX)
            .map(|draw| sample(seed, draw, game_time, WEATHER_SALT))
            .find(|&roll| roll < limit)
            .expect("weather draw must leave the rejection range");
        Self {
            raining,
            ticks: MIN_TICKS + (roll % width) as i64,
        }
    }

    pub(super) fn packet(&self) -> S2C {
        S2C::Weather {
            raining: self.raining,
        }
    }

    pub(super) fn rain_reaches(
        &self,
        world: &World,
        terrain: Option<&TerrainGenerator>,
        x: i32,
        y: i32,
        z: i32,
    ) -> bool {
        if !self.raining {
            return false;
        }
        let Some(chunk) = world.chunks.get(&(x >> 4, z >> 4)) else {
            return false;
        };
        (y.saturating_add(1).max(MIN_Y)..MIN_Y + HEIGHT).all(|by| {
            let state = chunk.get((x & 15) as usize, by, (z & 15) as usize);
            !blocks::is_solid(state) && !blocks::contains_fluid(state)
        }) && terrain.is_none_or(|terrain| {
            BIOMES[terrain.biome_at(x, z) as usize].precipitation == Precipitation::Rain
        })
    }
}

impl Server {
    pub fn raining(&self) -> bool {
        self.weather.raining
    }

    pub fn weather_data(&self) -> i64 {
        self.weather.ticks * 2 + i64::from(self.weather.raining)
    }

    pub fn set_weather_data(&mut self, data: i64) -> bool {
        let ticks = data >> 1;
        if !(1..=MAX_SAVED_TICKS).contains(&ticks) {
            return false;
        }
        self.weather = Weather {
            raining: data & 1 != 0,
            ticks,
        };
        self.broadcast_weather();
        true
    }

    pub fn rain_reaches(&self, x: i32, y: i32, z: i32) -> bool {
        self.weather
            .rain_reaches(&self.world, self.terrain.as_ref(), x, y, z)
    }

    fn broadcast_weather(&mut self) {
        let bytes = self.weather.packet().encode();
        for (&id, client) in &self.clients {
            if client.joined {
                self.outbox.push((id, bytes.clone()));
            }
        }
    }

    pub(super) fn tick_weather(&mut self) {
        self.weather.ticks -= 1;
        if self.weather.ticks == 0 {
            self.weather = Weather::new(self.seed, self.game_time, !self.raining());
            self.broadcast_weather();
        }
    }

    pub(super) fn clear_weather_after_sleep(&mut self) {
        if self.raining() {
            self.weather = Weather::new(self.seed, self.game_time, false);
            self.broadcast_weather();
        }
    }

    pub(super) fn command_weather(&mut self, id: u32, args: &str) {
        let mut args = args.split_whitespace();
        let mode = args.next().unwrap_or_default();
        let raining = if mode.eq_ignore_ascii_case("rain") {
            true
        } else if mode.eq_ignore_ascii_case("clear") {
            false
        } else {
            self.reply(id, USAGE);
            return;
        };
        let ticks = if let Some(seconds) = args.next() {
            let Ok(seconds) = seconds.parse::<i64>() else {
                self.reply(id, USAGE);
                return;
            };
            if !(1..=MAX_SECONDS).contains(&seconds) || args.next().is_some() {
                self.reply(id, USAGE);
                return;
            }
            seconds * i64::from(TICKS_PER_SECOND)
        } else {
            Weather::new(self.seed, self.game_time, raining).ticks
        };
        let changed = self.raining() != raining;
        self.weather = Weather { raining, ticks };
        if changed {
            self.broadcast_weather();
        }
        self.reply(
            id,
            if raining {
                "天候を雨にしました"
            } else {
                "天候を晴れにしました"
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{ChatKind, C2S, PROTOCOL_VERSION};
    use world::Chunk;
    use worldgen::Generator;

    fn join(server: &mut Server, id: u32) {
        server.connect(id);
        send(
            server,
            id,
            C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            },
        );
    }

    fn send(server: &mut Server, id: u32, packet: C2S) {
        server.handle_packet(id, &packet.encode());
    }

    fn packets(server: &mut Server) -> Vec<(u32, S2C)> {
        server
            .take_outbox()
            .into_iter()
            .map(|(id, bytes)| (id, S2C::decode(&bytes).unwrap()))
            .collect()
    }

    fn weather_packets(packets: &[(u32, S2C)]) -> Vec<(u32, bool)> {
        packets
            .iter()
            .filter_map(|(id, packet)| match packet {
                S2C::Weather { raining } => Some((*id, *raining)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn weather_changes_on_expiry_and_repeats_for_the_same_seed() {
        let run = || {
            let mut server = Server::new(1, Generator::Flat);
            server.set_external_generation(1);
            join(&mut server, 1);
            join(&mut server, 2);
            server.connect(3);
            assert!(!server.raining());
            let mut durations = Vec::new();
            for raining in [true, false] {
                let ticks = server.weather_data() >> 1;
                let max = if raining {
                    MAX_CLEAR_TICKS
                } else {
                    MAX_RAIN_TICKS
                };
                assert!((MIN_TICKS..=max).contains(&ticks));
                durations.push(ticks);
                for _ in 0..ticks - 1 {
                    server.tick();
                }
                assert_eq!(server.weather_data(), 2 + i64::from(!raining));
                let before = weather_packets(&packets(&mut server));
                if raining {
                    assert_eq!(before, [(1, false), (2, false)]);
                } else {
                    assert!(before.is_empty());
                }
                server.tick();
                assert_eq!(server.raining(), raining);
                assert_eq!(
                    weather_packets(&packets(&mut server)),
                    [(1, raining), (2, raining)]
                );
            }
            let ticks = server.weather_data() >> 1;
            assert!((MIN_TICKS..=MAX_CLEAR_TICKS).contains(&ticks));
            durations.push(ticks);
            durations
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn hello_sends_current_weather_after_welcome_and_inventory_without_time_update() {
        let mut server = Server::new(1, Generator::Flat);
        server.set_external_generation(1);
        server.set_time(100, 7400);
        assert!(server.set_weather_data(201));
        join(&mut server, 1);
        server.tick();
        let packets = packets(&mut server);
        assert!(matches!(
            &packets[..3],
            [
                (1, S2C::Welcome { game_time: 100, .. }),
                (1, S2C::Inventory { .. }),
                (1, S2C::Weather { raining: true }),
            ]
        ));
        assert_eq!(weather_packets(&packets), [(1, true)]);
        assert!(packets
            .iter()
            .all(|(_, packet)| !matches!(packet, S2C::TimeUpdate { .. })));
    }

    #[test]
    fn persisted_weather_validates_before_changing_state_and_notifies_joined_clients() {
        let mut server = Server::new(1, Generator::Flat);
        server.set_external_generation(1);
        join(&mut server, 1);
        server.connect(2);
        server.tick();
        server.take_outbox();
        for ticks in [1, 25_000, MAX_SAVED_TICKS] {
            for raining in [false, true] {
                let data = ticks * 2 + i64::from(raining);
                assert!(server.set_weather_data(data));
                assert_eq!(server.weather_data(), data);
                assert_eq!(server.raining(), raining);
                assert_eq!(weather_packets(&packets(&mut server)), [(1, raining)]);
            }
        }
        let before = server.weather_data();
        for data in [i64::MIN, -3, -1, 0, 1, 2 * (MAX_SAVED_TICKS + 1), i64::MAX] {
            assert!(!server.set_weather_data(data));
            assert_eq!(server.weather_data(), before);
            assert!(packets(&mut server).is_empty());
        }
    }

    #[test]
    fn both_weather_fields_affect_the_state_hash() {
        let mut server = Server::new(1, Generator::Flat);
        assert!(server.set_weather_data(10));
        let clear = server.state_hash();
        assert!(server.set_weather_data(11));
        assert_ne!(clear, server.state_hash());
        assert!(server.set_weather_data(12));
        assert_ne!(clear, server.state_hash());
        assert!(server.set_weather_data(10));
        assert_eq!(clear, server.state_hash());
    }

    fn system_lines(packets: &[(u32, S2C)]) -> Vec<&str> {
        packets
            .iter()
            .filter_map(|(id, packet)| match packet {
                S2C::Chat {
                    kind: ChatKind::System,
                    sender,
                    text,
                } => {
                    assert_eq!(*id, 1);
                    assert!(sender.is_empty());
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn weather_command_requires_operator_and_valid_arguments() {
        let mut server = Server::new(1, Generator::Flat);
        server.set_external_generation(1);
        join(&mut server, 1);
        join(&mut server, 2);
        server.tick();
        server.take_outbox();
        let command = |server: &mut Server, text: &str| {
            // Refill independently of command processing so every case reaches the parser.
            server.clients.get_mut(&1).unwrap().chat_tokens = crate::CHAT_CAPACITY;
            send(
                server,
                1,
                C2S::Chat {
                    text: text.to_owned(),
                },
            );
            server.tick();
            packets(server)
        };

        let before = server.weather_data();
        let denied = command(&mut server, "/weather rain");
        assert_eq!(
            system_lines(&denied),
            ["このコマンドを使う権限がありません"]
        );
        assert!(weather_packets(&denied).is_empty());
        assert_eq!(server.weather_data(), before - 2);
        assert!(system_lines(&command(&mut server, "/help"))
            .iter()
            .all(|line| !line.starts_with("/weather")));

        server.set_operator(1, true);
        let help = command(&mut server, "/help");
        assert!(system_lines(&help).windows(3).any(|lines| {
            lines[0].starts_with("/time add")
                && lines[1] == "/weather <clear|rain> [秒数]: 天候を変えます"
                && lines[2].starts_with("/seed")
        }));

        let rain = command(&mut server, "/WeAtHeR RaIn 1");
        assert_eq!(system_lines(&rain), ["天候を雨にしました"]);
        assert_eq!(weather_packets(&rain), [(1, true), (2, true)]);
        assert_eq!(server.weather_data(), 39); // The command tick has already elapsed.

        let extend = command(&mut server, "/weather rain 1000000");
        assert_eq!(system_lines(&extend), ["天候を雨にしました"]);
        assert!(weather_packets(&extend).is_empty());
        assert_eq!(server.weather_data(), 2 * (MAX_SAVED_TICKS - 1) + 1);

        for args in [
            "",
            "snow",
            "clear 0",
            "clear -1",
            "clear 1000001",
            "clear forever",
            "rain 1.5",
            "rain 1 more",
        ] {
            let before = server.weather_data();
            let result = command(&mut server, &format!("/weather {args}"));
            assert_eq!(system_lines(&result), [USAGE], "{args}");
            assert!(weather_packets(&result).is_empty(), "{args}");
            assert_eq!(server.weather_data(), before - 2, "{args}");
        }

        let clear = command(&mut server, "/weather CLEAR");
        assert_eq!(system_lines(&clear), ["天候を晴れにしました"]);
        assert_eq!(weather_packets(&clear), [(1, false), (2, false)]);
        assert_eq!(
            server.weather.ticks,
            Weather::new(server.seed, server.game_time - 1, false).ticks - 1
        );
    }

    #[test]
    fn rain_reaches_only_loaded_columns_without_blockers_above_the_target() {
        for generator in [Generator::Flat, Generator::DebugHills] {
            let mut server = Server::new(1, generator);
            server.world.insert_chunk(Chunk::empty(-1, 0));
            assert!(!server.rain_reaches(-1, 64, 0));
            assert!(server.set_weather_data(101));
            assert!(server.rain_reaches(-1, 64, 0));
            assert!(!server.rain_reaches(0, 64, 0));
            for blocker in [
                blocks::GLASS,
                blocks::OAK_SLAB,
                blocks::WATER,
                blocks::FALLING_WATER,
                blocks::FLOWING_LAVA,
                blocks::FALLING_LAVA,
            ] {
                server.world.set_block(-1, 65, 0, blocker).unwrap();
                assert!(!server.rain_reaches(-1, 64, 0), "{blocker}");
                assert!(server.rain_reaches(-1, 65, 0), "{blocker}");
            }
            server
                .world
                .set_block(-1, 65, 0, blocks::SHORT_GRASS)
                .unwrap();
            assert!(server.rain_reaches(-1, 64, 0));
        }
    }

    #[test]
    fn terrain_uses_column_biomes_to_allow_only_rain() {
        for generator in [
            Generator::Terrain,
            Generator::Terrain2,
            Generator::Terrain2Villages,
            Generator::Terrain2VillagesV2,
            Generator::Terrain2Wild,
            Generator::Terrain2Flora,
        ] {
            let mut server = Server::new(2026, generator);
            assert!(server.set_weather_data(101));
            let mut seen = [false; 3];
            for (x, z) in (-32..=32).flat_map(|z| (-32..=32).map(move |x| (x * 256, z * 256))) {
                let id = server.terrain.as_ref().unwrap().biome_at(x, z);
                let biome = &BIOMES[id as usize];
                let index = match biome.precipitation {
                    Precipitation::None => 0,
                    Precipitation::Rain => 1,
                    Precipitation::Snow => 2,
                };
                if !seen[index] {
                    seen[index] = true;
                    server.world.insert_chunk(Chunk::empty(x >> 4, z >> 4));
                    assert_eq!(server.rain_reaches(x, 70, z), index == 1, "{}", biome.name);
                }
                if seen == [true; 3] {
                    break;
                }
            }
            assert_eq!(seen, [true; 3]);
        }
    }
}
