use super::*;
use buildings::Kind;
use std::collections::{BTreeMap, BTreeSet};
use world::{blocks, HEIGHT, MIN_Y};

fn village_terrain(seed: i64) -> TerrainGenerator {
    TerrainGenerator::for_generator(Generator::Terrain2VillagesV2, seed).unwrap()
}

#[test]
fn village_search_reserves_space_at_coordinate_limits() {
    for (min, max) in [
        (i32::MIN, i32::MIN + CENTER_MARGIN - 1),
        (i32::MAX - CENTER_MARGIN + 1, i32::MAX),
    ] {
        for [x0, z0, x1, z1] in [[min, -384, max, 384], [-384, min, 384, max]] {
            assert!(village_centers(2026, x0, z0, x1, z1).is_empty());
        }
    }
    for [min, max] in [[i32::MIN, i32::MIN + 384], [i32::MAX - 384, i32::MAX]] {
        let clipped_min = min.max(i32::MIN + CENTER_MARGIN);
        let clipped_max = max.min(i32::MAX - CENTER_MARGIN);
        assert_eq!(
            village_centers(2026, min, min, max, max),
            village_centers(2026, clipped_min, clipped_min, clipped_max, clipped_max),
        );
    }
}

fn nearest_first(terrain: &TerrainGenerator) -> impl Iterator<Item = Village> + '_ {
    let bounds = Bounds::square([0, 0], CENTER_SEARCH);
    let mut surface = terrain.surface_sampler();
    let mut villages = find_villages(terrain, bounds, None, &mut surface);
    villages.sort_unstable_by_key(|v| {
        let [x, _, z] = v.center;
        (x * x + z * z, z, x)
    });
    villages
        .into_iter()
        .filter(move |v| v.layout(terrain, &mut surface).viable)
}

fn assert_geometry(village: &Village, layout: &Layout) {
    assert!((2 + village.size..=3 + village.size).contains(&layout.trunks));
    assert!((6..=10).contains(&layout.plaza.max[0].abs_diff(layout.plaza.min[0])));
    let range = Bounds::square([0, 0], village.extent());
    assert!(layout.viable);
    let mut used: BTreeSet<_> = layout.plaza.columns().collect();
    for &p in &layout.roads {
        assert!(range.contains(p) && used.insert(p));
    }
    assert!(!layout.roads.is_empty());
    let mut counts = [0; Kind::ALL.len()];
    for lot in &layout.lots {
        counts[lot.kind as usize] += 1;
        let padded = lot.footprint().expanded(1);
        for p in padded.columns() {
            assert!(
                range.contains(p)
                    && (!used.contains(&p)
                        || (lot.kind == Kind::Hall
                            && layout.plaza.contains(p)
                            && !lot.footprint().contains(p))),
                "{:?} overlaps at {p:?}",
                lot.kind
            );
        }
        used.extend(lot.footprint().columns());
        used.extend(lot.steps());
    }
    for kind in Kind::ALL {
        assert!(counts[kind as usize] <= kind.cap());
    }
    let (min, max) = Layout::workplace_range(village.size);
    let workplaces: usize = Kind::WORKPLACES
        .iter()
        .map(|&kind| counts[kind as usize])
        .sum();
    assert!(
        (min..=max).contains(&workplaces),
        "{:?}: {workplaces} shops",
        village.center
    );
    assert_eq!(counts[Kind::Hall as usize], 1, "{:?}", village.center);
    assert_eq!(counts[Kind::Farmhouse as usize], 1, "{:?}", village.center);
    let hall = layout
        .lots
        .iter()
        .find(|lot| lot.kind == Kind::Hall)
        .unwrap();
    let step = hall.steps().next().unwrap();
    assert!(Direction::ALL
        .into_iter()
        .any(|d| layout.plaza.contains(d.offset(step, 1))));
    for &p in &layout.lamps {
        assert!(range.contains(p));
        assert!(layout.plaza.contains(p) || used.insert(p));
    }
}

