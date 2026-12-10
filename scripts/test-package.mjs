// Install the packed npm tarball in an empty project, then type-check, bundle
// and run code that uses it.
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

  const entry = path.join(dir, 'main.ts');
  writeFileSync(path.join(dir, 'package.json'), '{ "type": "module" }');
  writeFileSync(
    entry,
    `import { PointIndex, UNITS, cellArea, latLngToCell, type Clusters, type ViewClusters } from 'h3o-wasm';
const cell: string = latLngToCell(48.85, 2.35, 5);
const area: number = cellArea(cell, UNITS.km2);
const index = new PointIndex(Float64Array.of(48.85, 2.35));
const clusters: Clusters = index.cluster(5);
const view: ViewClusters = index.clusterView([48, 2, 49, 3], 10);
if (clusters.cells[0].toString(16) !== cell || view.counts[0] !== 1 || !(area > 0)) throw new Error('wrong result');
console.log('ok');
`,
  );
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
    plugins: [wasm()],
    build: { target: 'esnext', lib: { entry, formats: ['es'], fileName: 'bundle' } },
  });
  const output = run(process.execPath, [path.join(dir, 'dist/bundle.js')]);
  if (output.trim() !== 'ok') throw new Error(`unexpected output: ${output}`);
  console.log(`${filename} installs, type-checks, bundles and runs.`);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
