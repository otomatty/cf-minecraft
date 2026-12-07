//! Turns one 16x16x16 section into quads.
//!
//! Like the game, every visible block face is its own quad (no greedy
//! merging): per-vertex ambient occlusion and per-vertex light make
//! neighbouring faces differ.
//!
//! Vertex layout, two `u32` per vertex:
//! ```text
//! word 0: x:9 | y:9 | z:9 | face:3 | ao:2 (position in sixteenths, 0..=256)
//! word 1: texture layer:12 | tint:1 | sky:4 | block:4 | u:5 | v:5 | fluid_top:1
//! ```
//! Face codes 6 and 7 mark a sunflower head's front and back. Its section-local
//! pivot in XY is encoded by x and y + v - 8; rotation leaves z unchanged.
//! Four vertices per quad, counter-clockwise seen from outside. The index
//! pattern `0 1 2, 0 2 3` is shared by all quads; when ambient occlusion asks
//! for the other diagonal the vertices are emitted rotated by one.

use world::{blocks, BlockState};

/// Edge length of the padded input: the section plus one block on every side.
pub const PADDED: usize = 18;
pub const PADDED_LEN: usize = PADDED * PADDED * PADDED;
pub const WORDS_PER_QUAD: usize = 8;

/// Index into the padded array for coordinates in -1..=16.
#[inline]
pub fn padded_index(x: i32, y: i32, z: i32) -> usize {
    ((y + 1) as usize * PADDED + (z + 1) as usize) * PADDED + (x + 1) as usize
}

/// Faces in the game's `Direction` order.
pub const DOWN: usize = 0;
pub const UP: usize = 1;
pub const NORTH: usize = 2;
pub const SOUTH: usize = 3;
pub const WEST: usize = 4;
pub const EAST: usize = 5;
const SUNFLOWER_FRONT: usize = 6;
const SUNFLOWER_BACK: usize = 7;

struct Face {
    normal: [i32; 3],
    /// Two in-plane axes with `b x c = normal`, which makes the corner order
    /// (0,0) (1,0) (1,1) (0,1) counter-clockwise from outside.
    b: [i32; 3],
    c: [i32; 3],
}

const FACES: [Face; 6] = [
    Face {
        normal: [0, -1, 0],
        b: [1, 0, 0],
        c: [0, 0, 1],
    },
    Face {
        normal: [0, 1, 0],
        b: [0, 0, 1],
        c: [1, 0, 0],
    },
    Face {
        normal: [0, 0, -1],
        b: [0, 1, 0],
        c: [1, 0, 0],
    },
    Face {
        normal: [0, 0, 1],
        b: [1, 0, 0],
        c: [0, 1, 0],
    },
    Face {
        normal: [-1, 0, 0],
        b: [0, 0, 1],
        c: [0, 1, 0],
    },
    Face {
        normal: [1, 0, 0],
        b: [0, 1, 0],
        c: [0, 0, 1],
    },
];

const CORNERS: [(i32, i32); 4] = [(0, 0), (1, 0), (1, 1), (0, 1)];

/// Texture coordinates in sixteenths, cropped to the box position on a face.
/// Side faces keep "up" at v = 0 and are not mirrored when seen from outside.
#[inline]
fn uv(face: usize, p: [i32; 3]) -> (u32, u32) {
    let (u, v) = match face {
        DOWN => (p[0], 16 - p[2]),
        UP => (p[0], p[2]),
        NORTH => (16 - p[0], 16 - p[1]),
        SOUTH => (p[0], 16 - p[1]),
        WEST => (p[2], 16 - p[1]),
        _ => (16 - p[2], 16 - p[1]),
    };
    (u as u32, v as u32)
}

fn local_face(face: usize, transform: impl Fn([i32; 3]) -> [i32; 3]) -> usize {
    let point = transform(FACES[face].normal.map(|n| 8 + n));
    FACES
        .iter()
        .position(|f| f.normal == point.map(|p| p - 8))
        .unwrap()
}

fn horizontal_transform(state: BlockState) -> impl Fn([i32; 3]) -> [i32; 3] {
    let first = match blocks::info(state).model {
        blocks::Model::Grindstone => blocks::GRINDSTONE,
        blocks::Model::Stonecutter => blocks::STONECUTTER,
        blocks::Model::Lectern => blocks::LECTERN,
        _ => unreachable!(),
    };
    let inverse = [0, 1, 3, 2][usize::from(state - first)];
    move |p| blocks::rotate_horizontal(p, inverse)
}

fn horizontal_local(state: BlockState, face: usize, p: [i32; 3]) -> (usize, [i32; 3]) {
    let transform = horizontal_transform(state);
    (local_face(face, &transform), transform(p))
}

fn decoration_texture(
    info: &blocks::BlockInfo,
    state: BlockState,
    part: usize,
    face: usize,
) -> u16 {
    match info.model {
        blocks::Model::Bell if part == 0 => blocks::info(blocks::OAK_PLANKS).tex[face],
        blocks::Model::Anvil if part != 2 && face == UP => info.tex[DOWN],
        blocks::Model::Grindstone if part < 2 => info.tex[DOWN],
        blocks::Model::Grindstone if part < 4 => info.tex[NORTH],
        blocks::Model::Grindstone => {
            let local = local_face(face, horizontal_transform(state));
            info.tex[if local >= WEST { EAST } else { UP }]
        }
        blocks::Model::Stonecutter if part == 1 => blocks::model_detail(state).unwrap(),
        blocks::Model::Lectern if part == 0 => info.tex[DOWN],
        blocks::Model::Lectern if part == 1 => info.tex[SOUTH],
        blocks::Model::Lectern => info.tex[local_face(face, horizontal_transform(state))],
        blocks::Model::Cauldron
            if (part == 0 && face == UP)
                || (part > 0 && face == [SOUTH, NORTH, EAST, WEST][part - 1]) =>
        {
            blocks::model_detail(state).unwrap()
        }
        blocks::Model::Composter if part == 0 && face == UP => info.tex[DOWN],
        _ => info.tex[face],
    }
}

fn grindstone_uv(
    state: BlockState,
    part: usize,
    face: usize,
    bounds: &blocks::Box16,
    p: [i32; 3],
) -> (u32, u32) {
    let transform = horizontal_transform(state);
    let face = local_face(face, &transform);
    let (u, v) = uv(face, transform(p));
    let uv_a = uv(face, transform(bounds.min.map(i32::from)));
    let uv_b = uv(face, transform(bounds.max.map(i32::from)));
    let (u, v) = (u - uv_a.0.min(uv_b.0), v - uv_a.1.min(uv_b.1));
    match part {
        2 | 3 if face <= UP => (v, u),
        _ => (u, v),
    }
}

/// Map the decorative models to the occupied regions of the pack's tiles.
fn model_uv(
    state: BlockState,
    model: blocks::Model,
    part: usize,
    face: usize,
    bounds: &blocks::Box16,
    p: [i32; 3],
) -> (u32, u32) {
    let (u, v) = uv(face, p);
    let local = |axis: usize| (p[axis] - i32::from(bounds.min[axis])) as u32;
    match model {
        blocks::Model::Lantern if face <= UP => (local(0), 9 + local(2)),
        blocks::Model::Lantern if part == 0 => {
            (u - 5, (i32::from(bounds.max[1]) - p[1]) as u32 + 8)
        }
        blocks::Model::Lantern => {
            let offset = if matches!(face, NORTH | EAST) { 6 } else { 7 };
            let height = u32::from(bounds.max[1] - bounds.min[1]);
            (11 + u - offset, 1 + (height - local(1)) * 4 / height)
        }
        blocks::Model::Anvil if state == blocks::ANVIL && part == 2 && face == UP => (v, 16 - u),
        blocks::Model::Bell if part != 0 && face <= UP => (local(0), local(2)),
        blocks::Model::Bell if part != 0 => (u - 4, v - 3),
        blocks::Model::Grindstone if part >= 2 => grindstone_uv(state, part, face, bounds, p),
        blocks::Model::Lectern | blocks::Model::Stonecutter => {
            let (face, p) = horizontal_local(state, face, p);
            let (u, v) = uv(face, p);
            (
                u,
                v + u32::from(model == blocks::Model::Stonecutter && part == 1) * 9,
            )
        }
        blocks::Model::Cube if (blocks::BARREL..blocks::BARREL + 12).contains(&state) => {
            let transform = |[x, y, z]: [i32; 3]| match (state - blocks::BARREL) / 2 {
                1 => [x, 16 - y, 16 - z],
                2 => [x, 16 - z, y],
                3 => [x, z, 16 - y],
                4 => [y, 16 - x, z],
                5 => [16 - y, x, z],
                _ => [x, y, z],
            };
            uv(local_face(face, transform), transform(p))
        }
        _ => (u, v),
    }
}

/// Fluid heights use the packed sixteenth coordinate and the existing 1/9 drop.
#[derive(Clone, Copy)]
struct FluidTop {
    y: i32,
    lowered: bool,
}

fn same_fluid(state: BlockState, neighbor: BlockState) -> bool {
    (blocks::contains_water(state) && blocks::contains_water(neighbor))
        || (blocks::is_lava(state) && blocks::is_lava(neighbor))
}

impl FluidTop {
    fn at(padded: &[BlockState], x: i32, y: i32, z: i32, state: BlockState) -> Self {
        if same_fluid(state, padded[padded_index(x, y + 1, z)]) {
            Self {
                y: 16,
                lowered: false,
            }
        } else if matches!(
            blocks::fluid_state(state),
            blocks::WATER | blocks::FALLING_WATER | blocks::LAVA | blocks::FALLING_LAVA
        ) {
            Self {
                y: 16,
                lowered: true,
            }
        } else {
            let first = if blocks::is_lava(state) {
                blocks::FLOWING_LAVA
            } else {
                blocks::FLOWING_WATER
            };
            Self {
                y: 14 - 2 * i32::from(state - first),
                lowered: false,
            }
        }
    }

    fn height(self) -> i32 {
        self.y * 9 - i32::from(self.lowered) * 16
    }
}

/// Meshes a section from its padded block array and appends vertex words to
/// `out`. Returns the number of quads.
///
/// Ambient occlusion levels 0..=3 count how open a vertex is: the two edge
/// neighbours and the diagonal one, where two solid edges also close the
/// diagonal. Mapped to 0.4/0.6/0.8/1.0 brightness this equals averaging the
/// game's 0.2 shade of opaque cubes over the four blocks touching a vertex.
pub fn mesh_section(padded: &[BlockState], out: &mut Vec<u32>) -> u32 {
    mesh_section_lit(padded, None, out)
}

