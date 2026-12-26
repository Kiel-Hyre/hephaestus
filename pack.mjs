// Puts a language, the compiler and all that they need in one file. Who gets that
// file has a compiler for the language, and only needs Node.js for it.
import { readFileSync, writeFileSync } from 'node:fs';
import * as path from 'node:path';
import { gzipSync } from 'node:zlib';
import { explain } from './compiler.mjs';

/** The code of a file, without what it takes from the others */
const codeOf = file => readFileSync(new URL(file, import.meta.url), 'utf8')
  .replaceAll('\r\n', '\n').replace(/^import .*;\n/gm, '').replace(/^export /gm, '');

/** A text for in the code of the page, whatever is in there */
const quoted = text => JSON.stringify(text).replaceAll('\u2028', '\\u2028').replaceAll('\u2029', '\\u2029');

export function pack(compiler, source, file) {
  const { language, problems } = compiler.check(source);
  if (problems.length) {
    for (const problem of problems) console.error(explain(problem, source, file));
    return 1;
  }
  const out = `${file.slice(0, file.length - path.extname(file).length)}.mjs`;
  const name = path.basename(out);
  const wasm = gzipSync(readFileSync(new URL('compiler.wasm', import.meta.url)), { level: 9 }).toString('base64');
  const title = language.name.replace(/\s+/g, ' ');
  const example = `hello${language.file || '.txt'}`;
  writeFileSync(out, `#!/usr/bin/env node
// The compiler of ${title}, in one file. It needs Node.js 20 or newer, and nothing else:
//   node ${name} ${example} --run
import { readFileSync, readSync, writeFileSync } from 'node:fs';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { gunzipSync } from 'node:zlib';

${codeOf('compiler.mjs')}
${codeOf('runner.mjs')}
${codeOf('folder.mjs')}
${codeOf('tool.mjs')}
const HELP = ${quoted(`The compiler of ${title}.

  node ${name} ${example}          compile a program to a .wasm file
  node ${name} ${example} --run    compile it and run it
  node ${name} ${example} --wat    show the WebAssembly that it compiles to
  node ${name} --language    show what the language looks like`)};
const LANGUAGE = ${quoted(source)};
const COMPILER = '${wasm}';

const options = process.argv.slice(2).filter(word => word.startsWith('--'));
const [file, ...others] = process.argv.slice(2).filter(word => !word.startsWith('--'));
if (options.includes('--language')) console.log(LANGUAGE);
else if (!file || others.length || options.some(option => !['--run', '--wat'].includes(option))) console.log(HELP);
else {
  const compiler = makeCompiler(gunzipSync(Buffer.from(COMPILER, 'base64')));
  process.exitCode = work(compiler, { source: LANGUAGE, file: ${quoted(path.basename(file))} }, file, {
    run: options.includes('--run'), wat: options.includes('--wat')
  });
}
`);
  console.log(`Made ${out}, the compiler of ${title}. Use it like: node ${name} ${example} --run`);
  return 0;
}
