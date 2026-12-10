import * as h3o from '../pkg/h3o_wasm_wrapper.js';
import * as h3 from 'h3-js';

// Test data - Generate valid H3 indices
const lat = 40.689247;
const lng = -74.044502;
const lat2 = 40.7;
const lng2 = -74.1;
const resolution = 9;
const parentRes = 7;
const childRes = 10;

// Generate valid test indices using h3-js
const h3Index = h3.latLngToCell(lat, lng, resolution);
const h3Index2 = h3.latLngToCell(lat2, lng2, resolution);
const h3OriginIndex = h3.cellToParent(h3Index, parentRes);

// Get valid edge and vertex from the generated cell
const edges = h3.originToDirectedEdges(h3Index);
const edge = edges[0];
const vertices = h3.cellToVertexes(h3Index);
const vertex = vertices[0];

const polygon = [
  [37.813318999983238, -122.4089866999972145],
  [37.7198061999978478, -122.3544736999993603],
  [37.8151571999998453, -122.4798767000009008],
];

const cellsToCompact = [
  '8928308280fffff',
  '8928308281fffff',
  '8928308282fffff',
  '8928308283fffff',
];

interface BenchmarkResult {
  wasmTime: number;
  h3jsTime: number;
  speedup: number;
  result: any;
  wasmFaster: boolean;
}

const ITERATIONS = 10000;

// Bulk workloads (see bench/bulk.mjs for the CLI version with correctness checks)
const BULK_ITERATIONS = 20;
const bulkPolygon = [
  [37.81, -122.52],
  [37.81, -122.35],
  [37.7, -122.35],
  [37.7, -122.52],
];
const bulkPolygonFlat = Float64Array.from(bulkPolygon.flat());
const bulkParent = h3.latLngToCell(37.77, -122.42, 5);
const bulkParentBig = BigInt('0x' + bulkParent);
const bulkHoley = h3.cellToChildren(bulkParent, 10).filter((_, i) => i % 97 !== 0);
const bulkHoleyBig = BigUint64Array.from(bulkHoley, (c) => BigInt('0x' + c));
const bulkCompacted = h3.compactCells(bulkHoley);
const bulkCompactedBig = BigUint64Array.from(bulkCompacted, (c) => BigInt('0x' + c));

function measureTime(fn: () => any, iterations: number = ITERATIONS): { time: number; result: any } {
  const start = performance.now();
  let result;
  for (let i = 0; i < iterations; i++) {
    result = fn();
  }
  const end = performance.now();
  return { time: end - start, result };
}

function updateRowResults(testName: string, result: BenchmarkResult) {
  const row = document.querySelector(`tr[data-test="${testName}"]`);
  if (!row) return;

  const cells = row.querySelectorAll('td');

  // WASM time
  cells[1].textContent = `${result.wasmTime.toFixed(2)} ms`;
  cells[1].className = result.wasmFaster ? 'time-cell faster' : 'time-cell';

  // H3-js time
  cells[2].textContent = `${result.h3jsTime.toFixed(2)} ms`;
  cells[2].className = result.wasmFaster ? 'time-cell' : 'time-cell slower';

  // Speedup
  const speedupText = result.wasmFaster
    ? `${result.speedup.toFixed(2)}x faster`
    : `${(1/result.speedup).toFixed(2)}x slower`;
  cells[3].textContent = speedupText;
  cells[3].className = result.wasmFaster ? 'faster' : 'slower';

  // Result
  const resultDiv = document.createElement('div');
  resultDiv.className = 'result';
  resultDiv.textContent = JSON.stringify(result.result, null, 2);
  cells[4].innerHTML = '';
  cells[4].appendChild(resultDiv);
}

async function runBenchmark(
  testName: string,
  wasmFn: () => any,
  h3jsFn: () => any,
  iterations: number = ITERATIONS
): Promise<BenchmarkResult> {
  // Warm up
  wasmFn();
  h3jsFn();

  // Measure WASM
  const wasm = measureTime(wasmFn, iterations);

  // Measure H3-js
  const h3js = measureTime(h3jsFn, iterations);

  const wasmFaster = wasm.time < h3js.time;
  const speedup = wasmFaster ? h3js.time / wasm.time : wasm.time / h3js.time;

  const result: BenchmarkResult = {
    wasmTime: wasm.time,
    h3jsTime: h3js.time,
    speedup,
    result: wasm.result,
    wasmFaster
  };

  updateRowResults(testName, result);

  return result;
}

