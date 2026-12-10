//! Numeric bulk API.
//!
//! Every function here takes and returns H3 indexes as raw `u64`s, which
//! wasm-bindgen maps to `bigint` / `BigUint64Array` on the JS side. Cell sets
//! cross the JS/WASM boundary as a single typed-array copy instead of one
//! hex string per cell, which is where the string API spends most of its time.
//!
//! Coordinates are passed as flat `Float64Array`s of `[lat, lng, lat, lng, ...]`
//! in degrees, matching the h3-js argument order.

use geo::{Coord, LineString, Polygon};
use h3o::{
    geom::{ContainmentMode, TilerBuilder},
    CellIndex, LatLng, Resolution,
};
use wasm_bindgen::prelude::*;

fn err(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

pub(crate) fn cell(index: u64) -> Result<CellIndex, JsValue> {
    CellIndex::try_from(index).map_err(err)
}

pub(crate) fn resolution(res: u8) -> Result<Resolution, JsValue> {
    Resolution::try_from(res).map_err(err)
}

fn cells(indexes: &[u64]) -> Result<Vec<CellIndex>, JsValue> {
    indexes.iter().map(|&i| cell(i)).collect()
}

fn to_u64(cells: impl IntoIterator<Item = CellIndex>) -> Vec<u64> {
    cells.into_iter().map(u64::from).collect()
}

fn ring(coords: &[f64]) -> Result<LineString<f64>, JsValue> {
    if !coords.len().is_multiple_of(2) {
        return Err(JsValue::from_str(
            "coordinates must be a flat [lat, lng, ...] array of even length",
        ));
    }
    Ok(LineString(
        coords
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[lat, lng]| Coord { x: lng, y: lat })
            .collect(),
    ))
}

/// Index many points at once. `coords` is `[lat, lng, lat, lng, ...]`.
#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn latLngToCellsU64(coords: &[f64], res: u8) -> Result<Vec<u64>, JsValue> {
    let res = resolution(res)?;
    let _ = ring(coords)?; // length check
    coords
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[lat, lng]| {
            LatLng::new(lat, lng)
                .map(|ll| u64::from(ll.to_cell(res)))
                .map_err(err)
        })
        .collect()
}

/// Same semantics as h3-js `polygonToCells` (centroid containment).
/// `outer` is the exterior ring; `holes` is a flat concatenation of hole rings
/// whose lengths (in points) are given by `holeSizes`.
#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn polygonToCellsU64(
    outer: &[f64],
    res: u8,
    holes: Option<Vec<f64>>,
    holeSizes: Option<Vec<u32>>,
) -> Result<Vec<u64>, JsValue> {
    let res = resolution(res)?;
    let exterior = ring(outer)?;

    let mut interiors = Vec::new();
    if let (Some(holes), Some(sizes)) = (holes, holeSizes) {
        let mut offset = 0usize;
        for size in sizes {
            let end = offset + 2 * size as usize;
            let slice = holes.get(offset..end).ok_or_else(|| {
                JsValue::from_str("holeSizes exceed holes length")
            })?;
            interiors.push(ring(slice)?);
            offset = end;
        }
    }

    let mut tiler = TilerBuilder::new(res)
        .containment_mode(ContainmentMode::ContainsCentroid)
        .build();
    tiler.add(Polygon::new(exterior, interiors)).map_err(err)?;
    Ok(to_u64(tiler.into_coverage()))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToChildrenU64(index: u64, res: u8) -> Result<Vec<u64>, JsValue> {
    Ok(to_u64(cell(index)?.children(resolution(res)?)))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn gridDiskU64(index: u64, k: u32) -> Result<Vec<u64>, JsValue> {
    Ok(to_u64(cell(index)?.grid_disk::<Vec<_>>(k)))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn compactCellsU64(indexes: &[u64]) -> Result<Vec<u64>, JsValue> {
    let mut cells = cells(indexes)?;
    CellIndex::compact(&mut cells).map_err(err)?;
    Ok(to_u64(cells))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn uncompactCellsU64(
    indexes: &[u64],
    res: u8,
) -> Result<Vec<u64>, JsValue> {
    Ok(to_u64(CellIndex::uncompact(
        cells(indexes)?,
        resolution(res)?,
    )))
}

/// Flat `[lat, lng, lat, lng, ...]` centers for many cells.
#[allow(non_snake_case)]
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
#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn u64ToH3Strings(indexes: &[u64]) -> Vec<String> {
    indexes.iter().map(|i| format!("{i:x}")).collect()
}

/// Parse h3-js style hex strings into a `BigUint64Array`.
#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn h3StringsToU64(indexes: Vec<String>) -> Result<Vec<u64>, JsValue> {
    indexes
        .iter()
        .map(|s| u64::from_str_radix(s, 16).map_err(err))
        .collect()
}
