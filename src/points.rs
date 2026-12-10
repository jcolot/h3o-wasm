//! Multi-resolution point clustering.
//!
//! Points are indexed once at a fine resolution and sorted by cell. H3 indexes
//! sort hierarchically, so the points of any coarser cell are contiguous and
//! clustering at any resolution is a single linear pass.

use h3o::{CellIndex, LatLng, Resolution, EARTH_RADIUS_KM};
use js_sys::{BigUint64Array, Float64Array, Object, Reflect, Uint32Array};
use std::{cmp::Reverse, ops::Range};
use wasm_bindgen::prelude::*;

use crate::convert::resolution as resolution_from;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** One entry per cluster, in the same order in every array. */
export interface Clusters {
  /** H3 cell of each cluster. */
  cells: BigUint64Array;
  /** Number of points in each cluster. */
  counts: Uint32Array;
  /** Mean position of each cluster's points: [lat, lng, lat, lng, ...]. */
  centers: Float64Array;
}

export interface ViewClusters extends Clusters {
  /**
   * Cells that make up the clusters, one cluster after the other. Their
   * resolution depends on the zoom, the radius and the latitude.
   */
  memberCells: BigUint64Array;
  /** Cluster `i` owns `memberCells` from `memberOffsets[i]` to `memberOffsets[i + 1]`. */
  memberOffsets: Uint32Array;
}
"#;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "Clusters")]
    pub type Clusters;
    #[wasm_bindgen(typescript_type = "ViewClusters")]
    pub type ViewClusters;
    #[wasm_bindgen(
        typescript_type = "readonly [south: number, west: number, north: number, east: number]"
    )]
    pub type Bounds;
}

type Vec3 = [f64; 3];

fn add(a: &mut Vec3, b: Vec3) {
    for (x, y) in a.iter_mut().zip(b) {
        *x += y;
    }
}

#[derive(Clone, Copy)]
struct Cluster {
    cell: CellIndex,
    count: u32,
    /// Sum of the points' unit vectors.
    sum: Vec3,
}

/// Number of low bits that differ between points of the same `res` cell.
fn shift(res: Resolution) -> u32 {
    3 * (15 - u32::from(u8::from(res)))
}

fn set(object: &Object, key: &str, value: &JsValue) -> Result<(), JsValue> {
    Reflect::set(object, &JsValue::from_str(key), value).map(|_| ())
}

impl Cluster {
    /// Mean position of the points, in degrees.
    fn center(&self) -> [f64; 2] {
        let [x, y, z] = self.sum;
        [z.atan2(x.hypot(y)).to_degrees(), y.atan2(x).to_degrees()]
    }
}

fn to_js(clusters: &[Cluster]) -> Result<Object, JsValue> {
    let cells: Vec<u64> = clusters.iter().map(|c| c.cell.into()).collect();
    let counts: Vec<u32> = clusters.iter().map(|c| c.count).collect();
    let centers: Vec<f64> = clusters.iter().flat_map(Cluster::center).collect();

    let object = Object::new();
    set(&object, "cells", &BigUint64Array::from(&cells[..]))?;
    set(&object, "counts", &Uint32Array::from(&counts[..]))?;
    set(&object, "centers", &Float64Array::from(&centers[..]))?;
    Ok(object)
}

/// A set of points that can be clustered by H3 cell at any resolution.
///
/// A point belongs to the parent of its cell at the index resolution. H3 cells
/// don't nest exactly, so near a cell edge this can differ from calling
/// `latLngToCell` at the coarser resolution.
#[wasm_bindgen]
pub struct PointIndex {
    resolution: Resolution,
    /// Cell of each point, sorted.
    cells: Vec<u64>,
    /// Position of each point in the input, in `cells` order.
    ids: Vec<u32>,
    /// Unit vector of each point, in `cells` order.
    vectors: Vec<Vec3>,
}

