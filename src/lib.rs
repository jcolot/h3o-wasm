//! WebAssembly bindings for h3o with the API of h3-js: same function names,
//! arguments, results and error codes.

// The exported names are the names of the h3-js functions.
#![allow(non_snake_case)]

use convert::{
    boundary, cell, cells, check_size, coord, coord_ij, edge, index, lat_lng,
    pair, resolution, rings, strings, vertex, CoordIJ, CoordPair, CoordPairs,
    H3IndexInput, H3IndexInputs, H3IndexRings, H3Indexes, MultiPolygonCoords,
    Name, Numbers, PolygonCoords, SplitLong,
};
use error::Code;
use geo::{Coord, LineString, Polygon};
use h3o::{
    geom::{ContainmentMode, SolventBuilder, TilerBuilder},
    BaseCell, CellIndex, DirectedEdgeIndex, Direction, LatLng, LocalIJ,
    Resolution, Vertex, VertexIndex,
};
use js_sys::{Array, Object, Reflect};
use polyfill::Mode;
use wasm_bindgen::{prelude::*, JsCast};

pub mod bulk;
mod convert;
mod error;
pub mod points;
mod polyfill;

// --------------------------------------------------------------- inspection

/// Convert an H3 index to a pair of 32-bit integers: `[lower, upper]`.
#[wasm_bindgen]
pub fn h3IndexToSplitLong(h3Index: &H3IndexInput) -> SplitLong {
    let bits = index(h3Index);
    let (lower, upper) = (bits as u32, (bits >> 32) as u32);
    Array::of2(&lower.into(), &upper.into()).unchecked_into()
}

/// Get an H3 index from a pair of 32-bit integers.
#[wasm_bindgen]
pub fn splitLongToH3Index(lower: u32, upper: u32) -> String {
    format!("{upper:x}{lower:08x}")
}

/// Whether an index is a valid cell.
#[wasm_bindgen]
pub fn isValidCell(h3Index: &H3IndexInput) -> bool {
    cell(h3Index).is_ok()
}

/// Whether an index is a valid cell, directed edge or vertex.
#[wasm_bindgen]
pub fn isValidIndex(h3Index: &H3IndexInput) -> bool {
    let bits = index(h3Index);
    CellIndex::try_from(bits).is_ok()
        || DirectedEdgeIndex::try_from(bits).is_ok()
        || VertexIndex::try_from(bits).is_ok()
}

// Like in h3-js, the four functions below read the bits of any index: they
// also work on edges and vertexes, and don't check that the index is valid.

const fn resolution_bits(bits: u64) -> u8 {
    (bits >> 52 & 0xf) as u8
}

const fn base_cell_bits(bits: u64) -> u8 {
    (bits >> 45 & 0x7f) as u8
}

const fn digit_bits(bits: u64, res: u8) -> u8 {
    (bits >> (3 * (15 - res)) & 0b111) as u8
}

/// Whether an index is a pentagon.
#[wasm_bindgen]
pub fn isPentagon(h3Index: &H3IndexInput) -> bool {
    let bits = index(h3Index);
    BaseCell::try_from(base_cell_bits(bits)).is_ok_and(BaseCell::is_pentagon)
        && (1..=resolution_bits(bits)).all(|res| digit_bits(bits, res) == 0)
}

/// Whether the resolution of an index is Class III (rotated versus the
/// icosahedron).
#[wasm_bindgen]
pub fn isResClassIII(h3Index: &H3IndexInput) -> bool {
    resolution_bits(index(h3Index)) % 2 == 1
}

/// Get the base cell (0-121) of an index.
#[wasm_bindgen]
pub fn getBaseCellNumber(h3Index: &H3IndexInput) -> u8 {
    base_cell_bits(index(h3Index))
}

/// Get an indexing digit (0-7) of an index, at a resolution from 1 to 15.
#[wasm_bindgen]
pub fn getIndexDigit(
    h3Index: &H3IndexInput,
    digit: f64,
) -> Result<u8, JsValue> {
    let res = u8::from(resolution(digit)?);
    if res == 0 {
        return Err(Code::ResDomain.into());
    }
    Ok(digit_bits(index(h3Index), res))
}

