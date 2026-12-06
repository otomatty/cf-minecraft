use super::{buildings::Kind, roll, Bounds, Building, Direction, EXTENTS};
use world::village_professions::PROFESSIONS;

pub(super) struct Layout {
    pub plaza: Bounds,
    pub well: bool,
    pub roads: Vec<[i32; 2]>,
    pub lots: Vec<Building>,
    pub lamps: Vec<[i32; 2]>,
    pub viable: bool,
    hall_buffer: Option<Bounds>,
    #[cfg(test)]
    pub trunks: usize,
}

struct Occupancy {
    extent: i32,
    side: usize,
    occupied: Vec<bool>,
}

impl Occupancy {
    fn new(extent: i32) -> Self {
        let side = (2 * extent + 1) as usize;
        Self {
            extent,
            side,
            occupied: vec![false; side * side],
        }
    }

    fn index(&self, [x, z]: [i32; 2]) -> usize {
        (z + self.extent) as usize * self.side + (x + self.extent) as usize
    }

    fn insert(&mut self, p: [i32; 2]) -> bool {
        let index = self.index(p);
        !std::mem::replace(&mut self.occupied[index], true)
    }

    fn accepts(&self, building: &Building) -> bool {
        let padded = building.footprint().expanded(1);
        let range = Bounds::square([0, 0], self.extent);
        range.contains(padded.min)
            && range.contains(padded.max)
            && padded.columns().all(|p| !self.occupied[self.index(p)])
    }

    fn reserve(&mut self, building: &Building) {
        for p in building.footprint().columns().chain(building.steps()) {
            self.insert(p);
        }
    }
}

struct Draw {
    key: u64,
    next: u64,
}

impl Draw {
    fn next(&mut self) -> u64 {
        let value = roll(self.key, self.next);
        self.next += 1;
        value
    }
}

fn weighted_order<const N: usize>(
    mut weights: [u32; N],
    mut draw: impl FnMut() -> u64,
) -> [usize; N] {
    let mut total: u64 = weights.iter().map(|&weight| u64::from(weight)).sum();
    std::array::from_fn(|_| {
        let mut ticket = draw() % total;
        let index = weights
            .iter()
            .position(|&weight| {
                let weight = u64::from(weight);
                if ticket < weight {
                    return true;
                }
                ticket -= weight;
                false
            })
            .unwrap();
        total -= u64::from(std::mem::take(&mut weights[index]));
        index
    })
}

// Clockwise headings from north, including the four diagonal headings.
const HEADINGS: [[i32; 2]; 8] = [
    [0, -1],
    [1, -1],
    [1, 0],
    [1, 1],
    [0, 1],
    [-1, 1],
    [-1, 0],
    [-1, -1],
];
const OUTLETS: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];

#[derive(Clone, Copy)]
struct Site {
    pos: [i32; 2],
    side: Direction,
}

