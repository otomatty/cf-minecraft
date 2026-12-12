//! Mining regression tests, including the exact server tick boundary.
use super::*;
use protocol::PROTOCOL_VERSION;

fn setup() -> (Server, [i32; 3]) {
    let mut s = Server::new(2026, Generator::Flat);
    s.set_game_mode(GameMode::Survival);
    for id in 1..=3 {
        s.connect(id);
        s.handle_packet(
            id,
            &C2S::Hello {
                protocol: PROTOCOL_VERSION,
                view_distance: 2,
            }
            .encode(),
        );
    }
    s.tick();
    let pos = s.spawn().map(|v| v.floor() as i32);
    s.clients.get_mut(&3).unwrap().sent.clear();
    s.clients.get_mut(&3).unwrap().pos[0] += 1000.0;
    s.take_outbox();
    (s, pos)
}
fn start(s: &mut Server, [x, y, z]: [i32; 3]) {
    s.handle_packet(1, &C2S::DigStart { x, y, z }.encode());
}
fn progress(s: &mut Server) -> Vec<(u32, S2C)> {
    s.take_outbox()
        .into_iter()
        .filter_map(|(id, b)| {
            let p = S2C::decode(&b).unwrap();
            matches!(p, S2C::DigProgress { .. }).then_some((id, p))
        })
        .collect()
}

#[test]
fn exact_duration_zero_duration_and_drops_for_every_state() {
    for state in 0..blocks::COUNT {
        let Some((ticks, drops)) = items::mining(state, None) else {
            continue;
        };
        let (mut s, [x, y, z]) = setup();
        if blocks::is_crop(state) {
            s.world.set_block(x, y - 1, z, blocks::FARMLAND);
        }
        let started = s.game_time;
        s.world.set_block(x, y, z, state);
        start(&mut s, [x, y, z]);
        s.tick(); // elapsed=0
        for _ in 0..ticks {
            assert_eq!(s.get_block(x, y, z), Some(state));
            s.tick();
        }
        let remains = if blocks::info(state).waterlogged {
            blocks::WATER
        } else {
            blocks::AIR
        };
        assert_eq!(s.get_block(x, y, z), Some(remains));
        assert!(s.clients[&1].dig.is_none());
        assert_eq!(s.stats.blocks_changed, 1);
        match state {
            state if blocks::has_grass_seed_drops(state) => {
                assert_grass_drop(&s, [x, y, z], started);
            }
            blocks::DEAD_BUSH => {
                let mut same_roll = Server::new(s.seed, Generator::Flat);
                same_roll.game_time = started;
                let count = same_roll.block_drop_random([x, y, z]).next_int_bound(2);
                assert_eq!(s.entities.len(), count as usize);
                if let Some(drop) = s.entities.values().next() {
                    assert_eq!(Some(drop.item), items::by_name("stick"));
                    assert_eq!(drop.count, 1);
                }
            }
            blocks::PODZOL | blocks::MYCELIUM | blocks::DIRT_PATH => {
                assert_eq!(s.entities.len(), 1);
                assert_eq!(
                    Some(s.entities.values().next().unwrap().item),
                    items::by_name("dirt")
                );
            }
            blocks::CLAY => {
                assert_eq!(s.entities.len(), 1);
                let drop = s.entities.values().next().unwrap();
                assert_eq!(Some(drop.item), items::by_name("clay_ball"));
                assert_eq!(drop.count, 4);
            }
            blocks::RED_MUSHROOM_BLOCK | blocks::BROWN_MUSHROOM_BLOCK => {
                let mut same_roll = Server::new(s.seed, Generator::Flat);
                same_roll.game_time = started + i64::from(ticks);
                let count = same_roll.block_drop_random([x, y, z]).next_int_bound(3) as u8;
                assert_eq!(s.entities.len(), usize::from(count != 0));
                if let Some(drop) = s.entities.values().next() {
                    assert_eq!(drop.item, items::block_loot(state)[0].0);
                    assert_eq!(drop.count, count);
                }
            }
            state
                if state == blocks::SEAGRASS
                    || blocks::vine_face(state).is_some()
                    || blocks::is_cave_vine(state)
                    || state == blocks::SCULK =>
            {
                assert!(s.entities.is_empty());
            }
            state if blocks::is_wheat(state) => assert_wheat_drops(&s, state),
            state if blocks::is_crop(state) || matches!(state, blocks::MELON | blocks::PUMPKIN) => {
                assert_produce_drops(&s, state);
            }
            state if blocks::is_sweet_berry_bush(state) => {
                let count = state.saturating_sub(blocks::SWEET_BERRY_BUSH + 1) as u8;
                assert_eq!(s.entities.len(), usize::from(count != 0));
                if let Some(drop) = s.entities.values().next() {
                    assert_eq!(Some(drop.item), items::by_name("sweet_berries"));
                    assert_eq!(drop.count, count);
                }
            }
            blocks::AMETHYST_CLUSTER => {
                assert_eq!(s.entities.len(), 1);
                let drop = s.entities.values().next().unwrap();
                assert_eq!(Some(drop.item), items::by_name("amethyst_shard"));
                assert_eq!(drop.count, 2);
            }
            blocks::BUDDING_AMETHYST | blocks::SMALL_AMETHYST_BUD..=blocks::LARGE_AMETHYST_BUD => {
                assert!(s.entities.is_empty());
            }
            _ => {
                assert_eq!(s.entities.len(), usize::from(drops));
                if drops {
                    assert_eq!(
                        s.entities.values().next().unwrap().item,
                        items::for_block(state).unwrap()
                    );
                }
            }
        }
    }
}

