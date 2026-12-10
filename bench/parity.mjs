// Parity test: every exported string-API function vs h3-js.
//
//   npm run test:parity              # builds pkg-node, then runs this
//   node bench/parity.mjs [pkgDir]   # test an existing build (default ../pkg-node)
//
// Discrete results must match exactly (as sets where h3-js gives no order
// guarantee). Floating-point results are compared with a tolerance and the
// worst deviation is reported.

import { createRequire } from 'node:module';
import path from 'node:path';
import * as h3 from 'h3-js';

const require = createRequire(import.meta.url);
const pkgDir = process.argv[2]
  ? path.resolve(process.argv[2])
  : path.resolve(path.dirname(new URL(import.meta.url).pathname), '../pkg-node');
const modPath = path.join(pkgDir, 'h3o_wasm.js');
let h3o = require(modPath);
let traps = 0;
// A Rust panic traps the wasm instance and leaves it unusable, so every later
// call would fail too. Load a fresh instance so one bug doesn't mask others.
function reloadAfterTrap() {
  traps++;
  for (const k of Object.keys(require.cache)) if (k.startsWith(pkgDir)) delete require.cache[k];
  h3o = require(modPath);
}

const COORD_TOL = 1e-9; // degrees (~0.1 mm)
const REL_TOL = 1e-9; // relative, for distances
// h3o >= 0.10 computes cell area / edge length with a different (more accurate)
// algorithm than the C library: they agree to ~3e-8 relative.
const MEASURE_TOL = 1e-7;
// h3-js returns its per-resolution averages from a table rounded to ~9 digits.
const TABLE_TOL = 1e-6;

// ------------------------------------------------------------------ harness

const stats = new Map(); // name -> { n, fail, maxDev, kind, example }
const stat = (name, kind) => {
  if (!stats.has(name)) stats.set(name, { n: 0, fail: 0, maxDev: 0, kind, example: null });
  return stats.get(name);
};

const SLOW_MS = 250;
// PARITY_TRACE=1 writes each check before it runs, to find a call that hangs.
import { writeSync } from 'node:fs';
const TRACE = !!process.env.PARITY_TRACE;
let current = ''; // "<function> <ctx>" of the check in progress, for slow-call reports

function call(fn, who) {
  if (TRACE) writeSync(2, `${who} ${current}\n`);
  const t0 = performance.now();
  try {
    return { ok: true, v: fn() };
  } catch (e) {
    if (e instanceof WebAssembly.RuntimeError) reloadAfterTrap();
    return { ok: false, v: String(e?.message ?? e), code: e?.code };
  } finally {
    const dt = performance.now() - t0;
    if (dt > SLOW_MS) console.error(`  slow: ${who} ${current} took ${dt.toFixed(0)} ms`);
  }
}

const sameOrdered = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
const sameSet = (a, b) => {
  const s = new Set(a);
  return a.length === b.length && b.every((x) => s.has(x));
};

// Where the C library reports either "failed" (1) or "pentagon" (9) for a grid
// path it can't compute, h3o doesn't always make the same choice.
const sameCode = (a, b) => a === b || (a === 9 && b === 1);

/** Exact comparison. `mode`: 'eq' | 'ordered' | 'set' | 'sets' | 'json'. */
function exact(name, mode, ours, ref, ctx) {
  const s = stat(name, 'exact');
  s.n++;
  current = `${name} ${JSON.stringify(ctx)}`;
  const a = call(ours, 'h3o');
  const b = call(ref, 'h3-js');
  let ok;
  if (!a.ok || !b.ok) ok = !a.ok && !b.ok && sameCode(a.code, b.code); // both must throw
  else if (mode === 'eq') ok = a.v === b.v;
  else if (mode === 'ordered') ok = sameOrdered(Array.from(a.v), b.v);
  else if (mode === 'set') ok = sameSet(Array.from(a.v), b.v);
  else if (mode === 'sets') ok = a.v.length === b.v.length && a.v.every((x, i) => sameSet(x, b.v[i]));
  else ok = JSON.stringify(a.v) === JSON.stringify(b.v);
  if (!ok) {
    s.fail++;
    s.example ??= { ctx, h3o: a.ok ? a.v : `throws: ${a.v}`, h3js: b.ok ? b.v : `throws: ${b.v}` };
  }
}