fn assert_foundation_terrain(terrain: &TerrainGenerator, village: &Village, layout: &Layout) {
    let [x, h0, z] = village.center;
    let info = terrain.column_info(x, z);
    assert!(CENTER_HEIGHT.contains(&h0));
    assert_eq!(h0, info.surface_y);
    assert!(!info.underwater && matches!(info.kind, TerrainKind::Land | TerrainKind::Highland));
    let bounds = Bounds::square([x, z], village.extent());
    assert!(!terrain.entrance_overlaps(bounds.entrance_query(), &mut terrain.surface_sampler()));
    let mut heights = vec![h0];
    for [dx, dz] in survey_points(village.extent()) {
        let info = terrain.column_info(x + dx, z + dz);
        assert!(!info.underwater && matches!(info.kind, TerrainKind::Land | TerrainKind::Highland));
        heights.push(info.surface_y);
    }
    assert!(heights.iter().max().unwrap() - heights.iter().min().unwrap() <= SURVEY_MAX_RELIEF);
    let mut surface = terrain.surface_sampler();
    let mut surface = |[dx, dz]: [i32; 2]| surface(x + dx, z + dz);
    for lot in &layout.lots {
        let Some(floor) = lot.floor(h0, &mut surface) else {
            continue;
        };
        let mut tops: Vec<_> = lot.footprint().columns().map(&mut surface).collect();
        tops.sort_unstable();
        let median = (tops[(tops.len() - 1) / 2] + tops[tops.len() / 2]) / 2;
        let expected = if lot.kind == Kind::Hall {
            median.clamp(h0 - 1, h0 + 1)
        } else {
            median
        };
        assert_eq!(floor, expected);
        assert!((median - h0).abs() <= 12);
        for (i, [dx, dz]) in lot.footprint().survey().into_iter().enumerate() {
            let info = terrain.column_info(x + dx, z + dz);
            assert!(
                !info.underwater && matches!(info.kind, TerrainKind::Land | TerrainKind::Highland)
            );
            assert!(i == 0 || (info.surface_y - median).abs() <= 4);
        }
    }
}

fn around_chunks(bounds: Bounds) -> impl DoubleEndedIterator<Item = [i32; 2]> {
    let chunks = Bounds {
        min: bounds.min.map(|n| n.div_euclid(16)),
        max: bounds.max.map(|n| n.div_euclid(16)),
    };
    (chunks.min[1]..=chunks.max[1])
        .flat_map(move |z| (chunks.min[0]..=chunks.max[0]).map(move |x| [x, z]))
}

#[test]
fn blocks_match_across_chunk_borders_and_keep_their_bounds() {
    let mut sizes = BTreeSet::new();
    let mut tree_removed = false;
    for seed in [2026, 0, -71] {
        let terrain = village_terrain(seed);
        let reverse = village_terrain(seed);
        let terrain2 = TerrainGenerator::for_generator(Generator::Terrain2, seed).unwrap();
        let mut found = BTreeSet::new();
        let villages: Vec<_> = nearest_first(&terrain)
            .filter(|village| found.insert(village.size))
            .take(3)
            .collect();
        assert_eq!(villages.len(), 3, "seed {seed}");
        for size in 0..3 {
            let village = villages
                .iter()
                .find(|v| v.size == size)
                .expect("each seed has every size");
            sizes.insert(village.size);
            let [x, _, z] = village.center;
            let layout = village.layout(&terrain, &mut terrain.surface_sampler());
            assert_geometry(village, &layout);
            assert_foundation_terrain(&terrain, village, &layout);
            let range = Bounds::square([x, z], village.extent());
            let mut reference = BTreeMap::new();
            village.blocks(
                &terrain,
                range,
                &mut |x, z| terrain.surface_y(x, z),
                |bx, y, bz, state| {
                    assert!(range.contains([bx, bz]));
                    assert!((MIN_Y..MIN_Y + HEIGHT).contains(&y));
                    reference.insert((bz.div_euclid(16), bx.div_euclid(16), bx, y, bz), state);
                },
            );
            assert!(!reference.is_empty());
            for (&(_, _, bx, y, bz), &state) in &reference {
                if let Some(([px, py, pz], partner)) = door_partner([bx, y, bz], state) {
                    assert!(!door_facing_half_open(state).unwrap().2);
                    assert_eq!(
                        reference.get(&(pz.div_euclid(16), px.div_euclid(16), px, py, pz)),
                        Some(&partner)
                    );
                }
            }

            let root_limit = village.extent() + MAX_CROWN_RADIUS;
            assert!(village.clears_tree_root(x + root_limit, z - root_limit));
            assert!(!village.clears_tree_root(x + root_limit + 1, z));
            let forward: Vec<_> = around_chunks(range)
                .map(|[cx, cz]| terrain.generate(cx, cz))
                .collect();
            for expected in forward.into_iter().rev() {
                let (cx, cz) = (expected.cx, expected.cz);
                let chunk = reverse.generate(cx, cz);
                let baseline = terrain2.generate(cx, cz);
                assert_eq!(expected, chunk, "seed {seed}, chunk {cx} {cz}");
                let at = |n: i32| n.rem_euclid(16) as usize;
                for (&(_, _, bx, y, bz), &state) in reference.range(
                    (cz, cx, i32::MIN, i32::MIN, i32::MIN)..=(cz, cx, i32::MAX, i32::MAX, i32::MAX),
                ) {
                    assert_eq!(
                        chunk.get(at(bx), y, at(bz)),
                        state,
                        "seed {seed}, block {bx} {y} {bz}"
                    );
                }
                for [bx, bz] in Bounds::chunk(cx, cz)
                    .columns()
                    .filter(|&p| range.contains(p))
                {
                    for y in MIN_Y..MIN_Y + HEIGHT {
                        let state = chunk.get(at(bx), y, at(bz));
                        if blocks::info(state).name.ends_with("_log") {
                            assert_eq!(reference.get(&(cz, cx, bx, y, bz)), Some(&state));
                        } else if !tree_removed {
                            tree_removed = blocks::info(baseline.get(at(bx), y, at(bz)))
                                .name
                                .ends_with("_log");
                        }
                    }
                }
            }
        }
    }
    assert_eq!(sizes.len(), 3);
    assert!(tree_removed);
}