/// Missing light uses full daylight (sky 15, block 0).
/// Samples on the outside of the face exclude opaque blocks; averages round
/// to the nearest integer before packing into four bits.
pub fn mesh_section_lit(
    padded: &[BlockState],
    light: Option<(&[u8], &[u8])>,
    out: &mut Vec<u32>,
) -> u32 {
    mesh_section_layers(padded, light, out).iter().sum()
}

/// Appends opaque, cutout, then translucent quads; returns counts in that order.
pub fn mesh_section_layers(
    padded: &[BlockState],
    light: Option<(&[u8], &[u8])>,
    out: &mut Vec<u32>,
) -> [u32; 3] {
    assert_eq!(padded.len(), PADDED_LEN);
    if let Some((sky, block)) = light {
        assert_eq!(sky.len(), PADDED_LEN);
        assert_eq!(block.len(), PADDED_LEN);
    }
    let mut layers: [Vec<u32>; 3] = std::array::from_fn(|_| Vec::new());
    let mut boxes = Vec::with_capacity(9);
    for y in 0..16i32 {
        for z in 0..16i32 {
            for x in 0..16i32 {
                let state = padded[padded_index(x, y, z)];
                if state == blocks::AIR {
                    continue;
                }
                let info = blocks::info(state);
                if info.model.is_cross_plant() || info.model == blocks::Model::BrewingStand {
                    let out = &mut layers[info.layer as usize];
                    let idx = padded_index(x, y, z);
                    let (sky, block) = light.map_or((15, 0), |(s, b)| (s[idx], b[idx]));
                    let base = if info.model == blocks::Model::BrewingStand {
                        2
                    } else {
                        0
                    };
                    let texture = blocks::model_detail(state).unwrap_or(info.tex[0]);
                    for plane in [
                        [[2, base, 2], [14, base, 14], [14, 16, 14], [2, 16, 2]],
                        [[14, base, 2], [2, base, 14], [2, 16, 14], [14, 16, 2]],
                    ] {
                        for reverse in [false, true] {
                            for k in 0..4 {
                                let j = if reverse { 3 - k } else { k };
                                let p = plane[j];
                                out.extend(pack(
                                    [x * 16 + p[0], y * 16 + p[1], z * 16 + p[2]],
                                    UP,
                                    3,
                                    ((j == 1 || j == 2) as u32 * 16, (j < 2) as u32 * 16),
                                    texture,
                                    info.tint[0],
                                    sky as u32,
                                    block as u32,
                                    false,
                                ));
                            }
                        }
                    }
                    if let blocks::Model::SunflowerTop { front, back } = info.model {
                        // An east-facing square centered on the stem at [8, 8, 8].
                        let plane = [[8, 0, 0], [8, 16, 0], [8, 16, 16], [8, 0, 16]];
                        for (marker, face, texture, order) in [
                            (SUNFLOWER_FRONT, EAST, front, [0, 1, 2, 3]),
                            (SUNFLOWER_BACK, WEST, back, [3, 2, 1, 0]),
                        ] {
                            for j in order {
                                let p = plane[j];
                                let (u, _) = uv(face, p);
                                out.extend(pack(
                                    [x * 16 + p[0], y * 16 + p[1], z * 16 + p[2]],
                                    marker,
                                    3,
                                    (u, if j == 0 || j == 3 { 16 } else { 0 }),
                                    texture,
                                    false,
                                    sky as u32,
                                    block as u32,
                                    false,
                                ));
                            }
                        }
                    }
                    // Waterlogged plants add their water and bamboo adds its pole.
                    if info.model.is_cross_plant()
                        && !info.waterlogged
                        && info.model != blocks::Model::BambooLeaves
                    {
                        continue;
                    }
                }
                let state = blocks::fluid_state(state);
                let info = blocks::info(state);
                let bed = blocks::bed_facing_part(state);
                let door = blocks::door_side(state);
                let torch = info.model == blocks::Model::Torch;
                let plate_face = if info.model == blocks::Model::LilyPad {
                    Some(UP)
                } else {
                    blocks::vine_face(state)
                };
                let backed_leaf_tex = if info.model == blocks::Model::Cube {
                    blocks::backed_leaf_texture(state)
                } else {
                    None
                };
                let fluid_top =
                    blocks::is_fluid(state).then(|| FluidTop::at(padded, x, y, z, state));
                boxes.clear();
                blocks::shape_boxes(
                    state,
                    |dx, dy, dz| padded[padded_index(x + dx, y + dy, z + dz)],
                    blocks::ShapePurpose::Render,
                    |b| boxes.push(b),
                );
                let body_parts = boxes.len();
                let surface_texture = blocks::contained_surface_texture(state);
                if surface_texture.is_some() {
                    let (inset, height) = if info.model == blocks::Model::Cauldron {
                        (3, 4 + 3 * (state - blocks::CAULDRON) as u8)
                    } else {
                        (2, 3 + (state - blocks::COMPOSTER) as u8)
                    };
                    boxes.push(blocks::Box16 {
                        min: [inset, height, inset],
                        max: [16 - inset, height, 16 - inset],
                    });
                }
                for (part, bounds) in boxes.iter().enumerate() {
                    let surface = part == body_parts;
                    let layer = if surface && info.model == blocks::Model::Cauldron {
                        blocks::RenderLayer::Translucent
                    } else {
                        info.layer
                    };
                    let out = &mut layers[layer as usize];
                    for (f, face) in FACES.iter().enumerate() {
                        if plate_face.is_some_and(|plate| plate / 2 != f / 2)
                            || (surface && f != UP)
                        {
                            continue;
                        }
                        let n = face.normal;
                        let (ax, ay, az) = (x + n[0], y + n[1], z + n[2]);
                        let neighbor = padded[padded_index(ax, ay, az)];
                        // A taller fluid cell exposes a strip above a neighboring
                        // surface. For side faces ay + 1 <= 16, including
                        // horizontal neighbors in the padding.
                        let joins_fluid = fluid_top.is_some() && same_fluid(state, neighbor);
                        let fluid_strip = fluid_top.and_then(|top| {
                            if f < NORTH || !joins_fluid {
                                return None;
                            }
                            let other = FluidTop::at(padded, ax, ay, az, neighbor);
                            (top.height() > other.height()).then_some(other)
                        });
                        let axis = n.iter().position(|v| *v != 0).unwrap();
                        if info.model == blocks::Model::Stonecutter
                            && part == 1
                            && bounds.min[axis] != bounds.max[axis]
                        {
                            continue;
                        }
                        if !surface
                            && matches!(
                                info.model,
                                blocks::Model::Grindstone
                                    | blocks::Model::Lectern
                                    | blocks::Model::Cauldron
                                    | blocks::Model::Composter
                            )
                            && boxes[..body_parts]
                                .iter()
                                .enumerate()
                                .any(|(other_part, other)| {
                                    other_part != part
                                        && if n[axis] < 0 {
                                            bounds.min[axis] == other.max[axis]
                                        } else {
                                            bounds.max[axis] == other.min[axis]
                                        }
                                        && (0..3).filter(|a| *a != axis).all(|a| {
                                            other.min[a] <= bounds.min[a]
                                                && other.max[a] >= bounds.max[a]
                                        })
                                })
                        {
                            continue;
                        }
                        // A lowered fluid top lies inside its cell, so blocks
                        // above cannot cull it or supply its AO/light samples.
                        let boundary = (if n[axis] < 0 {
                            bounds.min[axis] == 0
                        } else {
                            bounds.max[axis] == 16
                        }) && plate_face.is_none()
                            && !(torch && state != blocks::TORCH)
                            && !(f == UP && fluid_top.is_some_and(|top| top.height() < 144));
                        let same = state == neighbor
                            || joins_fluid
                            || (backed_leaf_tex.is_some()
                                && blocks::backed_leaf_texture(neighbor).is_some());
                        let joins_bed = bed.is_some_and(|(facing, head)| {
                            let delta = blocks::bed_delta(facing);
                            n == if head { delta.map(|v| -v) } else { delta }
                                && neighbor == blocks::bed_state(facing, !head)
                        });
                        let joins_door = door.is_some()
                            && matches!(f, UP | DOWN)
                            && blocks::door_partner([x, y, z], state)
                                == Some(([ax, ay, az], neighbor));
                        if boundary
                            && (blocks::occludes(neighbor)
                                || joins_bed
                                || joins_door
                                || (same && info.cull_same && fluid_strip.is_none()))
                        {
                            continue;
                        }

                        let texture = backed_leaf_tex
                            .filter(|_| {
                                blocks::backed_leaf_texture(
                                    padded[padded_index(x - n[0], y - n[1], z - n[2])],
                                )
                                .is_some()
                            })
                            .unwrap_or_else(|| {
                                if surface {
                                    surface_texture.unwrap()
                                } else {
                                    decoration_texture(info, state, part, f)
                                }
                            });
                        let mut words = [[0u32; 2]; 4];
                        let mut ao = [0u32; 4];
                        for (k, &(i, j)) in CORNERS.iter().enumerate() {
                            let (si, sj) = (2 * i - 1, 2 * j - 1);
                            let solid = |d: [i32; 3]| -> bool {
                                blocks::occludes(
                                    padded[padded_index(ax + d[0], ay + d[1], az + d[2])],
                                )
                            };
                            let side1 = solid([face.b[0] * si, face.b[1] * si, face.b[2] * si]);
                            let side2 = solid([face.c[0] * sj, face.c[1] * sj, face.c[2] * sj]);
                            let corner = solid([
                                face.b[0] * si + face.c[0] * sj,
                                face.b[1] * si + face.c[1] * sj,
                                face.b[2] * si + face.c[2] * sj,
                            ]);
                            ao[k] = if !boundary {
                                3
                            } else if side1 && side2 {
                                0
                            } else {
                                3 - (side1 as u32 + side2 as u32 + corner as u32)
                            };

                            // Corner position inside the unit cube.
                            let on = |axis: usize| -> i32 {
                                if n[axis] != 0 {
                                    if n[axis] > 0 {
                                        bounds.max[axis] as i32
                                    } else {
                                        bounds.min[axis] as i32
                                    }
                                } else {
                                    bounds.min[axis] as i32
                                        + (bounds.max[axis] - bounds.min[axis]) as i32
                                            * (face.b[axis] * i + face.c[axis] * j)
                                }
                            };
                            let mut p = [on(0), on(1), on(2)];
                            let edge = if p[1] == 16 { fluid_top } else { fluid_strip };
                            // The flag carries the shader's exact 1/9 displacement.
                            let lowered = edge.is_some_and(|top| top.lowered);
                            if let Some(top) = edge {
                                p[1] = top.y;
                            }
                            let (mut u, mut v) = model_uv(state, info.model, part, f, bounds, p);
                            if let Some(side) = door {
                                // When the panel swings, its outside faces into the
                                // opening. Both broad faces share the same hinge edge.
                                let front = if state & 1 == 0 { side } else { side ^ 1 };
                                u = uv(front, p).0;
                                if f <= UP {
                                    let axis = if side < WEST { 2 } else { 0 };
                                    let depth = (p[axis] - i32::from(bounds.min[axis])) as u32;
                                    v = if f == UP { depth } else { 16 - depth };
                                }
                            }
                            if let Some((facing, _)) = bed {
                                // Bed tiles are laid out with the head towards v = 0.
                                if f == UP {
                                    (u, v) = match facing {
                                        1 => (16 - u, 16 - v),
                                        2 => (16 - v, u),
                                        3 => (v, 16 - u),
                                        _ => (u, v),
                                    };
                                } else if f == [EAST, WEST, NORTH, SOUTH][facing] {
                                    // Each long side reads from head to foot.
                                    u = 16 - u;
                                }
                            }
                            if torch {
                                // Caps sample the flame and wood at the ends of the side texture.
                                match f {
                                    UP => v -= 1,
                                    DOWN => v += 7,
                                    _ => {}
                                }
                                p = blocks::torch_vertex(state, p);
                            }
                            let mut sums = [0u32; 2];
                            let mut count = 0;
                            for db in [0, si] {
                                for dc in [0, sj] {
                                    let idx = padded_index(
                                        ax + face.b[0] * db + face.c[0] * dc,
                                        ay + face.b[1] * db + face.c[1] * dc,
                                        az + face.b[2] * db + face.c[2] * dc,
                                    );
                                    if !blocks::occludes(padded[idx]) {
                                        let (sky, block) =
                                            light.map_or((15, 0), |(s, b)| (s[idx], b[idx]));
                                        sums[0] += sky as u32;
                                        sums[1] += block as u32;
                                        count += 1;
                                    }
                                }
                            }
                            if !boundary {
                                let idx = padded_index(x, y, z);
                                let (sky, block) = light.map_or((15, 0), |(s, b)| (s[idx], b[idx]));
                                sums = [sky as u32, block as u32];
                                count = 1;
                            }
                            // Boundary faces have a non-occluding direct neighbor;
                            // internal faces always use their own cell.
                            debug_assert!(count > 0);
                            let sky = (sums[0] + count / 2) / count;
                            let block = (sums[1] + count / 2) / count;
                            words[k] = pack(
                                [x * 16 + p[0], y * 16 + p[1], z * 16 + p[2]],
                                f,
                                ao[k],
                                (u, v),
                                texture,
                                info.tint[f],
                                sky,
                                block,
                                lowered,
                            );
                        }

                        // Split along the brighter diagonal so shading is symmetric.
                        let start = if ao[0] + ao[2] >= ao[1] + ao[3] { 0 } else { 1 };
                        for k in 0..4 {
                            let w = words[(start + k) % 4];
                            out.push(w[0]);
                            out.push(w[1]);
                        }
                    }
                }
            }
        }
    }
    let counts = layers.each_ref().map(|v| (v.len() / WORDS_PER_QUAD) as u32);
    for layer in layers {
        out.extend(layer);
    }
    counts
}

