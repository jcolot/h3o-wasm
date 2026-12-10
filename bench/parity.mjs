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

// h3o gives up on these paths near pentagons, where the C library (4.5) finds
// one. Only these exact pairs may fail, and only with this error. A pair that
// starts matching is reported as a failure too, so the list can't go stale.
const KNOWN_PATH_ERROR = 'pentagon distortion';
const KNOWN_PATH_FAILURES = new Set([
  '81303ffffffffff 812f7ffffffffff',
  '81ea3ffffffffff 81f3bffffffffff',
  '83d600fffffffff 83d62afffffffff',
  '841c001ffffffff 841c039ffffffff',
  '8a6200000007fff 8a62000000e7fff',
  '8aa600000007fff 8aa6000000e7fff',
  '8d300000000003f 8d3000000000abf',
  '8dea0000000003f 8dea00000000aff',
  '8e6200000000007 8e62000000000ef',
]);
const knownSeen = new Set();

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
    return { ok: false, v: String(e?.message ?? e) };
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

/** Exact comparison. `mode`: 'eq' | 'ordered' | 'set' | 'json'. */
function exact(name, mode, ours, ref, ctx) {
  const s = stat(name, 'exact');
  s.n++;
  current = `${name} ${JSON.stringify(ctx)}`;
  const a = call(ours, 'h3o');
  const b = call(ref, 'h3-js');
  let ok;
  if (!a.ok || !b.ok) ok = !a.ok && !b.ok; // both must throw
  else if (mode === 'eq') ok = a.v === b.v;
  else if (mode === 'ordered') ok = sameOrdered(Array.from(a.v), b.v);
  else if (mode === 'set') ok = sameSet(Array.from(a.v), b.v);
  else ok = JSON.stringify(a.v) === JSON.stringify(b.v);
  const pair = `${ctx.cell} ${ctx.other}`;
  if (!ok && name === 'gridPathCells' && KNOWN_PATH_FAILURES.has(pair) && b.ok && !a.ok && a.v === KNOWN_PATH_ERROR) {
    knownSeen.add(pair);
    return;
  }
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
  approx('cellToBoundary', () => h3o.cellToBoundary(cell), () => h3.cellToBoundary(cell), ctx);
  for (const unit of ['km2', 'm2', 'rads2']) {
    approx(`cellArea ${unit}`, () => h3o.cellArea(cell, unit), () => h3.cellArea(cell, unit), ctx, { rel: true, tol: MEASURE_TOL });
  }

  // round-trip through latLngToCell at the cell center
  const [lat, lng] = h3.cellToLatLng(cell);
  exact('latLngToCell', 'eq', () => h3o.latLngToCell(lat, lng, res), () => h3.latLngToCell(lat, lng, res), ctx);

  // hierarchy
  for (const pr of [0, Math.max(0, res - 1)]) {
    exact('cellToParent', 'eq', () => h3o.cellToParent(cell, pr), () => h3.cellToParent(cell, pr), { ...ctx, pr });
  }
  for (const cr of [res + 1, res + 2].filter((r) => r <= 15)) {
    exact('cellToCenterChild', 'eq', () => h3o.cellToCenterChild(cell, cr), () => h3.cellToCenterChild(cell, cr), { ...ctx, cr });
  }
  if (res <= 14) {
    exact('cellToChildren', 'set', () => h3o.cellToChildren(cell, res + 1), () => h3.cellToChildren(cell, res + 1), ctx);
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
  exact('getNumCells', 'eq', () => h3o.getNumCells(res), () => h3.getNumCells(res), { res });
}

for (let i = 0; i < 2000; i++) {
  const a = randomPoint();
  const b = randomPoint();
  for (const unit of ['km', 'm', 'rads']) {
    approx(`greatCircleDistance ${unit}`, () => h3o.greatCircleDistance(a[0], a[1], b[0], b[1], unit), () => h3.greatCircleDistance(a, b, unit), { a, b }, { rel: true });
  }
}

for (const res of [5, 7, 9]) {
  const poly = [
    [37.81, -122.52],
    [37.81, -122.35],
    [37.7, -122.35],
    [37.7, -122.52],
  ];
  exact('polygonToCells', 'set', () => h3o.polygonToCells(poly, res), () => h3.polygonToCells(poly, res), { res });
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
const stale = [...KNOWN_PATH_FAILURES].filter((p) => !knownSeen.has(p));
if (knownSeen.size) console.log(`\n${knownSeen.size} known gridPathCells failure(s) near pentagons (h3o limitation).`);
if (stale.length) console.log(`\nNo longer failing as expected, update KNOWN_PATH_FAILURES:\n  ${stale.join('\n  ')}`);
console.log(failed ? `\n${failed} function(s) differ from h3-js.` : '\nNo unexpected differences from h3-js.');
process.exit(failed || stale.length ? 1 : 0);
