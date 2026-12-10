// Bulk benchmark: h3-js vs h3o-wasm (string API) vs h3o-wasm (u64 API).
//
//   npm run bench:node            # builds pkg-node, then runs this
//   node bench/bulk.mjs           # reuse an existing pkg-node build
//
// Every workload is checked for set-equality against h3-js before timing.

import { createRequire } from 'node:module';
import { statSync, readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import * as h3 from 'h3-js';

const require = createRequire(import.meta.url);
const h3o = require('../pkg-node/h3o_wasm.js');

const MIN_MS = 300; // run each case for at least this long
const MIN_RUNS = 5;

// ---------------------------------------------------------------- helpers

function bench(fn) {
  fn(); // warm-up / JIT
  const samples = [];
  const start = performance.now();
  while (samples.length < MIN_RUNS || performance.now() - start < MIN_MS) {
    const t0 = performance.now();
    fn();
    samples.push(performance.now() - t0);
  }
  samples.sort((a, b) => a - b);
  return samples[samples.length >> 1]; // median
}

const toBig = (s) => BigInt('0x' + s);

function sameSet(h3jsStrings, other, label) {
  const a = new Set(h3jsStrings.map(toBig));
  const b = new Set(Array.from(other, (x) => (typeof x === 'bigint' ? x : toBig(x))));
  const ok = a.size === b.size && [...a].every((x) => b.has(x));
  if (!ok) {
    console.error(`  MISMATCH in ${label}: h3-js=${a.size} cells, h3o=${b.size} cells`);
  }
  return ok;
}

const rows = [];
let mismatches = 0;

function run(name, n, { h3js, str, u64 }, check) {
  if (check) {
    const ref = h3js();
    if (str && !sameSet(ref, str(), `${name} (string)`)) mismatches++;
    if (!sameSet(ref, u64(), `${name} (u64)`)) mismatches++;
  }
  const tJs = bench(h3js);
  const tStr = str ? bench(str) : NaN;
  const tU64 = bench(u64);
  rows.push({ name, n, tJs, tStr, tU64 });
}

const fmtMs = (t) => (Number.isNaN(t) ? '—' : t < 1 ? `${(t * 1000).toFixed(0)} µs` : `${t.toFixed(2)} ms`);
const fmtX = (js, t) => (Number.isNaN(t) ? '—' : `${(js / t).toFixed(2)}×`);

// ---------------------------------------------------------------- workloads

// ~14 km × 12 km box over San Francisco ([lat, lng] like h3-js).
const sf = [
  [37.81, -122.52],
  [37.81, -122.35],
  [37.7, -122.35],
  [37.7, -122.52],
];
const sfFlat = Float64Array.from(sf.flat());

for (const res of [9, 10, 11, 12]) {
  const n = h3.polygonToCells(sf, res).length;
  run(`polygonToCells r${res}`, n, {
    h3js: () => h3.polygonToCells(sf, res),
    str: () => h3o.polygonToCells(sf, res),
    u64: () => h3o.polygonToCellsU64(sfFlat, res),
  }, true);
}

const parent = h3.latLngToCell(37.77, -122.42, 5);
const parentBig = toBig(parent);
for (const res of [9, 10, 11]) {
  const n = 7 ** (res - 5);
  run(`cellToChildren r5→r${res}`, n, {
    h3js: () => h3.cellToChildren(parent, res),
    str: () => h3o.cellToChildren(parent, res),
    u64: () => h3o.cellToChildrenU64(parentBig, res),
  }, true);
}

const origin = h3.latLngToCell(37.77, -122.42, 9);
const originBig = toBig(origin);
for (const k of [10, 50, 150]) {
  const n = 3 * k * (k + 1) + 1;
  run(`gridDisk k=${k}`, n, {
    h3js: () => h3.gridDisk(origin, k),
    str: () => h3o.gridDisk(origin, k),
    u64: () => h3o.gridDiskU64(originBig, k),
  }, true);
}

{
  const children = h3.cellToChildren(parent, 10);
  const childrenBig = h3o.cellToChildrenU64(parentBig, 10);
  // drop a few cells so compaction has real work at every level
  const holey = children.filter((_, i) => i % 97 !== 0);
  const holeyBig = childrenBig.filter((_, i) => i % 97 !== 0);
  run('compactCells', holey.length, {
    h3js: () => h3.compactCells(holey),
    str: () => h3o.compactCells(holey),
    u64: () => h3o.compactCellsU64(holeyBig),
  }, true);

  const compacted = h3.compactCells(holey);
  const compactedBig = h3o.compactCellsU64(holeyBig);
  run('uncompactCells → r10', holey.length, {
    h3js: () => h3.uncompactCells(compacted, 10),
    str: () => h3o.uncompactCells(compacted, 10),
    u64: () => h3o.uncompactCellsU64(compactedBig, 10),
  }, true);
}

{
  // Deterministic pseudo-random points in the SF box.
  const N = 100_000;
  let seed = 42;
  const rnd = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 2 ** 32);
  const pts = Float64Array.from({ length: 2 * N }, (_, i) =>
    i % 2 === 0 ? 37.7 + rnd() * 0.11 : -122.52 + rnd() * 0.17,
  );
  const viaJs = () => {
    const out = new Array(N);
    for (let i = 0; i < N; i++) out[i] = h3.latLngToCell(pts[2 * i], pts[2 * i + 1], 9);
    return out;
  };
  const viaStr = () => {
    const out = new Array(N);
    for (let i = 0; i < N; i++) out[i] = h3o.latLngToCell(pts[2 * i], pts[2 * i + 1], 9);
    return out;
  };
  // per-point equality, not just set equality
  const a = viaJs();
  const b = h3o.latLngToCellsU64(pts, 9);
  const bad = a.findIndex((s, i) => toBig(s) !== b[i]);
  if (bad !== -1) {
    console.error(`  MISMATCH in latLngToCells at point ${bad}`);
    mismatches++;
  }
  run('latLngToCell ×100k r9', N, {
    h3js: viaJs,
    str: viaStr,
    u64: () => h3o.latLngToCellsU64(pts, 9),
  }, false);
}