#[test]
fn village_surface_sampler_matches_geological_height() {
    for seed in [2026, 0, -71] {
        let terrain = village_terrain(seed);
        let mut sample = terrain.surface_sampler();
        for z in (-1536..=1536).step_by(127) {
            for x in (-1536..=1536).step_by(97) {
                assert_eq!(
                    sample(x, z),
                    terrain.surface_y(x, z),
                    "seed {seed}, ({x}, {z})"
                );
            }
        }
    }
}

#[test]
fn loot_uses_distinct_slots_and_registered_items() {
    for kind in Kind::ALL {
        let table = loot::table(kind);
        let names: BTreeSet<_> = table.iter().map(|row| row.0).collect();
        assert_eq!(names.len(), table.len());
        assert!(names
            .iter()
            .all(|name| world::items::by_name(name).is_some()));
        if table.is_empty() {
            assert!(loot::draw(2026, [0, 0, 0], kind).is_empty());
            continue;
        }
        for seed in [2026, 0, -71] {
            for x in -16..16 {
                let pos = [x, 65, x * 7];
                let drawn = loot::draw(seed, pos, kind);
                assert_eq!(drawn, loot::draw(seed, pos, kind));
                assert!((3..=6).contains(&drawn.len()));
                let mut slots = BTreeSet::new();
                let mut items = BTreeSet::new();
                for (slot, name, count) in drawn {
                    assert!(slot < 27 && slots.insert(slot));
                    assert!(items.insert(name));
                    let &(_, min, max, _) = table.iter().find(|entry| entry.0 == name).unwrap();
                    assert!((min..=max).contains(&count));
                }
            }
        }
    }
}

#[test]
fn workplace_rates_follow_biome_profession_weights() {
    use world::village_professions::{group_name, PROFESSIONS};

    let workplaces = || Kind::WORKPLACES.into_iter().chain([Kind::Church]);
    let mut groups = BTreeMap::<_, (usize, [usize; PROFESSIONS])>::new();
    let mut sample = |seed, bounds| {
        let terrain = village_terrain(seed);
        let mut surface = terrain.surface_sampler();
        // Use the same candidates and viability check as village_centers, retaining
        // the layouts for counting without generating terrain chunks.
        for village in find_villages(&terrain, bounds, None, &mut surface) {
            let [x, y, z] = village.center;
            let name = group_name(terrain.biome_for_height(x, z, y));
            let layout = village.build_layout(&terrain, &mut surface);
            if !layout.viable {
                continue;
            }
            let (villages, counts) = groups.entry(name).or_default();
            *villages += 1;
            for (kind, count) in workplaces().zip(counts) {
                *count += usize::from(layout.lots.iter().any(|lot| lot.kind == kind));
            }
        }
    };
    let base = Bounds {
        min: [-12_288; 2],
        max: [12_287; 2],
    };
    for seed in 0..6 {
        sample(seed, base);
    }
    for (&group, &(villages, counts)) in &groups {
        let rates = counts.map(|count| 100.0 * count as f64 / villages as f64);
        eprintln!("{group} ({villages} villages): {rates:.1?}");
    }
    for group in ["default", "desert", "snow", "mesa"] {
        assert!(
            groups
                .get(group)
                .is_some_and(|&(villages, _)| villages >= 20),
            "{group}"
        );
    }
    let rate = |group: &str, kind: Kind| {
        let (villages, counts) = groups[group];
        let i = workplaces()
            .position(|workplace| workplace == kind)
            .unwrap();
        counts[i] as f64 / villages as f64
    };
    assert!(rate("desert", Kind::Mason) > rate("desert", Kind::FishingHut));
    assert!(rate("desert", Kind::Mason) > rate("default", Kind::Mason));
    assert!(rate("snow", Kind::FishingHut) > rate("default", Kind::FishingHut));
    assert!(rate("mesa", Kind::Armorer) > rate("default", Kind::Armorer));
}