/** Float comparison on (nested arrays of) numbers. `rel` selects relative tolerance. */
function approx(name, ours, ref, ctx, { rel = false, tol = rel ? REL_TOL : COORD_TOL } = {}) {
  const s = stat(name, rel ? 'rel' : 'abs');
  s.n++;
  current = `${name} ${JSON.stringify(ctx)}`;
  const a = call(ours, 'h3o');
  const b = call(ref, 'h3-js');
  if (!a.ok || !b.ok) {
    if (a.ok !== b.ok) {
      s.fail++;
      s.example ??= { ctx, h3o: a.ok ? a.v : `throws: ${a.v}`, h3js: b.ok ? b.v : `throws: ${b.v}` };
    }
    return;
  }
  const x = [a.v].flat(3);
  const y = [b.v].flat(3);
  if (x.length !== y.length) {
    s.fail++;
    s.example ??= { ctx, h3o: a.v, h3js: b.v };
    return;
  }
  let dev = 0;
  for (let i = 0; i < x.length; i++) {
    let d = Math.abs(x[i] - y[i]);
    if (!rel && d > 180) d = Math.abs(d - 360); // antimeridian wrap
    if (rel) d /= Math.max(Math.abs(y[i]), Number.MIN_VALUE);
    dev = Math.max(dev, d);
  }
  s.maxDev = Math.max(s.maxDev, dev);
  if (dev > tol) {
    s.fail++;
    s.example ??= { ctx, h3o: a.v, h3js: b.v, dev };
  }
}

// ------------------------------------------------------------------ test data

let seed = 1234;
const rnd = () => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 2 ** 32);
const randomPoint = () => [(Math.asin(2 * rnd() - 1) * 180) / Math.PI, rnd() * 360 - 180];

const cells = [];
for (let res = 0; res <= 15; res++) {
  for (const p of h3.getPentagons(res)) cells.push(p);
  for (let i = 0; i < 150; i++) cells.push(h3.latLngToCell(...randomPoint(), res));
}
for (const c of h3.getRes0Cells()) cells.push(c);

// ------------------------------------------------------------------ exports

for (const name of Object.keys(h3).filter((k) => typeof h3[k] === 'function')) {
  exact('exports', 'eq', () => typeof h3o[name], () => 'function', { name });
}

// Outlines have no defined order or starting point: start each ring from its
// smallest point, then sort the holes and the polygons.
function normalize(multiPolygon, isClosed) {
  const key = (ring) => ring[0].map((x) => x.toFixed(7)).join();
  const byKey = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
  const rotate = (ring) => {
    const open = isClosed ? ring.slice(0, -1) : ring;
    if (isClosed && ring[0].some((x, i) => x !== ring.at(-1)[i])) throw new Error('open ring');
    const keys = open.map((p) => key([p]));
    const start = keys.indexOf([...keys].sort(byKey)[0]);
    return [...open.slice(start), ...open.slice(0, start)];
  };
  return multiPolygon
    .map(([outer, ...holes]) => [rotate(outer), ...holes.map(rotate).sort((a, b) => byKey(key(a), key(b)))])
    .sort((a, b) => byKey(key(a[0]), key(b[0])));
}
function multiPolygon(set, ctx) {
  const shape = (polygons) => polygons.map((rings) => rings.map((ring) => ring.length));
  for (const geo of [false, true]) {
    const name = `cellsToMultiPolygon${geo ? ' GeoJSON' : ''}`;
    const ours = () => normalize(h3o.cellsToMultiPolygon(set, geo), geo);
    const ref = () => normalize(h3.cellsToMultiPolygon(set, geo), geo);
    exact(`${name} shape`, 'json', () => shape(ours()), () => shape(ref()), { ...ctx, set });
    approx(name, () => ours().flat(), () => ref().flat(), { ...ctx, set });
  }
}

// ------------------------------------------------------------------ per-cell checks