/// Get the icosahedron faces (0-19) that a cell intersects.
#[wasm_bindgen]
pub fn getIcosahedronFaces(h3Index: &H3IndexInput) -> Result<Numbers, JsValue> {
    let faces = cell(h3Index)?.icosahedron_faces();
    let array: Array =
        faces.iter().map(|f| JsValue::from(u8::from(f))).collect();
    Ok(array.unchecked_into())
}

/// Get the resolution (0-15) of a cell, or -1 if it is invalid.
#[wasm_bindgen]
pub fn getResolution(h3Index: &H3IndexInput) -> i32 {
    cell(h3Index).map_or(-1, |cell| u8::from(cell.resolution()).into())
}

/// Create a cell from its base cell and its indexing digits, one for each
/// resolution from 1. `res` must be the number of digits, if given.
#[wasm_bindgen]
pub fn constructCell(
    baseCellNumber: f64,
    digits: &Numbers,
    res: Option<f64>,
) -> Result<String, JsValue> {
    let digits = digits.dyn_ref::<Array>().ok_or(Code::DigitDomain)?;
    let len = digits.length();
    if len > 15 || res.is_some_and(|res| res != f64::from(len)) {
        return Err(Code::DigitDomain.with_value(len));
    }
    if baseCellNumber.fract() != 0. || !(0. ..=121.).contains(&baseCellNumber) {
        return Err(Code::BaseCellDomain.into());
    }
    let base_cell = BaseCell::try_from(baseCellNumber as u8)
        .map_err(|_| Code::BaseCellDomain)?;
    let directions = digits
        .iter()
        .map(|digit| {
            let digit = digit
                .as_f64()
                .filter(|d| d.fract() == 0. && (0. ..=6.).contains(d))
                .ok_or(Code::DigitDomain)?;
            Direction::try_from(digit as u8).map_err(|_| Code::DigitDomain)
        })
        .collect::<Result<Vec<_>, Code>>()?;
    // All the parts are in range: only a deleted subsequence can be invalid.
    let cell = CellIndex::from_raw_parts(base_cell, &directions)
        .map_err(|_| Code::DeletedDigit)?;
    Ok(cell.to_string())
}

// ----------------------------------------------------------------- indexing

/// Get the cell that contains a point.
#[wasm_bindgen]
pub fn latLngToCell(lat: f64, lng: f64, res: f64) -> Result<String, JsValue> {
    let res = resolution(res)?;
    let point = LatLng::new(lat, lng).map_err(|_| Code::LatLngDomain)?;
    Ok(point.to_cell(res).to_string())
}

/// Get the center of a cell, as `[lat, lng]`.
#[wasm_bindgen]
pub fn cellToLatLng(h3Index: &H3IndexInput) -> Result<CoordPair, JsValue> {
    Ok(lat_lng(cell(h3Index)?.into()))
}

/// Get the center of a cell, as `[lng, lat]`.
#[wasm_bindgen]
pub fn cellToLngLat(h3Index: &H3IndexInput) -> Result<CoordPair, JsValue> {
    let center = LatLng::from(cell(h3Index)?);
    Ok(coord(center.lat(), center.lng(), true))
}

/// Get the outline of a cell, as `[lat, lng]` points. With `formatAsGeoJson`,
/// the points are `[lng, lat]` and the loop is closed.
#[wasm_bindgen]
pub fn cellToBoundary(
    h3Index: &H3IndexInput,
    formatAsGeoJson: Option<bool>,
) -> Result<CoordPairs, JsValue> {
    let as_geojson = formatAsGeoJson.unwrap_or(false);
    Ok(boundary(&cell(h3Index)?.boundary(), as_geojson, as_geojson))
}

// ---------------------------------------------------------------- hierarchy

/// Checks that a cell has descendants at a resolution, and how many.
pub(crate) fn check_children(
    cell: CellIndex,
    res: Resolution,
    error: Code,
) -> Result<u64, Code> {
    if res < cell.resolution() {
        return Err(error);
    }
    Ok(cell.children_count(res))
}

pub(crate) fn uncompact(
    cells: Vec<CellIndex>,
    res: Resolution,
) -> Result<impl Iterator<Item = CellIndex>, JsValue> {
    let mut count = 0;
    for &cell in &cells {
        count += check_children(cell, res, Code::ResMismatch)?;
    }
    check_size(count)?;
    Ok(CellIndex::uncompact(cells, res))
}

