use super::*;
use buildings::Kind;
use std::collections::{BTreeMap, BTreeSet};
use world::{blocks, HEIGHT, MIN_Y};

fn terrain2(seed: i64) -> TerrainGenerator {
    TerrainGenerator::for_generator(Generator::Terrain2, seed).unwrap()
}

fn nearest_first(terrain: &TerrainGenerator) -> Vec<Village> {
    let bounds = Bounds::square([0, 0], CENTER_SEARCH);
    let mut villages = find_villages(terrain, bounds, None, &mut terrain.surface_sampler());
    villages.sort_unstable_by_key(|v| {
        let [x, _, z] = v.center;
        (x * x + z * z, z, x)
    });
    villages
}

fn assert_geometry(village: &Village, layout: &Layout) {
    assert!((2 + village.size..=3 + village.size).contains(&layout.trunks));
    assert!((6..=10).contains(&layout.plaza.max[0].abs_diff(layout.plaza.min[0])));
    let range = Bounds::square([0, 0], village.extent());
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
                range.contains(p) && !used.contains(&p),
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
    if village.size > 0 {
        assert_eq!(counts[Kind::Church as usize], 1, "{:?}", village.center);
    }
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
    assert!(!has_entrance(terrain, x, z));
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
        let Some(floor) = lot.floor(h0, &mut surface, |[dx, dz]| {
            has_entrance(terrain, x + dx, z + dz)
        }) else {
            continue;
        };
        let mut tops: Vec<_> = lot.footprint().columns().map(&mut surface).collect();
        tops.sort_unstable();
        assert_eq!(
            floor,
            (tops[(tops.len() - 1) / 2] + tops[tops.len() / 2]) / 2
        );
        assert!((floor - h0).abs() <= 12);
        for (i, [dx, dz]) in lot.footprint().survey().into_iter().enumerate() {
            let info = terrain.column_info(x + dx, z + dz);
            assert!(
                !info.underwater && matches!(info.kind, TerrainKind::Land | TerrainKind::Highland)
            );
            assert!(!has_entrance(terrain, x + dx, z + dz));
            assert!(i == 0 || (info.surface_y - floor).abs() <= 4);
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
        let terrain = terrain2(seed);
        let villages = nearest_first(&terrain);
        assert!(villages.len() >= 3, "seed {seed}");
        for size in 0..3 {
            let village = villages
                .iter()
                .find(|v| v.size == size)
                .expect("each seed has every size");
            sizes.insert(village.size);
            let [x, _, z] = village.center;
            let layout = Layout::new(village.size, village.key);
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
                let chunk = terrain.generate(cx, cz);
                let baseline = terrain.generate_without_structures(cx, cz);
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
        let terrain = terrain2(seed);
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
        if kind == Kind::Watchtower {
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
fn buildings_and_loot_appear_in_generated_villages() {
    let mut counts = [0; Kind::ALL.len()];
    for seed in [2026, 0, -71] {
        let terrain = terrain2(seed);
        for village in nearest_first(&terrain).into_iter().take(6) {
            let [x, h0, z] = village.center;
            let layout = Layout::new(village.size, village.key);
            let range = Bounds::square([x, z], village.extent());
            let mut surface = terrain.surface_sampler();
            let mut reference = BTreeMap::new();
            village.blocks(&terrain, range, &mut surface, |x, y, z, block| {
                reference.insert([x, y, z], block);
            });
            for lot in &layout.lots {
                let Some(floor) =
                    lot.floor(h0, &mut |[dx, dz]| surface(x + dx, z + dz), |[dx, dz]| {
                        has_entrance(&terrain, x + dx, z + dz)
                    })
                else {
                    continue;
                };
                counts[lot.kind as usize] += 1;
                let names: BTreeSet<_> = reference
                    .iter()
                    .filter(|(&[bx, _, bz], _)| lot.footprint().contains([bx - x, bz - z]))
                    .map(|(_, &state)| info(state).name)
                    .collect();
                let markers: &[&str] = match lot.kind {
                    Kind::Cottage => &["bed", "chest", "lantern"],
                    Kind::TwoStory => &["bed", "ladder", "furnace"],
                    Kind::Longhouse => &["bed", "bookshelf"],
                    Kind::Church => &["bell", "lantern"],
                    Kind::Smithy => &["anvil", "lava", "furnace"],
                    Kind::Hall => &["bookshelf", "lantern"],
                    Kind::Farm => &["farmland", "water"],
                    Kind::Pen => &["oak_fence", "wheat", "water"],
                    Kind::Warehouse => &["chest", "cobblestone_slab"],
                    Kind::Stall => &["oak_fence", "white_wool"],
                    Kind::Watchtower => &["ladder", "lantern"],
                };
                for marker in markers {
                    assert!(names.contains(marker), "{:?} missing {marker}", lot.kind);
                }
                if matches!(lot.kind, Kind::Cottage | Kind::TwoStory | Kind::Longhouse) {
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
                    assert_eq!(chest_loot(seed, pos), loot::draw(seed, pos, lot.kind));
                    assert!(chest_loot(seed, [pos[0], pos[1] + 1, pos[2]]).is_empty());
                }
            }
        }
    }
    eprintln!(
        "Placed counts in 18 villages: {:?}",
        Kind::ALL.into_iter().zip(counts).collect::<Vec<_>>()
    );
    for kind in Kind::ALL {
        assert!(counts[kind as usize] > 0, "no {kind:?}");
    }
}

#[test]
fn nearest_villages_for_seed_2026() {
    let terrain = terrain2(2026);
    let villages = nearest_first(&terrain);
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
            ([222, 74, 704], 56, "dune_waste"),
            ([803, 68, 220], 72, "mire_flats"),
            ([629, 65, -658], 56, "dune_waste"),
        ]
    );
    let village = &villages[0];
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
    for generator in [Generator::Flat, Generator::DebugHills, Generator::Terrain] {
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