// ---------------------------------------------------------------- report

const pad = (s, n) => String(s).padEnd(n);
const lpad = (s, n) => String(s).padStart(n);
console.log(`\nNode ${process.version} · h3-js ${require('h3-js/package.json').version} · median of ≥${MIN_RUNS} runs / ≥${MIN_MS} ms\n`);
console.log(
  pad('workload', 26) + lpad('cells', 9) + lpad('h3-js', 11) + lpad('h3o str', 11) + lpad('h3o u64', 11) +
    lpad('str vs js', 11) + lpad('u64 vs js', 11),
);
console.log('-'.repeat(90));
for (const r of rows) {
  console.log(
    pad(r.name, 26) + lpad(r.n.toLocaleString('en'), 9) + lpad(fmtMs(r.tJs), 11) + lpad(fmtMs(r.tStr), 11) +
      lpad(fmtMs(r.tU64), 11) + lpad(fmtX(r.tJs, r.tStr), 11) + lpad(fmtX(r.tJs, r.tU64), 11),
  );
}
console.log('\n(×) = h3-js time / h3o time; >1 means h3o is faster.');

// Size: what a user actually ships.
const h3jsFile = require.resolve('h3-js').replace(/[^/]+$/, 'h3-js.es.js');
const sizes = [
  ['h3-js (h3-js.es.js)', h3jsFile],
  ['h3o-wasm (.wasm)', new URL('../pkg-node/h3o_wasm_bg.wasm', import.meta.url)],
];
console.log('\nShipped size:');
for (const [label, f] of sizes) {
  try {
    const buf = readFileSync(f);
    console.log(`  ${pad(label, 22)} ${lpad((statSync(f).size / 1024).toFixed(0), 5)} KiB raw, ${lpad((gzipSync(buf).length / 1024).toFixed(0), 4)} KiB gzip`);
  } catch {
    console.log(`  ${label}: not found (${f})`);
  }
}

if (mismatches) {
  console.error(`\n${mismatches} correctness mismatch(es) against h3-js.`);
  process.exit(1);
}
console.log('\nAll results match h3-js.');
