//! Polygon to cells with the containment modes of the H3 library.
//!
//! h3o's tiler has no equivalent of `containmentOverlappingBbox` and refuses
//! polygons reduced to a point or a line, so this is a port of `polyfill.c`,
//! `polygon.c` and `bbox.c` from H3 4.5.0.
//!
//! Copyright 2016-2023 Uber Technologies, Inc., licensed under the Apache
//! License, Version 2.0 (see `LICENSE-H3`). Translated to Rust and simplified.

use crate::{convert::check_size, error::Code};
use core::f64::consts::{FRAC_PI_2, PI, TAU};
use h3o::{CellIndex, LatLng, Resolution};
use wasm_bindgen::JsValue;

/// Scale of a cell's bounding box that covers the cell.
const CELL_SCALE: f64 = 1.1;
/// Scale of a cell's bounding box that covers all of its descendants.
const CHILD_SCALE: f64 = 1.4;

/// Longest cell edge at each resolution, in radians.
#[rustfmt::skip]
const MAX_EDGE_LENGTH_RADS: [f64; 16] = [
    0.21577206265130, 0.08308767068495, 0.03148970436439, 0.01190662871439,
    0.00450053330908, 0.00170105523619, 0.00064293917678, 0.00024300820659,
    0.00009184847087, 0.00003471545901, 0.00001312121017, 0.00000495935129,
    0.00000187445860, 0.00000070847876, 0.00000026777980, 0.00000010121125,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mode {
    /// The center of the cell is in the polygon.
    Center,
    /// The cell is entirely in the polygon.
    Full,
    /// The cell overlaps the polygon.
    Overlapping,
    /// The bounding box of the cell overlaps the polygon.
    OverlappingBbox,
}

/// A point in radians.
#[derive(Clone, Copy, Debug)]
struct Point {
    lat: f64,
    lng: f64,
}

impl From<LatLng> for Point {
    fn from(ll: LatLng) -> Self {
        Self {
            lat: ll.lat_radians(),
            lng: ll.lng_radians(),
        }
    }
}

/// How to shift longitudes to compare boxes that cross the antimeridian.
#[derive(Clone, Copy, Debug)]
enum Shift {
    None,
    East,
    West,
}

impl Shift {
    fn apply(self, lng: f64) -> f64 {
        match self {
            Self::East if lng < 0. => lng + TAU,
            Self::West if lng > 0. => lng - TAU,
            _ => lng,
        }
    }

    fn for_boxes(a: &BBox, b: &BBox) -> (Self, Self) {
        let a_trends_east = a.west - b.east < b.west - a.east;
        match (a.is_transmeridian(), b.is_transmeridian()) {
            (false, false) => (Self::None, Self::None),
            (true, true) => (Self::East, Self::East),
            (true, false) if a_trends_east => (Self::East, Self::None),
            (true, false) => (Self::West, Self::None),
            (false, true) if a_trends_east => (Self::None, Self::West),
            (false, true) => (Self::None, Self::East),
        }
    }
}

/// A bounding box in radians. It crosses the antimeridian if `east < west`.
#[derive(Clone, Copy, Debug)]
struct BBox {
    north: f64,
    south: f64,
    east: f64,
    west: f64,
}

impl BBox {
    fn new(points: &[Point]) -> Self {
        let mut bbox = Self {
            north: f64::MIN,
            south: f64::MAX,
            east: f64::MIN,
            west: f64::MAX,
        };
        let mut min_positive = f64::MAX;
        let mut max_negative = f64::MIN;
        let mut is_transmeridian = false;
        for (point, next) in segments(points) {
            bbox.north = bbox.north.max(point.lat);
            bbox.south = bbox.south.min(point.lat);
            bbox.east = bbox.east.max(point.lng);
            bbox.west = bbox.west.min(point.lng);
            if point.lng > 0. {
                min_positive = min_positive.min(point.lng);
            }
            if point.lng < 0. {
                max_negative = max_negative.max(point.lng);
            }
            is_transmeridian |= (point.lng - next.lng).abs() > PI;
        }
        if is_transmeridian {
            bbox.east = max_negative;
            bbox.west = min_positive;
        }
        bbox
    }

    fn is_transmeridian(&self) -> bool {
        self.east < self.west
    }

    fn contains(&self, point: Point) -> bool {
        let after_west = point.lng >= self.west;
        let before_east = point.lng <= self.east;
        point.lat >= self.south
            && point.lat <= self.north
            && if self.is_transmeridian() {
                after_west || before_east
            } else {
                after_west && before_east
            }
    }

    fn overlaps(&self, other: &Self) -> bool {
        if self.north < other.south || self.south > other.north {
            return false;
        }
        let (a, b) = Shift::for_boxes(self, other);
        a.apply(self.east) >= b.apply(other.west)
            && a.apply(self.west) <= b.apply(other.east)
    }

    fn contains_bbox(&self, other: &Self) -> bool {
        if self.north < other.north || self.south > other.south {
            return false;
        }
        let (a, b) = Shift::for_boxes(self, other);
        a.apply(self.west) <= b.apply(other.west)
            && a.apply(self.east) >= b.apply(other.east)
    }

    /// Scales the width and the height, and normalizes the coordinates.
    fn scale(&mut self, scale: f64) {
        let wrap = |lng: f64| {
            if lng > PI {
                lng - TAU
            } else if lng < -PI {
                lng + TAU
            } else {
                lng
            }
        };
        let width = self.east - self.west
            + if self.is_transmeridian() { TAU } else { 0. };
        let height = self.north - self.south;
        let lng_buffer = (width * scale - width) * 0.5;
        let lat_buffer = (height * scale - height) * 0.5;
        self.north = (self.north + lat_buffer).min(FRAC_PI_2);
        self.south = (self.south - lat_buffer).max(-FRAC_PI_2);
        self.east = wrap(self.east + lng_buffer);
        self.west = wrap(self.west - lng_buffer);
    }

    fn corners(&self) -> [Point; 4] {
        [
            (self.north, self.east),
            (self.north, self.west),
            (self.south, self.west),
            (self.south, self.east),
        ]
        .map(|(lat, lng)| Point { lat, lng })
    }
}

/// The segments of a ring, including the one that closes it.
fn segments(points: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    let next = points.iter().cycle().skip(1);
    points.iter().copied().zip(next.copied())
}

fn segments_cross(a: (Point, Point), b: (Point, Point)) -> bool {
    let (a_lat, a_lng) = (a.1.lat - a.0.lat, a.1.lng - a.0.lng);
    let (b_lat, b_lng) = (b.1.lat - b.0.lat, b.1.lng - b.0.lng);
    let denominator = b_lng * a_lat - b_lat * a_lng;
    if denominator == 0. {
        return false;
    }
    let (lat, lng) = (a.0.lat - b.0.lat, a.0.lng - b.0.lng);
    let on_a = (b_lat * lng - b_lng * lat) / denominator;
    let on_b = (a_lat * lng - a_lng * lat) / denominator;
    (0. ..=1.).contains(&on_a) && (0. ..=1.).contains(&on_b)
}

/// Whether a ring of `(lat, lng)` in degrees crosses the antimeridian, i.e. has
/// a segment longer than 180 degrees.
pub(crate) fn is_transmeridian(ring: &[(f64, f64)]) -> bool {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).any(|(a, b)| (a.1 - b.1).abs() > 180.)
}