impl Layout {
    pub(super) fn new(
        size: usize,
        key: u64,
        origin: [i32; 2],
        near_water: bool,
        weights: &[u8; PROFESSIONS],
        mut level_site: impl FnMut(&Building) -> bool,
    ) -> Self {
        let extent = EXTENTS[size];
        let mut random = Draw { key, next: 12 };
        let half = 3 + (random.next() % 3) as i32;
        let plaza = Bounds::square([0, 0], half);
        let mut used = Occupancy::new(extent);
        for p in plaza.columns() {
            used.insert(p);
        }
        let trunks = 2 + size + (random.next() % 2) as usize;
        let mut layout = Self {
            plaza,
            well: random.next() & 1 == 0,
            roads: Vec::new(),
            lots: Vec::new(),
            lamps: vec![[-half, -half], [half, half]],
            hall_buffer: None,
            viable: false,
            #[cfg(test)]
            trunks,
        };
        let mut outlets = OUTLETS;
        for i in 0..outlets.len() - 1 {
            let j = i + (random.next() % (outlets.len() - i) as u64) as usize;
            outlets.swap(i, j);
        }
        let hall_key = random.next();
        let hall = outlets.into_iter().find_map(|edge| {
            (0..=half)
                .flat_map(|offset| [offset, -offset])
                .find_map(|offset| {
                    let center = edge.offset(edge.right().offset([0, 0], offset), half + 4);
                    let hall = Building::new(Kind::Hall, center, edge.opposite(), hall_key);
                    level_site(&hall).then_some((edge, hall))
                })
        });
        let hall_edge = hall.as_ref().map(|(edge, _)| *edge);
        if let Some((_, hall)) = hall {
            layout.hall_buffer = Some(hall.footprint().expanded(1));
            used.reserve(&hall);
            layout.lots.push(hall);
        }

        let road_outlets: Vec<_> = outlets
            .into_iter()
            .filter(|&edge| Some(edge) != hall_edge)
            .collect();
        let mut sites = Vec::new();
        let mut branches = Vec::new();
        for arm in 0..trunks {
            let dir = road_outlets[arm % road_outlets.len()];
            let outlet = OUTLETS.iter().position(|&d| d == dir).unwrap() * 2;
            let side_offset = if arm == 0 {
                -2
            } else if arm >= road_outlets.len() {
                2
            } else {
                0
            };
            let mut pos = dir.offset(dir.right().offset([0, 0], side_offset), half);
            let mut heading = outlet;
            let mut distance = 0;
            for _ in 0..(4 + size) {
                let length = 6 + (random.next() % 9) as i32;
                let traveled = layout.segment(
                    &mut used,
                    &mut sites,
                    &mut pos,
                    heading,
                    length,
                    &mut distance,
                    false,
                );
                if !traveled {
                    break;
                }
                let turn = [0, 0, 1, -1, 2, -2][(random.next() % 6) as usize];
                let candidate = (heading as i32 + turn).rem_euclid(8) as usize;
                let [dx, dz] = HEADINGS[candidate];
                let [ox, oz] = HEADINGS[outlet];
                // A trunk can run along its outlet edge, but does not turn back toward it.
                if dx * ox + dz * oz >= 0 {
                    heading = candidate;
                }
                let fork = random.next();
                if fork & 3 == 0 {
                    let heading = (heading + if fork & 4 == 0 { 2 } else { 6 }) % 8;
                    branches.push((pos, heading, 6 + ((fork >> 3) % 9) as i32));
                }
            }
        }
        for (mut pos, heading, length) in branches {
            layout.segment(
                &mut used, &mut sites, &mut pos, heading, length, &mut 0, true,
            );
        }

        let mut counts = [0; Kind::ALL.len()];
        let mut shops = Kind::WORKPLACES;
        // WORKPLACES follows registry order through Shepherd, then Farmhouse.
        let order =
            weighted_order::<11>(std::array::from_fn(|i| weights[i].into()), || random.next());
        for (shop, index) in shops.iter_mut().zip(order) {
            *shop = Kind::WORKPLACES[index];
        }
        // The farm supplies every village. Fishing gets priority if water is nearby.
        shops.sort_by_key(|&kind| match kind {
            Kind::Farmhouse => 0,
            Kind::FishingHut if near_water => 1,
            _ => 2,
        });
        let (min, max) = Self::workplace_range(size);
        let target = min + (random.next() % (max - min + 1) as u64) as usize;

        // Resolve the required roadside lots against terrain before reserving them.
        // Rotate the starting site so workplaces and homes spread across the roads.
        let mut place_required = |kind: Kind, used: &mut Occupancy, lots: &mut Vec<Building>| {
            let key = random.next();
            let start = (key % sites.len().max(1) as u64) as usize;
            let building = sites
                .iter()
                .cycle()
                .skip(start)
                .take(sites.len())
                .find_map(|site| {
                    site.building(kind, key, used, |lot| {
                        lot.spawns_in_door_chunk(origin) && level_site(lot)
                    })
                });
            if let Some(building) = building {
                counts[kind as usize] += 1;
                used.reserve(&building);
                lots.push(building);
                true
            } else {
                false
            }
        };
        let has_home = place_required(Kind::Cottage, &mut used, &mut layout.lots);
        let has_field = place_required(Kind::SmallField, &mut used, &mut layout.lots);
        let mut workplaces = 0;
        let mut has_farm = false;
        for kind in shops {
            if place_required(kind, &mut used, &mut layout.lots) {
                workplaces += 1;
                has_farm |= kind == Kind::Farmhouse;
                if workplaces == target {
                    break;
                }
            }
        }
        layout.viable =
            hall_edge.is_some() && has_home && has_field && has_farm && workplaces >= min;
        if !layout.viable {
            return layout;
        }
        if size > 0 {
            place_required(Kind::Church, &mut used, &mut layout.lots);
        }

        let stall_count = random.next() % 4;
        let first_edge = (random.next() % 4) as usize;
        for index in 0..stall_count {
            for offset in 0..4 {
                let edge = OUTLETS[(first_edge + index as usize + offset) % 4];
                let key = random.next();
                let lateral = if key & 1 == 0 { -half } else { half };
                let center = edge.offset(edge.right().offset([0, 0], lateral), half + 3);
                let stall = Building::new(Kind::Stall, center, edge.opposite(), key);
                if used.accepts(&stall) {
                    used.reserve(&stall);
                    layout.lots.push(stall);
                    break;
                }
            }
        }

        for site in &sites {
            let key = random.next();
            let kind = Kind::choose(key);
            let fields = counts[Kind::SmallField as usize] + counts[Kind::LargeField as usize];
            if counts[kind as usize] < kind.cap()
                && (!matches!(kind, Kind::SmallField | Kind::LargeField) || fields < 4)
            {
                if let Some(building) =
                    site.building(kind, key, &used, |lot| lot.spawns_in_door_chunk(origin))
                {
                    counts[kind as usize] += 1;
                    used.reserve(&building);
                    layout.lots.push(building);
                }
            }
        }
        for site in sites.iter().step_by(3) {
            for distance in [2, 3] {
                let p = site.side.offset(site.pos, distance);
                if Bounds::square([0, 0], extent).contains(p) && used.insert(p) {
                    layout.lamps.push(p);
                    break;
                }
            }
        }
        layout
    }