#[test]
fn tall_plant_placement_requires_both_cells_and_consumes_one_item() {
    let (mut s, [x, y, z]) = setup();
    let plant = blocks::SUNFLOWER;
    let stack = Stack {
        item: items::for_block(plant).unwrap(),
        count: 2,
        damage: 0,
    };
    s.clients
        .get_mut(&1)
        .unwrap()
        .inventory
        .set(0, Some(stack))
        .unwrap();
    s.world.set_block(x, y - 1, z, blocks::STONE);
    s.world.set_block(x, y, z, blocks::SHORT_GRASS);
    s.world.set_block(x, y + 1, z, blocks::STONE);
    s.apply(
        1,
        C2S::SetBlock {
            x,
            y,
            z,
            state: plant,
        },
    );
    assert_eq!(s.get_block(x, y, z), Some(blocks::SHORT_GRASS));
    assert_eq!(s.get_block(x, y + 1, z), Some(blocks::STONE));
    assert_eq!(s.clients[&1].inventory.selected_stack(), Some(stack));
    let corrections: Vec<_> = s
        .take_outbox()
        .into_iter()
        .filter_map(|(id, packet)| match S2C::decode(&packet).unwrap() {
            S2C::BlockUpdate { y, state, .. } if id == 1 => Some((y, state)),
            _ => None,
        })
        .collect();
    assert_eq!(
        corrections,
        [(y, blocks::SHORT_GRASS), (y + 1, blocks::STONE)]
    );

    s.world.set_block(x, y + 1, z, blocks::SHORT_GRASS);
    s.apply(
        1,
        C2S::SetBlock {
            x,
            y,
            z,
            state: plant + 1,
        },
    );
    assert_eq!(s.get_block(x, y, z), Some(blocks::SHORT_GRASS));
    s.apply(
        1,
        C2S::SetBlock {
            x,
            y,
            z,
            state: plant,
        },
    );
    assert_eq!(s.get_block(x, y, z), Some(plant));
    assert_eq!(s.get_block(x, y + 1, z), Some(plant + 1));
    assert_eq!(s.clients[&1].inventory.selected_stack().unwrap().count, 1);

    s.change_block_naturally([x, y - 1, z], blocks::AIR);
    assert_eq!(s.get_block(x, y, z), Some(plant));
    assert_eq!(s.get_block(x, y + 1, z), Some(plant + 1));

    let top = MIN_Y + HEIGHT - 1;
    s.clients.get_mut(&1).unwrap().pos = [f64::from(x) + 0.5, f64::from(top), f64::from(z) + 0.5];
    s.world.set_block(x, top - 1, z, blocks::STONE);
    s.apply(
        1,
        C2S::SetBlock {
            x,
            y: top,
            z,
            state: plant,
        },
    );
    assert_eq!(s.get_block(x, top, z), Some(blocks::AIR));
    assert_eq!(s.clients[&1].inventory.selected_stack().unwrap().count, 1);
}

#[test]
fn mining_either_half_removes_both_and_drops_once() {
    for plant in [
        blocks::SUNFLOWER,
        blocks::TALL_GRASS,
        blocks::LARGE_FERN,
        blocks::ROSE_BUSH,
    ] {
        for half in 0..2 {
            let (mut s, [x, y, z]) = setup();
            s.world.set_block(x, y, z, plant);
            s.world.set_block(x, y + 1, z, plant + 1);
            let pos = [x, y + half, z];
            let seed_drops = blocks::has_grass_seed_drops(plant);
            if seed_drops {
                // Both halves would drop a seed if harvested independently.
                while [y, y + 1]
                    .into_iter()
                    .any(|py| grass_seed_drop(s.block_drop_random([x, py, z])).is_none())
                {
                    s.game_time += 1;
                }
            }
            let now = s.game_time;
            start(&mut s, pos);
            s.tick();
            assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
            assert_eq!(s.get_block(x, y + 1, z), Some(blocks::AIR));
            if seed_drops {
                assert_grass_drop(&s, pos, now);
            } else {
                assert_eq!(s.entities.len(), 1);
                let drop = s.entities.values().next().unwrap();
                assert_eq!(Some(drop.item), items::for_block(plant));
                assert_eq!(drop.count, 1);
            }
        }
    }
}

#[test]
fn explosions_and_overwrites_remove_the_other_plant_half() {
    for mode in [GameMode::Survival, GameMode::Creative] {
        let (mut s, [x, y, z]) = setup();
        s.set_game_mode(mode);
        for exploded in [false, true] {
            s.entities.clear();
            s.world.set_block(x, y, z, blocks::ROSE_BUSH);
            s.world.set_block(x, y + 1, z, blocks::ROSE_BUSH + 1);
            if exploded {
                s.break_exploded_block([x, y + 1, z], mode == GameMode::Creative);
                s.break_exploded_block([x, y, z], true);
                assert_eq!(s.get_block(x, y + 1, z), Some(blocks::AIR));
            } else {
                s.change_block_naturally([x, y + 1, z], blocks::STONE);
                assert_eq!(s.get_block(x, y + 1, z), Some(blocks::STONE));
            }
            assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
            assert_eq!(s.entities.len(), usize::from(mode == GameMode::Survival));
        }
    }
}

#[test]
fn white_wool_breaks_by_hand_and_drops_itself() {
    let (mut s, [x, y, z]) = setup();
    let wool = blocks::WHITE_WOOL;
    assert!(blocks::is_full_opaque_cube(wool));
    assert_eq!(blocks::info(wool).dig_ticks, Some(16));
    assert_eq!(blocks::info(wool).tool, None);
    assert_eq!(items::mining(wool, None), Some((16, true)));
    s.world.set_block(x, y, z, wool);
    let ticks = 16;
    start(&mut s, [x, y, z]);
    s.tick();
    for _ in 0..ticks {
        assert_eq!(s.get_block(x, y, z), Some(wool));
        s.tick();
    }
    assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
    assert_eq!(s.entities.len(), 1);
    let drop = s.entities.values().next().unwrap();
    assert_eq!(
        (drop.item, drop.count),
        (items::by_name("white_wool").unwrap(), 1)
    );
}

#[test]
fn obsidian_requires_an_iron_pickaxe_and_drops_itself() {
    let (mut s, pos @ [x, y, z]) = setup();
    s.world.set_block(x, y, z, blocks::OBSIDIAN);
    let rejected = s.stats.packets_rejected;
    for held in [
        None,
        Some("wooden_pickaxe"),
        Some("stone_pickaxe"),
        Some("copper_pickaxe"),
        Some("iron_axe"),
    ] {
        let stack = held.map(|name| Stack {
            item: items::by_name(name).unwrap(),
            count: 1,
            damage: 0,
        });
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, stack)
            .unwrap();
        start(&mut s, pos);
        s.tick();
        assert!(s.clients[&1].dig.is_none(), "{held:?}");
        assert_eq!(s.get_block(x, y, z), Some(blocks::OBSIDIAN));
    }
    assert_eq!(s.stats.packets_rejected, rejected + 5);
    let pickaxe = items::by_name("iron_pickaxe").unwrap();
    s.clients
        .get_mut(&1)
        .unwrap()
        .inventory
        .set(
            0,
            Some(Stack {
                item: pickaxe,
                count: 1,
                damage: 0,
            }),
        )
        .unwrap();
    let ticks = 400u32.div_ceil(items::info(pickaxe).unwrap().tool.unwrap().speed());
    start(&mut s, pos);
    s.tick();
    for _ in 0..ticks {
        assert_eq!(s.get_block(x, y, z), Some(blocks::OBSIDIAN));
        s.tick();
    }
    assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
    assert_eq!(s.entities.len(), 1);
    assert_eq!(
        Some(s.entities.values().next().unwrap().item),
        items::by_name("obsidian")
    );
}

fn assert_grass_drop(s: &Server, pos: [i32; 3], mined_at: i64) {
    let mut same_roll = Server::new(s.seed, Generator::Flat);
    same_roll.game_time = mined_at;
    let roll = same_roll.block_drop_random(pos);
    let hit = roll.clone().next_int_bound(8) == 0;
    assert_eq!(s.entities.len(), usize::from(hit));
    if hit {
        let drop = s.entities.values().next().unwrap();
        assert_eq!(Some(drop.item), grass_seed_drop(roll));
        assert_eq!(drop.count, 1);
    }
}

