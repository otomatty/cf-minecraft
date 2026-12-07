use world::{blocks::*, BlockState};

use super::{dry_land, roll, Bounds, Direction, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Cottage,
    MediumHouse,
    LargeHouse,
    Armorer,
    Weaponsmith,
    Toolsmith,
    Butcher,
    Cartographer,
    Fletcher,
    Library,
    Mason,
    Tannery,
    FishingHut,
    Shepherd,
    Farmhouse,
    Hall,
    Church,
    SmallField,
    LargeField,
    Pen,
    Stable,
    FlowerBed,
    Fountain,
    Warehouse,
    Stall,
    Watchtower,
}

impl Kind {
    pub(super) const ALL: [Self; 26] = [
        Self::Cottage,
        Self::MediumHouse,
        Self::LargeHouse,
        Self::Armorer,
        Self::Weaponsmith,
        Self::Toolsmith,
        Self::Butcher,
        Self::Cartographer,
        Self::Fletcher,
        Self::Library,
        Self::Mason,
        Self::Tannery,
        Self::FishingHut,
        Self::Shepherd,
        Self::Farmhouse,
        Self::Hall,
        Self::Church,
        Self::SmallField,
        Self::LargeField,
        Self::Pen,
        Self::Stable,
        Self::FlowerBed,
        Self::Fountain,
        Self::Warehouse,
        Self::Stall,
        Self::Watchtower,
    ];

    pub(super) const WORKPLACES: [Self; 12] = [
        Self::Armorer,
        Self::Weaponsmith,
        Self::Toolsmith,
        Self::Butcher,
        Self::Cartographer,
        Self::Fletcher,
        Self::Library,
        Self::Mason,
        Self::Tannery,
        Self::FishingHut,
        Self::Shepherd,
        Self::Farmhouse,
    ];

    pub(super) fn choose(key: u64) -> Self {
        match key % 100 {
            0..=30 => Self::Cottage,
            31..=46 => Self::MediumHouse,
            47..=53 => Self::LargeHouse,
            54..=63 => Self::SmallField,
            64..=69 => Self::LargeField,
            70..=75 => Self::Pen,
            76..=80 => Self::Stable,
            81..=86 => Self::FlowerBed,
            87..=89 => Self::Fountain,
            90..=95 => Self::Warehouse,
            _ => Self::Watchtower,
        }
    }

    pub(super) fn cap(self) -> usize {
        match self {
            Self::Church | Self::Hall | Self::Stable | Self::Fountain | Self::Watchtower => 1,
            Self::LargeHouse | Self::Pen | Self::Warehouse => 2,
            Self::Stall => 3,
            _ if self.workshop().is_some() => 1,
            _ => usize::MAX,
        }
    }

