//! Multi-resolution point clustering.
//!
//! Points are indexed once at a fine resolution and sorted by cell. H3 indexes
//! sort hierarchically, so the points of any coarser cell are contiguous and
//! clustering at any resolution is a single linear pass.

use h3o::{CellIndex, LatLng, Resolution};
use js_sys::{BigUint64Array, Float64Array, Object, Reflect, Uint32Array};
use std::ops::Range;
use wasm_bindgen::prelude::*;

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
"#;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "Clusters")]
    pub type Clusters;
}

type Vec3 = [f64; 3];

fn add(a: &mut Vec3, b: Vec3) {
    for (x, y) in a.iter_mut().zip(b) {
        *x += y;
    }
}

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

fn to_js(clusters: &[Cluster]) -> Result<Object, JsValue> {
    let cells: Vec<u64> = clusters.iter().map(|c| c.cell.into()).collect();
    let counts: Vec<u32> = clusters.iter().map(|c| c.count).collect();
    let centers: Vec<f64> = clusters
        .iter()
        .flat_map(|c| {
            let [x, y, z] = c.sum;
            [z.atan2(x.hypot(y)).to_degrees(), y.atan2(x).to_degrees()]
        })
        .collect();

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
        let resolution = crate::bulk::resolution(resolution.unwrap_or(15))?;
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

    /// Positions, in the input array, of the points inside `cell`.
    pub fn members(&self, cell: u64) -> Result<Vec<u32>, JsValue> {
        let cell = crate::bulk::cell(cell)?;
        self.check_resolution(cell.resolution().into())?;
        Ok(self.ids[self.range(cell)].to_vec())
    }
}

impl PointIndex {
    fn check_resolution(&self, res: u8) -> Result<Resolution, JsValue> {
        let res = crate::bulk::resolution(res)?;
        if res > self.resolution {
            return Err(JsValue::from_str(&format!(
                "resolution {res} is finer than the index ({})",
                self.resolution
            )));
        }
        Ok(res)
    }

    fn range(&self, cell: CellIndex) -> Range<usize> {
        let shift = shift(cell.resolution());
        let child = cell
            .center_child(self.resolution)
            .expect("index is at least as fine as the cell");
        let key = u64::from(child) >> shift;
        let start = self.cells.partition_point(|&c| c >> shift < key);
        let len = self.cells[start..].partition_point(|&c| c >> shift == key);
        start..start + len
    }

    fn clusters(&self, res: Resolution) -> Vec<Cluster> {
        let shift = shift(res);
        let mut start = 0;
        self.cells
            .chunk_by(|a, b| a >> shift == b >> shift)
            .map(|group| {
                let mut sum = [0.; 3];
                for &v in &self.vectors[start..start + group.len()] {
                    add(&mut sum, v);
                }
                start += group.len();
                Cluster {
                    cell: CellIndex::try_from(group[0])
                        .expect("valid cell")
                        .parent(res)
                        .expect("index is at least as fine as res"),
                    count: group.len() as u32,
                    sum,
                }
            })
            .collect()
    }
}