/// Get the ancestor of a cell at a coarser resolution.
#[wasm_bindgen]
pub fn cellToParent(
    h3Index: &H3IndexInput,
    res: f64,
) -> Result<String, JsValue> {
    let parent = cell(h3Index)?
        .parent(resolution(res)?)
        .ok_or(Code::ResMismatch)?;
    Ok(parent.to_string())
}

/// Get the descendants of a cell at a finer resolution. The result is empty
/// if the cell is invalid.
#[wasm_bindgen]
pub fn cellToChildren(
    h3Index: &H3IndexInput,
    res: f64,
) -> Result<H3Indexes, JsValue> {
    let Ok(cell) = cell(h3Index) else {
        return Ok(strings(None::<CellIndex>));
    };
    let res = resolution(res)?;
    check_size(check_children(cell, res, Code::ResDomain)?)?;
    Ok(strings(cell.children(res)))
}

/// Get the number of descendants of a cell at a finer resolution.
#[wasm_bindgen]
pub fn cellToChildrenSize(
    h3Index: &H3IndexInput,
    res: f64,
) -> Result<f64, JsValue> {
    let cell = cell(h3Index)?;
    Ok(check_children(cell, resolution(res)?, Code::ResDomain)? as f64)
}

/// Get the descendant at the center of a cell, at a finer resolution.
#[wasm_bindgen]
pub fn cellToCenterChild(
    h3Index: &H3IndexInput,
    res: f64,
) -> Result<String, JsValue> {
    let child = cell(h3Index)?
        .center_child(resolution(res)?)
        .ok_or(Code::ResDomain)?;
    Ok(child.to_string())
}

/// Get the position of a cell in the ordered list of all the descendants of
/// its ancestor at `parentRes`.
#[wasm_bindgen]
pub fn cellToChildPos(
    h3Index: &H3IndexInput,
    parentRes: f64,
) -> Result<f64, JsValue> {
    let position = cell(h3Index)?
        .child_position(resolution(parentRes)?)
        .ok_or(Code::ResMismatch)?;
    Ok(position as f64)
}

/// Get the descendant of a cell at a position in the ordered list of all its
/// descendants at `childRes`.
#[wasm_bindgen]
pub fn childPosToCell(
    childPos: f64,
    h3Index: &H3IndexInput,
    childRes: f64,
) -> Result<String, JsValue> {
    let cell = cell(h3Index)?;
    let res = resolution(childRes)?;
    let count = check_children(cell, res, Code::ResMismatch)?;
    if !(0. ..count as f64).contains(&childPos) {
        return Err(Code::Domain.into());
    }
    let child = cell.child_at(childPos as u64, res).ok_or(Code::Domain)?;
    Ok(child.to_string())
}

/// Merge complete sets of children in their parents. The cells must be unique
/// and have the same resolution.
#[wasm_bindgen]
pub fn compactCells(h3Set: &H3IndexInputs) -> Result<H3Indexes, JsValue> {
    let mut cells = cells(h3Set)?;
    CellIndex::compact(&mut cells).map_err(Code::from)?;
    Ok(strings(cells))
}

/// Replace cells with their descendants at a resolution.
#[wasm_bindgen]
pub fn uncompactCells(
    compactedSet: &H3IndexInputs,
    res: f64,
) -> Result<H3Indexes, JsValue> {
    let res = resolution(res)?;
    Ok(strings(uncompact(cells(compactedSet)?, res)?))
}

// ----------------------------------------------------------- grid traversal

/// Checks the radius of a disk, and that the disk isn't too large.
pub(crate) fn disk_radius(k: f64) -> Result<u32, JsValue> {
    let k = ring_radius(k)?;
    check_size(3 * u64::from(k) * (u64::from(k) + 1) + 1)?;
    Ok(k)
}

fn ring_radius(k: f64) -> Result<u32, JsValue> {
    if k.fract() != 0. || !(0. ..=f64::from(i32::MAX)).contains(&k) {
        return Err(Code::Domain.into());
    }
    check_size(6 * k as u64)?;
    Ok(k as u32)
}

/// Get the cells within a grid distance of a cell.
#[wasm_bindgen]
pub fn gridDisk(
    h3Index: &H3IndexInput,
    ringSize: f64,
) -> Result<H3Indexes, JsValue> {
    let k = disk_radius(ringSize)?;
    Ok(strings(cell(h3Index)?.grid_disk::<Vec<_>>(k)))
}