for (const cell of cells) {
  const res = h3.getResolution(cell);
  const ctx = { cell, res };

  exact('isValidCell', 'eq', () => h3o.isValidCell(cell), () => h3.isValidCell(cell), ctx);
  exact('getResolution', 'eq', () => h3o.getResolution(cell), () => h3.getResolution(cell), ctx);
  exact('isPentagon', 'eq', () => h3o.isPentagon(cell), () => h3.isPentagon(cell), ctx);
  exact('isResClassIII', 'eq', () => h3o.isResClassIII(cell), () => h3.isResClassIII(cell), ctx);
  exact('getBaseCellNumber', 'eq', () => h3o.getBaseCellNumber(cell), () => h3.getBaseCellNumber(cell), ctx);

  approx('cellToLatLng', () => h3o.cellToLatLng(cell), () => h3.cellToLatLng(cell), ctx);
  approx('cellToBoundary GeoJSON', () => h3o.cellToBoundary(cell, true), () => h3.cellToBoundary(cell, true), ctx);
  approx('cellToBoundary', () => h3o.cellToBoundary(cell), () => h3.cellToBoundary(cell), ctx);
  for (const unit of ['km2', 'm2', 'rads2']) {
    approx(`cellArea ${unit}`, () => h3o.cellArea(cell, unit), () => h3.cellArea(cell, unit), ctx, { rel: true, tol: MEASURE_TOL });
  }

  const split = h3.h3IndexToSplitLong(cell);
  exact('h3IndexToSplitLong', 'ordered', () => h3o.h3IndexToSplitLong(cell), () => split, ctx);
  exact('splitLongToH3Index', 'eq', () => h3o.splitLongToH3Index(...split), () => h3.splitLongToH3Index(...split), ctx);
  exact('split long input', 'eq', () => h3o.cellToParent(split, 0), () => h3.cellToParent(split, 0), ctx);
  exact('split long input', 'eq', () => h3o.cellToParent(split.map((n) => n | 0), 0), () => h3.cellToParent(cell, 0), ctx);
  exact('isValidIndex', 'eq', () => h3o.isValidIndex(cell), () => h3.isValidIndex(cell), ctx);
  exact('getIcosahedronFaces', 'set', () => h3o.getIcosahedronFaces(cell), () => h3.getIcosahedronFaces(cell), ctx);
  const digits = [];
  for (let d = 1; d <= 15; d++) {
    exact('getIndexDigit', 'eq', () => h3o.getIndexDigit(cell, d), () => h3.getIndexDigit(cell, d), { ...ctx, d });
    if (d <= res) digits.push(h3.getIndexDigit(cell, d));
  }
  const base = h3.getBaseCellNumber(cell);
  exact('constructCell', 'eq', () => h3o.constructCell(base, digits), () => cell, ctx);
  exact('constructCell', 'eq', () => h3o.constructCell(base, digits, res), () => h3.constructCell(base, digits, res), ctx);

  // round-trip through latLngToCell at the cell center
  const [lat, lng] = h3.cellToLatLng(cell);
  exact('latLngToCell', 'eq', () => h3o.latLngToCell(lat, lng, res), () => h3.latLngToCell(lat, lng, res), ctx);

  // hierarchy
  for (const pr of [0, Math.max(0, res - 1)]) {
    const pos = h3.cellToChildPos(cell, pr);
    const parent = h3.cellToParent(cell, pr);
    exact('cellToChildPos', 'eq', () => h3o.cellToChildPos(cell, pr), () => pos, { ...ctx, pr });
    exact('childPosToCell', 'eq', () => h3o.childPosToCell(pos, parent, res), () => h3.childPosToCell(pos, parent, res), { ...ctx, pr });
    exact('cellToParent', 'eq', () => h3o.cellToParent(cell, pr), () => h3.cellToParent(cell, pr), { ...ctx, pr });
  }
  for (let cr = 0; cr <= 15; cr++) {
    exact('cellToChildrenSize', 'eq', () => h3o.cellToChildrenSize(cell, cr), () => h3.cellToChildrenSize(cell, cr), { ...ctx, cr });
  }
  for (const cr of [res + 1, res + 2].filter((r) => r <= 15)) {
    exact('cellToCenterChild', 'eq', () => h3o.cellToCenterChild(cell, cr), () => h3.cellToCenterChild(cell, cr), { ...ctx, cr });
  }
  if (res <= 14) {
    exact('cellToChildren', 'ordered', () => h3o.cellToChildren(cell, res + 1), () => h3.cellToChildren(cell, res + 1), ctx);
  }
  if (res <= 13) {
    const kids = h3.cellToChildren(cell, res + 2);
    const holey = kids.filter((_, i) => i % 5 !== 0);
    exact('compactCells', 'set', () => h3o.compactCells(holey), () => h3.compactCells(holey), ctx);
    exact('compactCells (full)', 'set', () => h3o.compactCells(kids), () => h3.compactCells(kids), ctx);
    const compacted = h3.compactCells(holey);
    exact('uncompactCells', 'set', () => h3o.uncompactCells(compacted, res + 2), () => h3.uncompactCells(compacted, res + 2), ctx);
  }

  // grid
  for (const k of [1, 2, 3]) {
    exact('gridDisk', 'set', () => h3o.gridDisk(cell, k), () => h3.gridDisk(cell, k), { ...ctx, k });
    exact('gridDiskDistances', 'sets', () => h3o.gridDiskDistances(cell, k), () => h3.gridDiskDistances(cell, k), { ...ctx, k });
    exact('gridRingUnsafe', 'set', () => h3o.gridRingUnsafe(cell, k), () => h3.gridRingUnsafe(cell, k), { ...ctx, k });
    // h3-js < 4.2 has only gridRingUnsafe; fall back to gridDiskDistances there.
    const refRing = h3.gridRing ? () => h3.gridRing(cell, k) : () => h3.gridDiskDistances(cell, k)[k];
    exact('gridRing', 'set', () => h3o.gridRing(cell, k), refRing, { ...ctx, k });
  }
  const disk = h3.gridDisk(cell, 3);
  const other = disk[Math.floor(rnd() * disk.length)];
  const neighbor = h3.gridDisk(cell, 1).find((c) => c !== cell);
  const pctx = { ...ctx, other };
  exact('gridDistance', 'eq', () => h3o.gridDistance(cell, other), () => h3.gridDistance(cell, other), pctx);
  exact('gridPathCells', 'ordered', () => h3o.gridPathCells(cell, other), () => h3.gridPathCells(cell, other), pctx);
  exact('areNeighborCells', 'eq', () => h3o.areNeighborCells(cell, other), () => h3.areNeighborCells(cell, other), pctx);
  exact('cellToLocalIj', 'json', () => h3o.cellToLocalIj(cell, other), () => h3.cellToLocalIj(cell, other), pctx);

  for (const ij of [{ i: 0, j: 0 }, { i: 1, j: -2 }, { i: Math.floor(rnd() * 40) - 20, j: Math.floor(rnd() * 40) - 20 }]) {
    exact('localIjToCell', 'eq', () => h3o.localIjToCell(cell, ij), () => h3.localIjToCell(cell, ij), { ...ctx, ij });
  }
  multiPolygon(disk.filter(() => rnd() < 0.7), ctx);

  // directed edges
  exact('originToDirectedEdges', 'ordered', () => h3o.originToDirectedEdges(cell), () => h3.originToDirectedEdges(cell), ctx);
  exact('cellsToDirectedEdge', 'eq', () => h3o.cellsToDirectedEdge(cell, neighbor), () => h3.cellsToDirectedEdge(cell, neighbor), { ...ctx, neighbor });
  for (const edge of h3.originToDirectedEdges(cell)) {
    const ectx = { ...ctx, edge };
    exact('isValidDirectedEdge', 'eq', () => h3o.isValidDirectedEdge(edge), () => h3.isValidDirectedEdge(edge), ectx);
    exact('getDirectedEdgeOrigin', 'eq', () => h3o.getDirectedEdgeOrigin(edge), () => h3.getDirectedEdgeOrigin(edge), ectx);
    exact('getDirectedEdgeDestination', 'eq', () => h3o.getDirectedEdgeDestination(edge), () => h3.getDirectedEdgeDestination(edge), ectx);
    exact('directedEdgeToCells', 'ordered', () => h3o.directedEdgeToCells(edge), () => h3.directedEdgeToCells(edge), ectx);
    approx('directedEdgeToBoundary', () => h3o.directedEdgeToBoundary(edge), () => h3.directedEdgeToBoundary(edge), ectx);
    approx('directedEdgeToBoundary GeoJSON', () => h3o.directedEdgeToBoundary(edge, true), () => h3.directedEdgeToBoundary(edge, true), ectx);
    exact('reverseDirectedEdge', 'eq', () => h3o.reverseDirectedEdge(edge), () => h3.reverseDirectedEdge(edge), ectx);
    for (const fn of ['isValidIndex', 'isPentagon', 'isResClassIII', 'getBaseCellNumber', 'getResolution']) {
      exact(`${fn} (edge)`, 'eq', () => h3o[fn](edge), () => h3[fn](edge), ectx);
    }
    for (const unit of ['km', 'm', 'rads']) {
      approx(`edgeLength ${unit}`, () => h3o.edgeLength(edge, unit), () => h3.edgeLength(edge, unit), ectx, { rel: true, tol: MEASURE_TOL });
    }
  }

  // vertexes
  exact('cellToVertexes', 'ordered', () => h3o.cellToVertexes(cell), () => h3.cellToVertexes(cell), ctx);
  const nv = h3.isPentagon(cell) ? 5 : 6;
  for (let v = 0; v < nv; v++) {
    exact('cellToVertex', 'eq', () => h3o.cellToVertex(cell, v), () => h3.cellToVertex(cell, v), { ...ctx, v });
  }
  for (const vtx of h3.cellToVertexes(cell)) {
    exact('isValidIndex', 'eq', () => h3o.isValidIndex(vtx), () => h3.isValidIndex(vtx), { ...ctx, vtx });
    exact('isValidVertex', 'eq', () => h3o.isValidVertex(vtx), () => h3.isValidVertex(vtx), { ...ctx, vtx });
    approx('vertexToLatLng', () => h3o.vertexToLatLng(vtx), () => h3.vertexToLatLng(vtx), { ...ctx, vtx });
  }
}

