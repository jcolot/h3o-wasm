// PointIndex.clusterView vs supercluster: same points, same map windows.
//
//   npm run bench:clusters                    # builds pkg-node, then runs this
//   node bench/supercluster.mjs [millions]    # reuse an existing build (default 1)
//
// supercluster computes the clusters of every zoom up front; PointIndex only
// sorts the points, and computes the clusters of a window when asked.

import { createRequire } from 'node:module';
import Supercluster from 'supercluster';

const { PointIndex } = createRequire(import.meta.url)('../pkg-node/h3o_wasm.js');

const N = Number(process.argv[2] ?? 1) * 1e6;
const RADIUS = 40;
const [WIDTH, HEIGHT] = [1280, 800];
const CITY = [48.85, 2.35];

let seed = 7;
const rnd = () => {
  // mulberry32
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
};
const gauss = () => Math.sqrt(-2 * Math.log(1 - rnd())) * Math.cos(2 * Math.PI * rnd());

// 20% uniform, 10% in the city on screen, the rest in 500 cities.
const cities = Array.from({ length: 500 }, () => [rnd() * 110 - 50, rnd() * 300 - 150]);
const coords = new Float64Array(2 * N);
for (let i = 0; i < N; i++) {
  const uniform = i % 5 === 0;
  const [lat, lng] = i % 10 === 1 ? CITY : cities[Math.floor(rnd() * cities.length)];
  coords[2 * i] = uniform ? rnd() * 140 - 70 : lat + gauss() * 0.15;
  coords[2 * i + 1] = uniform ? rnd() * 360 - 180 : lng + gauss() * 0.2;
}

const project = (lat, lng, zoom) => {
  const size = 256 * 2 ** zoom;
  const sin = Math.sin((lat * Math.PI) / 180);
  return [(lng / 360 + 0.5) * size, (0.5 - Math.log((1 + sin) / (1 - sin)) / (4 * Math.PI)) * size];
};
const unproject = (x, y, zoom) => {
  const size = 256 * 2 ** zoom;
  return [(Math.atan(Math.sinh(Math.PI * (1 - (2 * y) / size))) * 180) / Math.PI, (x / size - 0.5) * 360];
};
/** Window centered on the city, moved by (dx, dy) pixels: [south, west, north, east]. */
const view = (zoom, dx = 0, dy = 0) => {
  const [x, y] = project(...CITY, zoom);
  const [north, west] = unproject(x + dx - WIDTH / 2, y + dy - HEIGHT / 2, zoom);
  const [south, east] = unproject(x + dx + WIDTH / 2, y + dy + HEIGHT / 2, zoom);
  return [south, west, north, east];
};

const time = (fn) => {
  const t0 = performance.now();
  const result = fn();
  return [performance.now() - t0, result];
};
const median = (fn) => {
  for (let i = 0; i < 10; i++) fn();
  return Array.from({ length: 21 }, () => time(fn)[0]).sort((a, b) => a - b)[10];
};

const [indexMs, index] = time(() => new PointIndex(coords));
const features = Array.from({ length: N }, (_, i) => ({
  type: 'Feature',
  properties: {},
  geometry: { type: 'Point', coordinates: [coords[2 * i + 1], coords[2 * i]] },
}));
const [loadMs, sc] = time(() => new Supercluster({ radius: RADIUS, extent: 256, maxZoom: 16 }).load(features));

const libs = {
  PointIndex: {
    query: (zoom, bounds) => index.clusterView(bounds, zoom, RADIUS),
    list: ({ cells, counts, centers }) =>
      Array.from(cells, (id, i) => ({ id, count: counts[i], lat: centers[2 * i], lng: centers[2 * i + 1] })),
  },
  supercluster: {
    query: (zoom, [south, west, north, east]) => sc.getClusters([west, south, east, north], zoom),
    list: (found) =>
      found.map(({ id, properties, geometry: { coordinates } }) => ({
        id: id ?? coordinates.join(),
        count: properties.point_count ?? 1,
        lat: coordinates[1],
        lng: coordinates[0],
      })),
  },
};

/** Distance from each cluster to the nearest one, in pixels, sorted. */
const spacing = (clusters, zoom) => {
  const at = clusters.map((c) => project(c.lat, c.lng, zoom));
  return at
    .map((a, i) => Math.min(...at.map((b, j) => (i === j ? Infinity : Math.hypot(a[0] - b[0], a[1] - b[1])))))
    .sort((a, b) => a - b);
};

console.log(`${N / 1e6}M points, ${WIDTH} × ${HEIGHT} window, ${RADIUS} px radius, Node ${process.version}\n`);
console.log(`build: PointIndex ${indexMs.toFixed(0)} ms, supercluster ${loadMs.toFixed(0)} ms (+ creating the GeoJSON)\n`);
console.log('zoom'.padEnd(6) + Object.keys(libs).map((n) => `${n}: clusters`.padStart(24) + 'ms'.padStart(7) + 'spacing'.padStart(9)).join(''));

const totals = Object.fromEntries(Object.keys(libs).map((n) => [n, { kept: 0, compared: 0 }]));
for (let zoom = 4; zoom <= 16; zoom++) {
  let row = String(zoom).padEnd(6);
  for (const [name, { query, list }] of Object.entries(libs)) {
    const bounds = view(zoom);
    const clusters = list(query(zoom, bounds));
    const gaps = spacing(clusters, zoom);
    const ms = median(() => query(zoom, bounds));
    row += String(clusters.length).padStart(24) + ms.toFixed(2).padStart(7) + `${gaps[gaps.length >> 1].toFixed(0)} px`.padStart(9);

    // Clusters visible before and after moving the map should be the same.
    for (const move of [[200, 0], [0, 150], [-130, 90], [37, -21]]) {
      const moved = view(zoom, ...move);
      const both = (c) => [bounds, moved].every(([s, w, n, e]) => c.lat > s && c.lat < n && c.lng > w && c.lng < e);
      const key = (c) => `${c.id}/${c.count}`;
      const after = new Set(list(query(zoom, moved)).map(key));
      for (const c of clusters.filter(both)) {
        totals[name].compared++;
        if (after.has(key(c))) totals[name].kept++;
      }
    }
  }
  console.log(row);
}
console.log('\nspacing: median distance to the nearest cluster');
for (const [name, { kept, compared }] of Object.entries(totals)) {
  console.log(`${name}: ${compared - kept} of ${compared} clusters changed when panning`);
}
