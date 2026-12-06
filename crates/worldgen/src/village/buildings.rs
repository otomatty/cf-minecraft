use world::{blocks::*, BlockState};

use super::{dry_land, roll, Bounds, Direction, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Cottage,
    TwoStory,
    Longhouse,
    Church,
    Smithy,
    Hall,
    Farm,
    Pen,
    Warehouse,
    Stall,
    Watchtower,
}

impl Kind {
    pub(super) const ALL: [Self; 11] = [
        Self::Cottage,
        Self::TwoStory,
        Self::Longhouse,
        Self::Church,
        Self::Smithy,
        Self::Hall,
        Self::Farm,
        Self::Pen,
        Self::Warehouse,
        Self::Stall,
        Self::Watchtower,
    ];

    pub(super) fn choose(key: u64) -> Self {
        match key % 100 {
            0..=24 => Self::Cottage,
            25..=34 => Self::TwoStory,
            35..=44 => Self::Longhouse,
            45..=48 => Self::Church,
            49..=55 => Self::Smithy,
            56..=61 => Self::Hall,
            62..=78 => Self::Farm,
            79..=85 => Self::Pen,
            86..=94 => Self::Warehouse,
            _ => Self::Watchtower,
        }
    }

    pub(super) fn cap(self) -> usize {
        match self {
            Self::Church | Self::Smithy | Self::Hall | Self::Watchtower => 1,
            Self::Pen | Self::Warehouse => 2,
            Self::Stall => 3,
            _ => usize::MAX,
        }
    }
}

pub(super) struct Building {
    pub kind: Kind,
    center: [i32; 2],
    facing: Direction,
    key: u64,
}

impl Building {
    pub(super) fn new(kind: Kind, center: [i32; 2], facing: Direction, key: u64) -> Self {
        Self {
            kind,
            center,
            facing,
            key,
        }
    }

    pub(super) fn column(&self, [u, v]: [i32; 2]) -> [i32; 2] {
        self.facing
            .right()
            .offset(self.facing.offset(self.center, v), u)
    }

    pub(super) fn local_bounds(&self) -> Bounds {
        let [u, v] = match self.kind {
            // The terrain footprint of a roofed building includes its eaves.
            Kind::Cottage => [3, 3],
            Kind::TwoStory => [4, 4],
            Kind::Longhouse => [5, 3],
            Kind::Smithy => [5, 4],
            Kind::Hall => [5, 5],
            Kind::Pen => [4, 4],
            Kind::Warehouse => [2, 3],
            Kind::Stall | Kind::Watchtower => [1, 1],
            Kind::Church => return Bounds::new([-4, -10], [4, 7]),
            Kind::Farm => {
                let right = if self.key & 4 == 0 { 4 } else { 14 };
                return Bounds::new([-4, -7], [right, 6]);
            }
        };
        Bounds::new([-u, -v], [u, v])
    }

    pub(super) fn footprint(&self) -> Bounds {
        let bounds = self.local_bounds();
        Bounds::new(self.column(bounds.min), self.column(bounds.max))
    }