fn assert_produce_drops(s: &Server, state: u16) {
    let mut drops = s.entities.values();
    if state == RIPE_BEETROOTS {
        let beet = drops.next().unwrap();
        assert_eq!(Some(beet.item), items::by_name("beetroot"));
        assert_eq!(beet.count, 1);
    }
    let drop = drops.next().unwrap();
    let expected = if state == blocks::MELON {
        items::by_name("melon_slice")
    } else {
        items::for_block(state)
    };
    assert_eq!(Some(drop.item), expected);
    let range = match state {
        RIPE_CARROTS | RIPE_POTATOES => 2..=4,
        RIPE_BEETROOTS => 1..=2,
        blocks::MELON => 3..=5,
        _ => 1..=1,
    };
    assert!(range.contains(&drop.count));
    assert!(drops.next().is_none());
}

fn assert_wheat_drops(s: &Server, state: u16) {
    let seeds = items::by_name("wheat_seeds").unwrap();
    let wheat = items::by_name("wheat").unwrap();
    let seed_drop = s.entities.values().find(|e| e.item == seeds).unwrap();
    if state == blocks::RIPE_WHEAT {
        assert!((1..=2).contains(&seed_drop.count));
        assert_eq!(
            s.entities.values().find(|e| e.item == wheat).unwrap().count,
            1
        );
        assert_eq!(s.entities.len(), 2);
    } else {
        assert_eq!(seed_drop.count, 1);
        assert_eq!(s.entities.len(), 1);
    }
}

#[test]
fn direct_break_and_creative_dig_are_rejected() {
    let (mut s, [x, y, z]) = setup();
    s.world.set_block(x, y, z, blocks::DIRT);
    s.handle_packet(
        1,
        &C2S::SetBlock {
            x,
            y,
            z,
            state: blocks::AIR,
        }
        .encode(),
    );
    s.tick();
    assert_eq!(s.stats.packets_rejected, 1);
    assert_eq!(s.stats.edits_corrected, 1);
    assert_eq!(s.get_block(x, y, z), Some(blocks::DIRT));
    s.set_game_mode(GameMode::Creative);
    start(&mut s, [x, y, z]);
    s.handle_packet(1, &C2S::DigAbort.encode());
    s.tick();
    assert_eq!(s.stats.packets_rejected, 3);
    assert!(s.clients[&1].dig.is_none());
    s.handle_packet(
        1,
        &C2S::SetBlock {
            x,
            y,
            z,
            state: blocks::AIR,
        }
        .encode(),
    );
    s.tick();
    assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
    assert!(s.entities.is_empty());
}

#[test]
fn invalid_targets_reject_and_correct_only_available_blocks() {
    for state in [blocks::AIR, blocks::BEDROCK, blocks::WATER] {
        let (mut s, [x, y, z]) = setup();
        s.world.set_block(x, y, z, state);
        start(&mut s, [x, y, z]);
        s.tick();
        assert!(s.clients[&1].dig.is_none());
        assert_eq!(s.stats.packets_rejected, 1);
        assert_eq!(s.stats.edits_corrected, 1);
    }
    for reason in 0..4 {
        let (mut s, mut pos) = setup();
        s.world.set_block(pos[0], pos[1], pos[2], blocks::STONE);
        match reason {
            0 => s.clients.get_mut(&1).unwrap().sent.clear(),
            1 => s.clients.get_mut(&1).unwrap().pos[0] += 100.0,
            2 => pos[1] = MIN_Y - 1,
            _ => s.clients.get_mut(&1).unwrap().joined = false,
        }
        start(&mut s, pos);
        s.tick();
        assert!(s.clients[&1].dig.is_none());
        assert_eq!(s.stats.packets_rejected, 1);
        assert_eq!(s.stats.edits_corrected, u64::from(reason == 1));
    }
}

#[test]
fn changes_distance_abort_and_replacement_cancel_previous_dig() {
    for reason in 0..4 {
        let (mut s, [x, y, z]) = setup();
        s.world.set_block(x, y, z, blocks::STONE);
        start(&mut s, [x, y, z]);
        s.tick();
        match reason {
            0 => {
                s.world.set_block(x, y, z, blocks::DIRT);
            }
            1 => s.clients.get_mut(&1).unwrap().pos[0] += 100.0,
            2 => s.handle_packet(1, &C2S::DigAbort.encode()),
            _ => {
                s.world.set_block(x + 1, y, z, blocks::DIRT);
                start(&mut s, [x + 1, y, z]);
            }
        }
        s.tick();
        let digs = progress(&mut s);
        assert!(digs.contains(&(
            2,
            S2C::DigProgress {
                player: 1,
                x,
                y,
                z,
                stage: 255
            }
        )));
        if reason == 3 {
            assert_eq!(s.clients[&1].dig.unwrap().pos, [x + 1, y, z]);
        } else {
            assert!(s.clients[&1].dig.is_none());
        }
        for _ in 0..100 {
            s.tick();
        }
        assert_ne!(s.get_block(x, y, z), Some(blocks::AIR));
    }
}

#[test]
fn progress_only_changes_once_per_tick_and_filters_observers() {
    let (mut s, [x, y, z]) = setup();
    s.world.set_block(x, y, z, blocks::STONE);
    start(&mut s, [x, y, z]);
    for elapsed in 0..=140 {
        // Observer 3 is joined but streams distant chunks.
        s.tick();
        let packets = progress(&mut s);
        if elapsed % 14 == 0 {
            let stage = if elapsed == 140 {
                255
            } else {
                (elapsed / 14) as u8
            };
            assert_eq!(
                packets,
                vec![(
                    2,
                    S2C::DigProgress {
                        player: 1,
                        x,
                        y,
                        z,
                        stage
                    }
                )]
            );
        } else {
            assert!(packets.is_empty());
        }
    }
    s.tick();
    assert!(progress(&mut s).is_empty());
    s.world.set_block(x, y, z, blocks::DIRT);
    start(&mut s, [x, y, z]);
    s.handle_packet(1, &C2S::DigAbort.encode());
    start(&mut s, [x, y, z]);
    s.tick();
    assert_eq!(
        progress(&mut s),
        vec![(
            2,
            S2C::DigProgress {
                player: 1,
                x,
                y,
                z,
                stage: 0
            }
        )]
    );
    s.disconnect(1);
    s.tick();
    assert_eq!(
        progress(&mut s),
        vec![(
            2,
            S2C::DigProgress {
                player: 1,
                x,
                y,
                z,
                stage: 255
            }
        )]
    );
}

