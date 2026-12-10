// PointIndex: checks against a straightforward h3-js implementation.
//
//   npm run test:points              # builds pkg-node, then runs this
//   node bench/points.mjs            # reuse an existing pkg-node build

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

// clusterView without any spatial search: cluster the whole dataset, then merge
// by comparing every pair.
const MAX_LAT = 85.0511287798066;
const mod1 = (x) => x - Math.floor(x);
const project = (lat, lng) => {
  const sin = Math.sin(rad(Math.max(-MAX_LAT, Math.min(MAX_LAT, lat))));
  return [lng / 360 + 0.5, 0.5 - Math.log((1 + sin) / (1 - sin)) / (4 * Math.PI)];
};
const center = ([x, y, z]) => [(Math.atan2(z, Math.hypot(x, y)) * 180) / Math.PI, (Math.atan2(y, x) * 180) / Math.PI];

function referenceView(fineCells, fine, [south, west, north, east], zoom, radius) {
  const r = radius / (256 * 2 ** zoom);
  const resolution = (cosLat) => {
    const max = 7 ** -0.25 * r * 2 * Math.PI * 6371.007180918475 * Math.max(cosLat, Math.cos(rad(MAX_LAT)));
    for (let res = 0; res < fine; res++) if (h3.getHexagonEdgeLengthAvg(res, 'km') <= max) return res;
    return fine;
  };
  const coarse = resolution(1);
  // The first point of each coarse cell, in index order, decides its resolution.
  const first = new Map();
  fineCells.forEach((cell, i) => {
    const key = h3.cellToParent(cell, coarse);
    const f = first.get(key);
    if (f === undefined || cell < fineCells[f]) first.set(key, i);
  });
  const clusters = new Map();
  fineCells.forEach((fineCell, i) => {
    const res = resolution(Math.cos(rad(coords[2 * first.get(h3.cellToParent(fineCell, coarse))])));
    const cell = h3.cellToParent(fineCell, res);
    const c = clusters.get(cell) ?? { cell, count: 0, sum: [0, 0, 0] };
    c.count++;
    c.sum = plus(c.sum, toVec(coords[2 * i], coords[2 * i + 1]));
    clusters.set(cell, c);
  });

  const width = (east < west ? east - west + 360 : east - west) / 360;
  const left = west / 360 + 0.5;
  const [top, bottom] = [project(north, 0)[1], project(south, 0)[1]];
  const inside = ([x, y], pad) =>
    (width + 2 * pad >= 1 || mod1(x - left + pad) <= width + 2 * pad) && y >= top - pad && y <= bottom + pad;
  const around = width + 8 * r >= 1;
  const nodes = [...clusters.values()]
    .map((c) => ({ ...c, at: project(...center(c.sum)) }))
    .filter((c) => inside(c.at, 4 * r))
    .sort((a, b) => b.count - a.count || (a.cell < b.cell ? -1 : 1));
  const used = new Set();
  const out = [];
  for (const s of nodes) {
    if (used.has(s)) continue;
    used.add(s);
    const g = { cell: s.cell, count: s.count, sum: s.sum, members: [s.cell] };
    for (const o of nodes) {
      if (used.has(o)) continue;
      let dx = Math.abs(mod1(s.at[0] - left + 4 * r) - mod1(o.at[0] - left + 4 * r));
      if (around) dx = Math.min(dx, 1 - dx);
      if (Math.hypot(dx, s.at[1] - o.at[1]) > r) continue;
      used.add(o);
      g.count += o.count;
      g.sum = plus(g.sum, o.sum);
      g.members.push(o.cell);
    }
    if (inside(project(...center(g.sum)), 0)) out.push(g);
  }
  return out;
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

// Map windows of 1280 x 800 pixels around each spot, and some odd ones.
const views = [];
for (const [lat, lng] of [...spots, [65, 20], [0, -179.9]]) {
  for (const zoom of [0, 1, 2.5, 4, 7, 10, 13, 17, 21]) {
    const d = 360 / (256 * 2 ** zoom);
    const h = 400 * d * Math.max(0.1, Math.cos(rad(lat)));
    const w = Math.min(640 * d, 180);
    views.push([[Math.max(-90, lat - h), lng - w, Math.min(90, lat + h), lng + w], zoom]);
  }
}
for (const zoom of [0, 1, 3, 5]) {
  views.push([[-90, -180, 90, 180], zoom], [[-60, 170, 60, -170], zoom], [[-60, 530, 60, 550], zoom]);
  views.push([[-60, -175, 60, 175], zoom], [[80, -30, 90, 30], zoom], [[-85, -400, 85, 400], zoom]);
}

let merges = 0;
let shown = 0;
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
  for (const [bounds, zoom] of views) {
    for (const radius of [40, 90]) {
      const label = `index res ${fine}, view ${bounds} z${zoom} r${radius}`;
      const got = index.clusterView(bounds, zoom, radius);
      const want = referenceView(fineCells, fine, bounds, zoom, radius);
      same(got, want, label);
      assert.equal(got.memberOffsets.length, want.length + 1, label);
      want.forEach((c, i) => {
        const cells = got.memberCells.slice(got.memberOffsets[i], got.memberOffsets[i + 1]);
        assert.deepEqual(Array.from(cells, hex).sort(), c.members.sort(), `${label}: member cells`);
        const points = cells.reduce((n, cell) => n + index.members(cell).length, 0);
        assert.equal(points, c.count, `${label}: members`);
        merges += cells.length - 1;
      });
      shown += want.length;
    }
  }
  index.free();
}
assert.ok(merges > 0);

const small = new PointIndex(Float64Array.of(48.85, 2.35), 8);
const throws = (fn, message) => assert.throws(fn, (e) => message.test(String(e)));
throws(() => new PointIndex(Float64Array.of(1, 2, 3)), /even length/);
throws(() => new PointIndex(Float64Array.of(1, 2, NaN, 3)), /point 1/);
throws(() => new PointIndex(Float64Array.of(1, 2), 16), /Resolution/);
throws(() => small.cluster(9), /finer than the index/);
throws(() => small.clusterView([0, 0, 1], 5), /bounds/);
throws(() => small.clusterView([0, 0, NaN, 1], 5), /bounds/);
throws(() => small.clusterView([2, 0, 1, 1], 5), /south <= north/);
throws(() => small.clusterView([0, 0, 1, 1], -1), /zoom/);
throws(() => small.clusterView([0, 0, 1, 1], NaN), /zoom/);
throws(() => small.clusterView([0, 0, 1, 1], 5, 0), /radius/);
throws(() => small.members(BigInt(`0x${h3.latLngToCell(48.85, 2.35, 9)}`)), /finer than the index/);
assert.equal(small.members(BigInt(`0x${h3.latLngToCell(0, 0, 5)}`)).length, 0);
assert.equal(new PointIndex(Float64Array.of(48.85, 2.35)).resolution, 15);
const empty = new PointIndex(new Float64Array());
assert.equal(empty.cluster(3).cells.length, 0);
assert.deepEqual(Array.from(empty.clusterView([-90, -180, 90, 180], 3).memberOffsets), [0]);
console.log(`PointIndex matches the h3-js reference (${N} points, every resolution, ${shown} clusters in map views, ${merges} merges).`);