#[derive(Debug)]
struct Ring {
    points: Vec<Point>,
    bbox: BBox,
}

impl Ring {
    fn new(points: Vec<Point>) -> Self {
        let bbox = BBox::new(&points);
        Self { points, bbox }
    }

    /// Ray casting, with the same tie-breaks as the C library.
    fn contains(&self, point: Point) -> bool {
        if !self.bbox.contains(point) {
            return false;
        }
        let shift = if self.bbox.is_transmeridian() {
            Shift::East
        } else {
            Shift::None
        };
        let mut lat = point.lat;
        let mut lng = shift.apply(point.lng);
        let mut contains = false;
        for (a, b) in segments(&self.points) {
            let (a, b) = if a.lat > b.lat { (b, a) } else { (a, b) };
            if lat == a.lat || lat == b.lat {
                lat += f64::EPSILON;
            }
            if lat < a.lat || lat > b.lat {
                continue;
            }
            let (a_lng, b_lng) = (shift.apply(a.lng), shift.apply(b.lng));
            if a_lng == lng || b_lng == lng {
                lng -= f64::EPSILON;
            }
            let ratio = (lat - a.lat) / (b.lat - a.lat);
            if shift.apply(a_lng + (b_lng - a_lng) * ratio) > lng {
                contains = !contains;
            }
        }
        contains
    }