    fn doors(&self) -> &'static [[i32; 2]] {
        match self.kind {
            Kind::Cottage => &[[0, 2]],
            Kind::TwoStory => &[[0, 3]],
            Kind::Longhouse => &[[-2, 2], [2, 2]],
            Kind::Church => &[[0, 6]],
            Kind::Smithy => &[[-2, 3]],
            Kind::Hall => &[[0, 4]],
            Kind::Farm => &[[0, 5]],
            Kind::Warehouse => &[[0, 3]],
            Kind::Pen | Kind::Stall | Kind::Watchtower => &[],
        }
    }

    pub(super) fn steps(&self) -> impl Iterator<Item = [i32; 2]> + '_ {
        self.doors().iter().map(|&[u, v]| self.column([u, v + 1]))
    }

    fn has_raised_room(&self) -> bool {
        matches!(
            self.kind,
            Kind::Cottage | Kind::TwoStory | Kind::Longhouse | Kind::Farm
        )
    }

    fn is_eave(&self, [u, v]: [i32; 2]) -> bool {
        if self.kind == Kind::Farm {
            return u.abs() <= 3 && (0..=6).contains(&v) && (u.abs() == 3 || v == 0 || v == 6);
        }
        let bounds = self.local_bounds();
        u == bounds.min[0] || u == bounds.max[0] || v == bounds.min[1] || v == bounds.max[1]
    }

    pub(super) fn chests(&self) -> &'static [[i32; 2]] {
        match self.kind {
            Kind::Cottage => &[[0, -1]],
            Kind::TwoStory => &[[1, -2]],
            Kind::Longhouse => &[[0, -1]],
            Kind::Church => &[[2, -3]],
            Kind::Smithy => &[[-3, -1]],
            Kind::Hall => &[[-3, -3]],
            Kind::Farm => &[[1, 2]],
            Kind::Pen => &[[-2, -3]],
            Kind::Warehouse if self.key & 8 == 0 => &[[-1, -2], [0, -2], [1, -2]],
            Kind::Warehouse => &[[-1, -2], [0, -2], [1, -2], [1, 1]],
            Kind::Stall if self.key & 8 == 0 => &[[0, -1]],
            _ => &[],
        }
    }

    pub(super) fn floor(
        &self,
        plaza_y: i32,
        surface: &mut impl FnMut([i32; 2]) -> i32,
        entrance: impl Fn([i32; 2]) -> bool,
    ) -> Option<i32> {
        let bounds = self.footprint();
        let points = bounds.survey();
        let heights = points.map(&mut *surface);
        if heights.iter().any(|&y| !dry_land(y))
            || heights[1..].iter().max()? - heights[1..].iter().min()? > 8
            || points.into_iter().any(entrance)
        {
            return None;
        }
        let mut heights_at_columns: Vec<_> = bounds.columns().map(surface).collect();
        let middle = heights_at_columns.len() / 2;
        let even = heights_at_columns.len() % 2 == 0;
        let (below, upper, _) = heights_at_columns.select_nth_unstable(middle);
        // For an even number of columns use the integer mean of the middle pair.
        let floor = if even {
            (*upper + below.iter().max()?) / 2
        } else {
            *upper
        };
        ((floor - plaza_y).abs() <= 12 && heights[1..].iter().all(|&y| (y - floor).abs() <= 4))
            .then_some(floor)
    }

    pub(super) fn build(
        &self,
        floor: i32,
        style: Style,
        clip: Bounds,
        surface: &mut impl FnMut([i32; 2]) -> i32,
        emit: &mut impl FnMut([i32; 2], i32, BlockState),
    ) {
        let raised = self.has_raised_room();
        for local in self.local_bounds().columns() {
            let p = self.column(local);
            if !clip.contains(p) {
                continue;
            }
            // The room keeps its median floor height. The apron under the
            // overhang sits one block below it, exposing the raised floor.
            let grade = floor - i32::from(raised && self.is_eave(local));
            let top = surface(p);
            style.support(p, top, grade, emit);
            emit(p, grade, style.foundation);
            for y in grade + 1..=top.max(floor) + 3 {
                emit(p, y, AIR);
            }
        }

        let mut piece = Painter {
            style,
            facing: self.facing,
            put: |u, y, v, block| emit(self.column([u, v]), floor + y, block),
        };
        match self.kind {
            Kind::Cottage => {
                piece.house([2, 2], 0, 3, 2);
                piece.bed(-1, 1, -1);
                piece.set(1, 1, -1, CRAFTING_TABLE);
                piece.roof_light(0, 0, 4, 2);
            }
            Kind::TwoStory => {
                piece.house([3, 3], 0, 7, 3);
                piece.set(-2, 1, -2, FURNACE);
                piece.set(-1, 1, -2, CRAFTING_TABLE);
                for u in -2..=2 {
                    for v in -2..=2 {
                        piece.set(u, 4, v, style.wall);
                    }
                }
                for y in 1..=4 {
                    piece.set(
                        2,
                        y,
                        0,
                        LADDER + self.facing.right().opposite() as BlockState,
                    );
                }
                piece.bed(-2, 5, -2);
                piece.bed(0, 5, -2);
                piece.roof_light(0, 0, 8, 3);
                piece.set(0, 3, 0, LANTERN + 1);
            }
            Kind::Longhouse => {
                piece.house([4, 2], 0, 4, 2);
                piece.bed(-3, 1, -1);
                piece.bed(3, 1, -1);
                if self.key & 16 != 0 {
                    piece.bed(-1, 1, -1);
                }
                piece.set(1, 1, -1, BOOKSHELF);
                piece.roof_light(0, 0, 5, 2);
            }
            Kind::Church => piece.church(),
            Kind::Smithy => piece.smithy(),
            Kind::Hall => piece.hall(),
            Kind::Farm => {
                piece.house([2, 2], 3, 3, 2);
                piece.set(-1, 1, 2, CRAFTING_TABLE);
                piece.roof_light(0, 3, 4, 2);
                piece.field(0, self.key);
                if self.key & 4 != 0 {
                    piece.field(10, roll(self.key, 107));
                }
            }
            Kind::Pen => piece.pen(),
            Kind::Warehouse => piece.warehouse(),
            Kind::Stall => piece.stall(self.key),
            Kind::Watchtower => piece.watchtower(),
        }
        for &[u, v] in self.doors() {
            for upper in [false, true] {
                piece.set(
                    u,
                    1 + i32::from(upper),
                    v,
                    door_state(style.door, self.facing as usize, upper, false),
                );
            }
        }
        for &[u, v] in self.chests() {
            piece.set(u, 1, v, CHEST);
        }
        for p in self.steps().filter(|&p| clip.contains(p)) {
            let top = surface(p);
            if raised || top < floor {
                style.support(p, top, floor, emit);
                emit(p, floor, self.facing.opposite().stair(style.stairs));
            } else if top > floor {
                emit(p, floor + 1, self.facing.stair(style.stairs));
                for y in floor + 2..=top + 3 {
                    emit(p, y, AIR);
                }
            }
        }
    }
}