#[test]
fn identical_inputs_hash_identically_and_active_dig_changes_hash() {
    let (mut a, pos) = setup();
    let (mut b, _) = setup();
    for s in [&mut a, &mut b] {
        s.world.set_block(pos[0], pos[1], pos[2], blocks::STONE);
        start(s, pos);
    }
    for _ in 0..80 {
        a.tick();
        b.tick();
        assert_eq!(a.state_hash(), b.state_hash());
    }
    a.world.set_block(pos[0], pos[1], pos[2], blocks::STONE);
    b.world.set_block(pos[0], pos[1], pos[2], blocks::STONE);
    start(&mut a, pos);
    a.tick();
    b.tick();
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn instant_digs_break_and_drop_before_same_tick_abort_or_replacement() {
    for flower in
        (0..blocks::COUNT).filter(|&state| blocks::is_flower(state) || state == blocks::SHORT_GRASS)
    {
        for replace in [false, true] {
            let (mut s, [x, y, z]) = setup();
            s.world.set_block(x, y, z, flower);
            s.world.set_block(x + 1, y, z, blocks::STONE);
            let started = s.game_time;
            start(&mut s, [x, y, z]);
            if replace {
                start(&mut s, [x + 1, y, z]);
            } else {
                s.handle_packet(1, &C2S::DigAbort.encode());
            }
            s.tick();
            assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
            assert_eq!(s.get_block(x + 1, y, z), Some(blocks::STONE));
            assert_eq!(s.stats.blocks_changed, 1);
            assert_eq!(s.stats.packets_rejected, 0);
            if flower == blocks::SHORT_GRASS {
                assert_grass_drop(&s, [x, y, z], started);
            } else {
                assert_eq!(s.entities.len(), 1);
                assert_eq!(
                    s.entities.values().next().unwrap().item,
                    items::for_block(flower).unwrap()
                );
            }
            assert_eq!(
                s.clients[&1].dig.map(|d| d.pos),
                replace.then_some([x + 1, y, z])
            );
        }
    }
}

#[test]
fn short_grass_seed_rolls_change_after_misses_and_repeat_from_the_same_state() {
    let run = || {
        let (mut s, pos @ [x, y, z]) = setup();
        (0..128)
            .map(|_| {
                s.world.set_block(x, y, z, blocks::SHORT_GRASS);
                let mined_at = s.game_time;
                let next_id = s.next_entity_id;
                start(&mut s, pos);
                s.tick();
                assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
                assert_grass_drop(&s, pos, mined_at);
                let hit = !s.entities.is_empty();
                if !hit {
                    assert_eq!(s.next_entity_id, next_id);
                }
                s.entities.clear();
                hit
            })
            .collect::<Vec<_>>()
    };
    let results = run();
    assert_eq!(results, run());
    assert!(results.windows(2).any(|pair| pair == [false, true]));
}

#[test]
fn short_grass_seed_hits_have_the_expected_sixteen_way_distribution() {
    let (mut s, pos) = setup();
    let mut seen = [false; 16];
    let mut counts = BTreeMap::new();
    for tick in 0..4096 {
        s.game_time = tick;
        let roll = s.block_drop_random(pos);
        let mut reference = s.block_drop_random(pos);
        let drop = grass_seed_drop(roll);
        if reference.next_int_bound(8) != 0 {
            assert_eq!(drop, None);
            continue;
        }
        let index = reference.next_int_bound(16) as usize;
        if !seen[index] {
            seen[index] = true;
            *counts
                .entry(items::info(drop.unwrap()).unwrap().name)
                .or_insert(0) += 1;
        }
    }
    assert!(seen.into_iter().all(|seen| seen));
    assert_eq!(
        counts,
        BTreeMap::from([
            ("wheat_seeds", 8),
            ("carrot", 2),
            ("potato", 2),
            ("beetroot_seeds", 2),
            ("melon_seeds", 1),
            ("pumpkin_seeds", 1),
        ])
    );
}

#[test]
fn mature_new_crops_drop_the_harvest_on_support_loss_only_in_survival() {
    for mode in [GameMode::Survival, GameMode::Creative] {
        let (mut s, [x, y, z]) = setup();
        s.set_game_mode(mode);
        for base in (blocks::CARROTS..blocks::MELON).step_by(blocks::CROP_STAGES.into()) {
            let crop = base + 3;
            s.world.set_block(x, y - 1, z, blocks::FARMLAND);
            s.world.set_block(x, y, z, crop);
            s.change_block_naturally([x, y - 1, z], blocks::DIRT);
            assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
            if mode == GameMode::Survival {
                assert_produce_drops(&s, crop);
            } else {
                assert!(s.entities.is_empty());
            }
            s.entities.clear();
        }
    }
}

#[test]
fn digging_farmland_breaks_its_crop_and_drops_dirt_wheat_and_seeds() {
    let (mut s, pos @ [x, y, z]) = setup();
    s.world.set_block(x, y, z, blocks::FARMLAND);
    s.world.set_block(x, y + 1, z, blocks::RIPE_WHEAT);
    start(&mut s, pos);
    for _ in 0..=12 {
        s.tick();
    }
    assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
    assert_eq!(s.get_block(x, y + 1, z), Some(blocks::AIR));
    assert_eq!(s.stats.blocks_changed, 2);
    let dirt = s.entities.remove(&1).unwrap();
    assert_eq!(Some(dirt.item), items::by_name("dirt"));
    assert_eq!(dirt.count, 1);
    assert_wheat_drops(&s, blocks::RIPE_WHEAT);
}

#[test]
fn seeds_place_at_age_zero_only_in_air_above_farmland_in_both_modes() {
    for (crop, item) in [
        (blocks::WHEAT, "wheat_seeds"),
        (blocks::CARROTS, "carrot"),
        (blocks::POTATOES, "potato"),
        (blocks::BEETROOTS, "beetroot_seeds"),
        (blocks::MELON_VINE, "melon_seeds"),
        (blocks::PUMPKIN_VINE, "pumpkin_seeds"),
    ] {
        let mature = if crop == blocks::WHEAT {
            blocks::RIPE_WHEAT
        } else {
            crop + blocks::CROP_STAGES - 1
        };
        for mode in [GameMode::Survival, GameMode::Creative] {
            for (below, old, state, succeeds) in [
                (blocks::FARMLAND, blocks::AIR, crop, true),
                (blocks::MOIST_FARMLAND, blocks::AIR, crop, true),
                (blocks::DIRT, blocks::AIR, crop, false),
                (blocks::FARMLAND, blocks::WATER, crop, false),
                (blocks::FARMLAND, blocks::SHORT_GRASS, crop, false),
                (blocks::FARMLAND, crop + 1, crop, false),
                (blocks::FARMLAND, blocks::AIR, mature, false),
            ] {
                let (mut s, [x, y, z]) = setup();
                s.set_game_mode(mode);
                let seeds = Stack {
                    item: items::by_name(item).unwrap(),
                    count: 2,
                    damage: 0,
                };
                s.clients
                    .get_mut(&1)
                    .unwrap()
                    .inventory
                    .set(0, Some(seeds))
                    .unwrap();
                s.world.set_block(x, y - 1, z, below);
                s.world.set_block(x, y, z, old);
                s.apply(1, C2S::SetBlock { x, y, z, state });
                assert_eq!(s.stats.packets_rejected, u64::from(!succeeds));
                assert_eq!(
                    s.get_block(x, y, z),
                    Some(if succeeds { state } else { old })
                );
                assert_eq!(
                    s.clients[&1].inventory.selected_stack().unwrap().count,
                    if succeeds && mode == GameMode::Survival {
                        1
                    } else {
                        2
                    },
                );
            }
        }
    }
}

#[test]
fn hoe_uses_grass_and_dirt_in_both_modes_and_interrupts_mining() {
    for mode in [GameMode::Survival, GameMode::Creative] {
        for (ground, name) in [blocks::GRASS_BLOCK, blocks::DIRT]
            .into_iter()
            .flat_map(|ground| {
                ["wooden_hoe", "golden_hoe", "diamond_hoe"].map(|name| (ground, name))
            })
        {
            let (mut s, pos @ [x, y, z]) = setup();
            s.set_game_mode(mode);
            s.world.set_block(x, y, z, ground);
            let hoe = Stack {
                item: items::by_name(name).unwrap(),
                count: 1,
                damage: 0,
            };
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .set(0, Some(hoe))
                .unwrap();
            s.clients.get_mut(&2).unwrap().dig = Some(Dig {
                pos,
                state: ground,
                start: s.game_time,
                ticks: 12,
                drops: true,
                stage: None,
            });
            s.apply(1, C2S::UseBlock { x, y, z });
            assert_eq!(s.get_block(x, y, z), Some(blocks::FARMLAND));
            assert_eq!(
                s.clients[&1].inventory.selected_stack(),
                Some(Stack {
                    damage: u16::from(mode == GameMode::Survival),
                    ..hoe
                })
            );
            assert_eq!(s.clients[&1].inventory.screen, inventory::Screen::None);
            assert_eq!(s.stats.packets_rejected, 0);
            assert_eq!(s.stats.blocks_changed, 1);
            assert!(s.clients[&2].dig.is_none());
            assert!(s.take_outbox().contains(&(
                2,
                S2C::BlockUpdate {
                    x,
                    y,
                    z,
                    state: blocks::FARMLAND,
                }
                .encode()
            )));
        }
    }
}

#[test]
fn hoe_use_rejections_resend_inventory_and_workstations_still_open() {
    use inventory::Screen;
    for (ground, above, item, offset, screen) in [
        (blocks::DIRT, blocks::GLASS, "wooden_hoe", 0, Screen::None),
        (blocks::DIRT, blocks::AIR, "iron_shovel", 0, Screen::None),
        (blocks::DIRT, blocks::AIR, "stone_hoe", 10, Screen::None),
        (blocks::STONE, blocks::AIR, "copper_hoe", 0, Screen::None),
        (
            blocks::DIRT,
            blocks::AIR,
            "iron_hoe",
            0,
            Screen::CraftingTable { pos: [0; 3] },
        ),
        (
            blocks::CRAFTING_TABLE,
            blocks::AIR,
            "wooden_hoe",
            0,
            Screen::None,
        ),
        (blocks::FURNACE, blocks::AIR, "wooden_hoe", 0, Screen::None),
    ] {
        let (mut s, [x, y, z]) = setup();
        let x = x + offset;
        let pos = [x, y, z];
        s.world.set_block(x, y, z, ground).unwrap();
        s.world.set_block(x, y + 1, z, above);
        let client = s.clients.get_mut(&1).unwrap();
        let stack = Stack {
            item: items::by_name(item).unwrap(),
            count: 1,
            damage: 0,
        };
        client.inventory.set(0, Some(stack)).unwrap();
        client.inventory.screen = screen;
        client.inventory_dirty = false;
        s.apply(1, C2S::UseBlock { x, y, z });
        let (expected_screen, rejected) = match ground {
            blocks::CRAFTING_TABLE => (Screen::CraftingTable { pos }, 0),
            blocks::FURNACE => (Screen::Furnace { pos }, 0),
            _ => (screen, 1),
        };
        assert_eq!(s.stats.packets_rejected, rejected);
        assert_eq!(s.get_block(x, y, z), Some(ground));
        assert_eq!(s.clients[&1].inventory.selected_stack(), Some(stack));
        assert_eq!(s.clients[&1].inventory.screen, expected_screen);
        assert!(s.clients[&1].inventory_dirty);
    }
}

#[test]
fn axes_strip_each_log_in_both_modes_and_interrupt_mining() {
    let woods = [
        "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "cherry", "mangrove", "pale_oak",
    ];
    for mode in [GameMode::Survival, GameMode::Creative] {
        for name in [
            "wooden_axe",
            "stone_axe",
            "copper_axe",
            "iron_axe",
            "golden_axe",
            "diamond_axe",
        ] {
            let (mut s, pos @ [x, y, z]) = setup();
            s.set_game_mode(mode);
            s.world.set_block(x, y + 1, z, blocks::GLASS).unwrap();
            let axe = Stack {
                item: items::by_name(name).unwrap(),
                count: 1,
                damage: 0,
            };
            for wood in woods {
                let log = blocks::parse_state(&format!("{wood}_log")).unwrap();
                let stripped = blocks::parse_state(&format!("stripped_{wood}_log")).unwrap();
                s.world.set_block(x, y, z, log).unwrap();
                s.clients
                    .get_mut(&1)
                    .unwrap()
                    .inventory
                    .set(0, Some(axe))
                    .unwrap();
                for id in [1, 2] {
                    s.clients.get_mut(&id).unwrap().dig = Some(Dig {
                        pos,
                        state: log,
                        start: s.game_time,
                        ticks: 12,
                        drops: true,
                        stage: None,
                    });
                }
                s.apply(1, C2S::UseBlock { x, y, z });
                assert_eq!(s.get_block(x, y, z), Some(stripped), "{name} on {wood}");
                assert_eq!(s.get_block(x, y + 1, z), Some(blocks::GLASS));
                assert_eq!(
                    s.clients[&1].inventory.selected_stack(),
                    Some(Stack {
                        damage: u16::from(mode == GameMode::Survival),
                        ..axe
                    })
                );
                assert_eq!(s.clients[&1].inventory.screen, inventory::Screen::None);
                assert!(s.clients[&1].dig.is_none() && s.clients[&2].dig.is_none());
                assert!(s.entities.is_empty());
                assert!(s.take_outbox().contains(&(
                    2,
                    S2C::BlockUpdate {
                        x,
                        y,
                        z,
                        state: stripped,
                    }
                    .encode()
                )));
            }
            assert_eq!(s.stats.packets_rejected, 0);
            assert_eq!(s.stats.blocks_changed, woods.len() as u64);
        }
    }
}

#[test]
fn stripping_a_log_keeps_mining_in_progress_at_another_position() {
    let (mut s, pos @ [x, y, z]) = setup();
    s.world.set_block(x, y, z, blocks::STONE).unwrap();
    s.world.set_block(x, y + 1, z, blocks::OAK_LOG).unwrap();
    let axe = Stack {
        item: items::by_name("wooden_axe").unwrap(),
        count: 1,
        damage: 0,
    };
    s.clients
        .get_mut(&1)
        .unwrap()
        .inventory
        .set(0, Some(axe))
        .unwrap();
    start(&mut s, pos);
    s.tick();
    assert_eq!(s.clients[&1].dig.as_ref().map(|dig| dig.pos), Some(pos));

    s.apply(1, C2S::UseBlock { x, y: y + 1, z });
    assert_eq!(s.get_block(x, y + 1, z), Some(blocks::STRIPPED_OAK_LOG));
    assert_eq!(s.clients[&1].dig.as_ref().map(|dig| dig.pos), Some(pos));
}

#[test]
fn axe_use_rejections_resend_inventory_and_workstations_still_open() {
    use inventory::Screen;
    for (state, item, offset, screen) in [
        (blocks::OAK_LOG, None, 0, Screen::None),
        (blocks::OAK_LOG, Some("iron_hoe"), 0, Screen::None),
        (blocks::OAK_LOG, Some("stone_pickaxe"), 0, Screen::None),
        (blocks::OAK_LOG, Some("stone_axe"), 10, Screen::None),
        (
            blocks::OAK_LOG,
            Some("iron_axe"),
            0,
            Screen::CraftingTable { pos: [0; 3] },
        ),
        (
            blocks::STRIPPED_OAK_LOG,
            Some("wooden_axe"),
            0,
            Screen::None,
        ),
        (blocks::STONE, Some("golden_axe"), 0, Screen::None),
        (blocks::CRAFTING_TABLE, Some("wooden_axe"), 0, Screen::None),
        (blocks::FURNACE, Some("wooden_axe"), 0, Screen::None),
    ] {
        let (mut s, [x, y, z]) = setup();
        let x = x + offset;
        let pos = [x, y, z];
        s.world.set_block(x, y, z, state).unwrap();
        let stack = item.map(|name| Stack {
            item: items::by_name(name).unwrap(),
            count: 1,
            damage: 0,
        });
        let client = s.clients.get_mut(&1).unwrap();
        client.inventory.set(0, stack).unwrap();
        client.inventory.screen = screen;
        client.inventory_dirty = false;
        s.apply(1, C2S::UseBlock { x, y, z });
        let (expected_screen, rejected) = match state {
            blocks::CRAFTING_TABLE => (Screen::CraftingTable { pos }, 0),
            blocks::FURNACE => (Screen::Furnace { pos }, 0),
            _ => (screen, 1),
        };
        assert_eq!(s.stats.packets_rejected, rejected);
        assert_eq!(s.get_block(x, y, z), Some(state));
        assert_eq!(s.clients[&1].inventory.selected_stack(), stack);
        assert_eq!(s.clients[&1].inventory.screen, expected_screen);
        assert!(s.clients[&1].inventory_dirty);
        assert!(s.entities.is_empty());
    }
}

#[test]
fn creative_edits_break_unsupported_wheat_and_short_grass_without_drops() {
    let (mut s, [x, y, z]) = setup();
    s.set_game_mode(GameMode::Creative);
    s.world.set_block(x, y, z, blocks::FARMLAND);
    s.world.set_block(x, y + 1, z, blocks::RIPE_WHEAT);
    s.apply(
        1,
        C2S::SetBlock {
            x,
            y,
            z,
            state: blocks::STONE,
        },
    );
    assert_eq!(s.get_block(x, y + 1, z), Some(blocks::AIR));
    s.world.set_block(x, y, z, blocks::SHORT_GRASS);
    s.apply(
        1,
        C2S::SetBlock {
            x,
            y,
            z,
            state: blocks::AIR,
        },
    );
    assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
    assert_eq!(s.stats.packets_rejected, 0);
    assert!(s.entities.is_empty());
}

#[test]
fn slab_changed_and_restored_in_one_tick_cancels_all_miners() {
    let (mut s, [x, y, z]) = setup();
    let pos = s.clients[&1].pos;
    let sent = s.clients[&1].sent.clone();
    s.clients.get_mut(&3).unwrap().pos = pos;
    s.clients.get_mut(&3).unwrap().sent = sent;
    s.world.set_block(x, y, z, blocks::OAK_SLAB);
    start(&mut s, [x, y, z]);
    s.handle_packet(3, &C2S::DigStart { x, y, z }.encode());
    for _ in 0..5 {
        s.tick();
    }
    s.take_outbox();
    s.clients
        .get_mut(&2)
        .unwrap()
        .inventory
        .add(items::for_block(blocks::OAK_SLAB).unwrap(), 2);
    for state in [blocks::OAK_SLAB + 1, blocks::OAK_SLAB] {
        s.handle_packet(2, &C2S::SetBlock { x, y, z, state }.encode());
    }
    s.tick();
    assert_eq!(s.stats.packets_rejected, 0);
    assert_eq!(s.stats.blocks_changed, 2);
    assert_eq!(s.get_block(x, y, z), Some(blocks::OAK_SLAB));
    assert!(s.clients[&1].dig.is_none());
    assert!(s.clients[&3].dig.is_none());
    let packets = progress(&mut s);
    assert_eq!(packets.len(), 4);
    for player in [1, 3] {
        for observer in 1..=3 {
            if observer != player {
                assert!(packets.contains(&(
                    observer,
                    S2C::DigProgress {
                        player,
                        x,
                        y,
                        z,
                        stage: 255
                    }
                )));
            }
        }
    }
    for _ in 0..40 {
        s.tick();
    }
    assert_eq!(s.get_block(x, y, z), Some(blocks::OAK_SLAB));
    assert!(s.entities.is_empty());
}

#[test]
fn survival_tools_use_exact_duration_and_gate_drops() {
    for (block, held, ticks, drop) in [
        (
            blocks::STONE,
            Some("wooden_pickaxe"),
            35,
            Some("cobblestone"),
        ),
        (blocks::STONE, None, 140, None),
        (blocks::STONE, Some("diamond_sword"), 140, None),
        (blocks::GOLD_ORE, Some("stone_pickaxe"), 46, None),
        (
            blocks::GOLD_ORE,
            Some("copper_pickaxe"),
            18,
            Some("raw_gold"),
        ),
        (
            blocks::IRON_ORE,
            Some("golden_pickaxe"),
            10,
            Some("raw_iron"),
        ),
        (blocks::DIAMOND_ORE, Some("stone_pickaxe"), 50, None),
        (blocks::DIAMOND_ORE, Some("copper_pickaxe"), 40, None),
        (blocks::DIAMOND_ORE, Some("golden_pickaxe"), 24, None),
        (
            blocks::DIAMOND_ORE,
            Some("iron_pickaxe"),
            17,
            Some("diamond"),
        ),
        (
            blocks::DIAMOND_ORE,
            Some("diamond_pickaxe"),
            13,
            Some("diamond"),
        ),
        (
            blocks::OBSIDIAN,
            Some("diamond_pickaxe"),
            50,
            Some("obsidian"),
        ),
        (blocks::STONE_BRICKS, None, 140, None),
        (
            blocks::RED_STAINED_GLASS,
            None,
            8,
            Some("red_stained_glass"),
        ),
        (blocks::LIME_WOOL, None, 16, Some("lime_wool")),
        (blocks::TERRACOTTA, None, 120, None),
        (
            blocks::TERRACOTTA,
            Some("wooden_pickaxe"),
            30,
            Some("terracotta"),
        ),
        (
            blocks::BLUE_TERRACOTTA,
            Some("wooden_pickaxe"),
            30,
            Some("blue_terracotta"),
        ),
        (blocks::CYAN_CONCRETE, None, 140, None),
        (
            blocks::CYAN_CONCRETE,
            Some("wooden_pickaxe"),
            35,
            Some("cyan_concrete"),
        ),
        (
            blocks::BLACK_CONCRETE_POWDER,
            Some("wooden_shovel"),
            6,
            Some("black_concrete_powder"),
        ),
        (
            blocks::STONE_BRICKS,
            Some("wooden_pickaxe"),
            35,
            Some("stone_bricks"),
        ),
        (
            blocks::COAL_BLOCK,
            Some("wooden_pickaxe"),
            50,
            Some("coal_block"),
        ),
        (blocks::COPPER_BLOCK, Some("wooden_pickaxe"), 100, None),
        (
            blocks::COPPER_BLOCK,
            Some("stone_pickaxe"),
            25,
            Some("copper_block"),
        ),
        (blocks::IRON_BLOCK, Some("wooden_pickaxe"), 100, None),
        (
            blocks::IRON_BLOCK,
            Some("stone_pickaxe"),
            25,
            Some("iron_block"),
        ),
        (blocks::GOLD_BLOCK, Some("stone_pickaxe"), 50, None),
        (
            blocks::GOLD_BLOCK,
            Some("copper_pickaxe"),
            20,
            Some("gold_block"),
        ),
        (blocks::DIAMOND_BLOCK, Some("copper_pickaxe"), 48, None),
        (
            blocks::DIAMOND_BLOCK,
            Some("iron_pickaxe"),
            20,
            Some("diamond_block"),
        ),
    ] {
        let (mut s, [x, y, z]) = setup();
        if let Some(name) = held {
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .add(items::by_name(name).unwrap(), 1);
        }
        s.world.set_block(x, y, z, block);
        start(&mut s, [x, y, z]);
        s.tick();
        for _ in 0..ticks {
            assert_eq!(s.get_block(x, y, z), Some(block));
            s.tick();
        }
        assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
        assert_eq!(s.entities.len(), usize::from(drop.is_some()));
        assert_eq!(
            s.entities
                .values()
                .next()
                .map(|entity| (entity.item, entity.count)),
            drop.map(|name| (items::by_name(name).unwrap(), 1))
        );
        if let Some(name) = held {
            assert_eq!(
                s.clients[&1].inventory.selected_stack(),
                Some(Stack {
                    item: items::by_name(name).unwrap(),
                    count: 1,
                    damage: 1,
                })
            );
        }
    }
}

#[test]
fn changing_slots_or_held_contents_aborts_even_between_ticks() {
    for reason in 0..4 {
        let (mut s, [x, y, z]) = setup();
        let tool = items::by_name("wooden_pickaxe").unwrap();
        if reason != 3 {
            s.clients.get_mut(&1).unwrap().inventory.add(tool, 1);
        }
        s.world.set_block(x, y, z, blocks::STONE);
        start(&mut s, [x, y, z]);
        s.tick();
        match reason {
            0 | 1 => {
                s.handle_packet(1, &C2S::SelectSlot { slot: 1 }.encode());
                if reason == 1 {
                    s.handle_packet(1, &C2S::SelectSlot { slot: 0 }.encode());
                }
            }
            2 => s.handle_packet(1, &C2S::DropItem { dir: [0.0; 3] }.encode()),
            _ => s.spawn_item(tool, 1, s.clients[&1].pos, [0.0; 3], 0),
        }
        s.tick();
        assert!(s.clients[&1].dig.is_none());
        assert!(progress(&mut s)
            .iter()
            .any(|(_, p)| matches!(p, S2C::DigProgress { stage: 255, .. })));
        for _ in 0..150 {
            s.tick();
        }
        assert_eq!(s.get_block(x, y, z), Some(blocks::STONE));
    }
}

#[test]
fn held_item_count_changes_preserve_the_original_completion_tick() {
    for pickup in [true, false] {
        let (mut s, [x, y, z]) = setup();
        let dirt = items::for_block(blocks::DIRT).unwrap();
        s.clients.get_mut(&1).unwrap().inventory.add(dirt, 2);
        s.world.set_block(x, y, z, blocks::DIRT);
        start(&mut s, [x, y, z]);
        s.tick();
        let dig = s.clients[&1].dig.unwrap();
        assert_eq!(dig.ticks, 12);
        for elapsed in 1..=12 {
            if elapsed == 4 {
                if pickup {
                    s.spawn_item(dirt, 1, s.clients[&1].pos, [0.0; 3], 0);
                } else {
                    s.handle_packet(1, &C2S::DropItem { dir: [0.0; 3] }.encode());
                }
            }
            s.tick();
            if elapsed == 4 {
                assert_eq!(
                    s.clients[&1].inventory.selected_stack(),
                    Some(Stack {
                        item: dirt,
                        count: if pickup { 3 } else { 1 },
                        damage: 0,
                    })
                );
            }
            if elapsed < 12 {
                assert_eq!(s.get_block(x, y, z), Some(blocks::DIRT));
                assert_eq!(s.clients[&1].dig.unwrap().start, dig.start);
                assert!(!progress(&mut s)
                    .iter()
                    .any(|(_, p)| matches!(p, S2C::DigProgress { stage: 255, .. })));
            }
        }
        assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
        assert!(s.clients[&1].dig.is_none());
        assert_eq!(s.stats.blocks_changed, 1);
    }
}

#[test]
fn mining_wears_any_durable_item_except_on_instant_breaks() {
    for mode in [GameMode::Survival, GameMode::Creative] {
        let (mut s, [x, y, z]) = setup();
        s.set_game_mode(mode);
        let bow = Stack {
            item: items::by_name("bow").unwrap(),
            count: 1,
            damage: 0,
        };
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(0, Some(bow))
            .unwrap();

        for (block, nonzero_ticks) in [(blocks::SHORT_GRASS, false), (blocks::WHITE_WOOL, true)] {
            s.world.set_block(x, y, z, block);
            let (ticks, _) = items::mining(block, Some(bow.item)).unwrap();
            assert_eq!(ticks > 0, nonzero_ticks);
            match mode {
                GameMode::Survival => {
                    s.apply(1, C2S::DigStart { x, y, z });
                    s.game_time += i64::from(ticks);
                    s.tick_digs();
                }
                GameMode::Creative => s.apply(
                    1,
                    C2S::SetBlock {
                        x,
                        y,
                        z,
                        state: blocks::AIR,
                    },
                ),
            }
            assert_eq!(s.get_block(x, y, z), Some(blocks::AIR));
            assert_eq!(
                s.clients[&1].inventory.selected_stack(),
                Some(Stack {
                    damage: u16::from(nonzero_ticks && mode == GameMode::Survival),
                    ..bow
                })
            );
        }
    }
}

#[test]
fn last_use_finishes_mining_or_tilling_and_sends_break_and_empty_slot() {
    for (name, block, expected) in [
        ("wooden_pickaxe", blocks::STONE, blocks::AIR),
        ("wooden_hoe", blocks::DIRT, blocks::FARMLAND),
    ] {
        let (mut s, [x, y, z]) = setup();
        let item = items::by_name(name).unwrap();
        let damage = items::info(item).unwrap().durability.unwrap() - 1;
        s.clients
            .get_mut(&1)
            .unwrap()
            .inventory
            .set(
                0,
                Some(Stack {
                    item,
                    count: 1,
                    damage,
                }),
            )
            .unwrap();
        s.world.set_block(x, y, z, block);
        if expected == blocks::AIR {
            s.apply(1, C2S::DigStart { x, y, z });
            s.game_time += i64::from(s.clients[&1].dig.unwrap().ticks);
            s.tick_digs();
            assert_eq!(
                s.entities.values().next().unwrap().item,
                items::by_name("cobblestone").unwrap()
            );
        } else {
            s.apply(1, C2S::UseBlock { x, y, z });
        }
        assert_eq!(s.get_block(x, y, z), Some(expected));
        assert!(s.clients[&1].inventory.selected_stack().is_none());
        assert!(s.clients[&1].inventory_dirty);
        s.send_inventory(1);
        let packets = s.take_outbox();
        assert_eq!(
            packets
                .iter()
                .filter(|(_, p)| S2C::decode(p) == Ok(S2C::ToolBreak))
                .collect::<Vec<_>>(),
            [&(1, S2C::ToolBreak.encode())]
        );
        assert!(packets.iter().any(|(id, p)| {
            *id == 1
                && matches!(S2C::decode(p), Ok(S2C::Inventory { slots, .. }) if slots[0].is_none())
        }));
    }
}

#[test]
fn deepslate_ores_match_stone_ore_tiers_and_drops() {
    for (stone_name, drop) in [
        ("coal_ore", "coal"),
        ("copper_ore", "raw_copper"),
        ("iron_ore", "raw_iron"),
        ("gold_ore", "raw_gold"),
        ("diamond_ore", "diamond"),
        ("emerald_ore", "emerald"),
    ] {
        let stone = blocks::parse_state(stone_name).unwrap();
        let deep = blocks::parse_state(&format!("deepslate_{stone_name}")).unwrap();
        let stone_info = blocks::info(stone);
        let deep_info = blocks::info(deep);
        assert_eq!(stone_info.tool, deep_info.tool);
        assert_eq!(stone_info.min_tier, deep_info.min_tier);
        assert_eq!(
            u32::from(deep_info.dig_ticks.unwrap()) * 2,
            u32::from(stone_info.dig_ticks.unwrap()) * 3
        );
        let drop = items::by_name(drop).unwrap();
        assert_eq!(items::mining_drop(stone), Some(drop));
        assert_eq!(items::mining_drop(deep), Some(drop));
        for tool in [
            None,
            Some("wooden_pickaxe"),
            Some("stone_pickaxe"),
            Some("iron_pickaxe"),
            Some("diamond_pickaxe"),
        ] {
            let held = tool.and_then(items::by_name);
            let (_, stone_ok) = items::mining(stone, held).unwrap();
            let (_, deep_ok) = items::mining(deep, held).unwrap();
            assert_eq!(stone_ok, deep_ok, "{stone_name} {tool:?}");
        }
    }
    let deepslate = blocks::parse_state("deepslate").unwrap();
    assert_eq!(
        u32::from(blocks::info(deepslate).dig_ticks.unwrap()) * 2,
        u32::from(blocks::info(blocks::STONE).dig_ticks.unwrap()) * 3
    );
    assert_eq!(
        blocks::info(deepslate).min_tier,
        blocks::info(blocks::STONE).min_tier
    );
    assert_eq!(
        items::mining_drop(deepslate),
        items::by_name("cobbled_deepslate")
    );

    for (block_name, tool, drop) in [
        (
            "deepslate",
            Some("wooden_pickaxe"),
            Some("cobbled_deepslate"),
        ),
        ("deepslate", None, None),
        ("deepslate_coal_ore", Some("wooden_pickaxe"), Some("coal")),
        ("copper_ore", Some("wooden_pickaxe"), None),
        ("copper_ore", Some("stone_pickaxe"), Some("raw_copper")),
        ("deepslate_copper_ore", Some("wooden_pickaxe"), None),
        (
            "deepslate_copper_ore",
            Some("stone_pickaxe"),
            Some("raw_copper"),
        ),
        ("iron_ore", Some("wooden_pickaxe"), None),
        ("iron_ore", Some("stone_pickaxe"), Some("raw_iron")),
        ("deepslate_iron_ore", Some("wooden_pickaxe"), None),
        (
            "deepslate_iron_ore",
            Some("stone_pickaxe"),
            Some("raw_iron"),
        ),
        (
            "deepslate_diamond_ore",
            Some("iron_pickaxe"),
            Some("diamond"),
        ),
        (
            "deepslate_emerald_ore",
            Some("diamond_pickaxe"),
            Some("emerald"),
        ),
        ("deepslate_gold_ore", Some("stone_pickaxe"), None),
        ("gold_ore", Some("stone_pickaxe"), None),
        ("gold_ore", Some("copper_pickaxe"), Some("raw_gold")),
        (
            "deepslate_gold_ore",
            Some("copper_pickaxe"),
            Some("raw_gold"),
        ),
    ] {
        let block = blocks::parse_state(block_name).unwrap();
        let (mut s, [x, y, z]) = setup();
        if let Some(name) = tool {
            s.clients
                .get_mut(&1)
                .unwrap()
                .inventory
                .add(items::by_name(name).unwrap(), 1);
        }
        let (ticks, _) = items::mining(block, tool.and_then(items::by_name)).unwrap();
        s.world.set_block(x, y, z, block);
        start(&mut s, [x, y, z]);
        s.tick();
        for _ in 0..ticks {
            assert_eq!(s.get_block(x, y, z), Some(block), "{block_name}");
            s.tick();
        }
        assert_eq!(s.get_block(x, y, z), Some(blocks::AIR), "{block_name}");
        assert_eq!(
            s.entities
                .values()
                .map(|entity| (entity.item, entity.count))
                .collect::<Vec<_>>(),
            drop.and_then(items::by_name)
                .map(|item| (item, 1))
                .into_iter()
                .collect::<Vec<_>>(),
            "{block_name} {tool:?}"
        );
    }
}