    /// Whether a segment of this ring crosses a segment of `outline`.
    fn crosses(&self, outline: &[Point], bbox: &BBox) -> bool {
        if !self.bbox.overlaps(bbox) {
            return false;
        }
        let (shift, outline_shift) = Shift::for_boxes(&self.bbox, bbox);
        let move_by = |shift: Shift, point: Point| Point {
            lat: point.lat,
            lng: shift.apply(point.lng),
        };
        let east = outline_shift.apply(bbox.east);
        let west = outline_shift.apply(bbox.west);

        segments(&self.points).any(|(a, b)| {
            let (a, b) = (move_by(shift, a), move_by(shift, b));
            let is_outside = (a.lat >= bbox.north && b.lat >= bbox.north)
                || (a.lat <= bbox.south && b.lat <= bbox.south)
                || (a.lng <= west && b.lng <= west)
                || (a.lng >= east && b.lng >= east);
            !is_outside
                && segments(outline).any(|(c, d)| {
                    let c = move_by(outline_shift, c);
                    let d = move_by(outline_shift, d);
                    segments_cross((a, b), (c, d))
                })
        })
    }
}

struct Polyfill {
    exterior: Ring,
    holes: Vec<Ring>,
    /// The cell of the first point of the exterior.
    first_cell: Option<CellIndex>,
    /// The cells that contain the north and south poles, by resolution.
    poles: Vec<[CellIndex; 2]>,
    resolution: Resolution,
    mode: Mode,
    count: u64,
    cells: Vec<CellIndex>,
}

/// The cells of a polygon given as rings of `(lat, lng)` in degrees.
pub(crate) fn polygon_to_cells(
    rings: Vec<Vec<(f64, f64)>>,
    resolution: Resolution,
    mode: Mode,
) -> Result<Vec<CellIndex>, JsValue> {
    let mut rings = rings.into_iter().map(|ring| {
        ring.into_iter()
            .map(|(lat, lng)| Point {
                lat: lat.to_radians(),
                lng: lng.to_radians(),
            })
            .collect::<Vec<_>>()
    });
    let Some(exterior) = rings.next().filter(|ring| !ring.is_empty()) else {
        return Ok(Vec::new());
    };
    let holes = rings.filter(|r| !r.is_empty()).map(Ring::new).collect();

    let cell_at = |lat, lng, res| {
        LatLng::from_radians(lat, lng)
            .map(|ll| ll.to_cell(res))
            .map_err(|_| Code::LatLngDomain)
    };
    let first = exterior[0];
    let is_in_range = first.lat.abs() <= FRAC_PI_2 && first.lng.abs() <= PI;
    let mut polyfill = Polyfill {
        first_cell: is_in_range
            .then(|| cell_at(first.lat, first.lng, resolution))
            .transpose()?,
        exterior: Ring::new(exterior),
        holes,
        poles: Resolution::range(Resolution::Zero, resolution)
            .map(|res| {
                Ok([
                    cell_at(FRAC_PI_2, 0., res)?,
                    cell_at(-FRAC_PI_2, 0., res)?,
                ])
            })
            .collect::<Result<_, Code>>()?,
        resolution,
        mode,
        count: 0,
        cells: Vec::new(),
    };
    for cell in CellIndex::base_cells() {
        polyfill.visit(cell)?;
    }
    Ok(polyfill.cells)
}