struct Painter<F> {
    style: Style,
    facing: Direction,
    put: F,
}

impl<F: FnMut(i32, i32, i32, BlockState)> Painter<F> {
    fn set(&mut self, u: i32, y: i32, v: i32, state: BlockState) {
        (self.put)(u, y, v, state);
    }

    fn house(&mut self, [width, depth]: [i32; 2], center: i32, height: i32, tiers: i32) {
        self.room([width, depth], center, height);
        self.hip([width + 1, depth + 1], center, height + 1, tiers);
    }

    fn room(&mut self, [width, depth]: [i32; 2], center: i32, height: i32) {
        for u in -width..=width {
            for v in -depth..=depth {
                self.set(u, 0, v + center, self.style.wall);
                let side = u.abs() == width;
                let end = v.abs() == depth;
                if side || end {
                    for y in 1..=height {
                        let window = (y == 2 || (height >= 7 && y == 6))
                            && ((side && v.abs() < depth - 1) || (end && u.abs() == 1));
                        self.set(
                            u,
                            y,
                            v + center,
                            if side && end {
                                self.style.pillar
                            } else if window {
                                GLASS
                            } else {
                                self.style.wall
                            },
                        );
                    }
                }
            }
        }
    }

    fn hip(&mut self, [width, depth]: [i32; 2], center: i32, eave: i32, tiers: i32) {
        for u in -width..=width {
            for v in -depth..=depth {
                let du = width - u.abs();
                let dv = depth - v.abs();
                let ring = du.min(dv);
                let stair_facing = if du <= dv {
                    let right = self.facing.right();
                    if u < 0 {
                        right
                    } else {
                        right.opposite()
                    }
                } else if v < 0 {
                    self.facing
                } else {
                    self.facing.opposite()
                };
                let (y, block) = if let Some(trim) = self.style.flat_roof {
                    (eave, if ring == 0 { trim } else { self.style.wall })
                } else if ring < tiers {
                    (eave + ring, stair_facing.stair(self.style.stairs))
                } else {
                    (eave + tiers, self.style.slab)
                };
                // The high half of each stair meets the next tier above its inner edge.
                self.set(u, y, v + center, block);
            }
        }
    }