// ------------------------------------------------------------------ per-resolution / misc

for (let res = 0; res <= 15; res++) {
  for (const unit of ['km2', 'm2']) {
    approx(`getHexagonAreaAvg ${unit}`, () => h3o.getHexagonAreaAvg(res, unit), () => h3.getHexagonAreaAvg(res, unit), { res }, { rel: true, tol: TABLE_TOL });
  }
  for (const unit of ['km', 'm']) {
    approx(`getHexagonEdgeLengthAvg ${unit}`, () => h3o.getHexagonEdgeLengthAvg(res, unit), () => h3.getHexagonEdgeLengthAvg(res, unit), { res }, { rel: true, tol: TABLE_TOL });
  }
  exact('getPentagons', 'set', () => h3o.getPentagons(res), () => h3.getPentagons(res), { res });
  exact('getNumCells', 'eq', () => h3o.getNumCells(res), () => h3.getNumCells(res), { res });
}

for (let i = 0; i < 2000; i++) {
  const a = randomPoint();
  const b = randomPoint();
  for (const unit of ['km', 'm', 'rads']) {
    approx(`greatCircleDistance ${unit}`, () => h3o.greatCircleDistance(a, b, unit), () => h3.greatCircleDistance(a, b, unit), { a, b }, { rel: true });
  }
}

