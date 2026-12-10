//! Conversions between JS values and h3o types, and the TypeScript types of
//! the string API (the same names as in h3-js).

use crate::error::Code;
use h3o::{
    Boundary, CellIndex, DirectedEdgeIndex, LatLng, Resolution, VertexIndex,
};
use js_sys::{Array, Reflect};
use wasm_bindgen::{prelude::*, JsCast};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r"
/** 64-bit hexadecimal string representation of an H3 index. */
export type H3Index = string;
/** An H3 index as a string, or as two 32-bit integers: [lower, upper]. */
export type H3IndexInput = string | number[];
/** Two 32-bit integers representing a 64-bit value: [lower, upper]. */
export type SplitLong = number[];
/** [lat, lng] in degrees, or [lng, lat] if GeoJSON is requested. */
export type CoordPair = number[];
export interface CoordIJ {
  i: number;
  j: number;
}
/** The errors thrown by this library, with the error codes of H3. */
export interface H3Error extends Error {
  code: number;
}
";

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "H3IndexInput")]
    pub type H3IndexInput;
    #[wasm_bindgen(typescript_type = "H3IndexInput[]")]
    pub type H3IndexInputs;
    #[wasm_bindgen(typescript_type = "H3Index[]")]
    pub type H3Indexes;
    #[wasm_bindgen(typescript_type = "H3Index[][]")]
    pub type H3IndexRings;
    #[wasm_bindgen(typescript_type = "SplitLong")]
    pub type SplitLong;
    #[wasm_bindgen(typescript_type = "CoordPair")]
    pub type CoordPair;
    #[wasm_bindgen(typescript_type = "CoordPair[]")]
    pub type CoordPairs;
    #[wasm_bindgen(typescript_type = "CoordPair[][][]")]
    pub type MultiPolygonCoords;
    #[wasm_bindgen(typescript_type = "number[][] | number[][][]")]
    pub type PolygonCoords;
    #[wasm_bindgen(typescript_type = "CoordIJ")]
    pub type CoordIJ;
    #[wasm_bindgen(typescript_type = "number[]")]
    pub type Numbers;
    #[wasm_bindgen(typescript_type = "string")]
    pub type Name;
}

// ------------------------------------------------------------------- input

/// Reads an index, or 0 (never a valid index) if it is malformed.
pub(crate) fn index(value: &JsValue) -> u64 {
    if let Some(hex) = value.as_string() {
        // `from_str_radix` accepts a leading `+`.
        return if hex.starts_with('+') {
            0
        } else {
            u64::from_str_radix(&hex, 16).unwrap_or(0)
        };
    }
    let Some(parts) = value.dyn_ref::<Array>().filter(|a| a.length() == 2)
    else {
        return 0;
    };
    // Both signed and unsigned 32-bit integers are in use.
    let part = |i| {
        let n = parts.get(i).as_f64().filter(|n| n.fract() == 0.)?;
        Some(u64::from(n as i64 as u32))
    };
    match (part(0), part(1)) {
        (Some(lower), Some(upper)) => upper << 32 | lower,
        _ => 0,
    }
}

pub(crate) fn cell(value: &JsValue) -> Result<CellIndex, Code> {
    CellIndex::try_from(index(value)).map_err(|_| Code::CellInvalid)
}

pub(crate) fn edge(value: &JsValue) -> Result<DirectedEdgeIndex, Code> {
    DirectedEdgeIndex::try_from(index(value)).map_err(|_| Code::DirEdgeInvalid)
}

pub(crate) fn vertex(value: &JsValue) -> Result<VertexIndex, Code> {
    VertexIndex::try_from(index(value)).map_err(|_| Code::VertexInvalid)
}

/// Reads a list of cells. `null` and `undefined` are empty lists.
pub(crate) fn cells(value: &JsValue) -> Result<Vec<CellIndex>, Code> {
    if value.is_null() || value.is_undefined() {
        return Ok(Vec::new());
    }
    let array = value.dyn_ref::<Array>().ok_or(Code::CellInvalid)?;
    array.iter().map(|value| cell(&value)).collect()
}