    fn workshop(self) -> Option<Workshop> {
        // Half dimensions of the room, wall height, roof tiers, front door offset,
        // and the workbench and fittings on the inside of the room.
        let (room, height, tiers, door, bench, fittings): (_, _, _, _, _, &[_]) = match self {
            Self::Armorer => (
                [3, 2],
                4,
                2,
                -1,
                ([-2, -1], BLAST_FURNACE),
                &[([1, 1, -1], IRON_BLOCK), ([2, 1, 0], STONE_BRICKS)],
            ),
            Self::Weaponsmith => (
                [4, 2],
                3,
                2,
                2,
                ([-3, -1], GRINDSTONE),
                &[([0, 1, -1], ANVIL), ([-3, 1, 0], COBBLESTONE)],
            ),
            Self::Toolsmith => (
                [2, 3],
                4,
                2,
                0,
                ([-1, -2], SMITHING_TABLE),
                &[([1, 1, -2], CRAFTING_TABLE), ([1, 1, 0], OAK_PLANKS)],
            ),
            Self::Butcher => (
                [3, 3],
                3,
                2,
                1,
                ([-2, -2], SMOKER),
                &[
                    ([2, 1, -2], WHITE_WOOL),
                    ([2, 1, -1], WHITE_WOOL),
                    ([0, 1, -2], CRAFTING_TABLE),
                ],
            ),
            Self::Cartographer => (
                [2, 2],
                4,
                2,
                -1,
                ([-1, -1], CARTOGRAPHY_TABLE),
                &[([1, 1, -1], BOOKSHELF), ([1, 2, -1], BOOKSHELF)],
            ),
            Self::Fletcher => (
                [4, 2],
                4,
                3,
                -2,
                ([-3, -1], FLETCHING_TABLE),
                &[([2, 1, -1], OAK_FENCE), ([3, 1, -1], OAK_PLANKS)],
            ),
            Self::Library => (
                [4, 3],
                5,
                3,
                0,
                ([0, -1], LECTERN),
                &[
                    ([-3, 1, -2], BOOKSHELF),
                    ([-3, 2, -2], BOOKSHELF),
                    ([-2, 1, -2], BOOKSHELF),
                    ([2, 1, -2], BOOKSHELF),
                    ([3, 1, -2], BOOKSHELF),
                ],
            ),
            Self::Mason => (
                [4, 3],
                3,
                2,
                -2,
                ([-3, -2], STONECUTTER),
                &[
                    ([2, 1, -2], STONE_BRICKS),
                    ([3, 1, -2], SMOOTH_STONE),
                    ([3, 2, -2], CHISELED_STONE_BRICKS),
                ],
            ),
            Self::Tannery => (
                [3, 3],
                4,
                3,
                -1,
                ([-2, 0], CAULDRON + 2),
                &[([2, 1, -2], BROWN_WOOL), ([2, 2, -2], OAK_FENCE)],
            ),
            Self::FishingHut => (
                [2, 3],
                3,
                2,
                1,
                ([1, -2], BARREL),
                &[
                    ([-1, 1, -2], OAK_FENCE),
                    ([-1, 2, -2], OAK_FENCE),
                    ([1, 1, 0], OAK_SLAB),
                ],
            ),
            Self::Shepherd => (
                [3, 2],
                3,
                2,
                -1,
                ([-2, -1], LOOM),
                &[
                    ([1, 1, -1], WHITE_WOOL),
                    ([2, 1, -1], BLUE_WOOL),
                    ([2, 2, -1], YELLOW_WOOL),
                ],
            ),
            Self::Farmhouse => (
                [2, 2],
                3,
                2,
                0,
                ([-1, -1], COMPOSTER),
                &[([1, 1, 0], CRAFTING_TABLE)],
            ),
            _ => return None,
        };
        Some(Workshop {
            room,
            height,
            tiers,
            door,
            bench,
            fittings,
        })
    }

    #[cfg(test)]
    pub(super) fn job_block(self) -> Option<BlockState> {
        self.workshop()
            .map(|workshop| workshop.bench.1)
            .or_else(|| (self == Self::Church).then_some(BREWING_STAND))
    }
}

struct Workshop {
    room: [i32; 2],
    height: i32,
    tiers: i32,
    door: i32,
    bench: ([i32; 2], BlockState),
    fittings: &'static [([i32; 3], BlockState)],
}