#[wasm_bindgen]
impl PointIndex {
    /// Index `coords`, a flat `[lat, lng, lat, lng, ...]` array in degrees.
    /// `resolution` is the finest one that can be clustered (default 15).
    #[wasm_bindgen(constructor)]
    pub fn new(
        coords: &[f64],
        resolution: Option<u8>,
    ) -> Result<PointIndex, JsValue> {
        let resolution = resolution_from(resolution.unwrap_or(15).into())?;
        let (points, rest) = coords.as_chunks::<2>();
        if !rest.is_empty() {
            return Err(JsValue::from_str(
                "coordinates must be a flat [lat, lng, ...] array of even length",
            ));
        }

        let mut order = Vec::with_capacity(points.len());
        for (id, &[lat, lng]) in (0u32..).zip(points) {
            let point = LatLng::new(lat, lng)
                .map_err(|e| JsValue::from_str(&format!("point {id}: {e}")))?;
            order.push((u64::from(point.to_cell(resolution)), id));
        }
        order.sort_unstable();

        let vectors = order
            .iter()
            .map(|&(_, id)| {
                let [lat, lng] = points[id as usize].map(f64::to_radians);
                let (sin_lat, cos_lat) = lat.sin_cos();
                let (sin_lng, cos_lng) = lng.sin_cos();
                [cos_lat * cos_lng, cos_lat * sin_lng, sin_lat]
            })
            .collect();
        let (cells, ids) = order.into_iter().unzip();

        Ok(Self {
            resolution,
            cells,
            ids,
            vectors,
        })
    }

    /// Number of points.
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.cells.len()
    }

    /// Resolution the points are indexed at.
    #[wasm_bindgen(getter)]
    pub fn resolution(&self) -> u8 {
        self.resolution.into()
    }

    /// Group the points by their `resolution` cell, in ascending cell order.
    pub fn cluster(&self, resolution: u8) -> Result<Clusters, JsValue> {
        let res = self.check_resolution(resolution)?;
        Ok(to_js(&self.clusters(res))?.unchecked_into())
    }

    /// Cluster what a Web Mercator map shows, by distance on screen.
    ///
    /// `bounds` is `[south, west, north, east]` in degrees. It can cross the
    /// antimeridian, either as `west > east` or with longitudes beyond 180.
    /// `zoom` assumes a world of 256 pixels at zoom 0, like Leaflet and Google
    /// Maps; add 1 to the zoom of maps that use 512, like MapLibre and Mapbox.
    ///
    /// From the largest to the smallest, each cluster absorbs those within
    /// `radius` pixels (default 40). Clusters are returned in that order, if
    /// their center is inside `bounds`.
    #[wasm_bindgen(js_name = clusterView)]
    pub fn cluster_view(
        &self,
        bounds: &Bounds,
        zoom: f64,
        radius: Option<f64>,
    ) -> Result<ViewClusters, JsValue> {
        let bounds: Vec<f64> = js_sys::Array::from(bounds)
            .iter()
            .map(|v| v.as_f64().unwrap_or(f64::NAN))
            .collect();
        let view = View::new(&bounds, zoom, radius.unwrap_or(40.))
            .map_err(JsValue::from_str)?;
        let (merged, members, offsets) = view.merge(&self.clusters_near(&view));

        let object = to_js(&merged)?;
        set(&object, "memberCells", &BigUint64Array::from(&members[..]))?;
        set(&object, "memberOffsets", &Uint32Array::from(&offsets[..]))?;
        Ok(object.unchecked_into())
    }

    /// Positions, in the input array, of the points inside `cell`.
    pub fn members(&self, cell: u64) -> Result<Vec<u32>, JsValue> {
        let cell = crate::bulk::cell(cell)?;
        self.check_resolution(cell.resolution().into())?;
        Ok(self.ids[self.range(cell, 0..self.cells.len())].to_vec())
    }
}

impl PointIndex {
    fn check_resolution(&self, res: u8) -> Result<Resolution, JsValue> {
        let res = resolution_from(res.into())?;
        if res > self.resolution {
            return Err(JsValue::from_str(&format!(
                "resolution {res} is finer than the index ({})",
                self.resolution
            )));
        }
        Ok(res)
    }