    fn roof_light(&mut self, u: i32, v: i32, eave: i32, tiers: i32) {
        let rise = if self.style.flat_roof.is_some() {
            0
        } else {
            tiers
        };
        self.set(u, eave + rise - 1, v, LANTERN + 1);
    }

    fn bed(&mut self, u: i32, y: i32, head_v: i32) {
        let facing = self.facing.opposite() as usize;
        self.set(u, y, head_v, bed_state(facing, true));
        self.set(u, y, head_v + 1, bed_state(facing, false));
    }

    fn church(&mut self) {
        self.room([3, 5], 1, 5);
        for u in -4_i32..=4 {
            let rise = 4 - u.abs();
            let right = self.facing.right();
            let stairs = if u < 0 { right } else { right.opposite() };
            for v in -5..=7 {
                if v == -4 || v == 6 {
                    for y in 6..6 + rise {
                        self.set(u, y, v, self.style.wall);
                    }
                }
                self.set(
                    u,
                    6 + rise,
                    v,
                    if u == 0 {
                        self.style.wall
                    } else {
                        stairs.stair(self.style.stairs)
                    },
                );
            }
        }
        for u in [-2, 2] {
            for v in [-1, 1, 3] {
                self.set(u, 1, v, self.facing.stair(self.style.stairs));
            }
        }
        for u in -1..=1 {
            self.set(u, 1, -3, self.style.slab);
        }
        self.set(0, 2, -3, LANTERN);
        for u in -2_i32..=2 {
            for v in -10..=-6 {
                self.set(u, 9, v, self.style.foundation);
                self.set(u, 13, v, self.style.slab);
                if u.abs() == 2 && (v == -10 || v == -6) {
                    for y in 1..=12 {
                        self.set(u, y, v, self.style.pillar);
                    }
                } else if u.abs() == 2 || v == -10 || v == -6 {
                    for y in 1..=8 {
                        self.set(u, y, v, if y == 5 { GLASS } else { self.style.foundation });
                    }
                }
            }
        }
        for y in 1..=3 {
            for v in -6..=-4 {
                self.set(0, y, v, AIR);
            }
            for u in [-1, 1] {
                self.set(u, y, -5, self.style.foundation);
            }
        }
        self.set(0, 4, -5, self.style.foundation);
        self.set(0, 10, -8, BELL + self.axis());
        self.set(-1, 12, -8, LANTERN + 1);
        self.set(1, 12, -8, LANTERN + 1);
    }

    fn axis(&self) -> BlockState {
        BlockState::from(matches!(self.facing, Direction::East | Direction::West))
    }

    fn smithy(&mut self) {
        self.house([4, 3], 0, 4, 2);
        for v in -2..=3 {
            for y in 1..=3 {
                self.set(4, y, v, AIR);
                if v == 3 {
                    self.set(3, y, v, AIR);
                }
            }
        }
        for u in 0..=2 {
            for v in -3..=-1 {
                self.set(u, 0, v, STONE_BRICKS);
                self.set(
                    u,
                    1,
                    v,
                    if u == 1 && v == -2 {
                        LAVA
                    } else {
                        STONE_BRICKS
                    },
                );
            }
        }
        self.set(-3, 1, -2, FURNACE);
        self.set(-2, 1, -2, FURNACE);
        self.set(2, 1, 1, ANVIL + self.axis());
        self.roof_light(2, 0, 5, 2);
    }