exact('getRes0Cells', 'set', () => h3o.getRes0Cells(), () => h3.getRes0Cells(), {});
multiPolygon(h3.getRes0Cells(), { world: true });
multiPolygon([], {});
for (const x of [0, 1, -90, 180, 1e-9]) {
  exact('degsToRads', 'eq', () => h3o.degsToRads(x), () => h3.degsToRads(x), { x });
  exact('radsToDegs', 'eq', () => h3o.radsToDegs(x), () => h3.radsToDegs(x), { x });
}

// ------------------------------------------------------------------ polygons

const swap = (polygon) => polygon.map((ring) => ring.map(([lat, lng]) => [lng, lat]));
function polygonChecks(polygon, res) {
  const ctx = { polygon, res };
  const geo = swap(polygon);
  exact('polygonToCells', 'set', () => h3o.polygonToCells(polygon, res), () => h3.polygonToCells(polygon, res), ctx);
  exact('polygonToCells GeoJSON', 'set', () => h3o.polygonToCells(geo, res, true), () => h3.polygonToCells(geo, res, true), ctx);
  const [outer, ...holes] = polygon;
  const flat = [Float64Array.from(outer.flat()), res, Float64Array.from(holes.flat(2)), Uint32Array.from(holes, (h) => h.length)];
  exact('polygonToCellsU64', 'set', () => h3o.u64ToH3Strings(h3o.polygonToCellsU64(...flat)), () => h3.polygonToCells(polygon, res), ctx);
  for (const flag of Object.keys(h3.POLYGON_TO_CELLS_FLAGS)) experimental(polygon, res, flag);
}
function experimental(polygon, res, flag) {
  const args = [swap(polygon), res, flag, true];
  exact(flag, 'set', () => h3o.polygonToCellsExperimental(...args), () => h3.polygonToCellsExperimental(...args), { polygon, res });
}
/** A star-shaped ring around a point. */
function star([lat, lng], radius, n) {
  return Array.from({ length: n }, (_, i) => {
    const angle = (2 * Math.PI * (i + rnd() * 0.8)) / n;
    const r = radius * (0.5 + rnd() / 2);
    const x = lng + (r * Math.cos(angle)) / Math.cos((lat * Math.PI) / 180);
    return [lat + r * Math.sin(angle), ((x + 540) % 360) - 180];
  });
}