pub(super) struct Bed {
    // Local head block and the adjacent clear floor space for the villager.
    pub head: [i32; 3],
    pub spawn: [i32; 2],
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
        if let Some(shop) = self.kind.workshop() {
            let [u, v] = shop.room;
            let bounds = Bounds::new([-u - 1, -v - 1], [u + 1, v + 1]);
            return if self.kind == Kind::Farmhouse {
                Bounds::new([-3, -9], bounds.max)
            } else {
                bounds
            };
        }
        let [u, v] = match self.kind {
            Kind::Cottage => [3, 3],
            Kind::MediumHouse => [5, 3],
            Kind::LargeHouse => [4, 4],
            Kind::Hall => [3, 3],
            Kind::SmallField => [3, 2],
            Kind::LargeField => [5, 3],
            Kind::Pen => [4, 4],
            Kind::Stable => [4, 3],
            Kind::FlowerBed | Kind::Warehouse => [2, 3],
            Kind::Fountain => [2, 2],
            Kind::Stall | Kind::Watchtower => [1, 1],
            Kind::Church => return Bounds::new([-4, -10], [4, 7]),
            _ => unreachable!(),
        };
        Bounds::new([-u, -v], [u, v])
    }

    pub(super) fn footprint(&self) -> Bounds {
        let bounds = self.local_bounds();
        Bounds::new(self.column(bounds.min), self.column(bounds.max))
    }

    fn door(&self) -> Option<[i32; 2]> {
        if let Some(shop) = self.kind.workshop() {
            return Some([shop.door, shop.room[1]]);
        }
        match self.kind {
            Kind::Cottage | Kind::MediumHouse | Kind::Hall => Some([0, 2]),
            Kind::LargeHouse | Kind::Warehouse => Some([0, 3]),
            Kind::Church => Some([0, 6]),
            _ => None,
        }
    }

    pub(super) fn door_column(&self) -> Option<[i32; 2]> {
        self.door().map(|p| self.column(p))
    }

    pub(super) fn steps(&self) -> impl Iterator<Item = [i32; 2]> + '_ {
        self.door()
            .into_iter()
            .map(|[u, v]| self.column([u, v + 1]))
    }

    pub(super) fn beds(&self) -> impl Iterator<Item = Bed> {
        let layout: &[_] = match self.kind {
            Kind::Cottage => &[([-1, 1, -1], [-1, 1])],
            Kind::MediumHouse => &[([-3, 1, -1], [-3, 1]), ([3, 1, -1], [3, 1])],
            Kind::LargeHouse if self.key & 16 == 0 => &[
                ([-2, 1, -2], [-2, 0]),
                ([-2, 5, -2], [-2, 0]),
                ([0, 5, -2], [0, 0]),
            ],
            Kind::LargeHouse => &[
                ([-2, 1, -2], [-2, 0]),
                ([-2, 5, -2], [-2, 0]),
                ([0, 5, -2], [0, 0]),
                ([2, 5, -2], [2, 1]),
            ],
            _ => &[],
        };
        layout.iter().map(|&(head, spawn)| Bed { head, spawn })
    }

    // Keep the initial occupants and the door in the same saved chunk.
    pub(super) fn spawns_in_door_chunk(&self, [x, z]: [i32; 2]) -> bool {
        let chunk = |[dx, dz]: [i32; 2]| [(x + dx) >> 4, (z + dz) >> 4];
        let door = self.door_column().map(chunk);
        self.beds()
            .all(|bed| Some(chunk(self.column(bed.spawn))) == door)
    }

    fn has_raised_room(&self) -> bool {
        self.kind.workshop().is_some()
            || matches!(
                self.kind,
                Kind::Cottage | Kind::MediumHouse | Kind::LargeHouse
            )
    }

    fn is_eave(&self, [u, v]: [i32; 2]) -> bool {
        let bounds = if self.kind == Kind::Farmhouse {
            Bounds::square([0, 0], 3)
        } else {
            self.local_bounds()
        };
        bounds.contains([u, v])
            && (u == bounds.min[0]
                || u == bounds.max[0]
                || v == bounds.min[1]
                || v == bounds.max[1])
    }

    pub(super) fn chests(&self) -> &'static [[i32; 2]] {
        match self.kind {
            Kind::Cottage => &[[0, -1]],
            Kind::LargeHouse => &[[1, -2]],
            Kind::MediumHouse => &[[-1, -1]],
            Kind::Church => &[[2, -3]],
            Kind::Armorer
            | Kind::Weaponsmith
            | Kind::Toolsmith
            | Kind::Butcher
            | Kind::Cartographer
            | Kind::Fletcher
            | Kind::Library
            | Kind::Mason
            | Kind::Tannery
            | Kind::FishingHut
            | Kind::Shepherd
            | Kind::Farmhouse => &[[0, 0]],
            Kind::Hall => &[[-1, -1]],
            Kind::Pen | Kind::Stable => &[[-2, -2]],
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
    ) -> Option<i32> {
        let bounds = self.footprint();
        let points = bounds.survey();
        let heights = points.map(&mut *surface);
        if heights.iter().any(|&y| !dry_land(y))
            || heights[1..].iter().max()? - heights[1..].iter().min()? > 8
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
        if (floor - plaza_y).abs() > 12 || heights[1..].iter().any(|&y| (y - floor).abs() > 4) {
            return None;
        }
        // The hall's leveled apron meets the plaza directly.
        Some(if self.kind == Kind::Hall {
            floor.clamp(plaza_y - 1, plaza_y + 1)
        } else {
            floor
        })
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
            let clearance = if self.kind == Kind::LargeHouse { 7 } else { 3 };
            for y in grade + 1..=(top + 3).max(floor + clearance) {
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
                piece.set(1, 1, -1, CRAFTING_TABLE);
                piece.roof_light(0, 0, 4, 2);
            }
            Kind::MediumHouse => {
                piece.house([4, 2], 0, 4, 2);
                // An opening at the front connects the hearth room and the bedroom.
                for v in -1..=1 {
                    for y in 1..=4 {
                        if v != 1 || y > 2 {
                            piece.set(0, y, v, style.wall);
                        }
                    }
                }
                piece.set(2, 1, -1, FURNACE);
                piece.roof_light(-2, 0, 5, 2);
                piece.roof_light(2, 0, 5, 2);
            }
            Kind::LargeHouse => {
                piece.house([3, 3], 0, 7, 3);
                piece.set(0, 1, -2, FURNACE);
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
                piece.roof_light(0, 0, 8, 3);
                piece.set(0, 3, 0, LANTERN + 1);
            }
            Kind::Church => piece.church(),
            Kind::Hall => piece.hall(),
            Kind::SmallField => piece.field(self.local_bounds(), self.key),
            Kind::LargeField => piece.field(self.local_bounds(), self.key),
            Kind::Pen => piece.pen(),
            Kind::Stable => piece.stable(),
            Kind::FlowerBed => piece.flower_bed(self.key),
            Kind::Fountain => piece.fountain(),
            Kind::Warehouse => piece.warehouse(),
            Kind::Stall => piece.stall(self.key),
            Kind::Watchtower => piece.watchtower(),
            kind => {
                piece.workshop(&kind.workshop().unwrap(), kind);
                if kind == Kind::Farmhouse {
                    piece.field(Bounds::new([-3, -9], [3, -4]), self.key);
                }
            }
        }
        for Bed {
            head: [u, y, v], ..
        } in self.beds()
        {
            piece.bed(u, y, v);
        }
        if let Some([u, v]) = self.door() {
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
        // The hall already has a level approach across its apron.
        if self.kind == Kind::Hall {
            return;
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
        self.set(0, 1, -3, self.style.foundation);
        self.set(0, 2, -3, BREWING_STAND);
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

    fn workshop(&mut self, shop: &Workshop, kind: Kind) {
        self.house(shop.room, 0, shop.height, shop.tiers);
        let ([u, v], state) = shop.bench;
        let rotation = self.facing as BlockState;
        let state = match state {
            BLAST_FURNACE | SMOKER => state + rotation * 2,
            GRINDSTONE | STONECUTTER | LOOM | LECTERN => state + rotation,
            _ => state,
        };
        self.set(u, 1, v, state);
        for &([u, y, v], state) in shop.fittings {
            self.set(
                u,
                y,
                v,
                if state == ANVIL {
                    ANVIL + self.axis()
                } else {
                    state
                },
            );
        }
        let [width, depth] = shop.room;
        match kind {
            Kind::Armorer | Kind::Butcher => {
                // A chimney rises out of the back slope above the furnace.
                for y in shop.height..=shop.height + shop.tiers + 2 {
                    self.set(u, y, -depth, STONE_BRICKS);
                }
            }
            Kind::Fletcher | Kind::FishingHut => {
                for y in 0..=shop.height {
                    self.set(
                        width,
                        y,
                        depth + 1,
                        if y == 0 {
                            self.style.wall
                        } else {
                            self.style.pillar
                        },
                    );
                }
            }
            Kind::Library | Kind::Cartographer => {
                for u in -1..=1 {
                    self.set(u, 3, -depth, GLASS);
                }
            }
            _ => {}
        }
        self.roof_light(0, 0, shop.height + 1, shop.tiers);
    }

    fn hall(&mut self) {
        self.house([2, 2], 0, 5, 2);
        self.set(0, 1, 0, self.style.slab);
        self.set(-1, 1, 0, self.facing.right().stair(self.style.stairs));
        self.set(
            1,
            1,
            0,
            self.facing.right().opposite().stair(self.style.stairs),
        );
        self.set(0, 1, -1, self.style.pillar);
        self.set(0, 2, -1, BELL + self.axis());
        self.roof_light(0, 0, 6, 2);
    }

    fn field(&mut self, bounds: Bounds, key: u64) {
        let (crop, stages) =
            [(WHEAT, 8), (CARROTS, 4), (POTATOES, 4), (BEETROOTS, 4)][(key % 4) as usize];
        for [u, v] in bounds.columns() {
            let edge = u == bounds.min[0]
                || u == bounds.max[0]
                || v == bounds.min[1]
                || v == bounds.max[1];
            let state = if edge {
                self.style.pillar
            } else if u == 0 {
                WATER
            } else {
                MOIST_FARMLAND
            };
            self.set(u, 0, v, state);
            if !edge && u != 0 {
                let age = roll(key, ((u + 5) * 16 + v + 9) as u64) % stages;
                self.set(u, 1, v, crop + age as BlockState);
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
    }

    fn stable(&mut self) {
        self.hip([4, 3], 0, 4, 2);
        for u in [-3, 0, 3] {
            for v in [-2, 2] {
                for y in 1..=3 {
                    self.set(u, y, v, self.style.pillar);
                }
            }
            for v in -1..=1 {
                self.set(u, 1, v, OAK_FENCE);
            }
        }
        for u in [-2, -1, 1, 2] {
            self.set(u, 1, -2, self.facing.stair(self.style.stairs));
            self.set(u, 0, -1, MOIST_FARMLAND);
            self.set(u, 1, -1, RIPE_WHEAT);
        }
        self.set(0, 3, 0, LANTERN + 1);
    }

    fn flower_bed(&mut self, key: u64) {
        for u in -2_i32..=2 {
            for v in -3_i32..=3 {
                if u.abs() == 2 || v.abs() == 3 {
                    self.set(u, 1, v, self.style.slab);
                } else {
                    self.set(u, 0, v, GRASS_BLOCK);
                    let flowers = [RED_FLOWER, YELLOW_FLOWER, OXEYE_DAISY];
                    self.set(
                        u,
                        1,
                        v,
                        flowers[(roll(key, ((u + 2) * 7 + v + 3) as u64) % 3) as usize],
                    );
                }
            }
        }
    }

    fn fountain(&mut self) {
        for u in -2_i32..=2 {
            for v in -2_i32..=2 {
                let distance = u.abs().max(v.abs());
                let state = match distance {
                    0 => self.style.pillar,
                    1 => WATER,
                    _ => self.style.foundation,
                };
                self.set(u, 1, v, state);
            }
        }
        self.set(0, 2, 0, self.style.slab);
        self.set(0, 3, 0, LANTERN);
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
