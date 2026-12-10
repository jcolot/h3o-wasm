// PointIndex: checks against a straightforward h3-js implementation, then timings.
//
//   npm run test:points              # builds pkg-node, then runs the checks
//   node bench/points.mjs --bench    # also time 1M points on an existing build

import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import * as h3 from 'h3-js';

const { PointIndex } = createRequire(import.meta.url)('../pkg-node/h3o_wasm.js');

let seed = 7;
const rnd = () => {
  // mulberry32
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
};
const gauss = () => Math.sqrt(-2 * Math.log(1 - rnd())) * Math.cos(2 * Math.PI * rnd());
const hex = (c) => c.toString(16);
const rad = (d) => (d * Math.PI) / 180;
const toVec = (lat, lng) => [Math.cos(rad(lat)) * Math.cos(rad(lng)), Math.cos(rad(lat)) * Math.sin(rad(lng)), Math.sin(rad(lat))];
const plus = (a, b) => a.map((x, i) => x + b[i]);
const unit = (v) => v.map((x) => x / Math.hypot(...v));
const chord = (a, b) => Math.hypot(...unit(a).map((x, i) => x - unit(b)[i]));

// ------------------------------------------------------------------ checks

const coords = [];
for (let i = 0; i < 4000; i++) coords.push((Math.asin(2 * rnd() - 1) * 180) / Math.PI, rnd() * 360 - 180);
// Dense spots at several scales: a city, a pentagon, the antimeridian, both poles.
const spots = [[37.77, -122.42], h3.cellToLatLng(h3.getPentagons(9)[3]), [-17, 180], [90, 0], [-90, 0]];
for (const [lat, lng] of spots) {
  for (const spread of [1, 1e-2, 1e-4, 1e-5]) {
    for (let i = 0; i < 400; i++) {
      const la = lat + gauss() * spread;
      const ln = lng + gauss() * spread;
      coords.push(Math.max(-90, Math.min(90, la)), ln > 180 ? ln - 360 : ln);
    }
  }
}
const N = coords.length / 2;

function reference(fineCells, res) {
  const m = new Map();
  for (let i = 0; i < N; i++) {
    const cell = h3.cellToParent(fineCells[i], res);
    const c = m.get(cell) ?? { cell, count: 0, sum: [0, 0, 0], ids: [] };
    c.count++;
    c.sum = plus(c.sum, toVec(coords[2 * i], coords[2 * i + 1]));
    c.ids.push(i);
    m.set(cell, c);
  }
  return m;
}

function same(got, ref, label) {
  assert.deepEqual(Array.from(got.cells, hex), ref.map((c) => c.cell), `${label}: cells`);
  assert.deepEqual(Array.from(got.counts), ref.map((c) => c.count), `${label}: counts`);
  assert.equal(got.centers.length, 2 * ref.length);
  ref.forEach((c, i) => {
    const d = chord(toVec(got.centers[2 * i], got.centers[2 * i + 1]), c.sum);
    assert.ok(d < 1e-12, `${label}: center of ${c.cell} is off by ${d} rad`);
  });
}

for (const fine of [15, 8, 0]) {
  const index = new PointIndex(Float64Array.from(coords), fine);
  assert.equal(index.length, N);
  assert.equal(index.resolution, fine);
  const fineCells = Array.from({ length: N }, (_, i) => h3.latLngToCell(coords[2 * i], coords[2 * i + 1], fine));
  for (let res = 0; res <= fine; res++) {
    const label = `index res ${fine}, cluster res ${res}`;
    const ref = reference(fineCells, res);
    same(index.cluster(res), [...ref.values()].sort((a, b) => (a.cell < b.cell ? -1 : 1)), label);
    for (const c of ref.values()) {
      assert.deepEqual(Array.from(index.members(BigInt(`0x${c.cell}`))).sort((a, b) => a - b), c.ids, `${label}: members`);
    }
  }
  index.free();
}

const small = new PointIndex(Float64Array.of(48.85, 2.35), 8);
const throws = (fn, message) => assert.throws(fn, (e) => message.test(String(e)));
throws(() => new PointIndex(Float64Array.of(1, 2, 3)), /even length/);
throws(() => new PointIndex(Float64Array.of(1, 2, NaN, 3)), /point 1/);
throws(() => new PointIndex(Float64Array.of(1, 2), 16), /resolution/);
throws(() => small.cluster(9), /finer than the index/);
throws(() => small.members(BigInt(`0x${h3.latLngToCell(48.85, 2.35, 9)}`)), /finer than the index/);
assert.equal(small.members(BigInt(`0x${h3.latLngToCell(0, 0, 5)}`)).length, 0);
assert.equal(new PointIndex(Float64Array.of(48.85, 2.35)).resolution, 15);
const empty = new PointIndex(new Float64Array());
assert.equal(empty.cluster(3).cells.length, 0);
console.log(`PointIndex matches the h3-js reference (${N} points, every resolution).`);

// ------------------------------------------------------------------ timings

if (process.argv.includes('--bench')) {
  const M = 1_000_000;
  const cities = Array.from({ length: 500 }, () => [rnd() * 110 - 50, rnd() * 340 - 170]);
  const pts = new Float64Array(2 * M);
  for (let i = 0; i < M; i++) {
    const [lat, lng] = cities[Math.floor(rnd() * cities.length)];
    const uniform = i % 5 === 0;
    pts[2 * i] = uniform ? rnd() * 140 - 70 : lat + gauss() * 0.3;
    pts[2 * i + 1] = uniform ? rnd() * 360 - 180 : lng + gauss() * 0.3;
  }
  const median = (fn) => {
    fn();
    const t = Array.from({ length: 7 }, () => {
      const t0 = performance.now();
      fn();
      return performance.now() - t0;
    });
    return `${t.sort((a, b) => a - b)[3].toFixed(1)} ms`;
  };
  console.log(`\n1M points: build ${median(() => new PointIndex(pts).free())}`);
  const index = new PointIndex(pts);
  for (const res of [2, 4, 6, 8, 10]) {
    const n = index.cluster(res).cells.length;
    console.log(`  res ${res}: ${n} clusters in ${median(() => index.cluster(res))}`);
  }
}