/// Checks a resolution. It is an `f64` so that fractions, `NaN` and
/// `undefined` are refused instead of being rounded.
pub(crate) fn resolution(res: f64) -> Result<Resolution, Code> {
    if res.fract() != 0. || !(0. ..=15.).contains(&res) {
        return Err(Code::ResDomain);
    }
    Resolution::try_from(res as u8).map_err(|_| Code::ResDomain)
}

/// Reads a `[first, second]` pair of numbers.
pub(crate) fn pair(value: &JsValue) -> Option<(f64, f64)> {
    let array = value.dyn_ref::<Array>()?;
    Some((array.get(0).as_f64()?, array.get(1).as_f64()?))
}

/// Reads the rings of a polygon as `(lat, lng)` in degrees. The input is a
/// list of rings (the exterior, then the holes), or only the exterior.
pub(crate) fn rings(
    value: &JsValue,
    is_geojson: bool,
) -> Result<Vec<Vec<(f64, f64)>>, Code> {
    let ring = |value: &JsValue| {
        let points = value.dyn_ref::<Array>().ok_or(Code::Failed)?;
        points
            .iter()
            .map(|point| {
                let (a, b) = pair(&point)
                    .filter(|(a, b)| a.is_finite() && b.is_finite())
                    .ok_or(Code::LatLngDomain)?;
                Ok(if is_geojson { (b, a) } else { (a, b) })
            })
            .collect::<Result<Vec<_>, Code>>()
    };
    let array = value.dyn_ref::<Array>().ok_or(Code::Failed)?;
    let is_single_ring = array
        .get(0)
        .dyn_ref::<Array>()
        .is_some_and(|first| first.get(0).as_f64().is_some());
    if is_single_ring {
        Ok(vec![ring(value)?])
    } else {
        array.iter().map(|value| ring(&value)).collect()
    }
}

/// Refuses outputs too large for a JS array or for the WASM memory.
pub(crate) fn check_size(count: u64) -> Result<(), JsValue> {
    if count > u64::from(u32::MAX) {
        return Err(Code::ArrayLength.with_value(count));
    }
    let bytes = count * 8;
    if bytes > i32::MAX as u64 {
        return Err(Code::MemoryAlloc.with_value(bytes));
    }
    Ok(())
}

// ------------------------------------------------------------------ output

/// An array of indexes, as strings.
pub(crate) fn strings<T: ToString>(
    indexes: impl IntoIterator<Item = T>,
) -> H3Indexes {
    let array = Array::new();
    for index in indexes {
        array.push(&JsValue::from_str(&index.to_string()));
    }
    array.unchecked_into()
}

pub(crate) fn coord(lat: f64, lng: f64, as_geojson: bool) -> CoordPair {
    let (a, b) = if as_geojson { (lng, lat) } else { (lat, lng) };
    Array::of2(&a.into(), &b.into()).unchecked_into()
}

pub(crate) fn boundary(
    boundary: &Boundary,
    as_geojson: bool,
    close: bool,
) -> CoordPairs {
    let array = Array::new();
    let first = boundary.iter().take(usize::from(close));
    for point in boundary.iter().chain(first) {
        array.push(&coord(point.lat(), point.lng(), as_geojson));
    }
    array.unchecked_into()
}

pub(crate) fn lat_lng(point: LatLng) -> CoordPair {
    coord(point.lat(), point.lng(), false)
}

pub(crate) fn coord_ij(value: &JsValue) -> Result<h3o::CoordIJ, JsValue> {
    let get = |key: &str| {
        Reflect::get(value, &key.into())
            .ok()
            .and_then(|n| n.as_f64())
    };
    match (get("i"), get("j")) {
        (Some(i), Some(j)) => Ok(h3o::CoordIJ::new(i as i32, j as i32)),
        _ => Err(js_sys::Error::new(
            "Coordinates must be provided as an {i, j} object",
        )
        .into()),
    }
}
