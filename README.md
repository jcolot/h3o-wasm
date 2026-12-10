# h3o-wasm

[![Crates.io](https://img.shields.io/crates/v/h3o.svg)](https://crates.io/crates/h3o)
[![Docs.rs](https://docs.rs/h3o/badge.svg)](https://docs.rs/h3o)
[![CI Status](https://github.com/HydroniumLabs/h3o/actions/workflows/ci.yml/badge.svg)](https://github.com/HydroniumLabs/h3o/actions)
[![Coverage](https://img.shields.io/codecov/c/github/HydroniumLabs/h3o)](https://app.codecov.io/gh/HydroniumLabs/h3o)
[![License](https://img.shields.io/badge/license-BSD-green)](https://opensource.org/licenses/BSD-3-Clause)

A [Rust](https://rustlang.org) implementation of the [H3](https://h3geo.org) geospatial indexing system, compiled to
WebAssembly for use in JavaScript projects.

## Design

**Experimental**: this package compiles `h3o` to WASM, with the API of [`h3-js`](https://github.com/uber/h3-js) 4.5.

`h3o` is a Rust reimplementation of the H3 geospatial indexing system, designed with the following goals:

- Leverage Rust's strong typing for safer usage.
- Provide a 100% Rust solution, eliminating C dependencies for painless compilation to WebAssembly and easier link-time
  optimization.
- Match or exceed the performance of the reference H3 library.

`h3o-wasm` exposes `h3o` functions to Javascript

## Compatibility with h3-js

Every function and constant of [`h3-js` 4.5](https://github.com/uber/h3-js#api-reference) is available, with the same
arguments, results and error codes. `npm run test:parity` compares them all. The known differences are:

- Invalid indexes are always refused. `h3-js` doesn't check them in some functions, and returns a meaningless result.
- `compactCells` always throws if cells are duplicated or have different resolutions. `h3-js` may not notice.
- `greatCircleDistance` throws if a coordinate is `NaN` or infinite, instead of returning `NaN`.
- `polygonToCells` returns an empty array if the polygon has less than 3 points. `h3-js` may throw.
- Where no grid path or distance can be computed, the error code can be 9 (pentagon) instead of 1 (failed).
- The order of the results can differ where H3 doesn't define it.
- Areas and edge lengths differ by up to 1e-7 (relative), because `h3o` uses another algorithm.

There are also functions that `h3-js` doesn't have: `cellToLngLat`, `PointIndex` (see below), and functions for large sets
of cells, which use typed arrays instead of strings: `latLngToCellsU64`, `cellsToLatLngsU64`, `polygonToCellsU64`,
`cellToChildrenU64`, `gridDiskU64`, `compactCellsU64`, `uncompactCellsU64`, `u64ToH3Strings` and `h3StringsToU64`.

## Installation

The `h3o-wasm` package is distributed via npm.

```bash
npm install h3o-wasm
```

The first two numbers of the version are those of `h3o`: `0.11.x` is built on `h3o` 0.11. The last number is specific to this
package.

## Usage

There are two entry points, with the same functions. All the calls are synchronous: only the way the WASM is loaded differs.

### `h3o-wasm`

```javascript
import { latLngToCell } from "h3o-wasm";

const h3Index = latLngToCell(37.3615593, -122.0553238, 7);
```

This is the smallest one, and it doesn't block the page while loading. It imports a `.wasm` file, so it needs a bundler that
supports this. For example, with Vite, install `vite-plugin-wasm` and add it to `vite.config.js`:

```javascript
import { defineConfig } from "vite";
import wasm from "vite-plugin-wasm";

export default defineConfig({
  plugins: [wasm()],
  build: { target: "esnext" }, // for top-level await
});
```

### `h3o-wasm/sync`

```javascript
import { latLngToCell } from "h3o-wasm/sync"; // instead of "h3-js"
```

This is a drop-in replacement for `h3-js`. The WASM is embedded in the JavaScript, so it works without a bundler plugin, and
in Node.js. In exchange:

- it is about 40% larger once compressed (330 KiB instead of 240 KiB with gzip);
- the WASM is compiled during the import, which blocks the thread. Old versions of Chrome refuse to do this on the main
  thread for a module of this size.

It is an ES module: `require("h3o-wasm/sync")` needs Node.js 22.12 or later.

With either entry point, a page with a Content Security Policy must allow `'wasm-unsafe-eval'` in `script-src`.

### Clustering points

`PointIndex` clusters points for a map, or groups them by H3 cell. The points are indexed and sorted once, then only those
near the map window are read.

```javascript
const index = new h3o.PointIndex(Float64Array.of(48.85, 2.35, 48.86, 2.34, 40.71, -74.0)); // lat, lng, ...

// What a map shows: clusters merged within 40 pixels
const { cells, counts, centers, memberCells, memberOffsets } = index.clusterView([south, west, north, east], zoom, 40);
// cells:   BigUint64Array, the main H3 cell of each cluster
// counts:  Uint32Array, points per cluster
// centers: Float64Array, mean position of the points [lat, lng, ...]

// Points of cluster i, as positions in the input
const points = [...memberCells.slice(memberOffsets[i], memberOffsets[i + 1])].flatMap((cell) => [...index.members(cell)]);

// One cluster per H3 cell, for heatmaps and hexagon layers
index.cluster(5); // { cells, counts, centers }

index.free(); // release the WASM memory
```

- `zoom` assumes 256-pixel tiles, like Leaflet and Google Maps. Add 1 for MapLibre and Mapbox, which use 512.
- Each zoom is clustered separately: unlike with [supercluster](https://github.com/mapbox/supercluster), a cluster's points
  don't always stay together when zooming out. `npm run bench:clusters` compares the two.
- A point belongs to the parent of its finest cell (resolution 15 by default, or the constructor's second argument). H3 cells
  don't nest exactly, so near a cell edge this can differ from `latLngToCell` at the coarser resolution.

## Building

Install [Rust](https://www.rust-lang.org/tools/install), [wasm-pack](https://rustwasm.github.io/wasm-pack/installer/) and
Node.js, then:

```bash
npm install
npm run build        # the npm package, in pkg/
npm run test:parity  # compare every function with h3-js
npm run test:package # check both entry points of the npm package
npm run benchmark    # compare the performance with h3-js in a browser
```

## Why this name?

Rust is an iron oxide.
A Rust version of H3 is an H3 oxide, in other word $H_3O$ (a.k.a hydronium).
Chemically speaking this is wrong ( $H_3O$ is produced by protonation of
$H_2O$, not oxidation of $H_3$), but ¯\\_(ツ)_/¯

## License

[BSD 3-Clause](./LICENSE)

`src/polyfill.rs` is ported from [H3](https://github.com/uber/h3), under the [Apache License 2.0](./LICENSE-H3).
