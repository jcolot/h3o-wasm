// Install the packed npm tarball in an empty project, then type-check, bundle
// and run code that uses it, with both entry points.
//
//   npm run test:package             # builds pkg, then runs this
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';
import wasmPlugin from 'vite-plugin-wasm';

const wasm = wasmPlugin.default ?? wasmPlugin;
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const dir = realpathSync(mkdtempSync(path.join(tmpdir(), 'h3o-wasm-')));
const run = (cmd, args, options) => execFileSync(cmd, args, { encoding: 'utf-8', ...options });

try {
  const [{ filename }] = JSON.parse(run('npm', ['pack', '--json', '--pack-destination', dir], { cwd: path.join(root, 'pkg') }));
  const installed = path.join(dir, 'node_modules/h3o-wasm');
  mkdirSync(installed, { recursive: true });
  run('tar', ['-xzf', path.join(dir, filename), '-C', installed, '--strip-components=1']);

  writeFileSync(path.join(dir, 'package.json'), '{ "type": "module" }');
  const source = (name) => `import {
  POLYGON_TO_CELLS_FLAGS, PointIndex, UNITS, cellArea, cellsToMultiPolygon, latLngToCell, polygonToCellsExperimental,
  type Clusters, type CoordPair, type ViewClusters,
} from '${name}';
const cell: string = latLngToCell(48.85, 2.35, 5);
const area: number = cellArea(cell, UNITS.km2);
const outline: CoordPair[][][] = cellsToMultiPolygon([cell], true);
const inside: string[] = polygonToCellsExperimental(outline[0], 5, POLYGON_TO_CELLS_FLAGS.containmentOverlapping, true);
if (!inside.includes(cell)) throw new Error('wrong cells');
const index = new PointIndex(Float64Array.of(48.85, 2.35));
const clusters: Clusters = index.cluster(5);
const view: ViewClusters = index.clusterView([48, 2, 49, 3], 10);
if (clusters.cells[0].toString(16) !== cell || view.counts[0] !== 1 || !(area > 0)) throw new Error('wrong result');
console.log('ok');
`;
  const expectOk = (args) => {
    const output = run(process.execPath, args, { cwd: dir });
    if (output.trim() !== 'ok') throw new Error(`unexpected output: ${output}`);
  };
  const check = async (id, code, plugins) => {
    const entry = path.join(dir, `${id}.ts`);
    writeFileSync(entry, code);
    run(
      process.execPath,
      [
        path.join(root, 'node_modules/typescript/bin/tsc'),
        ...['--noEmit', '--strict', '--target', 'es2022', '--lib', 'es2022,dom'],
        ...['--module', 'esnext', '--moduleResolution', 'bundler', entry],
      ],
      { cwd: dir, stdio: 'inherit' },
    );
    await build({
      configFile: false,
      root: dir,
      logLevel: 'warn',
      plugins,
      build: { target: 'esnext', emptyOutDir: false, lib: { entry, formats: ['es'], fileName: id } },
    });
    expectOk([path.join(dir, `dist/${id}.js`)]);
  };

  await check('main', source('h3o-wasm'), [wasm()]);
  // The sync entry point needs no plugin, and no bundler.
  await check('sync', source('h3o-wasm/sync'), []);
  expectOk(['--input-type=module', '-e', `import { UNITS, cellArea, getRes0Cells } from 'h3o-wasm/sync';
if (cellArea(getRes0Cells()[0], UNITS.km2) > 0) console.log('ok');`]);
  // Bundlers must keep the code that loads the WASM, even if only a function is used.
  for (const [id, name, plugins] of [['function', 'h3o-wasm', [wasm()]], ['function-sync', 'h3o-wasm/sync', []]]) {
    await check(id, `import { latLngToCell } from '${name}';
if (latLngToCell(37.3615593, -122.0553238, 7) === '87283472bffffff') console.log('ok');
`, plugins);
  }
  // Each entry point has its own WASM instance.
  await check(
    'both',
    `import * as a from 'h3o-wasm';
import * as b from 'h3o-wasm/sync';
const [x, y] = [new a.PointIndex(Float64Array.of(1, 2)), new b.PointIndex(Float64Array.of(1, 2, 3, 4))];
if (x.length !== 1 || y.length !== 2) throw new Error('shared state');
if (a.latLngToCell(1, 2, 5) !== b.latLngToCell(1, 2, 5)) throw new Error('different results');
console.log('ok');
`,
    [wasm()],
  );
  console.log(`${filename} installs, type-checks, bundles and runs.`);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
