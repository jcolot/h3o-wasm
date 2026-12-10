// Finish the wasm-pack output: add the package entry points (the generated
// bindings plus the constants of h3-js) and list them in package.json.
//
//   h3o-wasm       imports the .wasm file, which needs support from the bundler
//   h3o-wasm/sync  plain JavaScript: embeds the .wasm file, compiled on import
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const pkgDir = path.join(path.dirname(fileURLToPath(import.meta.url)), 'pkg');
const read = (name, encoding) => fs.readFileSync(path.join(pkgDir, name), encoding);
const write = (name, content) => fs.writeFileSync(path.join(pkgDir, name), content);

const names = (values) => Object.fromEntries(values.map((v) => [v, v]));
const constants = {
  UNITS: names(['m', 'm2', 'km', 'km2', 'rads', 'rads2']),
  POLYGON_TO_CELLS_FLAGS: names([
    'containmentCenter',
    'containmentFull',
    'containmentOverlapping',
    'containmentOverlappingBbox',
  ]),
};
const declare = (prefix, separator) =>
  Object.entries(constants)
    .map(([name, value]) => `export ${prefix} ${name}${separator} ${JSON.stringify(value, null, 2)};\n`)
    .join('');

write('h3o_wasm_wrapper.js', `export * from "./h3o_wasm.js";\n${declare('const', ' =')}`);
write(
  'h3o_wasm_wrapper.d.ts',
  // Recent wasm-bindgen versions declare [Symbol.dispose] on classes.
  `/// <reference lib="esnext.disposable" />
export * from "./h3o_wasm.js";
${declare('declare const', ':')}`,
);

// The bindings hold the state of one WASM instance, so the sync entry point
// needs its own copy: an app may load both.
write('sync_bg.js', read('h3o_wasm_bg.js', 'utf-8'));
write(
  'sync.js',
  `import * as bindings from "./sync_bg.js";
export * from "./sync_bg.js";
${declare('const', ' =')}
function decode(base64) {
  if (Uint8Array.fromBase64) return Uint8Array.fromBase64(base64);
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < bytes.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

const module = new WebAssembly.Module(decode("${read('h3o_wasm_bg.wasm', 'base64')}"));
const { exports } = new WebAssembly.Instance(module, { "./h3o_wasm_bg.js": bindings });
bindings.__wbg_set_wasm(exports);
exports.__wbindgen_start();
`,
);
write('sync.d.ts', 'export * from "./h3o_wasm_wrapper.js";\n');

// The license of the code ported from H3.
fs.copyFileSync(path.join(pkgDir, '../LICENSE-H3'), path.join(pkgDir, 'LICENSE-H3'));

const packageJson = JSON.parse(read('package.json', 'utf-8'));
packageJson.type = 'module';
packageJson.main = './h3o_wasm_wrapper.js';
packageJson.module = './h3o_wasm_wrapper.js';
packageJson.types = './h3o_wasm_wrapper.d.ts';
packageJson.exports = {
  '.': { types: './h3o_wasm_wrapper.d.ts', default: './h3o_wasm_wrapper.js' },
  './sync': { types: './sync.d.ts', default: './sync.js' },
  './*': './*',
};
const unique = (values) => [...new Set(values)];
packageJson.files = unique([
  ...packageJson.files,
  'h3o_wasm.d.ts',
  'h3o_wasm_wrapper.js',
  'h3o_wasm_wrapper.d.ts',
  'sync.js',
  'sync_bg.js',
  'sync.d.ts',
  'LICENSE-H3',
]);
// Without the wrapper here, bundlers skip it if none of its constants are used,
// and drop the module that loads the WASM with it.
packageJson.sideEffects = unique([...packageJson.sideEffects, './h3o_wasm_wrapper.js', './sync.js']);
write('package.json', JSON.stringify(packageJson, null, 2));

console.log('Build customization completed.');