async function runAllBenchmarks() {
  const button = document.getElementById('run-benchmark') as HTMLButtonElement;
  button.disabled = true;
  button.textContent = 'Running...';

  const results: BenchmarkResult[] = [];

  // Helper to add small delay between tests
  const delay = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));

  try {
    // BASIC OPERATIONS
    results.push(await runBenchmark('isValidCell',
      () => h3o.isValidCell(h3Index),
      () => h3.isValidCell(h3Index)
    ));
    await delay(10);

    results.push(await runBenchmark('getResolution',
      () => h3o.getResolution(h3Index),
      () => h3.getResolution(h3Index)
    ));
    await delay(10);

    results.push(await runBenchmark('getBaseCellNumber',
      () => h3o.getBaseCellNumber(h3Index),
      () => h3.getBaseCellNumber(h3Index)
    ));
    await delay(10);

    results.push(await runBenchmark('isPentagon',
      () => h3o.isPentagon(h3Index),
      () => h3.isPentagon(h3Index)
    ));
    await delay(10);

    results.push(await runBenchmark('isResClassIII',
      () => h3o.isResClassIII(h3Index),
      () => h3.isResClassIII(h3Index)
    ));
    await delay(10);

    // COORDINATE CONVERSION
    results.push(await runBenchmark('latLngToCell',
      () => h3o.latLngToCell(lat, lng, resolution),
      () => h3.latLngToCell(lat, lng, resolution)
    ));
    await delay(10);

    results.push(await runBenchmark('cellToLatLng',
      () => h3o.cellToLatLng(h3Index),
      () => h3.cellToLatLng(h3Index)
    ));
    await delay(10);

    results.push(await runBenchmark('cellToBoundary',
      () => h3o.cellToBoundary(h3Index),
      () => h3.cellToBoundary(h3Index)
    ));
    await delay(10);

    results.push(await runBenchmark('cellToLocalIj',
      () => h3o.cellToLocalIj(h3OriginIndex, h3Index),
      () => h3.cellToLocalIj(h3OriginIndex, h3Index)
    ));
    await delay(10);

    // HIERARCHY OPERATIONS
    results.push(await runBenchmark('cellToParent',
      () => h3o.cellToParent(h3Index, parentRes),
      () => h3.cellToParent(h3Index, parentRes)
    ));
    await delay(10);

    results.push(await runBenchmark('cellToChildren',
      () => h3o.cellToChildren(h3Index, childRes),
      () => h3.cellToChildren(h3Index, childRes)
    ));
    await delay(10);

    results.push(await runBenchmark('cellToCenterChild',
      () => h3o.cellToCenterChild(h3Index, childRes),
      () => h3.cellToCenterChild(h3Index, childRes)
    ));
    await delay(10);

    results.push(await runBenchmark('compactCells',
      () => h3o.compactCells(cellsToCompact),
      () => h3.compactCells(cellsToCompact)
    ));
    await delay(10);

    results.push(await runBenchmark('uncompactCells',
      () => h3o.uncompactCells([h3Index], childRes),
      () => h3.uncompactCells([h3Index], childRes)
    ));
    await delay(10);

    // GRID TRAVERSAL (NEW)
    results.push(await runBenchmark('gridDisk',
      () => h3o.gridDisk(h3Index, 2),
      () => h3.gridDisk(h3Index, 2)
    ));
    await delay(10);

    results.push(await runBenchmark('gridRing',
      () => h3o.gridRing(h3Index, 2),
      () => h3.gridRingUnsafe(h3Index, 2)
    ));
    await delay(10);

    results.push(await runBenchmark('gridDistance',
      () => h3o.gridDistance(h3Index, h3Index2),
      () => h3.gridDistance(h3Index, h3Index2)
    ));
    await delay(10);

    results.push(await runBenchmark('gridPathCells',
      () => h3o.gridPathCells(h3Index, h3Index2),
      () => h3.gridPathCells(h3Index, h3Index2)
    ));
    await delay(10);

    results.push(await runBenchmark('areNeighborCells',
      () => h3o.areNeighborCells(h3Index, h3Index2),
      () => h3.areNeighborCells(h3Index, h3Index2)
    ));
    await delay(10);

    // DIRECTED EDGES (NEW)
    results.push(await runBenchmark('isValidDirectedEdge',
      () => h3o.isValidDirectedEdge(edge),
      () => h3.isValidDirectedEdge(edge)
    ));
    await delay(10);

    results.push(await runBenchmark('cellsToDirectedEdge',
      () => h3o.cellsToDirectedEdge(h3Index, h3Index2),
      () => h3.cellsToDirectedEdge(h3Index, h3Index2)
    ));
    await delay(10);

    results.push(await runBenchmark('getDirectedEdgeOrigin',
      () => h3o.getDirectedEdgeOrigin(edge),
      () => h3.getDirectedEdgeOrigin(edge)
    ));
    await delay(10);

    results.push(await runBenchmark('getDirectedEdgeDestination',
      () => h3o.getDirectedEdgeDestination(edge),
      () => h3.getDirectedEdgeDestination(edge)
    ));
    await delay(10);

    results.push(await runBenchmark('directedEdgeToCells',
      () => h3o.directedEdgeToCells(edge),
      () => h3.directedEdgeToCells(edge)
    ));
    await delay(10);

    results.push(await runBenchmark('originToDirectedEdges',
      () => h3o.originToDirectedEdges(h3Index),
      () => h3.originToDirectedEdges(h3Index)
    ));
    await delay(10);

    results.push(await runBenchmark('directedEdgeToBoundary',
      () => h3o.directedEdgeToBoundary(edge),
      () => h3.directedEdgeToBoundary(edge)
    ));
    await delay(10);

    // VERTEX OPERATIONS (NEW)
    results.push(await runBenchmark('isValidVertex',
      () => h3o.isValidVertex(vertex),
      () => h3.isValidVertex(vertex)
    ));
    await delay(10);

    results.push(await runBenchmark('cellToVertex',
      () => h3o.cellToVertex(h3Index, 0),
      () => h3.cellToVertex(h3Index, 0)
    ));
    await delay(10);

    results.push(await runBenchmark('cellToVertexes',
      () => h3o.cellToVertexes(h3Index),
      () => h3.cellToVertexes(h3Index)
    ));
    await delay(10);

    results.push(await runBenchmark('vertexToLatLng',
      () => h3o.vertexToLatLng(vertex),
      () => h3.vertexToLatLng(vertex)
    ));
    await delay(10);

    // MEASUREMENT FUNCTIONS
    results.push(await runBenchmark('cellArea',
      () => h3o.cellArea(h3Index, 'km2'),
      () => h3.cellArea(h3Index, h3.UNITS.km2)
    ));
    await delay(10);

    results.push(await runBenchmark('edgeLength',
      () => h3o.edgeLength(edge, 'km'),
      () => h3.edgeLength(edge, h3.UNITS.km)
    ));
    await delay(10);

    results.push(await runBenchmark('getHexagonAreaAvg',
      () => h3o.getHexagonAreaAvg(resolution, 'km2'),
      () => h3.getHexagonAreaAvg(resolution, h3.UNITS.km2)
    ));
    await delay(10);

    results.push(await runBenchmark('getHexagonEdgeLengthAvg',
      () => h3o.getHexagonEdgeLengthAvg(resolution, 'km'),
      () => h3.getHexagonEdgeLengthAvg(resolution, h3.UNITS.km)
    ));
    await delay(10);

    results.push(await runBenchmark('greatCircleDistance',
      () => h3o.greatCircleDistance([lat, lng], [lat2, lng2], h3o.UNITS.km),
      () => h3.greatCircleDistance([lat, lng], [lat2, lng2], h3.UNITS.km)
    ));
    await delay(10);

    // REGION OPERATIONS
    results.push(await runBenchmark('polygonToCells',
      () => h3o.polygonToCells(polygon, resolution),
      () => h3.polygonToCells(polygon, resolution)
    ));
    await delay(10);

    results.push(await runBenchmark('getNumCells',
      () => h3o.getNumCells(resolution),
      () => h3.getNumCells(resolution)
    ));
    await delay(10);

    // BULK (u64 API): BigUint64Array in/out instead of one hex string per cell
    results.push(await runBenchmark('polygonToCellsU64',
      () => h3o.polygonToCellsU64(bulkPolygonFlat, 11),
      () => h3.polygonToCells(bulkPolygon, 11),
      BULK_ITERATIONS
    ));
    await delay(10);

    results.push(await runBenchmark('cellToChildrenU64',
      () => h3o.cellToChildrenU64(bulkParentBig, 10),
      () => h3.cellToChildren(bulkParent, 10),
      BULK_ITERATIONS
    ));
    await delay(10);

    results.push(await runBenchmark('gridDiskU64',
      () => h3o.gridDiskU64(BigInt('0x' + h3Index), 50),
      () => h3.gridDisk(h3Index, 50),
      BULK_ITERATIONS
    ));
    await delay(10);

    results.push(await runBenchmark('compactCellsU64',
      () => h3o.compactCellsU64(bulkHoleyBig),
      () => h3.compactCells(bulkHoley),
      BULK_ITERATIONS
    ));
    await delay(10);

    results.push(await runBenchmark('uncompactCellsU64',
      () => h3o.uncompactCellsU64(bulkCompactedBig, 10),
      () => h3.uncompactCells(bulkCompacted, 10),
      BULK_ITERATIONS
    ));

    // Update statistics
    updateStatistics(results);

  } catch (error) {
    console.error('Benchmark error:', error);
    alert(`Error running benchmark: ${error}`);
  } finally {
    button.disabled = false;
    button.textContent = 'Run Benchmark Again';
  }
}

function updateStatistics(results: BenchmarkResult[]) {
  const totalTests = results.length;
  const wasmFaster = results.filter(r => r.wasmFaster).length;
  const h3jsFaster = totalTests - wasmFaster;

  const avgSpeedup = results.reduce((sum, r) => {
    return sum + (r.wasmFaster ? r.speedup : 1 / r.speedup);
  }, 0) / totalTests;

  document.getElementById('total-tests')!.textContent = totalTests.toString();
  document.getElementById('wasm-faster')!.textContent = wasmFaster.toString();
  document.getElementById('h3js-faster')!.textContent = h3jsFaster.toString();
  document.getElementById('avg-speedup')!.textContent = `${avgSpeedup.toFixed(2)}x`;
}

// Auto-run on page load
document.getElementById('run-benchmark')!.addEventListener('click', runAllBenchmarks);

// Show ready message
console.log('Benchmark ready! Click "Run Benchmark" to start.');