#[test]
fn hall_apron_connects_the_plaza_to_the_door_on_sloping_ground() {
    let hall = Building::new(Kind::Hall, [0, 0], Direction::North, 0);
    let apron = hall.steps().next().unwrap();
    let door = hall.door_column().unwrap();
    let style = Style::for_biome("broadleaf_wood", false);
    for ground in [60, 68] {
        let mut surface = |_| ground;
        let floor = hall.floor(64, &mut surface).unwrap();
        assert_eq!(floor, if ground < 64 { 63 } else { 65 });
        let mut blocks = BTreeMap::new();
        hall.build(
            floor,
            style,
            hall.footprint(),
            &mut surface,
            &mut |p, y, state| {
                blocks.insert((p, y), state);
            },
        );
        assert_eq!(blocks[&(apron, floor)], style.foundation);
        assert_eq!(blocks[&(apron, floor + 1)], AIR);
        assert_eq!(blocks[&(apron, floor + 2)], AIR);
        assert!(blocks::is_door(blocks[&(door, floor + 1)]));
    }
}

#[test]
fn buildings_and_loot_appear_in_generated_villages() {
    let mut counts = [0; Kind::ALL.len()];
    let mut distribution = BTreeMap::new();
    let mut per_seed = Vec::new();
    for seed in [2026, 0, -71] {
        let terrain = village_terrain(seed);
        let mut seed_counts = [0; Kind::ALL.len()];
        let mut decor = [0; 2];
        for village in nearest_first(&terrain).take(6) {
            let mut placed = [0; Kind::ALL.len()];
            let [x, h0, z] = village.center;
            let layout = village.layout(&terrain, &mut terrain.surface_sampler());
            decor[0] += layout.lamps.len();
            decor[1] += 1;
            assert_geometry(&village, &layout);
            let range = Bounds::square([x, z], village.extent());
            let mut surface = terrain.surface_sampler();
            let mut reference = BTreeMap::new();
            village.blocks(&terrain, range, &mut surface, |x, y, z, block| {
                reference.insert([x, y, z], block);
            });
            for lot in &layout.lots {
                let Some(floor) = lot.floor(h0, &mut |[dx, dz]| surface(x + dx, z + dz)) else {
                    continue;
                };
                placed[lot.kind as usize] += 1;
                let states: Vec<_> = reference
                    .iter()
                    .filter(|(&[bx, _, bz], _)| lot.footprint().contains([bx - x, bz - z]))
                    .map(|(_, &state)| state)
                    .collect();
                let names: BTreeSet<_> = states.iter().map(|&state| info(state).name).collect();
                if let Some(job) = lot.kind.job_block() {
                    assert_eq!(
                        states
                            .iter()
                            .filter(|&&state| info(state).name == info(job).name)
                            .count(),
                        1
                    );
                    assert_eq!(
                        states
                            .iter()
                            .filter(|&&state| Kind::WORKPLACES
                                .into_iter()
                                .chain([Kind::Church])
                                .any(
                                    |kind| info(kind.job_block().unwrap()).name == info(state).name
                                ))
                            .count(),
                        1
                    );
                }
                let markers: &[&str] = match lot.kind {
                    Kind::Cottage => &["bed", "chest", "lantern"],
                    Kind::LargeHouse => &["bed", "ladder", "furnace"],
                    Kind::MediumHouse => &["bed", "furnace"],
                    Kind::Church => &["bell", "lantern"],
                    Kind::Weaponsmith => &["anvil", "grindstone", "lantern"],
                    Kind::Library => &["bookshelf", "lectern", "lantern"],
                    Kind::Hall => &["bell", "lantern"],
                    Kind::SmallField | Kind::LargeField | Kind::Farmhouse => &["farmland", "water"],
                    Kind::Pen => &["oak_fence", "grass_block"],
                    Kind::Stable => &["oak_fence", "lantern"],
                    Kind::FlowerBed => &["grass_block"],
                    Kind::Fountain => &["water", "lantern"],
                    Kind::Warehouse => &["chest", "cobblestone_slab"],
                    Kind::Stall => &["oak_fence", "white_wool"],
                    Kind::Watchtower => &["ladder", "lantern"],
                    _ => &["lantern", "chest"],
                };
                for marker in markers {
                    assert!(names.contains(marker), "{:?} missing {marker}", lot.kind);
                }
                if matches!(
                    lot.kind,
                    Kind::Cottage | Kind::LargeHouse | Kind::MediumHouse
                ) {
                    assert!(names.iter().any(|name| name.ends_with("_door")));
                }
                if lot.kind == Kind::Stall {
                    assert!(names
                        .iter()
                        .any(|name| name.ends_with("_wool") && *name != "white_wool"));
                }
                for &local in lot.chests() {
                    let [dx, dz] = lot.column(local);
                    let pos = [x + dx, floor + 1, z + dz];
                    assert_eq!(reference.get(&pos), Some(&CHEST));
                    assert_eq!(terrain.chest_loot(pos), loot::draw(seed, pos, lot.kind));
                    assert!(terrain.chest_loot([pos[0], pos[1] + 1, pos[2]]).is_empty());
                }
            }
            for kind in Kind::ALL {
                assert!(placed[kind as usize] <= kind.cap());
                seed_counts[kind as usize] += placed[kind as usize];
                counts[kind as usize] += placed[kind as usize];
            }
            let fields = placed[Kind::SmallField as usize] + placed[Kind::LargeField as usize];
            assert!((1..=4).contains(&fields));
            let workplaces: usize = Kind::WORKPLACES
                .iter()
                .map(|&kind| placed[kind as usize])
                .sum();
            let (min, max) = Layout::workplace_range(village.size);
            assert!(
                (min..=max).contains(&workplaces),
                "{:?}: {workplaces} shops",
                village.center
            );
            *distribution.entry((village.size, workplaces)).or_insert(0) += 1;
        }
        per_seed.push((seed, seed_counts, decor));
    }
    eprintln!("Per-seed building counts and [lamps, plaza fountains]: {per_seed:?}");
    eprintln!("Workplace distribution: {distribution:?}");
    eprintln!(
        "Placed counts in 18 villages: {:?}",
        Kind::ALL.into_iter().zip(counts).collect::<Vec<_>>()
    );
    for kind in Kind::ALL {
        assert!(counts[kind as usize] > 0, "no {kind:?}");
    }
}