/// Get the cells within a grid distance of a cell, as one array for each
/// distance.
#[wasm_bindgen]
pub fn gridDiskDistances(
    h3Index: &H3IndexInput,
    ringSize: f64,
) -> Result<H3IndexRings, JsValue> {
    let k = disk_radius(ringSize)?;
    let mut disk = vec![Vec::new(); k as usize + 1];
    for (cell, distance) in cell(h3Index)?.grid_disk_distances::<Vec<_>>(k) {
        disk[distance as usize].push(cell);
    }
    let array: Array = disk.into_iter().map(strings).collect();
    Ok(array.unchecked_into())
}

/// Get the cells at an exact grid distance of a cell.
#[wasm_bindgen]
pub fn gridRing(
    h3Index: &H3IndexInput,
    ringSize: f64,
) -> Result<H3Indexes, JsValue> {
    let k = ring_radius(ringSize)?;
    Ok(strings(cell(h3Index)?.grid_ring::<Vec<_>>(k)))
}

/// Get the cells at an exact grid distance of a cell. Throws if it finds a
/// pentagon.
#[wasm_bindgen]
pub fn gridRingUnsafe(
    h3Index: &H3IndexInput,
    ringSize: f64,
) -> Result<H3Indexes, JsValue> {
    let k = ring_radius(ringSize)?;
    let ring = cell(h3Index)?
        .grid_ring_fast(k)
        .collect::<Option<Vec<_>>>()
        .ok_or(Code::Pentagon)?;
    Ok(strings(ring))
}

/// Get the grid distance between two cells. Throws if the cells are too far
/// apart, or on both sides of a pentagon.
#[wasm_bindgen]
pub fn gridDistance(
    origin: &H3IndexInput,
    destination: &H3IndexInput,
) -> Result<i32, JsValue> {
    let distance = cell(origin)?.grid_distance(cell(destination)?);
    Ok(distance.map_err(Code::from)?)
}

/// Get a line of neighbor cells between two cells, both included. Throws if
/// `gridDistance` does.
#[wasm_bindgen]
pub fn gridPathCells(
    origin: &H3IndexInput,
    destination: &H3IndexInput,
) -> Result<H3Indexes, JsValue> {
    let (origin, destination) = (cell(origin)?, cell(destination)?);
    let path = |from: CellIndex, to| {
        from.grid_path_cells(to)?.collect::<Result<Vec<_>, _>>()
    };
    // Near a pentagon, the line may exist only from the other end.
    let cells = path(origin, destination).or_else(|error| {
        origin.grid_distance(destination)?;
        let mut cells = path(destination, origin).map_err(|_| error)?;
        cells.reverse();
        Ok(cells)
    });
    Ok(strings(cells.map_err(
        |error: h3o::error::LocalIjError| Code::from(error),
    )?))
}

/// Get the coordinates of a cell in a local system anchored on `origin`.
#[wasm_bindgen]
pub fn cellToLocalIj(
    origin: &H3IndexInput,
    destination: &H3IndexInput,
) -> Result<CoordIJ, JsValue> {
    let coord = cell(destination)?
        .to_local_ij(cell(origin)?)
        .map_err(Code::from)?
        .coord;
    let object = Object::new();
    Reflect::set(&object, &"i".into(), &coord.i.into())?;
    Reflect::set(&object, &"j".into(), &coord.j.into())?;
    Ok(object.unchecked_into())
}

/// Get the cell at some coordinates in a local system anchored on `origin`.
#[wasm_bindgen]
pub fn localIjToCell(
    origin: &H3IndexInput,
    coords: &CoordIJ,
) -> Result<String, JsValue> {
    let coord = coord_ij(coords)?;
    let cell = CellIndex::try_from(LocalIJ::new(cell(origin)?, coord))
        .map_err(Code::from)?;
    Ok(cell.to_string())
}

// ------------------------------------------------------------------ regions

