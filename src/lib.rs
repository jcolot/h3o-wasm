use h3o::{
    geom::{ContainmentMode, TilerBuilder},
    CellIndex, DirectedEdgeIndex, LatLng, Resolution, Vertex, VertexIndex,
};
use wasm_bindgen::prelude::*;

use geo::{Coord, LineString, Polygon};
use js_sys::Array;
use serde_wasm_bindgen::from_value;

pub mod bulk;
pub mod points;

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn isValidCell(hex_index: &str) -> bool {
    if let Ok(index) = u64::from_str_radix(hex_index, 16) {
        if let Ok(_) = CellIndex::try_from(index) {
            return true;
        }
    }
    false
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn getResolution(h3Index: &str) -> Result<u8, JsValue> {
    let h3_index = u64::from_str_radix(h3Index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(h3_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let resolution_value: u8 = cell_index.resolution().into();
    Ok(resolution_value)
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn isResClassIII(hex_index: &str) -> Result<bool, JsValue> {
    let index = u64::from_str_radix(hex_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let resolution: Resolution = cell_index.resolution();
    Ok(resolution.is_class3())
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn getBaseCellNumber(h3Index: &str) -> Result<u32, JsValue> {
    let h3_index = u64::from_str_radix(h3Index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(h3_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let base_cell_u8: u8 = cell_index.base_cell().into();
    let base_cell_number = base_cell_u8 as u32;

    Ok(base_cell_number)
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn isPentagon(hex_index: &str) -> Result<bool, JsValue> {
    // Attempt to parse the hexadecimal string to a u64
    let index = u64::from_str_radix(hex_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let pentagon = cell_index.is_pentagon();

    Ok(pentagon)
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellArea(h3Index: &str, unit: &str) -> Result<f64, JsValue> {
    // Attempt to parse the hexadecimal string to a u64
    let h3_index_u64 = u64::from_str_radix(h3Index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    // Use the parsed index to create a CellIndex and proceed as before
    let cell_index = CellIndex::try_from(h3_index_u64)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let area = match unit {
        "km2" => cell_index.area_km2(),
        "m2" => cell_index.area_m2(),
        "rads2" => cell_index.area_rads2(),
        _ => {
            return Err(JsValue::from_str(
                "Invalid unit specified. Use 'km2','m2' or 'rads2'.",
            ))
        }
    };

    Ok(area)
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn edgeLength(edge_index: &str, unit: &str) -> Result<f64, JsValue> {
    // Attempt to parse the hexadecimal string to a u64
    let index = u64::from_str_radix(edge_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    // Use the parsed index to create a CellIndex and proceed as before
    let directed_edge_index = DirectedEdgeIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let edge_length = match unit {
        "km" => directed_edge_index.length_km(),
        "m" => directed_edge_index.length_m(),
        "rads" => directed_edge_index.length_rads(),
        _ => {
            return Err(JsValue::from_str(
                "Invalid unit specified. Use 'km','m' or 'rads'.",
            ))
        }
    };

    Ok(edge_length)
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToLatLng(h3_index: &str) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let latlng = LatLng::from(cell_index);

    let lat = latlng.lat();
    let lng = latlng.lng();

    let latlng_array = Array::new();
    latlng_array.push(&JsValue::from_f64(lat));
    latlng_array.push(&JsValue::from_f64(lng));

    Ok(latlng_array.into())
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToLngLat(h3_index: &str) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let latlng = LatLng::from(cell_index);

    let lng = latlng.lng();
    let lat = latlng.lat();

    let lnglat_array = Array::new();
    lnglat_array.push(&JsValue::from_f64(lng));
    lnglat_array.push(&JsValue::from_f64(lat));

    Ok(lnglat_array.into())
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToBoundary(h3_index: &str) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let boundary = cell_index.boundary();

    // Collect all coordinates into a Vec<JsValue>
    let boundary_vec: Vec<JsValue> = boundary
        .iter()
        .map(|latlng| {
            let coord_array = js_sys::Array::of2(
                &JsValue::from_f64(latlng.lat()),
                &JsValue::from_f64(latlng.lng()),
            );
            coord_array.into()
        })
        .collect();

    // Convert the Vec<JsValue> into a js_sys::Array
    let boundary_array = js_sys::Array::from(&boundary_vec.into());

    Ok(boundary_array.into())
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToChildren(h3_index: &str, res: u8) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let resolution = Resolution::try_from(res).map_err(|e| {
        JsValue::from_str(&format!("Invalid resolution: {}", e))
    })?;

    let children = cell_index.children(resolution);

    let children_vec: Vec<_> = children
        .into_iter()
        .map(|child| JsValue::from_str(&child.to_string()))
        .collect();

    let js_array = js_sys::Array::from(&children_vec.into());

    Ok(js_array.into())
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToParent(h3_index: &str, res: u8) -> Result<JsValue, JsValue> {
    // Try converting the input h3Index string to a CellIndex
    let h3_index_u64 = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(h3_index_u64)
        .map_err(|e| JsValue::from_str(&format!("Invalid H3 index: {}", e)))?;

    let resolution = Resolution::try_from(res).map_err(|e| {
        JsValue::from_str(&format!("Invalid resolution: {}", e))
    })?;

    let parent = cell_index.parent(resolution).ok_or_else(|| {
        JsValue::from_str("Failed to find parent at given resolution")
    })?;

    Ok(JsValue::from_str(&parent.to_string()))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToCenterChild(h3Index: &str, res: u8) -> Result<JsValue, JsValue> {
    let h3_index_u64 = u64::from_str_radix(h3Index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(h3_index_u64)
        .map_err(|e| JsValue::from_str(&format!("Invalid H3 index: {}", e)))?;

    let resolution = Resolution::try_from(res).map_err(|e| {
        JsValue::from_str(&format!("Invalid resolution: {}", e))
    })?;

    let center_child =
        cell_index.center_child(resolution).ok_or_else(|| {
            JsValue::from_str("Failed to find center child at given resolution")
        })?;

    Ok(JsValue::from_str(&center_child.to_string()))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn latLngToCell(
    lat: f64,
    lng: f64,
    resolution: u8,
) -> Result<JsValue, JsValue> {
    let ll =
        LatLng::new(lat, lng).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let resolution = Resolution::try_from(resolution)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let cellIndex = ll.to_cell(resolution);

    Ok(JsValue::from_str(&cellIndex.to_string()))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToLocalIj(
    h3_origin_index: &str,
    h3_index: &str,
) -> Result<JsValue, JsValue> {
    let h3_origin_index_u64 = u64::from_str_radix(h3_origin_index, 16)
        .map_err(|e| {
            JsValue::from_str(&format!("Invalid origin hex string: {}", e))
        })?;

    let cell_origin_index =
        CellIndex::try_from(h3_origin_index_u64).map_err(|e| {
            JsValue::from_str(&format!("Invalid origin H3 index: {}", e))
        })?;

    let h3_index_u64 = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(h3_index_u64)
        .map_err(|e| JsValue::from_str(&format!("Invalid H3 index: {}", e)))?;

    let local_ij = cell_index
        .to_local_ij(cell_origin_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let coords = local_ij.coord;
    let i = coords.i;
    let j = coords.j;

    let obj = js_sys::Object::new();
    js_sys::Reflect::set(&obj, &JsValue::from_str("i"), &JsValue::from(i))
        .unwrap();
    js_sys::Reflect::set(&obj, &JsValue::from_str("j"), &JsValue::from(j))
        .unwrap();

    Ok(obj.into())
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn polygonToCells(
    polygon_js: &JsValue,
    resolution_js: u8,
) -> Result<JsValue, JsValue> {
    let resolution = Resolution::try_from(resolution_js)
        .map_err(|_| JsValue::from_str("Invalid resolution"))?;

    let polygon_coords: Vec<Vec<f64>> = from_value(polygon_js.clone())
        .map_err(|_| {
            JsValue::from_str("Failed to parse polygon coordinates")
        })?;

    let exterior_coords: Vec<Coord<f64>> = polygon_coords
        .iter()
        .map(|pair| Coord {
            x: pair[1],
            y: pair[0],
        })
        .collect();

    let polygon = Polygon::new(LineString(exterior_coords), vec![]);

    let mut tiler = TilerBuilder::new(resolution)
        .containment_mode(ContainmentMode::ContainsCentroid) // same as h3-js
        .build();

    tiler
        .add(polygon)
        .map_err(|_| JsValue::from_str("Failed to add polygon to tiler"))?;

    let cells_iter = tiler.into_coverage();

    let cells_array = js_sys::Array::new();
    for cell_index in cells_iter {
        cells_array.push(&JsValue::from_str(&cell_index.to_string()));
    }

    Ok(JsValue::from(cells_array))
}

// Grid traversal functions

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn gridDisk(h3_index: &str, k: u32) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let grid_disk = cell_index.grid_disk::<Vec<_>>(k);

    let cells_array = js_sys::Array::new();
    for cell in grid_disk {
        cells_array.push(&JsValue::from_str(&cell.to_string()));
    }

    Ok(JsValue::from(cells_array))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn gridRing(h3_index: &str, k: u32) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    // Exact ring, including around pentagons (grid_ring_fast gives up there).
    let grid_ring = cell_index.grid_ring::<Vec<_>>(k);

    let cells_array = js_sys::Array::new();
    for cell in grid_ring {
        cells_array.push(&JsValue::from_str(&cell.to_string()));
    }

    Ok(JsValue::from(cells_array))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn gridDistance(origin: &str, destination: &str) -> Result<i32, JsValue> {
    let origin_index = u64::from_str_radix(origin, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid origin hex string: {}", e))
    })?;

    let dest_index = u64::from_str_radix(destination, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid destination hex string: {}", e))
    })?;

    let origin_cell = CellIndex::try_from(origin_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let dest_cell = CellIndex::try_from(dest_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let distance = origin_cell
        .grid_distance(dest_cell)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    Ok(distance)
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn gridPathCells(
    origin: &str,
    destination: &str,
) -> Result<JsValue, JsValue> {
    let origin_index = u64::from_str_radix(origin, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid origin hex string: {}", e))
    })?;

    let dest_index = u64::from_str_radix(destination, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid destination hex string: {}", e))
    })?;

    let origin_cell = CellIndex::try_from(origin_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let dest_cell = CellIndex::try_from(dest_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let cells_array = js_sys::Array::new();

    let path_iter = origin_cell
        .grid_path_cells(dest_cell)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let path_cells: Vec<CellIndex> =
        path_iter
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

    for cell in path_cells {
        cells_array.push(&JsValue::from_str(&cell.to_string()));
    }

    Ok(JsValue::from(cells_array))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn areNeighborCells(
    origin: &str,
    destination: &str,
) -> Result<bool, JsValue> {
    let origin_index = u64::from_str_radix(origin, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid origin hex string: {}", e))
    })?;

    let dest_index = u64::from_str_radix(destination, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid destination hex string: {}", e))
    })?;

    let origin_cell = CellIndex::try_from(origin_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let dest_cell = CellIndex::try_from(dest_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let is_neighbor = origin_cell
        .is_neighbor_with(dest_cell)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    Ok(is_neighbor)
}

// Directed Edge functions

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellsToDirectedEdge(
    origin: &str,
    destination: &str,
) -> Result<JsValue, JsValue> {
    let origin_index = u64::from_str_radix(origin, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid origin hex string: {}", e))
    })?;

    let dest_index = u64::from_str_radix(destination, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid destination hex string: {}", e))
    })?;

    let origin_cell = CellIndex::try_from(origin_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let dest_cell = CellIndex::try_from(dest_index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let edge = origin_cell
        .edge(dest_cell)
        .ok_or_else(|| JsValue::from_str("Cells are not neighbors"))?;

    Ok(JsValue::from_str(&edge.to_string()))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn isValidDirectedEdge(edge_index: &str) -> bool {
    if let Ok(index) = u64::from_str_radix(edge_index, 16) {
        if let Ok(_) = DirectedEdgeIndex::try_from(index) {
            return true;
        }
    }
    false
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn getDirectedEdgeOrigin(edge_index: &str) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(edge_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let edge = DirectedEdgeIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    Ok(JsValue::from_str(&edge.origin().to_string()))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn getDirectedEdgeDestination(
    edge_index: &str,
) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(edge_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let edge = DirectedEdgeIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    Ok(JsValue::from_str(&edge.destination().to_string()))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn directedEdgeToCells(edge_index: &str) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(edge_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let edge = DirectedEdgeIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let cells_array = js_sys::Array::new();
    cells_array.push(&JsValue::from_str(&edge.origin().to_string()));
    cells_array.push(&JsValue::from_str(&edge.destination().to_string()));

    Ok(JsValue::from(cells_array))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn originToDirectedEdges(h3_index: &str) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    // h3o >= 0.10 yields edges counter-clockwise; H3/h3-js order them by
    // edge number, i.e. ascending index.
    let mut edges: Vec<_> = cell_index.edges().collect();
    edges.sort_unstable();

    let edges_array = js_sys::Array::new();
    for edge in edges {
        edges_array.push(&JsValue::from_str(&edge.to_string()));
    }

    Ok(JsValue::from(edges_array))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn directedEdgeToBoundary(edge_index: &str) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(edge_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let edge = DirectedEdgeIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let boundary = edge.boundary();

    let boundary_vec: Vec<JsValue> = boundary
        .iter()
        .map(|latlng| {
            let coord_array = js_sys::Array::of2(
                &JsValue::from_f64(latlng.lat()),
                &JsValue::from_f64(latlng.lng()),
            );
            coord_array.into()
        })
        .collect();

    let boundary_array = js_sys::Array::from(&boundary_vec.into());

    Ok(boundary_array.into())
}

// Vertex functions

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToVertex(
    h3_index: &str,
    vertex_num: u8,
) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let vertex_enum = Vertex::try_from(vertex_num).map_err(|e| {
        JsValue::from_str(&format!("Invalid vertex number: {}", e))
    })?;

    let vertex = cell_index
        .vertex(vertex_enum)
        .ok_or_else(|| JsValue::from_str("Invalid vertex number"))?;

    Ok(JsValue::from_str(&vertex.to_string()))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn cellToVertexes(h3_index: &str) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(h3_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let cell_index = CellIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let vertexes_array = js_sys::Array::new();
    for vertex in cell_index.vertexes() {
        vertexes_array.push(&JsValue::from_str(&vertex.to_string()));
    }

    Ok(JsValue::from(vertexes_array))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn isValidVertex(vertex_index: &str) -> bool {
    if let Ok(index) = u64::from_str_radix(vertex_index, 16) {
        if let Ok(_) = VertexIndex::try_from(index) {
            return true;
        }
    }
    false
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn vertexToLatLng(vertex_index: &str) -> Result<JsValue, JsValue> {
    let index = u64::from_str_radix(vertex_index, 16).map_err(|e| {
        JsValue::from_str(&format!("Invalid hex string: {}", e))
    })?;

    let vertex = VertexIndex::try_from(index)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let latlng = LatLng::from(vertex);

    let latlng_array = Array::new();
    latlng_array.push(&JsValue::from_f64(latlng.lat()));
    latlng_array.push(&JsValue::from_f64(latlng.lng()));

    Ok(latlng_array.into())
}

// Hierarchy and compaction functions

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn compactCells(h3_indexes: &JsValue) -> Result<JsValue, JsValue> {
    let indexes_array: Vec<String> = from_value(h3_indexes.clone())
        .map_err(|_| JsValue::from_str("Failed to parse H3 indexes array"))?;

    let mut cells: Vec<CellIndex> = Vec::new();
    for idx_str in indexes_array {
        let index = u64::from_str_radix(&idx_str, 16).map_err(|e| {
            JsValue::from_str(&format!("Invalid hex string: {}", e))
        })?;
        let cell = CellIndex::try_from(index)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        cells.push(cell);
    }

    CellIndex::compact(&mut cells)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let result_array = js_sys::Array::new();
    for cell in cells {
        result_array.push(&JsValue::from_str(&cell.to_string()));
    }

    Ok(JsValue::from(result_array))
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn uncompactCells(
    h3_indexes: &JsValue,
    resolution: u8,
) -> Result<JsValue, JsValue> {
    let indexes_array: Vec<String> = from_value(h3_indexes.clone())
        .map_err(|_| JsValue::from_str("Failed to parse H3 indexes array"))?;

    let mut cells: Vec<CellIndex> = Vec::new();
    for idx_str in indexes_array {
        let index = u64::from_str_radix(&idx_str, 16).map_err(|e| {
            JsValue::from_str(&format!("Invalid hex string: {}", e))
        })?;
        let cell = CellIndex::try_from(index)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        cells.push(cell);
    }

    let target_resolution = Resolution::try_from(resolution).map_err(|e| {
        JsValue::from_str(&format!("Invalid resolution: {}", e))
    })?;

    let uncompacted = CellIndex::uncompact(cells, target_resolution);

    let result_array = js_sys::Array::new();
    for cell in uncompacted {
        result_array.push(&JsValue::from_str(&cell.to_string()));
    }

    Ok(JsValue::from(result_array))
}

// Miscellaneous functions

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn getHexagonAreaAvg(resolution: u8, unit: &str) -> Result<f64, JsValue> {
    let res = Resolution::try_from(resolution).map_err(|e| {
        JsValue::from_str(&format!("Invalid resolution: {}", e))
    })?;

    let area = match unit {
        "km2" => res.area_km2(),
        "m2" => res.area_m2(),
        _ => {
            return Err(JsValue::from_str(
                "Invalid unit specified. Use 'km2' or 'm2'.",
            ))
        }
    };

    Ok(area)
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn getHexagonEdgeLengthAvg(
    resolution: u8,
    unit: &str,
) -> Result<f64, JsValue> {
    let res = Resolution::try_from(resolution).map_err(|e| {
        JsValue::from_str(&format!("Invalid resolution: {}", e))
    })?;

    let length = match unit {
        "km" => res.edge_length_km(),
        "m" => res.edge_length_m(),
        _ => {
            return Err(JsValue::from_str(
                "Invalid unit specified. Use 'km' or 'm'.",
            ))
        }
    };

    Ok(length)
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn getNumCells(resolution: u8) -> Result<f64, JsValue> {
    let res = Resolution::try_from(resolution).map_err(|e| {
        JsValue::from_str(&format!("Invalid resolution: {}", e))
    })?;

    // cell_count() returns u64, convert to f64 for JavaScript compatibility
    Ok(res.cell_count() as f64)
}

#[allow(non_snake_case)]
#[wasm_bindgen]
pub fn greatCircleDistance(
    lat1: f64,
    lng1: f64,
    lat2: f64,
    lng2: f64,
    unit: &str,
) -> Result<f64, JsValue> {
    let point1 = LatLng::new(lat1, lng1)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let point2 = LatLng::new(lat2, lng2)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    // Use h3o's own conversions so the Earth radius matches H3's.
    let distance = match unit {
        "km" => point1.distance_km(point2),
        "m" => point1.distance_m(point2),
        "rads" => point1.distance_rads(point2),
        _ => {
            return Err(JsValue::from_str(
                "Invalid unit specified. Use 'km', 'm', or 'rads'.",
            ))
        }
    };

    Ok(distance)
}