    /// Points of `cell`, given a range that is known to contain them all.
    fn range(&self, cell: CellIndex, within: Range<usize>) -> Range<usize> {
        let shift = shift(cell.resolution());
        let child = cell
            .center_child(self.resolution)
            .expect("index is at least as fine as the cell");
        let key = u64::from(child) >> shift;
        let cells = &self.cells[within.clone()];
        let start = cells.partition_point(|&c| c >> shift < key);
        let len = cells[start..].partition_point(|&c| c >> shift == key);
        within.start + start..within.start + start + len
    }

    /// Split a range of whole `res` cells into one range per cell.
    fn split(
        &self,
        range: Range<usize>,
        res: Resolution,
    ) -> impl Iterator<Item = Range<usize>> {
        let shift = shift(res);
        let mut start = range.start;
        self.cells[range]
            .chunk_by(move |a, b| a >> shift == b >> shift)
            .map(move |group| {
                let range = start..start + group.len();
                start = range.end;
                range
            })
    }

    /// Cluster of all the points in `range`, which must be a whole `res` cell.
    fn sum(&self, range: Range<usize>, res: Resolution) -> Cluster {
        let mut sum = [0.; 3];
        for &v in &self.vectors[range.clone()] {
            add(&mut sum, v);
        }
        Cluster {
            cell: CellIndex::try_from(self.cells[range.start])
                .expect("valid cell")
                .parent(res)
                .expect("index is at least as fine as res"),
            count: range.len() as u32,
            sum,
        }
    }

    fn clusters(&self, res: Resolution) -> Vec<Cluster> {
        self.split(0..self.cells.len(), res)
            .map(|range| self.sum(range, res))
            .collect()
    }

    /// Clusters in and around `view`, small enough to be merged by distance.
    ///
    /// Mercator stretches cells away from the equator, so they need a finer
    /// resolution there. Each cell picks its own from the points it contains:
    /// if it depended on the view, clusters would change when panning.
    fn clusters_near(&self, view: &View) -> Vec<Cluster> {
        let coarse = view.resolution(1., self.resolution);
        let mut ranges = Vec::new();
        for cell in CellIndex::base_cells() {
            self.visit(cell, 0..self.cells.len(), coarse, view, &mut ranges);
        }
        ranges
            .into_iter()
            .flat_map(|range| self.split(range, coarse))
            .flat_map(|range| {
                let sin_lat = self.vectors[range.start][2];
                let cos_lat = (1. - sin_lat * sin_lat).max(0.).sqrt();
                let res = view.resolution(cos_lat, self.resolution);
                self.split(range, res)
                    .map(move |range| self.sum(range, res))
            })
            .collect()
    }