/// The cells whose center is in a polygon, given as rings of `(lat, lng)` in
/// degrees.
pub(crate) fn cells_in_polygon(
    mut rings: Vec<Vec<(f64, f64)>>,
    res: Resolution,
) -> Result<Vec<CellIndex>, JsValue> {
    // h3o's tiler misplaces the holes of polygons that cross the antimeridian.
    if rings.len() > 1 && polyfill::is_transmeridian(&rings[0]) {
        return polyfill::polygon_to_cells(rings, res, Mode::Center);
    }

    for ring in &mut rings {
        if ring.first() != ring.last() {
            ring.push(ring[0]);
        }
    }
    // A closed ring with less than 4 points has no area.
    let has_area = |ring: &Vec<_>| ring.len() >= 4;
    if !rings.first().is_some_and(has_area) {
        return Ok(Vec::new());
    }
    let mut rings = rings.into_iter().filter(has_area).map(|ring| {
        ring.into_iter()
            .map(|(y, x)| Coord { x, y })
            .collect::<LineString>()
    });
    let exterior = rings.next().ok_or(Code::Failed)?;
    let polygon = Polygon::new(exterior, rings.collect());

    let mut tiler = TilerBuilder::new(res)
        .containment_mode(ContainmentMode::ContainsCentroid)
        .build();
    tiler.add(polygon).map_err(|_| Code::Failed)?;
    Ok(tiler.into_coverage().collect())
}

/// Get the cells whose center is in a polygon.
///
/// `coordinates` is a list of rings: the exterior, then the holes. It can also
/// be only the exterior. The points are `[lat, lng]`, or `[lng, lat]` with
/// `isGeoJson`.
#[wasm_bindgen]
pub fn polygonToCells(
    coordinates: &PolygonCoords,
    res: f64,
    isGeoJson: Option<bool>,
) -> Result<H3Indexes, JsValue> {
    let res = resolution(res)?;
    let rings = rings(coordinates, isGeoJson.unwrap_or(false))?;
    Ok(strings(cells_in_polygon(rings, res)?))
}

/// Get the cells of a polygon, with a choice of containment mode: a value of
/// `POLYGON_TO_CELLS_FLAGS`. See `polygonToCells` for the other arguments.
#[wasm_bindgen]
pub fn polygonToCellsExperimental(
    coordinates: &PolygonCoords,
    res: f64,
    flags: &Name,
    isGeoJson: Option<bool>,
) -> Result<H3Indexes, JsValue> {
    let res = resolution(res)?;
    let mode = match flags.as_string().as_deref() {
        Some("containmentCenter") => Mode::Center,
        Some("containmentFull") => Mode::Full,
        Some("containmentOverlapping") => Mode::Overlapping,
        Some("containmentOverlappingBbox") => Mode::OverlappingBbox,
        _ => return Err(Code::OptionInvalid.with_value(display(flags))),
    };
    let rings = rings(coordinates, isGeoJson.unwrap_or(false))?;
    Ok(strings(polyfill::polygon_to_cells(rings, res, mode)?))
}

/// Get the outlines of a set of cells: a list of polygons, each a list of
/// rings. The cells must be unique and have the same resolution.
///
/// The points are `[lat, lng]`. With `formatAsGeoJson`, they are `[lng, lat]`
/// and the rings are closed.
#[wasm_bindgen]
pub fn cellsToMultiPolygon(
    h3Indexes: &H3IndexInputs,
    formatAsGeoJson: Option<bool>,
) -> Result<MultiPolygonCoords, JsValue> {
    let as_geojson = formatAsGeoJson.unwrap_or(false);
    let polygons = SolventBuilder::new()
        .build()
        .dissolve(cells(h3Indexes)?)
        .map_err(Code::from)?;

    let ring = |ring: &LineString| {
        let len = ring.0.len() - usize::from(!as_geojson);
        let points = ring.0[..len].iter();
        points
            .map(|p| coord(p.y, p.x, as_geojson))
            .collect::<Array>()
    };
    let polygons: Array = polygons
        .iter()
        .map(|polygon| {
            std::iter::once(polygon.exterior())
                .chain(polygon.interiors())
                .map(ring)
                .collect::<Array>()
        })
        .collect();
    Ok(polygons.unchecked_into())
}

// ----------------------------------------------------------- directed edges

