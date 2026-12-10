//! Numeric bulk API.
//!
//! Every function here takes and returns H3 indexes as raw `u64`s, which
//! wasm-bindgen maps to `bigint` / `BigUint64Array` on the JS side. Cell sets
//! cross the JS/WASM boundary as a single typed-array copy instead of one
//! hex string per cell, which is where the string API spends most of its time.
//!
//! Coordinates are passed as flat `Float64Array`s of `[lat, lng, lat, lng, ...]`
//! in degrees, matching the h3-js argument order.

use h3o::{CellIndex, LatLng};
use wasm_bindgen::prelude::*;

use crate::{
    cells_in_polygon, check_children,
    convert::{check_size, resolution},
    disk_radius,
    error::Code,
    uncompact,
};

pub(crate) fn cell(index: u64) -> Result<CellIndex, JsValue> {
    Ok(CellIndex::try_from(index).map_err(|_| Code::CellInvalid)?)
}

fn cells(indexes: &[u64]) -> Result<Vec<CellIndex>, JsValue> {
    indexes.iter().map(|&i| cell(i)).collect()
}

fn to_u64(cells: impl IntoIterator<Item = CellIndex>) -> Vec<u64> {
    cells.into_iter().map(u64::from).collect()
}

/// Reads a flat array as `(lat, lng)` points.
fn ring(coords: &[f64]) -> Result<Vec<(f64, f64)>, JsValue> {
    let (points, rest) = coords.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(JsValue::from_str(
            "coordinates must be a flat [lat, lng, ...] array of even length",
        ));
    }
    if !coords.iter().all(|x| x.is_finite()) {
        return Err(Code::LatLngDomain.into());
    }
    Ok(points.iter().map(|&[lat, lng]| (lat, lng)).collect())
}

/// Index many points at once. `coords` is `[lat, lng, lat, lng, ...]`.
#[wasm_bindgen]
pub fn latLngToCellsU64(coords: &[f64], res: f64) -> Result<Vec<u64>, JsValue> {
    let res = resolution(res)?;
    ring(coords)?
        .into_iter()
        .map(|(lat, lng)| {
            LatLng::new(lat, lng)
                .map(|ll| u64::from(ll.to_cell(res)))
                .map_err(|_| Code::LatLngDomain.into())
        })
        .collect()
}

/// Same semantics as h3-js `polygonToCells` (centroid containment).
/// `outer` is the exterior ring; `holes` is a flat concatenation of hole rings
/// whose lengths (in points) are given by `holeSizes`.
#[wasm_bindgen]
pub fn polygonToCellsU64(
    outer: &[f64],
    res: f64,
    holes: Option<Vec<f64>>,
    holeSizes: Option<Vec<u32>>,
) -> Result<Vec<u64>, JsValue> {
    let res = resolution(res)?;
    let mut rings = vec![ring(outer)?];
    if let (Some(holes), Some(sizes)) = (holes, holeSizes) {
        let mut offset = 0usize;
        for size in sizes {
            let end = offset + 2 * size as usize;
            let slice = holes.get(offset..end).ok_or_else(|| {
                JsValue::from_str("holeSizes exceed holes length")
            })?;
            rings.push(ring(slice)?);
            offset = end;
        }
    }
    Ok(to_u64(cells_in_polygon(rings, res)?))
}

#[wasm_bindgen]
pub fn cellToChildrenU64(index: u64, res: f64) -> Result<Vec<u64>, JsValue> {
    let (cell, res) = (cell(index)?, resolution(res)?);
    check_size(check_children(cell, res, Code::ResDomain)?)?;
    Ok(to_u64(cell.children(res)))
}

#[wasm_bindgen]
pub fn gridDiskU64(index: u64, k: f64) -> Result<Vec<u64>, JsValue> {
    Ok(to_u64(cell(index)?.grid_disk::<Vec<_>>(disk_radius(k)?)))
}

#[wasm_bindgen]
pub fn compactCellsU64(indexes: &[u64]) -> Result<Vec<u64>, JsValue> {
    let mut cells = cells(indexes)?;
    CellIndex::compact(&mut cells).map_err(Code::from)?;
    Ok(to_u64(cells))
}

#[wasm_bindgen]
pub fn uncompactCellsU64(
    indexes: &[u64],
    res: f64,
) -> Result<Vec<u64>, JsValue> {
    let res = resolution(res)?;
    Ok(to_u64(uncompact(cells(indexes)?, res)?))
}

/// Flat `[lat, lng, lat, lng, ...]` centers for many cells.
#[wasm_bindgen]
pub fn cellsToLatLngsU64(indexes: &[u64]) -> Result<Vec<f64>, JsValue> {
    let mut out = Vec::with_capacity(indexes.len() * 2);
    for &i in indexes {
        let ll = LatLng::from(cell(i)?);
        out.push(ll.lat());
        out.push(ll.lng());
    }
    Ok(out)
}

/// Convert indexes to h3-js style hex strings (for interop / display).
#[wasm_bindgen]
pub fn u64ToH3Strings(indexes: &[u64]) -> Vec<String> {
    indexes.iter().map(|i| format!("{i:x}")).collect()
}

/// Parse h3-js style hex strings into a `BigUint64Array`.
#[wasm_bindgen]
pub fn h3StringsToU64(indexes: Vec<String>) -> Result<Vec<u64>, JsValue> {
    indexes
        .iter()
        .map(|s| {
            u64::from_str_radix(s, 16).map_err(|_| Code::CellInvalid.into())
        })
        .collect()
}