    /// Collect the points of the cells that may be in `view`, as ranges of
    /// whole `finest` cells.
    fn visit(
        &self,
        cell: CellIndex,
        within: Range<usize>,
        finest: Resolution,
        view: &View,
        ranges: &mut Vec<Range<usize>>,
    ) {
        // Not worth descending for fewer points than this.
        const FEW: usize = 32;

        let range = self.range(cell, within);
        if range.is_empty() {
            return;
        }
        let overlap = view.overlap(cell);
        if overlap == Overlap::None {
            return;
        }
        match cell.resolution().succ() {
            Some(next)
                if overlap == Overlap::Partial
                    && next <= finest
                    && range.len() > FEW =>
            {
                for child in cell.children(next) {
                    self.visit(child, range.clone(), finest, view, ranges);
                }
            }
            _ => ranges.push(range),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Overlap {
    None,
    Partial,
    Full,
}

/// Highest latitude of a Web Mercator map, in degrees.
const MAX_LAT: f64 = 85.051_128_779_806_59;

/// Extra space clustered around the view, in radii. What happens outside can
/// change which clusters merge inside, less and less with the distance.
const PADDING: f64 = 4.;

/// Vertical Web Mercator position, from 0 (north) to 1 (south).
fn mercator_y(lat: f64) -> f64 {
    let sin = lat.clamp(-MAX_LAT, MAX_LAT).to_radians().sin();
    0.5 - ((1. + sin) / (1. - sin)).ln() / (4. * std::f64::consts::PI)
}

fn mercator_lat(y: f64) -> f64 {
    (std::f64::consts::PI * (1. - 2. * y))
        .sinh()
        .atan()
        .to_degrees()
}

/// A box on the map. Distances are fractions of the world's width.
struct Area {
    west: f64,
    /// 1 or more if the area goes all around the world.
    width: f64,
    north: f64,
    south: f64,
}

impl Area {
    /// Distance from the west side, going east.
    fn x(&self, x: f64) -> f64 {
        (x - self.west).rem_euclid(1.)
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        (self.width >= 1. || self.x(x) <= self.width)
            && (self.north..=self.south).contains(&y)
    }
}

struct View {
    bounds: Area,
    padded: Area,
    /// Latitudes of `padded`, in degrees, up to the poles.
    lats: [f64; 2],
    /// Merge distance.
    radius: f64,
}

impl View {
    fn new(
        bounds: &[f64],
        zoom: f64,
        radius: f64,
    ) -> Result<Self, &'static str> {
        let &[south, west, north, east] = bounds else {
            return Err("bounds must be [south, west, north, east]");
        };
        if !bounds.iter().all(|v| v.is_finite()) || south > north {
            return Err(
                "bounds must be [south, west, north, east], with south <= north",
            );
        }
        if !(0. ..=30.).contains(&zoom) {
            return Err("zoom must be between 0 and 30");
        }
        if !(radius.is_finite() && radius >= 1.) {
            return Err("radius must be a number of pixels >= 1");
        }

        let radius = radius / (256. * zoom.exp2());
        let width = if east < west {
            (east - west).rem_euclid(360.)
        } else {
            east - west
        } / 360.;
        let bounds = Area {
            west: west / 360. + 0.5,
            width,
            north: mercator_y(north),
            south: mercator_y(south),
        };
        let pad = PADDING * radius;
        let padded = Area {
            west: bounds.west - pad,
            width: bounds.width + 2. * pad,
            north: bounds.north - pad,
            south: bounds.south + pad,
        };
        // Points beyond the map's latitudes are drawn on its edge.
        let lats = [
            if padded.south < mercator_y(-MAX_LAT) {
                mercator_lat(padded.south)
            } else {
                -90.
            },
            if padded.north > mercator_y(MAX_LAT) {
                mercator_lat(padded.north)
            } else {
                90.
            },
        ];
        Ok(Self {
            bounds,
            padded,
            lats,
            radius,
        })
    }

    /// Resolution whose cells are about one step smaller than the clusters,
    /// at the latitude with this cosine.
    fn resolution(&self, cos_lat: f64, finest: Resolution) -> Resolution {
        // Halfway, in log scale, between the radius and the next resolution:
        // 7^(-1/4), as edges shrink by sqrt(7).
        const EDGE: f64 = 0.614_788_152_951_264_5;

        let cos_lat = cos_lat.max(MAX_LAT.to_radians().cos());
        let circumference = std::f64::consts::TAU * EARTH_RADIUS_KM * cos_lat;
        let max_edge = EDGE * self.radius * circumference;
        Resolution::range(Resolution::Zero, finest)
            .find(|res| res.edge_length_km() <= max_edge)
            .unwrap_or(finest)
    }

    /// Compare the padded view with a circle around all the points of `cell`.
    fn overlap(&self, cell: CellIndex) -> Overlap {
        // In average edge lengths. Distorted cells and descendants that stick
        // out reach about 1.15.
        const CELL_RADIUS: f64 = 1.5;

        let center = LatLng::from(cell);
        let angle =
            CELL_RADIUS * cell.resolution().edge_length_km() / EARTH_RADIUS_KM;
        let (lat, degrees) = (center.lat(), angle.to_degrees());
        let [south, north] = self.lats;
        if lat + degrees < south || lat - degrees > north {
            return Overlap::None;
        }
        let lat_inside = lat - degrees >= south && lat + degrees <= north;

        let lng_inside = if self.padded.width >= 1. {
            true
        } else if lat.abs() + degrees >= 90. {
            false // The circle contains a pole, so it has every longitude.
        } else {
            let half = (angle.sin() / center.lat_radians().cos()).asin()
                / std::f64::consts::TAU;
            // Distance from the view's west side to the circle's.
            let x = self.padded.x(center.lng() / 360. + 0.5 - half);
            if x > self.padded.width && x + 2. * half < 1. {
                return Overlap::None;
            }
            x + 2. * half <= self.padded.width
        };
        if lat_inside && lng_inside {
            Overlap::Full
        } else {
            Overlap::Partial
        }
    }

    /// Returns the merged clusters, their member cells, and the offset of each
    /// cluster's first member.
    fn merge(
        &self,
        clusters: &[Cluster],
    ) -> (Vec<Cluster>, Vec<u64>, Vec<u32>) {
        let position = |cluster: &Cluster| {
            let [lat, lng] = cluster.center();
            (lng / 360. + 0.5, mercator_y(lat))
        };
        let mut nodes: Vec<(&Cluster, f64, f64)> = clusters
            .iter()
            .filter_map(|c| {
                let (x, y) = position(c);
                self.padded.contains(x, y).then(|| (c, self.padded.x(x), y))
            })
            .collect();
        nodes.sort_unstable_by_key(|(c, ..)| {
            (Reverse(c.count), u64::from(c.cell))
        });

        // Grid of tiles at least as wide as the radius: what can be merged with
        // a cluster is in the tiles around it. When the view goes around the
        // world, so does the grid.
        let around = self.padded.width >= 1.;
        let columns = (1. / self.radius).floor().max(1.);
        let last = columns as u64 - 1;
        let tile = |x: f64, y: f64| {
            (
                ((y - self.padded.north) / self.radius) as u64,
                ((x * columns) as u64).min(last),
            )
        };
        let mut grid: Vec<((u64, u64), usize)> = nodes
            .iter()
            .enumerate()
            .map(|(i, &(_, x, y))| (tile(x, y), i))
            .collect();
        grid.sort_unstable();

        let mut used = vec![false; nodes.len()];
        let mut merged = Vec::new();
        let mut members = Vec::new();
        let mut offsets = vec![0];
        for (seed, &(cluster, x, y)) in nodes.iter().enumerate() {
            if std::mem::replace(&mut used[seed], true) {
                continue;
            }
            let mut cluster = *cluster;
            let first_member = members.len();
            members.push(cluster.cell.into());

            let (row, column) = tile(x, y);
            let near = column.saturating_sub(1)..=(column + 1).min(last);
            let wrapped = match column {
                _ if !around || last < 3 => None,
                0 => Some(last..=last),
                c if c == last => Some(0..=0),
                _ => None,
            };
            let near = if around && last < 3 { 0..=last } else { near };
            for row in row.saturating_sub(1)..=row + 1 {
                for columns in [Some(near.clone()), wrapped.clone()] {
                    let Some(columns) = columns else { continue };
                    let start =
                        grid.partition_point(|e| e.0 < (row, *columns.start()));
                    for &(tile, i) in &grid[start..] {
                        if tile > (row, *columns.end()) {
                            break;
                        }
                        let (other, other_x, other_y) = nodes[i];
                        let mut dx = (x - other_x).abs();
                        if around {
                            dx = dx.min(1. - dx);
                        }
                        if used[i] || dx.hypot(y - other_y) > self.radius {
                            continue;
                        }
                        used[i] = true;
                        cluster.count += other.count;
                        add(&mut cluster.sum, other.sum);
                        members.push(other.cell.into());
                    }
                }
            }

            let (x, y) = position(&cluster);
            if self.bounds.contains(x, y) {
                merged.push(cluster);
                offsets.push(members.len() as u32);
            } else {
                members.truncate(first_member);
            }
        }
        (merged, members, offsets)
    }
}
