// Optimise a wasm file in place with the pinned binaryen from node_modules.
import { execFileSync } from 'node:child_process';
import { renameSync, statSync } from 'node:fs';

const file = process.argv[2];
if (!file) {
  console.error('usage: node scripts/wasm-opt.js <file.wasm>');
  process.exit(1);
}
const tmp = `${file}.opt`;
const before = statSync(file).size;
// Only the post-MVP features rustc emits by default; all are baseline in
// every current browser and Node >= 16.
const features = [
  '--enable-bulk-memory',
  '--enable-sign-ext',
  '--enable-nontrapping-float-to-int',
  '--enable-mutable-globals',
  '--enable-reference-types',
  '--enable-multivalue',
];
execFileSync('npx', ['--no-install', 'wasm-opt', file, '-o', tmp, '-O3', ...features], {
  stdio: 'inherit',
});
renameSync(tmp, file);
const after = statSync(file).size;
console.log(`wasm-opt: ${file} ${(before / 1024).toFixed(0)} KiB -> ${(after / 1024).toFixed(0)} KiB`);