const square = [[37.81, -122.52], [37.81, -122.35], [37.7, -122.35], [37.7, -122.52]];
const hole = [[37.78, -122.47], [37.78, -122.4], [37.73, -122.4], [37.73, -122.47]];
for (const res of [5, 7, 9]) {
  polygonChecks([square], res);
  polygonChecks([square, hole], res);
  exact('polygonToCells', 'set', () => h3o.polygonToCells(square, res), () => h3.polygonToCells(square, res), { res });
}
for (let i = 0; i < 400; i++) {
  const res = Math.floor(rnd() * 10);
  // A few to a few hundred cells. Every third polygon is near the antimeridian.
  const radius = Math.min(15, (h3.getHexagonEdgeLengthAvg(res, 'km') / 111) * (0.3 + rnd() * 12));
  const center = [rnd() * 140 - 70, i % 3 ? rnd() * 360 - 180 : 180 - rnd() * radius];
  if (center[1] > 180) center[1] -= 360;
  const polygon = [star(center, radius, 3 + Math.floor(rnd() * 9))];
  if (i % 2) polygon.push(star(center, radius * 0.2, 5));
  polygonChecks(polygon, res);
}
for (const flag of Object.keys(h3.POLYGON_TO_CELLS_FLAGS)) {
  experimental([[[10, 10]]], 4, flag);
  experimental([[[10, 10], [11, 11]]], 4, flag);
  experimental([[[85, -120], [85, 0], [85, 120]]], 3, flag);
}
exact('polygonToCells', 'set', () => h3o.polygonToCells([], 5), () => h3.polygonToCells([], 5), {});
exact('polygonToCells', 'set', () => h3o.polygonToCells([[]], 5), () => h3.polygonToCells([[]], 5), {});
exact('polygonToCells', 'set', () => h3o.polygonToCells([square, []], 7), () => h3.polygonToCells([square, []], 7), {});

// ------------------------------------------------------------------ errors

