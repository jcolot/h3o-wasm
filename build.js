// Finish the wasm-pack output: add the package entry point (the generated
// bindings plus UNITS, like h3-js) and list it in package.json.
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const pkgDir = path.join(path.dirname(fileURLToPath(import.meta.url)), 'pkg');
const write = (name, content) => fs.writeFileSync(path.join(pkgDir, name), content);

const units = ['m', 'm2', 'km', 'km2', 'rads', 'rads2'];

write(
  'h3o_wasm_wrapper.js',
  `export * from "./h3o_wasm.js";
export const UNITS = {
${units.map((u) => `  ${u}: "${u}",`).join('\n')}
};
`,
);
write(
  'h3o_wasm_wrapper.d.ts',
  // Recent wasm-bindgen versions declare [Symbol.dispose] on classes.
  `/// <reference lib="esnext.disposable" />
export * from "./h3o_wasm.js";
export declare const UNITS: {
${units.map((u) => `  ${u}: "${u}";`).join('\n')}
};
`,
);

const packageJson = JSON.parse(fs.readFileSync(path.join(pkgDir, 'package.json'), 'utf-8'));
packageJson.main = './h3o_wasm_wrapper.js';
packageJson.module = './h3o_wasm_wrapper.js';
packageJson.types = './h3o_wasm_wrapper.d.ts';
packageJson.files = [
  ...new Set([...packageJson.files, 'h3o_wasm.d.ts', 'h3o_wasm_wrapper.js', 'h3o_wasm_wrapper.d.ts']),
];
// Without the wrapper here, bundlers skip it if none of its constants are used,
// and drop the module that loads the WASM with it.
packageJson.sideEffects = [...new Set([...packageJson.sideEffects, './h3o_wasm_wrapper.js'])];
write('package.json', JSON.stringify(packageJson, null, 2));

console.log('Build customization completed.');