impl Polyfill {
    fn visit(&mut self, cell: CellIndex) -> Result<(), JsValue> {
        let next = cell.resolution().succ();
        let (true, Some(next)) = (cell.resolution() < self.resolution, next)
        else {
            return if self.matches(cell) {
                self.add(cell)
            } else {
                Ok(())
            };
        };

        let bbox = self.cell_bbox(cell, CHILD_SCALE);
        if !self.exterior.bbox.overlaps(&bbox) {
            return Ok(());
        }
        if self.exterior.bbox.contains_bbox(&bbox)
            && self.contains_outline(&bbox.corners(), &bbox)
        {
            return self.add(cell);
        }
        cell.children(next).try_for_each(|child| self.visit(child))
    }

    /// Adds all the descendants of a cell at the output resolution.
    fn add(&mut self, cell: CellIndex) -> Result<(), JsValue> {
        self.count += cell.children_count(self.resolution);
        check_size(self.count)?;
        self.cells.extend(cell.children(self.resolution));
        Ok(())
    }

    fn matches(&self, cell: CellIndex) -> bool {
        let is_overlap =
            matches!(self.mode, Mode::Overlapping | Mode::OverlappingBbox);
        if self.mode != Mode::Full
            && self.contains(Point::from(LatLng::from(cell)))
        {
            return true;
        }
        if self.mode == Mode::Center {
            return false;
        }
        // The polygon may be entirely in the cell.
        if is_overlap && self.first_cell == Some(cell) {
            return true;
        }

        let outline = cell
            .boundary()
            .iter()
            .map(|&p| p.into())
            .collect::<Vec<_>>();
        let bbox = self.cell_bbox(cell, CELL_SCALE);
        if self.mode == Mode::Full {
            return self.contains_outline(&outline, &bbox);
        }
        if self.crosses(&outline, &bbox) {
            return true;
        }
        if self.mode == Mode::Overlapping {
            return false;
        }

        let bbox = self.cell_bbox(cell, CHILD_SCALE);
        let corners = bbox.corners();
        self.exterior.bbox.overlaps(&bbox)
            && (bbox.contains_bbox(&self.exterior.bbox)
                || self.contains(corners[0])
                || self.crosses(&corners, &bbox))
    }

    fn contains(&self, point: Point) -> bool {
        self.exterior.contains(point)
            && !self.holes.iter().any(|hole| hole.contains(point))
    }

    fn crosses(&self, outline: &[Point], bbox: &BBox) -> bool {
        self.exterior.crosses(outline, bbox)
            || self.holes.iter().any(|hole| hole.crosses(outline, bbox))
    }

    fn contains_outline(&self, outline: &[Point], bbox: &BBox) -> bool {
        if !self.contains(outline[0]) || self.crosses(outline, bbox) {
            return false;
        }
        // Without crossings, a hole is either outside or entirely inside.
        let outline = Ring {
            points: outline.to_vec(),
            bbox: *bbox,
        };
        !self
            .holes
            .iter()
            .any(|hole| outline.contains(hole.points[0]))
    }

    fn cell_bbox(&self, cell: CellIndex, scale: f64) -> BBox {
        let res = usize::from(cell.resolution());
        let mut bbox = if res == 0 {
            let outline = cell
                .boundary()
                .iter()
                .map(|&p| p.into())
                .collect::<Vec<_>>();
            BBox::new(&outline)
        } else {
            let center = Point::from(LatLng::from(cell));
            let height = MAX_EDGE_LENGTH_RADS[res];
            let width = height / center.lat.cos();
            BBox {
                north: center.lat + height,
                south: center.lat - height,
                east: center.lng + width,
                west: center.lng - width,
            }
        };
        bbox.scale(scale);

        let [north, south] = self.poles[res];
        if cell == north {
            bbox.north = FRAC_PI_2;
        }
        if cell == south {
            bbox.south = -FRAC_PI_2;
        }
        // Around a pole, the box covers all longitudes.
        if bbox.north == FRAC_PI_2 || bbox.south == -FRAC_PI_2 {
            bbox.east = PI;
            bbox.west = -PI;
        }
        bbox
    }
}