/// Two-word vertex ABI shared by WASM, the renderer and translucent sorting.
#[allow(clippy::too_many_arguments)]
fn pack(
    p: [i32; 3],
    face: usize,
    ao: u32,
    uv: (u32, u32),
    tex: u16,
    tint: bool,
    sky: u32,
    block: u32,
    fluid_top: bool,
) -> [u32; 2] {
    [
        p[0] as u32 | (p[1] as u32) << 9 | (p[2] as u32) << 18 | (face as u32) << 27 | ao << 30,
        tex as u32
            | (tint as u32) << 12
            | sky << 13
            | block << 17
            | uv.0 << 21
            | uv.1 << 26
            | (fluid_top as u32) << 31,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Vec<BlockState> {
        vec![blocks::AIR; PADDED_LEN]
    }

    fn position(v: &[u32]) -> [u32; 3] {
        [v[0] & 511, (v[0] >> 9) & 511, (v[0] >> 18) & 511]
    }

    #[test]
    fn lily_pads_and_vines_render_both_faces_of_their_thin_plates() {
        let pad = blocks::parse_state("lily_pad").unwrap();
        let vines = ["north", "south", "west", "east"]
            .map(|facing| blocks::parse_state(&format!("vine[facing={facing}]")).unwrap());
        for (state, axis, face, low) in [
            (pad, 1, DOWN, 0),
            (vines[0], 2, NORTH, 0),
            (vines[1], 2, NORTH, 15),
            (vines[2], 0, WEST, 0),
            (vines[3], 0, WEST, 15),
        ] {
            let mut padded = empty();
            padded[padded_index(0, 0, 0)] = state;
            // Check that the backing block leaves both quads in the mesh.
            if let Some(support) = blocks::vine_face(state) {
                let [dx, dy, dz] = blocks::FACE_NORMALS[support];
                padded[padded_index(dx, dy, dz)] = blocks::STONE;
            }
            let mut out = Vec::new();
            let [opaque, cutout, translucent] = mesh_section_layers(&padded, None, &mut out);
            assert_eq!((cutout, translucent), (2, 0));
            for (i, quad) in out.as_chunks::<WORDS_PER_QUAD>().0[opaque as usize..]
                .iter()
                .enumerate()
            {
                let vertices = quad.as_chunks::<2>().0;
                for (j, vertex) in vertices.iter().enumerate() {
                    assert_eq!((vertex[0] >> 27) & 7, (face + i) as u32);
                    assert_eq!(
                        vertex[1] & 4095,
                        u32::from(blocks::info(state).tex[face + i])
                    );
                    assert_ne!(vertex[1] & (1 << 12), 0);
                    assert_eq!(position(vertex)[axis], low + i as u32);
                    for other in (0..3).filter(|&other| other != axis) {
                        assert!([0, 16].contains(&position(vertex)[other]), "vertex {j}");
                    }
                }
            }
        }
    }

    #[test]
    fn torches_use_cutout_quads_with_upright_uvs_and_tilt_away_from_walls() {
        for (state, (base, top)) in (blocks::TORCH..blocks::COUNT).zip([
            ([7, 0, 7], [7, 10, 7]),
            ([7, 3, 14], [7, 13, 8]),
            ([7, 3, 0], [7, 13, 6]),
            ([14, 3, 7], [8, 13, 7]),
            ([0, 3, 7], [6, 13, 7]),
        ]) {
            let mut p = empty();
            let mut light = vec![0; PADDED_LEN];
            p[padded_index(0, 0, 0)] = state;
            light[padded_index(0, 0, 0)] = 14;
            let mut out = Vec::new();
            assert_eq!(
                mesh_section_layers(&p, Some((&light, &light)), &mut out),
                [0, 6, 0]
            );
            for (face, quad) in out.as_chunks::<WORDS_PER_QUAD>().0.iter().enumerate() {
                for vertex in quad.as_chunks::<2>().0 {
                    let [x, y, z] = position(vertex);
                    let corner = if y == base[1] { base } else { top };
                    assert_eq!(y, corner[1]);
                    assert!([corner[0], corner[0] + 2].contains(&x));
                    assert!([corner[2], corner[2] + 2].contains(&z));
                    assert_eq!(vertex[1] & 4095, u32::from(blocks::info(state).tex[face]));
                    let v = (vertex[1] >> 26) & 31;
                    if face == UP {
                        assert!([6, 8].contains(&v));
                    } else if face >= NORTH {
                        assert_eq!(v, if y == top[1] { 6 } else { 16 });
                        assert_eq!((vertex[1] >> 17) & 15, 14);
                    }
                }
            }
        }
    }

    #[test]
    fn dense_partial_models_fit_the_section_quad_budget() {
        for (state, per_cell) in [
            (blocks::OAK_SLAB, 6),
            (blocks::RED_FLOWER, 4),
            (blocks::OAK_STAIRS, 12),
            (blocks::OAK_FENCE, 54),
        ] {
            let p = vec![state; PADDED_LEN];
            let mut out = Vec::new();
            assert_eq!(mesh_section(&p, &mut out), 4096 * per_cell);
            assert_eq!(out.len(), 4096 * per_cell as usize * WORDS_PER_QUAD);
        }
    }

    #[test]
    fn stairs_use_padded_corners_and_cull_only_boundary_faces() {
        let mut p = empty();
        p[padded_index(0, 0, 0)] = blocks::OAK_STAIRS;
        for (neighbor, expected) in [
            (blocks::AIR, 12),
            (blocks::STONE, 10),
            (blocks::COBBLESTONE_STAIRS + 4, 12),
        ] {
            p[padded_index(0, 0, -1)] = neighbor;
            let mut out = Vec::new();
            assert_eq!(mesh_section(&p, &mut out), expected);
            let top: Vec<_> = out
                .chunks(8)
                .filter(|q| ((q[0] >> 27) & 7) == UP as u32)
                .collect();
            assert_eq!(top.len(), 2);
            let upper: Vec<_> = top.into_iter().filter(|q| position(q)[1] == 16).collect();
            assert_eq!(upper.len(), 1);
            let positions: Vec<_> = upper[0].chunks(2).map(position).collect();
            assert_eq!(positions.iter().map(|p| p[2]).max(), Some(8));
            assert_eq!(
                positions.iter().map(|p| p[0]).max(),
                Some(if neighbor == blocks::COBBLESTONE_STAIRS + 4 {
                    8
                } else {
                    16
                })
            );
        }
        // A stone above hides the step top but leaves the internal slab top.
        let mut p = empty();
        p[padded_index(0, 15, 0)] = blocks::OAK_STAIRS;
        p[padded_index(0, 16, 0)] = blocks::STONE;
        let mut out = Vec::new();
        assert_eq!(mesh_section(&p, &mut out), 11);
        let tops: Vec<_> = out
            .chunks(8)
            .filter(|q| ((q[0] >> 27) & 7) == UP as u32)
            .collect();
        assert_eq!(tops.len(), 1);
        assert_eq!(position(tops[0])[1], 248);
    }

    #[test]
    fn fence_rails_use_padding_and_boundary_culling() {
        for other in [blocks::AIR, blocks::OAK_FENCE, blocks::STONE] {
            let mut p = empty();
            p[padded_index(15, 0, 0)] = blocks::OAK_FENCE;
            p[padded_index(16, 0, 0)] = other;
            let mut out = Vec::new();
            assert_eq!(
                mesh_section(&p, &mut out),
                match other {
                    blocks::AIR => 6,
                    blocks::STONE => 16,
                    _ => 18,
                }
            );
            let positions: Vec<_> = out.chunks(2).map(position).collect();
            assert_eq!(
                positions.iter().map(|p| p[0]).max(),
                Some(if other == blocks::AIR { 250 } else { 256 })
            );
            assert_eq!(positions.iter().map(|p| p[1]).max(), Some(16));
            if other != blocks::AIR {
                for y in [6, 9, 12, 15] {
                    assert!(positions.iter().any(|p| p[0] == 256 && p[1] == y));
                }
            }
        }
    }

    #[test]
    fn slabs_have_six_faces_at_exact_positions_and_cropped_uvs() {
        for base in [blocks::OAK_SLAB, blocks::COBBLESTONE_SLAB] {
            for (kind, lo, hi) in [(0, 0, 8), (1, 8, 16), (2, 0, 16)] {
                let mut p = empty();
                // Exercise the maximum section coordinate, 256.
                p[padded_index(15, 15, 15)] = base + kind;
                let mut out = Vec::new();
                assert_eq!(mesh_section(&p, &mut out), 6);
                let ys: Vec<_> = out.chunks(2).map(|v| position(v)[1]).collect();
                assert_eq!(ys.iter().min(), Some(&(240 + lo)));
                assert_eq!(ys.iter().max(), Some(&(240 + hi)));
                for q in out.chunks(8) {
                    let face = (q[0] >> 27) & 7;
                    for v in q.chunks(2) {
                        let local = position(v).map(|a| a as i32 - 240);
                        assert_eq!(
                            ((v[1] >> 21) & 31, (v[1] >> 26) & 31),
                            uv(face as usize, local)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn only_boundary_faces_are_culled_and_partial_shapes_do_not_hide_neighbors() {
        for (kind, internal_face) in [(0, UP), (1, DOWN), (2, usize::MAX)] {
            for (f, face) in FACES.iter().enumerate() {
                let mut p = empty();
                p[padded_index(0, 0, 0)] = blocks::OAK_SLAB + kind;
                // A padded neighbor contributes no faces itself.
                let n = face.normal;
                let cell = n.map(|a| if a > 0 { 15 } else { 0 });
                p[padded_index(0, 0, 0)] = blocks::AIR;
                p[padded_index(cell[0], cell[1], cell[2])] = blocks::OAK_SLAB + kind;
                p[padded_index(cell[0] + n[0], cell[1] + n[1], cell[2] + n[2])] = blocks::STONE;
                assert_eq!(
                    mesh_section(&p, &mut Vec::new()),
                    if f == internal_face { 6 } else { 5 }
                );
            }
        }
        for neighbor in [blocks::OAK_SLAB, blocks::OAK_SLAB + 1, blocks::RED_FLOWER] {
            let mut p = empty();
            p[padded_index(15, 0, 0)] = blocks::STONE;
            p[padded_index(16, 0, 0)] = neighbor;
            assert_eq!(mesh_section(&p, &mut Vec::new()), 6);
        }
    }

    #[test]
    fn internal_faces_and_crosses_use_cell_light_without_ao() {
        for state in [
            blocks::OAK_SLAB,
            blocks::OAK_SLAB + 1,
            blocks::RED_FLOWER,
            blocks::YELLOW_FLOWER,
            blocks::SHORT_GRASS,
        ] {
            let mut p = vec![blocks::STONE; PADDED_LEN];
            p[padded_index(5, 5, 5)] = state;
            let mut sky = vec![0; PADDED_LEN];
            let mut block = vec![0; PADDED_LEN];
            sky[padded_index(5, 5, 5)] = 7;
            block[padded_index(5, 5, 5)] = 11;
            let mut out = Vec::new();
            let counts = mesh_section_layers(&p, Some((&sky, &block)), &mut out);
            let plant = blocks::info(state).model.is_cross_plant();
            let layer = if plant { 1 } else { 0 };
            let texture = blocks::info(state).tex[0] as u32;
            let quads: Vec<_> = out.chunks(8).filter(|q| q[1] & 4095 == texture).collect();
            assert_eq!(quads.len(), if plant { 4 } else { 1 });
            assert!(counts[layer] >= quads.len() as u32);
            for q in &quads {
                for v in q.chunks(2) {
                    assert_eq!(v[0] >> 30, 3);
                    assert_eq!((v[1] >> 13) & 15, 7);
                    assert_eq!((v[1] >> 17) & 15, 11);
                }
            }
            if plant {
                // Every plane has an identical back with reversed winding.
                for pair in quads.chunks(2) {
                    for i in 0..4 {
                        assert_eq!(
                            position(&pair[0][i * 2..]),
                            position(&pair[1][(3 - i) * 2..])
                        );
                    }
                    let p: Vec<_> = pair[0]
                        .chunks(2)
                        .map(|v| position(v).map(|a| a as i32))
                        .collect();
                    assert_ne!(cross(sub(p[1], p[0]), sub(p[2], p[0])), [0; 3]);
                }
            }
        }
    }

    #[test]
    fn sunflower_upper_adds_a_lit_cutout_flower_with_two_sides() {
        let mut p = empty();
        let lower = padded_index(15, 14, 15);
        let upper = padded_index(15, 15, 15);
        p[lower] = blocks::SUNFLOWER;
        let mut sky = vec![0; PADDED_LEN];
        let mut block = vec![0; PADDED_LEN];
        sky[upper] = 7;
        block[upper] = 11;
        let mut out = Vec::new();
        assert_eq!(mesh_section_layers(&p, None, &mut out), [0, 4, 0]);
        assert!(out
            .as_chunks::<2>()
            .0
            .iter()
            .all(|v| { blocks::TEXTURES[(v[1] & 4095) as usize] == "sunflower_bottom" }));

        p[upper] = blocks::SUNFLOWER + 1;
        out.clear();
        assert_eq!(
            mesh_section_layers(&p, Some((&sky, &block)), &mut out),
            [0, 10, 0]
        );
        let (quads, []) = out.as_chunks::<WORDS_PER_QUAD>() else {
            panic!("expected complete quads");
        };
        assert!(quads[..8]
            .iter()
            .flat_map(|q| q.as_chunks::<2>().0)
            .enumerate()
            .all(|(i, v)| {
                let texture = if i < 16 {
                    "sunflower_bottom"
                } else {
                    "sunflower_top"
                };
                (v[0] >> 27) & 7 == UP as u32 && blocks::TEXTURES[(v[1] & 4095) as usize] == texture
            }));
        let front = [
            [248, 240, 240],
            [248, 256, 240],
            [248, 256, 256],
            [248, 240, 256],
        ];
        let mut back = front;
        back.reverse();
        for (face, texture, positions, quad) in [
            (SUNFLOWER_FRONT, "sunflower_front", front, &quads[8]),
            (SUNFLOWER_BACK, "sunflower_back", back, &quads[9]),
        ] {
            for ((v, p), (u, tex_v)) in quad.as_chunks::<2>().0.iter().zip(positions).zip([
                (16, 16),
                (16, 0),
                (0, 0),
                (0, 16),
            ]) {
                assert_eq!(position(v), p);
                assert_eq!((v[0] >> 27) & 7, face as u32);
                assert_eq!(v[0] >> 30, 3);
                assert_eq!(blocks::TEXTURES[(v[1] & 4095) as usize], texture);
                assert_eq!((v[1] >> 12) & 1, 0);
                assert_eq!((v[1] >> 13) & 15, 7);
                assert_eq!((v[1] >> 17) & 15, 11);
                assert_eq!(((v[1] >> 21) & 31, (v[1] >> 26) & 31), (u, tex_v));
                assert_eq!(
                    [position(v)[0], position(v)[1] + ((v[1] >> 26) & 31) - 8],
                    [248, 248]
                );
            }
        }
    }

    #[test]
    fn fluid_surface_height_matches_the_mesh_for_all_fluid_states() {
        let mut p = empty();
        let fluids = [blocks::WATER, blocks::LAVA]
            .into_iter()
            .chain(blocks::FLOWING_WATER..=blocks::FALLING_WATER)
            .chain(blocks::FLOWING_LAVA..=blocks::FALLING_LAVA);
        for state in fluids {
            p[padded_index(5, 5, 5)] = state;
            for above in [blocks::AIR, blocks::WATER, blocks::LAVA] {
                p[padded_index(5, 6, 5)] = above;
                let height = FluidTop::at(&p, 5, 5, 5, state).height();
                assert_eq!(
                    blocks::fluid_surface_height(state, above),
                    Some(f64::from(height) / 144.0),
                    "state {state}, above {above}"
                );
            }
        }
        assert_eq!(
            blocks::fluid_surface_height(blocks::AIR, blocks::LAVA),
            None
        );
    }

    #[test]
    fn water_top_and_side_upper_edges_lower_to_eight_ninths_only_when_exposed() {
        let mut p = empty();
        p[padded_index(5, 5, 5)] = blocks::WATER;
        for stacked in [false, true] {
            if stacked {
                p[padded_index(5, 6, 5)] = blocks::WATER;
            }
            let mut out = Vec::new();
            assert_eq!(mesh_section(&p, &mut out), if stacked { 10 } else { 6 });
            let mut lowered = 0;
            for v in out.chunks(2) {
                let y = position(v)[1] as f64 / 16.0;
                let flag = v[1] >> 31;
                let expected_flag = u32::from(y == if stacked { 7.0 } else { 6.0 });
                assert_eq!(flag, expected_flag);
                let rendered_y = y - flag as f64 / 9.0;
                if flag == 1 {
                    lowered += 1;
                    assert!(
                        (rendered_y - (if stacked { 6.0 } else { 5.0 }) - 8.0 / 9.0).abs() < 1e-12
                    );
                }
            }
            assert_eq!(lowered, 12); // Four top corners and two upper corners on each side.
        }
    }

    #[test]
    fn waterlogged_seagrass_adds_crosses_to_the_source_water_mesh() {
        let center = padded_index(5, 5, 5);
        let mut p = empty();
        for [dx, dy, dz] in blocks::FACE_NORMALS {
            p[padded_index(5 + dx, 5 + dy, 5 + dz)] = blocks::WATER;
        }
        for above in [blocks::WATER, blocks::AIR] {
            p[padded_index(5, 6, 5)] = above;
            p[center] = blocks::WATER;
            let mut source = Vec::new();
            let counts = mesh_section_layers(&p, None, &mut source);
            p[center] = blocks::SEAGRASS;
            let mut seagrass = Vec::new();
            assert_eq!(
                mesh_section_layers(&p, None, &mut seagrass),
                [0, 4, counts[2]]
            );
            let (plant, water) = seagrass.split_at(4 * WORDS_PER_QUAD);
            assert!(plant
                .as_chunks::<2>()
                .0
                .iter()
                .all(|v| { v[1] & 4095 == u32::from(blocks::info(blocks::SEAGRASS).tex[UP]) }));
            assert_eq!(water, source);
            let center_top = water.as_chunks::<WORDS_PER_QUAD>().0.iter().any(|q| {
                (q[0] >> 27) & 7 == UP as u32
                    && q.as_chunks::<2>().0.iter().all(|v| {
                        let [x, y, z] = position(v);
                        (80..=96).contains(&x)
                            && y == 96
                            && (80..=96).contains(&z)
                            && v[1] >> 31 == 1
                    })
            });
            assert_eq!(center_top, above == blocks::AIR);
        }
    }

    #[test]
    fn flowing_water_culls_equal_neighbors_and_emits_only_the_exposed_step() {
        for (state, height) in
            (blocks::FLOWING_WATER..blocks::FALLING_WATER).zip((2..=14).rev().step_by(2))
        {
            let mut p = empty();
            p[padded_index(5, 5, 5)] = state;
            p[padded_index(6, 5, 5)] = state;
            let mut out = Vec::new();
            assert_eq!(mesh_section(&p, &mut out), 10);
            let top = out
                .as_chunks::<2>()
                .0
                .iter()
                .filter(|v| (v[0] >> 27) & 7 == UP as u32);
            for vertex in top {
                assert_eq!(position(vertex)[1], 80 + height);
                assert_eq!(vertex[1] >> 31, 0);
            }
            p[padded_index(5, 5, 5)] = blocks::FALLING_WATER;
            out.clear();
            assert_eq!(mesh_section(&p, &mut out), 11);
            let steps: Vec<_> = out
                .as_chunks::<8>()
                .0
                .iter()
                .filter(|q| {
                    q.as_chunks::<2>()
                        .0
                        .iter()
                        .all(|v| position(v)[0] == 96 && (v[0] >> 27) & 7 == EAST as u32)
                })
                .collect();
            assert_eq!(steps.len(), 1);
            let mut edges: Vec<_> = steps[0]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|v| (position(v)[1], v[1] >> 31))
                .collect();
            edges.sort_unstable();
            assert_eq!(
                edges,
                [(80 + height, 0), (80 + height, 0), (96, 1), (96, 1)]
            );
        }
    }

    #[test]
    fn lava_has_water_surface_heights_in_the_opaque_layer() {
        let mut padded = empty();
        for (state, height, lowered) in [
            (blocks::LAVA, 16, 1),
            (blocks::FLOWING_LAVA, 14, 0),
            (blocks::FLOWING_LAVA + 1, 12, 0),
            (blocks::FLOWING_LAVA + 2, 10, 0),
            (blocks::FALLING_LAVA, 16, 1),
        ] {
            padded[padded_index(5, 5, 5)] = state;
            padded[padded_index(6, 5, 5)] = state;
            let mut out = Vec::new();
            assert_eq!(mesh_section_layers(&padded, None, &mut out), [10, 0, 0]);
            let mut tops = 0;
            for vertex in out.as_chunks::<2>().0 {
                assert_eq!(vertex[1] & 4095, u32::from(blocks::info(state).tex[UP]));
                assert_eq!((vertex[1] >> 12) & 1, 0);
                if (vertex[0] >> 27) & 7 == UP as u32 {
                    assert_eq!(position(vertex)[1], 80 + height);
                    assert_eq!(vertex[1] >> 31, lowered);
                    tops += 1;
                }
            }
            assert_eq!(tops, 8);
        }
    }

    #[test]
    fn lowered_water_top_survives_opaque_cover_and_uses_cell_light_without_ao() {
        for y in [5, 15] {
            for above in [blocks::STONE, blocks::AIR, blocks::GLASS, blocks::WATER] {
                let mut p = empty();
                p[padded_index(5, y, 5)] = blocks::WATER;
                p[padded_index(5, y + 1, 5)] = above;
                // These edge blockers would darken an ordinary boundary face.
                p[padded_index(4, y + 1, 5)] = blocks::STONE;
                p[padded_index(5, y + 1, 4)] = blocks::STONE;
                let mut sky = vec![0; PADDED_LEN];
                let mut block = vec![2; PADDED_LEN];
                sky[padded_index(5, y, 5)] = 7;
                block[padded_index(5, y, 5)] = 11;
                let mut out = Vec::new();
                mesh_section_lit(&p, Some((&sky, &block)), &mut out);
                let top: Vec<_> = out
                    .chunks(WORDS_PER_QUAD)
                    .filter(|q| {
                        q[1] & 4095 == blocks::info(blocks::WATER).tex[UP] as u32
                            && (q[0] >> 27) & 7 == UP as u32
                            && q.chunks(2).all(|v| position(v)[1] == (y + 1) as u32 * 16)
                    })
                    .collect();
                assert_eq!(
                    top.len(),
                    usize::from(above != blocks::WATER),
                    "above={above}, y={y}"
                );
                for q in top {
                    for v in q.chunks(2) {
                        assert_eq!(v[1] >> 31, 1);
                        let height = position(v)[1] as f64 / 16.0 - 1.0 / 9.0;
                        assert!((height - y as f64 - 8.0 / 9.0).abs() < 1e-12);
                        assert_eq!((v[0] >> 30) & 3, 3);
                        assert_eq!((v[1] >> 13) & 15, 7);
                        assert_eq!((v[1] >> 17) & 15, 11);
                    }
                }
            }
        }
    }

    fn assert_water_strip(out: &[u32], cell: [i32; 3], face: usize, expected: usize) {
        let n = FACES[face].normal;
        let axis = if n[0] != 0 { 0 } else { 2 };
        let plane = (cell[axis] + i32::from(n[axis] > 0)) as u32 * 16;
        let top = (cell[1] + 1) as u32 * 16;
        let quads: Vec<_> = out
            .chunks(WORDS_PER_QUAD)
            .filter(|q| {
                (q[0] >> 27) & 7 == face as u32
                    && q.chunks(2).all(|v| {
                        let p = position(v);
                        p[axis] == plane && p[1] >= top - 16 && p[1] <= top
                    })
            })
            .collect();
        assert_eq!(quads.len(), expected, "cell {cell:?}, face {face}");
        for q in quads {
            let mut lower = 0;
            let points: Vec<_> = q
                .chunks(2)
                .map(|v| {
                    let p = position(v);
                    assert_eq!(p[1], top);
                    let drop = (v[1] >> 31) as f64 / 9.0;
                    lower += usize::from(drop != 0.0);
                    let y = p[1] as f64 / 16.0 - drop;
                    // Both raw V values are zero; the shader adds the same drop
                    // to V on side faces, cropping precisely the upper ninth.
                    assert_eq!((v[1] >> 26) & 31, 0);
                    let texture_v = ((v[1] >> 26) & 31) as f64 / 16.0 + drop;
                    assert!((texture_v - (cell[1] as f64 + 1.0 - y)).abs() < 1e-12);
                    assert_eq!((v[0] >> 30) & 3, 3);
                    assert_eq!((v[1] >> 13) & 15, 15);
                    assert_eq!((v[1] >> 17) & 15, 0);
                    [p[0] as f64 / 16.0, y, p[2] as f64 / 16.0]
                })
                .collect();
            assert_eq!(lower, 2);
            for tri in [[0, 1, 2], [0, 2, 3]] {
                let a: [f64; 3] = std::array::from_fn(|i| points[tri[1]][i] - points[tri[0]][i]);
                let b: [f64; 3] = std::array::from_fn(|i| points[tri[2]][i] - points[tri[0]][i]);
                let normal = [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ];
                assert!((normal[axis] * n[axis] as f64 - 1.0 / 9.0).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn water_column_height_difference_emits_only_the_high_side_strip() {
        // Includes the reported (5,5,5)/(5,6,5)/(6,5,5) arrangement.
        for (face, direction) in FACES.iter().enumerate().skip(NORTH) {
            for y in [0, 5, 15] {
                for border in [false, true] {
                    let n = direction.normal;
                    let axis = if n[0] != 0 { 0 } else { 2 };
                    let mut cell = [5, y, 5];
                    if border {
                        cell[axis] = if n[axis] < 0 { 0 } else { 15 };
                    }
                    let neighbor: [i32; 3] = std::array::from_fn(|i| cell[i] + n[i]);
                    let mut p = empty();
                    p[padded_index(cell[0], y, cell[2])] = blocks::WATER;
                    p[padded_index(cell[0], y + 1, cell[2])] = blocks::WATER;
                    p[padded_index(neighbor[0], y, neighbor[2])] = blocks::WATER;
                    let mut out = Vec::new();
                    mesh_section(&p, &mut out);
                    assert_water_strip(&out, cell, face, 1);
                    if !border {
                        assert_water_strip(&out, neighbor, face ^ 1, 0);
                    }
                    // Two full-height neighboring cells must still cull.
                    p[padded_index(neighbor[0], y + 1, neighbor[2])] = blocks::WATER;
                    out.clear();
                    mesh_section(&p, &mut out);
                    assert_water_strip(&out, cell, face, 0);
                    if !border {
                        assert_water_strip(&out, neighbor, face ^ 1, 0);
                    }
                }
            }
        }
    }

    #[test]
    fn water_strip_matches_both_sections_at_a_top_horizontal_padding_corner() {
        let water = [[15, 15, 15], [15, 16, 15], [16, 15, 15]];
        for origin_x in [0, 16] {
            let mut p = empty();
            for [x, y, z] in water {
                let x = x - origin_x;
                if (-1..=16).contains(&x) {
                    p[padded_index(x, y, z)] = blocks::WATER;
                }
            }
            let mut out = Vec::new();
            mesh_section(&p, &mut out);
            if origin_x == 0 {
                assert_water_strip(&out, [15, 15, 15], EAST, 1);
            } else {
                assert_water_strip(&out, [0, 15, 15], WEST, 0);
            }
        }
    }

    #[test]
    fn layer_counts_and_material_boundaries() {
        for (a, b, expected) in [
            (blocks::GLASS, blocks::GLASS, [0, 10, 0]),
            (blocks::WATER, blocks::WATER, [0, 0, 10]),
            (blocks::OAK_LEAVES, blocks::OAK_LEAVES, [0, 10, 0]),
            (blocks::OAK_LEAVES, blocks::PLACED_OAK_LEAVES, [0, 10, 0]),
            (blocks::PLACED_OAK_LEAVES, blocks::OAK_LEAVES, [0, 10, 0]),
            (
                blocks::PLACED_OAK_LEAVES,
                blocks::PLACED_OAK_LEAVES,
                [0, 10, 0],
            ),
            (blocks::OAK_LEAVES, blocks::AIR, [0, 6, 0]),
            (blocks::OAK_LEAVES, blocks::GLASS, [0, 12, 0]),
            (blocks::GLASS, blocks::OAK_LEAVES, [0, 12, 0]),
            (blocks::STONE, blocks::GLASS, [6, 5, 0]),
            (blocks::GLASS, blocks::STONE, [6, 5, 0]),
            (blocks::STONE, blocks::WATER, [6, 0, 5]),
            (blocks::STONE, blocks::OAK_LEAVES, [6, 5, 0]),
            (blocks::OAK_LEAVES, blocks::STONE, [6, 5, 0]),
        ] {
            let mut p = empty();
            p[padded_index(3, 3, 3)] = a;
            p[padded_index(4, 3, 3)] = b;
            let mut out = Vec::new();
            assert_eq!(mesh_section_layers(&p, None, &mut out), expected);
            assert_eq!(
                out.len(),
                expected.iter().sum::<u32>() as usize * WORDS_PER_QUAD
            );
            // Same culling rules across a section boundary.
            p[padded_index(3, 3, 3)] = blocks::AIR;
            p[padded_index(4, 3, 3)] = blocks::AIR;
            p[padded_index(15, 3, 3)] = a;
            p[padded_index(16, 3, 3)] = b;
            out.clear();
            let count = if blocks::occludes(b) || expected.iter().sum::<u32>() == 10 {
                5
            } else {
                6
            };
            assert_eq!(mesh_section(&p, &mut out), count);
        }
        let mut p = empty();
        for (x, state) in [
            (2, blocks::WATER),
            (5, blocks::OAK_LEAVES),
            (8, blocks::STONE),
        ] {
            p[padded_index(x, 3, 3)] = state;
        }
        let mut out = Vec::new();
        assert_eq!(mesh_section_layers(&p, None, &mut out), [6, 6, 6]);
        for (quads, state) in out
            .chunks(48)
            .zip([blocks::STONE, blocks::OAK_LEAVES, blocks::WATER])
        {
            for &[position, material] in quads.as_chunks::<2>().0 {
                let face = ((position >> 27) & 7) as usize;
                assert_eq!(material & 4095, u32::from(blocks::info(state).tex[face]));
            }
        }
    }

    #[test]
    fn adjacent_leaves_have_no_internal_faces_in_any_direction() {
        for axis in 0..3 {
            let mut p = empty();
            let a = [5, 5, 5];
            let mut b = a;
            b[axis] += 1;
            for [x, y, z] in [a, b] {
                p[padded_index(x, y, z)] = blocks::OAK_LEAVES;
            }
            let mut out = Vec::new();
            assert_eq!(mesh_section_layers(&p, None, &mut out), [0, 10, 0]);
            let internal_faces = decode(&out)
                .iter()
                .filter(|quad| quad.iter().all(|v| v.pos[axis] == b[axis]))
                .count();
            assert_eq!(internal_faces, 0, "axis={axis}");
        }
    }

    #[test]
    fn paired_leaves_use_dense_texture_on_the_two_end_faces() {
        for neighbor in [blocks::OAK_LEAVES, blocks::PLACED_OAK_LEAVES] {
            for axis in 0..3 {
                let mut p = empty();
                let mut b = [5, 5, 5];
                b[axis] += 1;
                p[padded_index(5, 5, 5)] = blocks::OAK_LEAVES;
                p[padded_index(b[0], b[1], b[2])] = neighbor;
                let mut out = Vec::new();
                assert_eq!(mesh_section_layers(&p, None, &mut out), [0, 10, 0]);
                let mut end_faces = 0;
                for quad in decode(&out) {
                    let normal = FACES[quad[0].face].normal[axis];
                    let texture = if normal == 0 {
                        "oak_leaves"
                    } else {
                        end_faces += 1;
                        let end = if normal < 0 { 5 } else { 7 };
                        assert!(quad.iter().all(|v| v.pos[axis] == end));
                        "oak_leaves_dense"
                    };
                    for v in quad {
                        assert_eq!(blocks::TEXTURES[v.layer as usize], texture);
                        assert!(v.tint);
                    }
                }
                assert_eq!(end_faces, 2);
            }
        }
    }

    #[test]
    fn mixed_leaves_cull_shared_faces_and_keep_their_own_dense_textures() {
        let mut padded = empty();
        let pair = [blocks::SPRUCE_LEAVES + 1, blocks::CHERRY_LEAVES];
        for (x, state) in [5, 6].into_iter().zip(pair) {
            padded[padded_index(x, 5, 5)] = state;
        }
        let mut out = Vec::new();
        assert_eq!(mesh_section_layers(&padded, None, &mut out), [0, 10, 0]);
        let ends: Vec<_> = decode(&out)
            .into_iter()
            .filter(|quad| FACES[quad[0].face].normal[0] != 0)
            .map(|quad| {
                let v = &quad[0];
                (blocks::TEXTURES[v.layer as usize], v.tint)
            })
            .collect();
        assert_eq!(
            ends,
            [
                ("spruce_leaves_dense", true),
                ("cherry_leaves_dense", false)
            ]
        );
    }

    #[test]
    fn leaves_without_another_leaf_behind_keep_regular_texture() {
        for leaf in [blocks::OAK_LEAVES, blocks::PLACED_OAK_LEAVES] {
            for neighbor in [blocks::AIR, blocks::OAK_LOG, blocks::STONE] {
                let mut p = empty();
                p[padded_index(5, 5, 5)] = leaf;
                p[padded_index(4, 5, 5)] = neighbor;
                let mut out = Vec::new();
                let [opaque, cutout, translucent] = mesh_section_layers(&p, None, &mut out);
                assert_eq!(cutout, if neighbor == blocks::AIR { 6 } else { 5 });
                assert_eq!(translucent, 0);
                let quads = decode(&out[opaque as usize * WORDS_PER_QUAD..]);
                assert!(quads.iter().any(|quad| quad[0].face == EAST));
                for v in quads.iter().flatten() {
                    assert_eq!(blocks::TEXTURES[v.layer as usize], "oak_leaves");
                }
            }
        }
    }

    #[test]
    fn transparent_solids_do_not_occlude_ao_or_light_samples() {
        for state in [blocks::GLASS, blocks::OAK_LEAVES, blocks::WATER] {
            let mut p = empty();
            p[padded_index(5, 5, 5)] = blocks::STONE;
            p[padded_index(4, 6, 4)] = state;
            let mut sky = vec![15; PADDED_LEN];
            sky[padded_index(4, 6, 4)] = 3;
            let block = vec![0; PADDED_LEN];
            let mut out = Vec::new();
            mesh_section_lit(&p, Some((&sky, &block)), &mut out);
            let v = out
                .chunks(2)
                .find(|v| {
                    v[0] & 511 == 5 * 16
                        && (v[0] >> 9) & 511 == 6 * 16
                        && (v[0] >> 18) & 511 == 5 * 16
                        && (v[0] >> 27) & 7 == UP as u32
                })
                .unwrap();
            assert_eq!((v[0] >> 30) & 3, 3);
            assert_eq!((v[1] >> 13) & 15, 12);
        }
        // Glass fully enclosed by opaque cubes has no faces of its own.
        let mut p = vec![blocks::STONE; PADDED_LEN];
        p[padded_index(5, 5, 5)] = blocks::GLASS;
        let mut out = Vec::new();
        mesh_section(&p, &mut out);
        let glass: Vec<_> = out.chunks(2).filter(|v| v[1] & 4095 == 12).collect();
        assert!(glass.is_empty());
        assert_eq!(mesh_section_layers(&p, None, &mut Vec::new())[1], 0);
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    struct V {
        pos: [i32; 3],
        face: usize,
        ao: u32,
        uv: (u32, u32),
        layer: u32,
        tint: bool,
    }

    fn decode(out: &[u32]) -> Vec<[V; 4]> {
        out.chunks(8)
            .map(|q| {
                let v = |i: usize| {
                    let (a, b) = (q[i * 2], q[i * 2 + 1]);
                    V {
                        pos: [
                            (a & 511) as i32 / 16,
                            ((a >> 9) & 511) as i32 / 16,
                            ((a >> 18) & 511) as i32 / 16,
                        ],
                        face: ((a >> 27) & 7) as usize,
                        ao: (a >> 30) & 3,
                        uv: (((b >> 21) & 31) / 16, ((b >> 26) & 31) / 16),
                        layer: b & 0xFFF,
                        tint: (b >> 12) & 1 == 1,
                    }
                };
                [v(0), v(1), v(2), v(3)]
            })
            .collect()
    }

    fn sub(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    fn cross(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    #[test]
    fn smooth_light_averages_outside_cells_and_excludes_opaque_samples() {
        let mut p = empty();
        p[padded_index(5, 5, 5)] = blocks::STONE;
        let mut sky = vec![15; PADDED_LEN];
        let mut block = vec![0; PADDED_LEN];
        let mut out = Vec::new();
        mesh_section_lit(&p, Some((&sky, &block)), &mut out);
        assert!(out.chunks(2).all(|v| (v[1] >> 13) & 15 == 15));
        // Lower x/z vertex on the top face touches these four exterior cells.
        for (x, z, v) in [(5, 5, 12), (4, 5, 8), (5, 4, 4), (4, 4, 0)] {
            sky[padded_index(x, 6, z)] = v;
            block[padded_index(x, 6, z)] = 15 - v;
        }
        let vertex = |out: &[u32]| -> u32 {
            out.chunks(2)
                .find(|v| {
                    v[0] & 511 == 5 * 16
                        && (v[0] >> 9) & 511 == 6 * 16
                        && (v[0] >> 18) & 511 == 5 * 16
                        && (v[0] >> 27) & 7 == UP as u32
                })
                .unwrap()[1]
        };
        out.clear();
        mesh_section_lit(&p, Some((&sky, &block)), &mut out);
        assert_eq!((vertex(&out) >> 13) & 15, 6);
        assert_eq!((vertex(&out) >> 17) & 15, 9);
        p[padded_index(4, 6, 4)] = blocks::STONE;
        out.clear();
        mesh_section_lit(&p, Some((&sky, &block)), &mut out);
        assert_eq!((vertex(&out) >> 13) & 15, 8);
        assert_eq!((vertex(&out) >> 17) & 15, 7);
        // Adjacent to a lamp, a lit exterior face keeps block light at night.
        p[padded_index(4, 6, 4)] = blocks::LAMP_BLOCK;
        sky.fill(0);
        block.fill(14);
        out.clear();
        mesh_section_lit(&p, Some((&sky, &block)), &mut out);
        assert_eq!((vertex(&out) >> 13) & 15, 0);
        assert_eq!((vertex(&out) >> 17) & 15, 14);
    }

    #[test]
    fn lone_block_has_six_outward_facing_fully_lit_quads() {
        let mut p = empty();
        p[padded_index(5, 6, 7)] = blocks::GRASS_BLOCK;
        let mut out = Vec::new();
        assert_eq!(mesh_section(&p, &mut out), 6);
        let quads = decode(&out);
        let mut faces_seen = [false; 6];
        for q in &quads {
            let f = q[0].face;
            faces_seen[f] = true;
            // Both triangles (0,1,2) and (0,2,3) wind counter-clockwise around the outward normal.
            for tri in [[0, 1, 2], [0, 2, 3]] {
                let n = cross(
                    sub(q[tri[1]].pos, q[tri[0]].pos),
                    sub(q[tri[2]].pos, q[tri[0]].pos),
                );
                assert_eq!(n, FACES[f].normal, "face {f} winding");
            }
            // The four corners carry the four distinct texture corners.
            let mut uvs: Vec<_> = q.iter().map(|v| v.uv).collect();
            uvs.sort();
            assert_eq!(uvs, vec![(0, 0), (0, 1), (1, 0), (1, 1)]);
            assert!(q.iter().all(|v| v.ao == 3));
            assert!(out.chunks(2).all(|v| (v[1] >> 13) & 255 == 15));
            for v in q {
                for axis in 0..3 {
                    let base = [5, 6, 7][axis];
                    assert!(v.pos[axis] == base || v.pos[axis] == base + 1);
                }
            }
        }
        assert_eq!(faces_seen, [true; 6]);
        // Both the turf and the fringe on the side use the biome colour.
        let layer_of = |f: usize| quads.iter().find(|q| q[0].face == f).unwrap()[0];
        assert_eq!((layer_of(DOWN).layer, layer_of(DOWN).tint), (3, false));
        assert_eq!((layer_of(UP).layer, layer_of(UP).tint), (1, true));
        assert_eq!((layer_of(EAST).layer, layer_of(EAST).tint), (2, true));
    }

    #[test]
    fn side_faces_keep_the_texture_upright() {
        let mut p = empty();
        p[padded_index(0, 0, 0)] = blocks::OAK_LOG;
        let mut out = Vec::new();
        mesh_section(&p, &mut out);
        for q in decode(&out) {
            if q[0].face >= NORTH {
                for v in q {
                    // Top edge of the block (y = 1) maps to the top row of the texture (v = 0).
                    assert_eq!(v.uv.1, 1 - v.pos[1] as u32);
                }
            }
        }
    }

    #[test]
    fn workstation_cubes_put_their_front_and_caps_on_the_facing_side() {
        let cube = |state| {
            let (layers, quads) = workstation_mesh(state);
            assert_eq!(layers, [6, 0, 0]);
            std::array::from_fn::<_, 6, _>(|face| workstation_tex(&quads[face]))
        };
        for (base, fronts, top, bottom, side) in [
            (
                blocks::BLAST_FURNACE,
                ["blast_furnace_front_off", "blast_furnace_front_on"],
                "blast_furnace_top",
                "blast_furnace_top",
                "blast_furnace_side",
            ),
            (
                blocks::SMOKER,
                ["smoker_front_off", "smoker_front_on"],
                "smoker_top",
                "smoker_bottom",
                "smoker_side",
            ),
        ] {
            for face in NORTH..=EAST {
                for (lit, front) in fronts.into_iter().enumerate() {
                    let mut expected = [side; 6];
                    (expected[DOWN], expected[UP], expected[face]) = (bottom, top, front);
                    assert_eq!(cube(base + ((face - NORTH) * 2 + lit) as u16), expected);
                }
            }
        }
        for face in NORTH..=EAST {
            assert_eq!(
                cube(blocks::LOOM + (face - NORTH) as u16)[face],
                "loom_front"
            );
        }
        for (state, top, side) in [
            (
                blocks::SMITHING_TABLE,
                "smithing_table_top",
                "smithing_table_front",
            ),
            (
                blocks::FLETCHING_TABLE,
                "fletcher_table_top",
                "fletcher_table_side1",
            ),
            (
                blocks::CARTOGRAPHY_TABLE,
                "cartography_table_top",
                "cartography_table_side1",
            ),
        ] {
            let faces = cube(state);
            assert_eq!((faces[UP], faces[SOUTH]), (top, side));
        }
        for (index, face) in [UP, DOWN, NORTH, SOUTH, WEST, EAST].into_iter().enumerate() {
            for (open, lid) in ["barrel_top", "barrel_top_open"].into_iter().enumerate() {
                let mut expected = ["barrel_side"; 6];
                (expected[face], expected[face ^ 1]) = (lid, "barrel_bottom");
                assert_eq!(cube(blocks::BARREL + (index * 2 + open) as u16), expected);
            }
        }
    }

    fn workstation_mesh(state: BlockState) -> ([u32; 3], Vec<[u32; WORDS_PER_QUAD]>) {
        let mut padded = empty();
        padded[padded_index(0, 0, 0)] = state;
        let mut words = Vec::new();
        let layers = mesh_section_layers(&padded, None, &mut words);
        let (quads, remainder) = words.as_chunks();
        assert!(remainder.is_empty());
        (layers, quads.to_vec())
    }

    fn workstation_tex(quad: &[u32; WORDS_PER_QUAD]) -> &'static str {
        blocks::TEXTURES[(quad[1] & 4095) as usize]
    }

    fn workstation_height(quad: &[u32; WORDS_PER_QUAD]) -> [u32; 4] {
        std::array::from_fn(|v| (quad[v * 2] >> 9) & 511)
    }

    #[test]
    fn shaped_workstations_mesh_their_parts_and_rotate() {
        for (offset, saw_faces, wheel_faces) in [
            (0, [NORTH, SOUTH], [WEST, EAST]),
            (1, [NORTH, SOUTH], [WEST, EAST]),
            (2, [WEST, EAST], [NORTH, SOUTH]),
            (3, [WEST, EAST], [NORTH, SOUTH]),
        ] {
            let (layers, grindstone) = workstation_mesh(blocks::GRINDSTONE + offset);
            assert_eq!(layers, [0, grindstone.len() as u32, 0]);
            for name in ["dark_oak_log_side", "grindstone_pivot", "grindstone_round"] {
                assert!(grindstone.iter().any(|q| workstation_tex(q) == name));
            }
            let wheel: Vec<_> = grindstone
                .iter()
                .filter(|q| workstation_tex(q) == "grindstone_side")
                .map(|q| (q[0] >> 27) as usize & 7)
                .collect();
            assert_eq!(wheel, wheel_faces);

            let (layers, stonecutter) = workstation_mesh(blocks::STONECUTTER + offset);
            assert_eq!(layers, [0, 8, 0]);
            assert!(stonecutter.iter().any(
                |q| workstation_tex(q) == "stonecutter2_top" && workstation_height(q) == [9; 4]
            ));
            let blade: Vec<_> = stonecutter
                .iter()
                .filter(|q| workstation_tex(q) == "stonecutter2_saw")
                .collect();
            assert_eq!(
                blade
                    .iter()
                    .map(|q| (q[0] >> 27) as usize & 7)
                    .collect::<Vec<_>>(),
                saw_faces
            );
            for q in blade {
                assert_eq!(workstation_height(q).into_iter().min(), Some(9));
                assert_eq!(workstation_height(q).into_iter().max(), Some(16));
                assert!(q
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|v| (9..=16).contains(&((v[1] >> 26) & 31))));
            }

            let (_, lectern) = workstation_mesh(blocks::LECTERN + offset);
            let steps: Vec<_> = lectern
                .iter()
                .filter(|q| workstation_tex(q) == "lectern_top")
                .map(workstation_height)
                .collect();
            assert_eq!(steps, [[12; 4], [14; 4], [16; 4]]);
            let front = (NORTH + usize::from(offset)) as u32;
            assert!(lectern
                .iter()
                .filter(|q| workstation_tex(q) == "lectern_front")
                .all(|q| (q[0] >> 27) & 7 == front));
        }
        let (layers, brewing) = workstation_mesh(blocks::BREWING_STAND);
        assert_eq!(layers, [0, 10, 0]);
        assert_eq!(
            brewing
                .iter()
                .filter(|q| workstation_tex(q) == "brewing_stand")
                .count(),
            4
        );
        assert!(
            brewing
                .iter()
                .any(|q| workstation_tex(q) == "brewing_stand_base"
                    && workstation_height(q) == [2; 4])
        );
    }

    #[test]
    fn hollow_workstations_mesh_one_surface_at_each_nonempty_level() {
        for (first, max_level, inset, top) in [
            (blocks::CAULDRON, 3, 3, "cauldron_top"),
            (blocks::COMPOSTER, 8, 2, "composter_top"),
        ] {
            let cauldron = first == blocks::CAULDRON;
            for level in 0..=max_level {
                let (layers, quads) = workstation_mesh(first + level);
                let rims: Vec<_> = quads.iter().filter(|q| workstation_tex(q) == top).collect();
                assert_eq!(rims.len(), 4);
                assert!(rims.iter().all(|q| workstation_height(q) == [16; 4]));
                let contents: Vec<_> = quads
                    .iter()
                    .filter(|q| {
                        matches!(
                            workstation_tex(q),
                            "cauldron_water" | "compost" | "compost_ready"
                        )
                    })
                    .collect();
                assert_eq!(layers[2], u32::from(cauldron && level > 0));
                assert_eq!(contents.len(), usize::from(level > 0));
                if let Some(q) = contents.first() {
                    let (name, height) = if cauldron {
                        ("cauldron_water", 4 + 3 * level)
                    } else {
                        (
                            if level == 8 {
                                "compost_ready"
                            } else {
                                "compost"
                            },
                            3 + level,
                        )
                    };
                    assert_eq!(workstation_tex(q), name);
                    assert_eq!((q[0] >> 27) & 7, UP as u32);
                    assert_eq!(workstation_height(q), [u32::from(height); 4]);
                    for v in q.as_chunks::<2>().0 {
                        assert!([inset, 16 - inset].contains(&(v[0] & 511)));
                        assert!([inset, 16 - inset].contains(&((v[0] >> 18) & 511)));
                    }
                }
                if cauldron {
                    assert_eq!(
                        quads
                            .iter()
                            .filter(|q| workstation_tex(q) == "cauldron_inner")
                            .count(),
                        5
                    );
                }
            }
        }
    }

    #[test]
    fn decorations_mesh_their_boxes_and_pack_faces() {
        for state in blocks::LANTERN..blocks::BLAST_FURNACE {
            let mut padded = empty();
            padded[padded_index(8, 8, 8)] = state;
            let mut out = Vec::new();
            let cutout = state < blocks::ANVIL || blocks::is_ladder(state);
            let faces = if state < blocks::ANVIL {
                12
            } else if cutout {
                6
            } else {
                18
            };
            assert_eq!(
                mesh_section_layers(&padded, None, &mut out),
                if cutout { [0, faces, 0] } else { [faces, 0, 0] }
            );
            let mut boxes = Vec::new();
            blocks::shape_boxes(
                state,
                |_, _, _| blocks::AIR,
                blocks::ShapePurpose::Render,
                |b| boxes.push(b),
            );
            let (parts, remainder) = out.as_chunks::<{ 6 * WORDS_PER_QUAD }>();
            assert!(remainder.is_empty());
            for (part_faces, bounds) in parts.iter().zip(boxes) {
                for (face, quad) in part_faces
                    .as_chunks::<WORDS_PER_QUAD>()
                    .0
                    .iter()
                    .enumerate()
                {
                    let axis = [1, 2, 0][face / 2];
                    let plane = if face % 2 == 0 {
                        bounds.min[axis]
                    } else {
                        bounds.max[axis]
                    };
                    for vertex in quad.as_chunks::<2>().0 {
                        assert_eq!((vertex[0] >> 27) & 7, face as u32);
                        assert_eq!((vertex[0] >> (9 * axis)) & 511, 128 + u32::from(plane));
                        assert!((vertex[1] >> 21) & 31 <= 16);
                        assert!((vertex[1] >> 26) & 31 <= 16);
                    }
                }
            }
            let texture = |part: usize, face: usize| {
                blocks::TEXTURES[(out[(part * 6 + face) * WORDS_PER_QUAD + 1] & 4095) as usize]
            };
            if state < blocks::ANVIL {
                assert_eq!(texture(0, NORTH), "lantern");
                assert_eq!(texture(1, UP), "lantern");
            } else if state < blocks::BELL {
                assert_eq!(texture(0, UP), "anvil_base");
                assert_eq!(texture(2, UP), "anvil_top_damaged_0");
            } else if state < blocks::LADDER {
                assert_eq!(texture(0, SOUTH), "oak_planks");
                assert_eq!(texture(1, UP), "bell_top");
                assert_eq!(texture(1, EAST), "bell_side");
                assert_eq!(texture(2, DOWN), "bell_bottom");
            } else {
                assert_eq!(texture(0, NORTH), "ladder");
                let support = blocks::attachment_face(state).unwrap();
                let [dx, _, dz] = blocks::FACE_NORMALS[support];
                padded[padded_index(8 - dx, 8, 8 - dz)] = blocks::STONE;
                assert_eq!(mesh_section_layers(&padded, None, &mut out)[1], 5);
            }
        }
    }

    #[test]
    fn door_panels_mesh_on_the_facing_or_hinge_side() {
        let [x, y, z] = [8, 8, 8];
        for (facing, (closed, open)) in [(NORTH, WEST), (SOUTH, EAST), (WEST, SOUTH), (EAST, NORTH)]
            .into_iter()
            .enumerate()
        {
            for (opened, side) in [(false, closed), (true, open)] {
                let mut padded = empty();
                for dy in 0..=1 {
                    padded[padded_index(x, y + dy, z)] =
                        blocks::door_state(blocks::OAK_DOOR, facing, dy == 1, opened);
                }
                let mut out = Vec::new();
                assert_eq!(mesh_section_layers(&padded, None, &mut out), [0, 10, 0]);
                let axis = if side < WEST { 2 } else { 0 };
                let origin = [x, y, z][axis] as u32 * 16;
                let [outside, inside] = if side & 1 == 0 { [0, 3] } else { [16, 13] };
                let mut planes = Vec::new();
                for quad in out.as_chunks::<WORDS_PER_QUAD>().0 {
                    let face = ((quad[0] >> 27) & 7) as usize;
                    if face == side || face == side ^ 1 {
                        let plane = if face == side { outside } else { inside };
                        for vertex in quad.as_chunks::<2>().0 {
                            assert_eq!((vertex[0] >> (9 * axis)) & 511, origin + plane);
                        }
                        planes.push((face, blocks::TEXTURES[(quad[1] & 4095) as usize]));
                    }
                }
                assert_eq!(planes.len(), 4);
                for face in [side, side ^ 1] {
                    assert!(planes.contains(&(face, "door_wood_lower")));
                    assert!(planes.contains(&(face, "door_wood_upper")));
                }
            }
        }
    }

    #[test]
    fn beds_point_the_top_textures_toward_the_head_and_hide_the_join() {
        let foot = [8, 8, 8];
        for facing in 0..4 {
            let [dx, _, dz] = blocks::bed_delta(facing);
            let head = [foot[0] + dx, foot[1], foot[2] + dz];
            let mut padded = vec![blocks::AIR; 18 * 18 * 18];
            for ([x, y, z], is_head) in [(foot, false), (head, true)] {
                padded[padded_index(x, y, z)] = blocks::bed_state(facing, is_head);
            }
            let mut out = Vec::new();
            assert_eq!(mesh_section(&padded, &mut out), 10);
            let quads = decode(&out);
            for (cell, part) in [(foot, "feet"), (head, "head")] {
                let top = format!("bed_{part}_top");
                let quad = quads
                    .iter()
                    .find(|q| blocks::TEXTURES[q[0].layer as usize] == top)
                    .unwrap();
                for vertex in quad {
                    let [x, _, z] = sub(vertex.pos, cell);
                    assert_eq!(
                        vertex.uv.1,
                        match (dx, dz) {
                            (0, -1) => z,
                            (0, 1) => 1 - z,
                            (-1, 0) => x,
                            (1, 0) => 1 - x,
                            _ => unreachable!(),
                        } as u32,
                    );
                }
                let end = format!("bed_{part}_end");
                let quad = quads
                    .iter()
                    .find(|q| blocks::TEXTURES[q[0].layer as usize] == end)
                    .unwrap();
                let sign = if part == "head" { 1 } else { -1 };
                assert_eq!(FACES[quad[0].face].normal, [sign * dx, 0, sign * dz]);
            }
        }
    }

    #[test]
    fn touching_faces_are_culled_including_across_the_section_border() {
        let mut p = empty();
        p[padded_index(3, 3, 3)] = blocks::STONE;
        p[padded_index(4, 3, 3)] = blocks::STONE;
        let mut out = Vec::new();
        assert_eq!(mesh_section(&p, &mut out), 10);

        // A neighbour in the padding (outside the section) hides the face too,
        // but is not meshed itself.
        let mut p = empty();
        p[padded_index(0, 0, 0)] = blocks::STONE;
        p[padded_index(-1, 0, 0)] = blocks::STONE;
        let mut out = Vec::new();
        assert_eq!(mesh_section(&p, &mut out), 5);
        assert!(decode(&out).iter().all(|q| q[0].face != WEST));
    }

    #[test]
    fn ambient_occlusion_levels() {
        // A floor with one block standing on it: the floor's top face next to
        // the pillar gets darker corners where it touches.
        let mut p = empty();
        for z in 0..3 {
            for x in 0..3 {
                p[padded_index(x, 0, z)] = blocks::STONE;
            }
        }
        p[padded_index(1, 1, 1)] = blocks::STONE;
        let mut out = Vec::new();
        mesh_section(&p, &mut out);
        let quads = decode(&out);
        let top_at = |x: i32, z: i32| -> [V; 4] {
            *quads
                .iter()
                .find(|q| {
                    q[0].face == UP
                        && q.iter().map(|v| v.pos[0]).min() == Some(x)
                        && q.iter().map(|v| v.pos[2]).min() == Some(z)
                        && q[0].pos[1] == 1
                })
                .unwrap()
        };
        // Edge-adjacent floor tile (0,1): the two vertices on the pillar side see one solid side.
        let q = top_at(0, 1);
        for v in q {
            let expected = if v.pos[0] == 1 { 2 } else { 3 };
            assert_eq!(v.ao, expected, "{v:?}");
        }
        // Diagonal floor tile (0,0): only the shared corner vertex is darkened.
        let q = top_at(0, 0);
        for v in q {
            let expected = if v.pos[0] == 1 && v.pos[2] == 1 { 2 } else { 3 };
            assert_eq!(v.ao, expected, "{v:?}");
        }
        // The diagonal split avoids the single dark corner: triangle 0-2 edge
        // must connect the two vertices with the larger AO sum.
        assert!(q[0].ao + q[2].ao >= q[1].ao + q[3].ao);

        // An inner corner (two walls) closes fully: level 0.
        let mut p = empty();
        p[padded_index(1, 0, 1)] = blocks::STONE;
        p[padded_index(0, 1, 1)] = blocks::STONE;
        p[padded_index(1, 1, 0)] = blocks::STONE;
        let mut out = Vec::new();
        mesh_section(&p, &mut out);
        let quads = decode(&out);
        let top = quads
            .iter()
            .find(|q| q[0].face == UP && q[0].pos[1] == 1)
            .unwrap();
        let dark = top.iter().find(|v| v.pos[0] == 1 && v.pos[2] == 1).unwrap();
        assert_eq!(dark.ao, 0);
    }

    #[test]
    fn full_section_only_shows_its_shell() {
        let mut p = empty();
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    p[padded_index(x, y, z)] = blocks::STONE;
                }
            }
        }
        let mut out = Vec::new();
        assert_eq!(mesh_section(&p, &mut out), 6 * 256);
        assert_eq!(out.len(), 6 * 256 * WORDS_PER_QUAD);
    }
}