/// Whether two cells share an edge.
#[wasm_bindgen]
pub fn areNeighborCells(
    origin: &H3IndexInput,
    destination: &H3IndexInput,
) -> Result<bool, JsValue> {
    let are_neighbors = cell(origin)?.is_neighbor_with(cell(destination)?);
    Ok(are_neighbors.map_err(|_| Code::ResMismatch)?)
}

/// Get the edge from a cell to its neighbor.
#[wasm_bindgen]
pub fn cellsToDirectedEdge(
    origin: &H3IndexInput,
    destination: &H3IndexInput,
) -> Result<String, JsValue> {
    let edge = cell(origin)?
        .edge(cell(destination)?)
        .ok_or(Code::NotNeighbors)?;
    Ok(edge.to_string())
}

/// Get the origin cell of an edge.
#[wasm_bindgen]
pub fn getDirectedEdgeOrigin(
    edgeIndex: &H3IndexInput,
) -> Result<String, JsValue> {
    Ok(edge(edgeIndex)?.origin().to_string())
}

/// Get the destination cell of an edge.
#[wasm_bindgen]
pub fn getDirectedEdgeDestination(
    edgeIndex: &H3IndexInput,
) -> Result<String, JsValue> {
    Ok(edge(edgeIndex)?.destination().to_string())
}

/// Whether an index is a valid directed edge.
#[wasm_bindgen]
pub fn isValidDirectedEdge(edgeIndex: &H3IndexInput) -> bool {
    edge(edgeIndex).is_ok()
}

/// Get the `[origin, destination]` cells of an edge.
#[wasm_bindgen]
pub fn directedEdgeToCells(
    edgeIndex: &H3IndexInput,
) -> Result<H3Indexes, JsValue> {
    let (origin, destination) = edge(edgeIndex)?.cells();
    Ok(strings([origin, destination]))
}

/// Get all the edges from a cell.
#[wasm_bindgen]
pub fn originToDirectedEdges(
    h3Index: &H3IndexInput,
) -> Result<H3Indexes, JsValue> {
    // h3o >= 0.10 yields edges counter-clockwise; H3/h3-js order them by
    // edge number, i.e. ascending index.
    let mut edges: Vec<_> = cell(h3Index)?.edges().collect();
    edges.sort_unstable();
    Ok(strings(edges))
}

/// Get the points of an edge, as `[lat, lng]`, or `[lng, lat]` with
/// `formatAsGeoJson`.
#[wasm_bindgen]
pub fn directedEdgeToBoundary(
    edgeIndex: &H3IndexInput,
    formatAsGeoJson: Option<bool>,
) -> Result<CoordPairs, JsValue> {
    let as_geojson = formatAsGeoJson.unwrap_or(false);
    Ok(boundary(&edge(edgeIndex)?.boundary(), as_geojson, false))
}

/// Get the same edge in the other direction.
#[wasm_bindgen]
pub fn reverseDirectedEdge(
    edgeIndex: &H3IndexInput,
) -> Result<String, JsValue> {
    Ok(edge(edgeIndex)?.reverse().to_string())
}

// ---------------------------------------------------------------- vertexes

/// Get a vertex of a cell, from its number (0-5, or 0-4 for a pentagon).
#[wasm_bindgen]
pub fn cellToVertex(
    h3Index: &H3IndexInput,
    vertexNum: f64,
) -> Result<String, JsValue> {
    let cell = cell(h3Index)?;
    if vertexNum.fract() != 0. || !(0. ..=5.).contains(&vertexNum) {
        return Err(Code::Domain.into());
    }
    let vertex = Vertex::try_from(vertexNum as u8)
        .ok()
        .and_then(|vertex| cell.vertex(vertex))
        .ok_or(Code::Domain)?;
    Ok(vertex.to_string())
}

/// Get all the vertexes of a cell.
#[wasm_bindgen]
pub fn cellToVertexes(h3Index: &H3IndexInput) -> Result<H3Indexes, JsValue> {
    Ok(strings(cell(h3Index)?.vertexes()))
}

/// Get the position of a vertex, as `[lat, lng]`.
#[wasm_bindgen]
pub fn vertexToLatLng(h3Index: &H3IndexInput) -> Result<CoordPair, JsValue> {
    Ok(lat_lng(vertex(h3Index)?.into()))
}

/// Whether an index is a valid vertex.
#[wasm_bindgen]
pub fn isValidVertex(h3Index: &H3IndexInput) -> bool {
    vertex(h3Index).is_ok()
}