    pub(super) fn workplace_range(size: usize) -> (usize, usize) {
        [(3, 4), (5, 7), (8, 10)][size]
    }

    #[allow(clippy::too_many_arguments)]
    fn segment(
        &mut self,
        used: &mut Occupancy,
        sites: &mut Vec<Site>,
        pos: &mut [i32; 2],
        heading: usize,
        length: i32,
        distance: &mut i32,
        branch: bool,
    ) -> bool {
        let [dx, dz] = HEADINGS[heading];
        let direction = OUTLETS[heading / 2];
        let side = direction.right();
        let limit = Bounds::square([0, 0], used.extent - 2);
        for _ in 0..length {
            let [x, z] = *pos;
            let next = [x + dx, z + dz];
            if !limit.contains(next)
                || self.plaza.contains(next)
                || self
                    .hall_buffer
                    .is_some_and(|b| b.expanded(2).contains(next))
            {
                return false;
            }
            // Split a diagonal step into two cardinal steps to leave a connected surface.
            if dx != 0 && dz != 0 {
                let corner = if heading == 1 || heading == 5 {
                    [x, z + dz]
                } else {
                    [x + dx, z]
                };
                let turn = OUTLETS[(heading / 2 + 1) % 4].right();
                self.road_row(used, corner, side, branch);
                self.road_row(used, next, turn, branch);
            } else {
                self.road_row(used, next, side, branch);
            }
            *pos = next;
            *distance += 1;
            if *distance % 4 == 2 {
                sites.push(Site { pos: next, side });
                sites.push(Site {
                    pos: next,
                    side: side.opposite(),
                });
            }
        }
        true
    }

    fn road_row(&mut self, used: &mut Occupancy, pos: [i32; 2], side: Direction, branch: bool) {
        for offset in i32::from(branch) - 1..=1 {
            let p = side.offset(pos, offset);
            if used.insert(p) {
                self.roads.push(p);
            }
        }
    }
}

impl Site {
    fn building(
        self,
        kind: Kind,
        key: u64,
        used: &Occupancy,
        mut accepts: impl FnMut(&Building) -> bool,
    ) -> Option<Building> {
        let facing = self.side.opposite();
        let front = Building::new(kind, self.pos, facing, key)
            .local_bounds()
            .max[1];
        (3..=5).find_map(|gap| {
            let center = self.side.offset(self.pos, front + gap);
            let building = Building::new(kind, center, facing, key);
            (used.accepts(&building) && accepts(&building)).then_some(building)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_order_samples_each_workplace_once_in_eleven_draws() {
        let weights = [3, 3, 3, 3, 5, 2, 6, 9, 4, 1, 1];
        let total: u32 = weights.iter().sum();
        let trials = 100_000;
        let mut first = [0; 11];
        for key in 0..trials {
            let mut random = Draw { key, next: 0 };
            let order = weighted_order(weights, || random.next());
            first[order[0]] += 1;
            let mut sorted = order;
            sorted.sort_unstable();
            assert_eq!(sorted, std::array::from_fn(|i| i));
            assert_eq!(random.next, 11);
        }
        for (count, weight) in first.into_iter().zip(weights) {
            let observed = f64::from(count) / trials as f64;
            let expected = f64::from(weight) / f64::from(total);
            assert!(
                (observed - expected).abs() < expected * 0.05,
                "{observed} vs {expected}"
            );
        }
    }
}