const c5 = '85283473fffffff';
const c4 = h3.cellToParent(c5, 4);
const far = h3.latLngToCell(-40, 50, 5);
for (const [fn, ...args] of [
  ['latLngToCell', 0, 0, 16],
  ['latLngToCell', 0, 0, -1],
  ['latLngToCell', 0, 0, 256],
  ['latLngToCell', NaN, 0, 5],
  ['cellToParent', c5, 6],
  ['cellToParent', c5, 16],
  ['cellToChildren', c5, 4],
  ['cellToChildren', 'zz', 6],
  ['cellToChildrenSize', 'zz', 6],
  ['cellToCenterChild', c5, 4],
  ['cellToChildPos', c5, 6],
  ['cellToChildPos', c5, 16],
  ['childPosToCell', -1, c5, 6],
  ['childPosToCell', 7, c5, 6],
  ['childPosToCell', 0, c5, 4],
  ['getIndexDigit', c5, 0],
  ['getIndexDigit', c5, 16],
  ['constructCell', 122, []],
  ['constructCell', -1, []],
  ['constructCell', 0, [7]],
  ['constructCell', 0, [1, 2], 3],
  ['constructCell', 0, Array(16).fill(0)],
  ['constructCell', 4, [0, 1]],
  ['gridDisk', c5, -1],
  ['gridDisk', c5, 1e6],
  ['gridDisk', c5, 20000],
  ['gridDiskDistances', c5, -1],
  ['gridRing', c5, -1],
  ['gridRingUnsafe', h3.getPentagons(5)[0], 1],
  ['gridDistance', c5, far],
  ['gridDistance', c5, c4],
  ['gridPathCells', c5, far],
  ['cellToLocalIj', c5, far],
  ['cellToLocalIj', c5, c4],
  ['localIjToCell', c5, { i: 2147483647, j: -2147483648 }],
  ['localIjToCell', c5, { i: 100000, j: 0 }],
  ['localIjToCell', c5, [1, 2]],
  ['localIjToCell', c5, undefined],
  ['areNeighborCells', c5, c4],
  ['cellsToDirectedEdge', c5, c5],
  ['cellsToDirectedEdge', c5, far],
  ['getDirectedEdgeOrigin', c5],
  ['getDirectedEdgeDestination', c5],
  ['directedEdgeToBoundary', c5],
  ['reverseDirectedEdge', c5],
  ['cellToVertex', c5, 6],
  ['cellToVertex', c5, -1],
  ['uncompactCells', [c5], 4],
  ['uncompactCells', [c5], 16],
  ['uncompactCells', null, 5],
  ['compactCells', undefined],
  ['cellsToMultiPolygon', [c5, c5]],
  ['cellsToMultiPolygon', [c5, c4]],
  ['cellsToMultiPolygon', ['zz']],
  ['polygonToCells', [square], 16],
  ['polygonToCells', [square], 1.5],
  ['polygonToCellsExperimental', [square], 5, 'x'],
  ['cellArea', c5, 'x'],
  ['cellArea', c5, undefined],
  ['edgeLength', c5, 'km'],
  ['greatCircleDistance', [0, 0], [1, 1], 'x'],
  ['getHexagonAreaAvg', 16, 'km2'],
  ['getHexagonAreaAvg', 5, 'x'],
  ['getHexagonEdgeLengthAvg', 5, 'x'],
  ['getNumCells', 16],
  ['getPentagons', -1],
  ['getResolution', 'zz'],
  ['isPentagon', 'zz'],
  ['isValidCell', undefined],
  ['isValidCell', '+' + c5],
  ['h3IndexToSplitLong', 'zz'],
]) {
  exact('errors and edge cases', 'json', () => h3o[fn](...args), () => h3[fn](...args), { fn, args });
}

// ------------------------------------------------------------------ report

const fmtDev = (s) => (s.kind === 'exact' ? '' : s.maxDev === 0 ? '0' : s.maxDev.toExponential(1));
console.log(`\nh3o-wasm (${path.relative(process.cwd(), pkgDir) || '.'}) vs h3-js ${require('h3-js/package.json').version}`);
console.log(`${cells.length} cells (all resolutions, incl. every pentagon) · coord tol ${COORD_TOL}° · rel tol ${REL_TOL}\n`);
console.log('function'.padEnd(32) + 'checks'.padStart(8) + 'fail'.padStart(8) + 'max dev'.padStart(10));
console.log('-'.repeat(58));
let failed = 0;
for (const [name, s] of stats) {
  if (s.fail) failed++;
  console.log((s.fail ? '✗ ' : '  ') + name.padEnd(30) + String(s.n).padStart(8) + String(s.fail || '').padStart(8) + fmtDev(s).padStart(10));
}
for (const [name, s] of stats) {
  if (s.example) console.log(`\n${name} — first failure:\n${JSON.stringify(s.example, (_, v) => (typeof v === 'bigint' ? v.toString(16) : v))}`);
}
if (traps) console.log(`\n${traps} wasm trap(s) (Rust panics); the module was reloaded after each.`);
console.log(failed ? `\n${failed} function(s) differ from h3-js.` : '\nNo differences from h3-js.');
process.exit(failed ? 1 : 0);