#[test]
fn villager_spawns_match_beds_and_belong_to_the_lower_door_chunk() {
    let terrain = village_terrain(2026);
    let village = &nearest_first(&terrain).next().unwrap();
    let [x, _, z] = village.center;
    let range = Bounds::square([x, z], village.extent());
    let layout = village.layout(&terrain, &mut terrain.surface_sampler());
    let mut blocks = BTreeMap::new();
    village.blocks(
        &terrain,
        range,
        &mut terrain.surface_sampler(),
        |x, y, z, state| {
            blocks.insert([x, y, z], state);
        },
    );
    let mut expected = BTreeMap::<_, BTreeSet<_>>::new();
    let mut all_beds = BTreeSet::new();
    let mut positions = BTreeSet::new();
    for lot in &layout.lots {
        if lot.beds().next().is_none() {
            continue;
        }
        let Some(floor) = village.floor(lot, &mut terrain.surface_sampler()) else {
            continue;
        };
        let [door_x, door_z] = lot.door_column().unwrap();
        let door = blocks[&[x + door_x, floor + 1, z + door_z]];
        assert!(door_facing_half_open(door).is_some_and(|(_, upper, _)| !upper));
        let owner = [(x + door_x) >> 4, (z + door_z) >> 4];
        let count = lot.beds().count();
        let room = lot.footprint();
        assert_eq!(
            blocks
                .iter()
                .filter(|(&[bx, _, bz], &state)| {
                    room.contains([bx - x, bz - z])
                        && bed_facing_part(state).is_some_and(|(_, head)| head)
                })
                .count(),
            count
        );
        for bed in lot.beds() {
            let [u, y, v] = bed.head;
            let [bx, bz] = lot.column([u, v]);
            let pos = [x + bx, floor + y, z + bz];
            assert!(all_beds.insert(pos));
            assert!(expected.entry(owner).or_default().insert(pos));
        }
    }
    assert!(!all_beds.is_empty());
    for [cx, cz] in around_chunks(range) {
        let spawns = terrain.village_villagers(cx, cz);
        assert_eq!(spawns, terrain.village_villagers(cx, cz));
        assert_eq!(
            spawns.len(),
            expected.get(&[cx, cz]).map_or(0, BTreeSet::len)
        );
        for spawn in spawns {
            assert_eq!(spawn.plaza, village.center);
            assert!(all_beds.remove(&spawn.bed));
            assert!(expected[&[cx, cz]].contains(&spawn.bed));
            let [x, y, z] = spawn.position;
            assert_eq!([x >> 4, z >> 4], [cx, cz]);
            assert!(positions.insert(spawn.position));
            assert_eq!(blocks[&spawn.position], AIR);
            assert_eq!(blocks[&[x, y + 1, z]], AIR);
            assert_ne!(blocks[&[x, y - 1, z]], AIR);
        }
    }
    assert!(all_beds.is_empty());
}

