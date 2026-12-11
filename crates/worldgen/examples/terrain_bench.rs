use std::{hint::black_box, time::Instant};
use worldgen::{generate, village_centers, Generator, TerrainGenerator};

const SEED: i64 = 2026;

fn measure<T>(name: &str, cx: i32, cz: i32, radius: i32, mut sample: impl FnMut(i32, i32) -> T) {
    let mut total = 0.0f64;
    let mut max = 0.0f64;
    for z in cz - radius..=cz + radius {
        for x in cx - radius..=cx + radius {
            let start = Instant::now();
            black_box(sample(black_box(x), black_box(z)));
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            total += ms;
            max = max.max(ms);
        }
    }
    let count = (2 * radius + 1).pow(2);
    println!("{name}: mean={:.3} ms/chunk max={max:.3} ms/chunk ({count} chunks, seed={SEED}; initialization excluded)", total / f64::from(count));
}

fn main() {
    let terrain = TerrainGenerator::new(SEED);
    let terrain2 = TerrainGenerator::for_generator(Generator::Terrain2, SEED).unwrap();
    let with_villages =
        TerrainGenerator::for_generator(Generator::Terrain2VillagesV2, SEED).unwrap();
    let wild = TerrainGenerator::for_generator(Generator::Terrain2Wild, SEED).unwrap();
    let flora = TerrainGenerator::for_generator(Generator::Terrain2Flora, SEED).unwrap();
    let [x, y, z] = village_centers(SEED, -4096, -4096, 4096, 4096)
        .into_iter()
        .min_by_key(|&[x, _, z]| (x * x + z * z, z, x))
        .expect("benchmark seed must have a village");
    let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
    println!("Nearest village: ({x}, {y}, {z})");

    // Five chunks in each direction cover the complete 72-block radius,
    // including the offset of the center within its chunk.
    // The nearest large village for this seed.
    let (large_cx, large_cz) = (1152_i32.div_euclid(16), 2359_i32.div_euclid(16));
    for (area, x, z, radius) in [
        ("origin", 0, 0, 12),
        ("nearest village", cx, cz, 5),
        ("large village", large_cx, large_cz, 5),
    ] {
        measure(&format!("Terrain2 ({area})"), x, z, radius, |cx, cz| {
            terrain2.generate(cx, cz)
        });
        measure(
            &format!("Terrain2+Villages2 ({area})"),
            x,
            z,
            radius,
            |cx, cz| with_villages.generate(cx, cz),
        );
        measure(
            &format!("Terrain2+Wild ({area})"),
            x,
            z,
            radius,
            |cx, cz| wild.generate(cx, cz),
        );
        measure(
            &format!("Terrain2+Flora ({area})"),
            x,
            z,
            radius,
            |cx, cz| flora.generate(cx, cz),
        );
    }

    measure("Terrain", 0, 0, 12, |cx, cz| terrain.generate(cx, cz));
    measure("DebugHills", 0, 0, 12, |cx, cz| {
        generate(Generator::DebugHills, SEED, cx, cz)
    });
    measure("biome_cells", 0, 0, 12, |cx, cz| {
        terrain.biome_cells(cx, cz)
    });
}