    fn hall(&mut self) {
        self.house([4, 4], 0, 5, 3);
        for u in -2..=2 {
            self.set(u, 1, -3, BOOKSHELF);
            self.set(u, 1, 0, self.style.slab);
            self.set(u, 1, -1, self.facing.stair(self.style.stairs));
            self.set(u, 1, 1, self.facing.opposite().stair(self.style.stairs));
        }
        self.roof_light(0, 0, 6, 3);
    }

    fn field(&mut self, center: i32, key: u64) {
        let (crop, stages) =
            [(WHEAT, 8), (CARROTS, 4), (POTATOES, 4), (BEETROOTS, 4)][(key % 4) as usize];
        for u in -4_i32..=4 {
            for v in -7..=-1 {
                let edge = u.abs() == 4 || v == -7 || v == -1;
                let state = if edge {
                    self.style.pillar
                } else if u == 0 {
                    WATER
                } else {
                    MOIST_FARMLAND
                };
                self.set(u + center, 0, v, state);
                if !edge && u != 0 {
                    self.set(
                        u + center,
                        1,
                        v,
                        crop + (roll(key, (u + 5) as u64) % stages) as BlockState,
                    );
                }
            }
        }
    }

    fn pen(&mut self) {
        for u in -4_i32..=4 {
            for v in -4_i32..=4 {
                self.set(
                    u,
                    0,
                    v,
                    if u.abs() == 4 || v.abs() == 4 {
                        self.style.foundation
                    } else {
                        GRASS_BLOCK
                    },
                );
                if (u.abs() == 4 || v.abs() == 4) && !(v == 4 && u == 0) {
                    self.set(u, 1, v, OAK_FENCE);
                }
            }
        }
        for u in -3_i32..=3 {
            for v in -3..=-1 {
                self.set(u, 4, v, self.style.slab);
                if u.abs() == 3 && v != -2 {
                    for y in 1..=3 {
                        self.set(u, y, v, self.style.pillar);
                    }
                }
            }
        }
        for u in -2..=2 {
            self.set(u, 0, -2, if u == 0 { WATER } else { MOIST_FARMLAND });
            if u != 0 {
                self.set(u, 1, -2, RIPE_WHEAT);
            }
        }
    }

    fn warehouse(&mut self) {
        for u in -2_i32..=2 {
            for v in -3_i32..=3 {
                for y in 1..=3 {
                    if u.abs() == 2 || v.abs() == 3 {
                        self.set(u, y, v, self.style.foundation);
                    }
                }
                self.set(u, 4, v, COBBLESTONE_SLAB);
            }
        }
        self.set(0, 2, -3, GLASS);
        self.set(0, 3, 0, LANTERN + 1);
    }

    fn stall(&mut self, key: u64) {
        let wool = [RED_WOOL, BLUE_WOOL, YELLOW_WOOL, PINK_WOOL, GREEN_WOOL][(key % 5) as usize];
        for u in -1_i32..=1 {
            for v in -1_i32..=1 {
                self.set(u, 3, v, if u == 0 { WHITE_WOOL } else { wool });
                if u.abs() == 1 && v.abs() == 1 {
                    self.set(u, 1, v, OAK_FENCE);
                    self.set(u, 2, v, OAK_FENCE);
                }
            }
        }
        if key & 8 != 0 {
            self.set(0, 1, -1, self.style.slab);
        }
    }

    fn watchtower(&mut self) {
        for u in -1_i32..=1 {
            for v in -1_i32..=1 {
                if u.abs() == 1 && v.abs() == 1 || u == 0 && v == -1 {
                    for y in 1..=8 {
                        self.set(u, y, v, self.style.pillar);
                    }
                }
                if u != 0 || v != 0 {
                    self.set(u, 8, v, self.style.wall);
                }
                if u.abs() == 1 || v == -1 {
                    self.set(u, 9, v, OAK_FENCE);
                }
            }
        }
        for y in 1..=8 {
            self.set(0, y, 0, LADDER + self.facing as BlockState);
        }
        self.set(0, 9, 1, LANTERN);
    }
}