#[test]
fn nearest_villages_for_seed_2026() {
    let terrain = village_terrain(2026);
    let villages: Vec<_> = nearest_first(&terrain).take(3).collect();
    let centers: Vec<_> = villages
        .iter()
        .take(3)
        .map(|v| {
            (
                v.center,
                v.extent(),
                BIOMES[terrain.biome_at(v.center[0], v.center[2]) as usize].name,
            )
        })
        .collect();
    assert_eq!(
        centers,
        [
            ([-848, 61, -807], 40, "pale_thicket"),
            ([-1170, 65, 831], 56, "spruce_reach"),
            ([1382, 75, 871], 56, "pale_thicket"),
        ]
    );
    let village = &villages[0];
    assert_eq!(nearest_village(&terrain), Some(village.center));
    let mut names = BTreeSet::new();
    village.blocks(
        &terrain,
        Bounds::square(village.position(), village.extent()),
        &mut terrain.surface_sampler(),
        |_, _, _, state| {
            names.insert(blocks::info(state).name);
        },
    );
    for name in ["chest", "bed", "lantern"] {
        assert!(names.contains(name), "nearest village is missing {name}");
    }
    assert!(names.iter().any(|name| name.ends_with("_door")));
    for generator in [
        Generator::Flat,
        Generator::DebugHills,
        Generator::Terrain,
        Generator::Terrain2,
    ] {
        for [cx, cz] in around_chunks(Bounds::square(village.position(), village.extent())) {
            let chunk = crate::generate(generator, 2026, cx, cz);
            for section in &chunk.sections {
                for state in [CHEST, BED, FARMLAND, LANTERN, LAMP_BLOCK] {
                    assert!(
                        !section.states.may_contain(state),
                        "{generator:?} has a village block"
                    );
                }
            }
        }
    }
}

#[test]
fn village_rejects_passage_with_root_outside_its_bounds() {
    let terrain = village_terrain(2026);
    let [x, y, z] = [629, 65, -658];
    let extent = 56;
    let mut surface = terrain.surface_sampler();
    assert_eq!(surface(x, z), y);
    assert!(CENTER_HEIGHT.contains(&y));
    assert!(suitable_surface(x, y, z, extent, &mut surface));
    assert!(terrain.caves.entrance_value(x, z) <= crate::caves::ENTRANCE_THRESHOLD);

    let bounds = Bounds::square([x, z], extent);
    let passage_crosses_bounds = around_chunks(bounds)
        .flat_map(|[cx, cz]| terrain.entrances_for_chunk(cx, cz, 0))
        .any(|entrance| {
            let [rx, _, rz] = entrance.root;
            !bounds.contains([rx, rz])
                && entrance
                    .block_list()
                    .into_iter()
                    .any(|[bx, _, bz]| bounds.contains([bx, bz]))
        });
    assert!(passage_crosses_bounds);
    assert!(find_villages(&terrain, bounds, None, &mut surface).is_empty());
}