// ------------------------------------------------------------- measurements

/// A value for an error message.
fn display(value: &JsValue) -> String {
    value.as_string().unwrap_or_else(|| {
        if value.is_undefined() {
            "undefined".to_owned()
        } else {
            format!("{value:?}")
        }
    })
}

fn unknown_unit(unit: &Name) -> JsValue {
    Code::UnknownUnit.with_value(display(unit))
}

/// Get the distance between two `[lat, lng]` points, in `m`, `km` or `rads`.
#[wasm_bindgen]
pub fn greatCircleDistance(
    latLng1: &CoordPair,
    latLng2: &CoordPair,
    unit: &Name,
) -> Result<f64, JsValue> {
    let point = |value| {
        let (lat, lng) = pair(value).ok_or(Code::LatLngDomain)?;
        LatLng::new(lat, lng).map_err(|_| Code::LatLngDomain)
    };
    let (a, b) = (point(latLng1)?, point(latLng2)?);
    match unit.as_string().as_deref() {
        Some("m") => Ok(a.distance_m(b)),
        Some("km") => Ok(a.distance_km(b)),
        Some("rads") => Ok(a.distance_rads(b)),
        _ => Err(unknown_unit(unit)),
    }
}

/// Get the exact area of a cell, in `m2`, `km2` or `rads2`.
#[wasm_bindgen]
pub fn cellArea(h3Index: &H3IndexInput, unit: &Name) -> Result<f64, JsValue> {
    let cell = cell(h3Index)?;
    match unit.as_string().as_deref() {
        Some("m2") => Ok(cell.area_m2()),
        Some("km2") => Ok(cell.area_km2()),
        Some("rads2") => Ok(cell.area_rads2()),
        _ => Err(unknown_unit(unit)),
    }
}

/// Get the exact length of an edge, in `m`, `km` or `rads`.
#[wasm_bindgen]
pub fn edgeLength(
    edgeIndex: &H3IndexInput,
    unit: &Name,
) -> Result<f64, JsValue> {
    let edge = edge(edgeIndex)?;
    match unit.as_string().as_deref() {
        Some("m") => Ok(edge.length_m()),
        Some("km") => Ok(edge.length_km()),
        Some("rads") => Ok(edge.length_rads()),
        _ => Err(unknown_unit(unit)),
    }
}

/// Get the average area of the hexagons at a resolution, in `m2` or `km2`.
#[wasm_bindgen]
pub fn getHexagonAreaAvg(res: f64, unit: &Name) -> Result<f64, JsValue> {
    let res = resolution(res)?;
    match unit.as_string().as_deref() {
        Some("m2") => Ok(res.area_m2()),
        Some("km2") => Ok(res.area_km2()),
        _ => Err(unknown_unit(unit)),
    }
}

/// Get the average edge length of the hexagons at a resolution, in `m` or
/// `km`.
#[wasm_bindgen]
pub fn getHexagonEdgeLengthAvg(res: f64, unit: &Name) -> Result<f64, JsValue> {
    let res = resolution(res)?;
    match unit.as_string().as_deref() {
        Some("m") => Ok(res.edge_length_m()),
        Some("km") => Ok(res.edge_length_km()),
        _ => Err(unknown_unit(unit)),
    }
}

// ------------------------------------------------------------ miscellaneous

/// Get the number of cells at a resolution.
#[wasm_bindgen]
pub fn getNumCells(res: f64) -> Result<f64, JsValue> {
    Ok(resolution(res)?.cell_count() as f64)
}

/// Get all the cells at resolution 0.
#[wasm_bindgen]
pub fn getRes0Cells() -> H3Indexes {
    strings(CellIndex::base_cells())
}

/// Get the 12 pentagons at a resolution.
#[wasm_bindgen]
pub fn getPentagons(res: f64) -> Result<H3Indexes, JsValue> {
    Ok(strings(resolution(res)?.pentagons()))
}

/// Convert degrees to radians.
#[wasm_bindgen]
pub fn degsToRads(deg: f64) -> f64 {
    deg * std::f64::consts::PI / 180.
}

/// Convert radians to degrees.
#[wasm_bindgen]
pub fn radsToDegs(rad: f64) -> f64 {
    rad * 180. / std::f64::consts::PI
}
