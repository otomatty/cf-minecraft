use std::{hint::black_box, ops::RangeInclusive, time::Instant};
use worldgen::{generate, village_centers, Generator, TerrainGenerator};

const SEED: i64 = 2026;

fn measure<T>(
    name: &str,
    xs: RangeInclusive<i32>,
    zs: RangeInclusive<i32>,
    mut generate: impl FnMut(i32, i32) -> T,
) {
    let mut total = 0.0f64;
    let mut max = 0.0f64;
    let mut count = 0;
    for cz in zs {
        for cx in xs.clone() {
            let start = Instant::now();
            black_box(generate(black_box(cx), black_box(cz)));
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            total += ms;
            max = max.max(ms);
            count += 1;
        }
    }
    println!("{name}: mean={:.3} ms/chunk max={max:.3} ms/chunk ({count} chunks, seed={SEED}; initialization excluded)", total / f64::from(count));
}

fn main() {
    let terrain = TerrainGenerator::new(SEED);
    let villages = TerrainGenerator::with_villages(SEED);
    measure("Terrain", -12..=12, -12..=12, |cx, cz| {
        terrain.generate(cx, cz)
    });
    measure("TerrainVillages", -12..=12, -12..=12, |cx, cz| {
        villages.generate(cx, cz)
    });
    measure("DebugHills", -12..=12, -12..=12, |cx, cz| {
        generate(Generator::DebugHills, SEED, cx, cz)
    });
    measure("biome_cells", -12..=12, -12..=12, |cx, cz| {
        terrain.biome_cells(cx, cz)
    });

    if village_centers(SEED, -192, -192, 207, 207).is_empty() {
        if let Some([x, _, z]) = village_centers(SEED, -2048, -2048, 2048, 2048)
            .into_iter()
            .min_by_key(|&[x, _, z]| (x * x + z * z, z, x))
        {
            let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
            measure(
                "Terrain (village area)",
                cx - 3..=cx + 3,
                cz - 3..=cz + 3,
                |cx, cz| terrain.generate(cx, cz),
            );
            measure(
                "TerrainVillages (village area)",
                cx - 3..=cx + 3,
                cz - 3..=cz + 3,
                |cx, cz| villages.generate(cx, cz),
            );
        }
    }
}
