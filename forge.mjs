#!/usr/bin/env node
// The forge command. See HELP, or the README.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import * as path from 'node:path';
import { makeCompiler } from './compiler.mjs';
import { pack } from './pack.mjs';
import { work } from './tool.mjs';

/** What to type to get here. Only npm makes it a command of its own. */
const COMMAND = import.meta.dirname.split(path.sep).includes('node_modules') ? 'forge' : 'node forge.mjs';

const USES = [
  ['my.lang', 'look for mistakes in your language'],
  ['my.lang hello.my', 'compile a program in it to hello.wasm'],
  ['my.lang hello.my --run', 'compile it and run it'],
  ['my.lang hello.my --wat', 'show the WebAssembly that it compiles to'],
  ['my.lang --pack', 'make my.mjs, the compiler of your language in one file, for others'],
  ['--new my.lang', 'make a small language to start with, and a program in it'],
  ['--pieces', 'show everything that a language can have'],
  ['--help', 'show this']
];
const HELP = `Makes a compiler out of a text file that says what your language looks like.

${USES.map(([words, help]) => `  ${`${COMMAND} ${words}`.padEnd(40)} ${help}`).join('\n')}`;

const STARTER = `# This is a whole language. Change how a piece looks, and add more of them.
# ${COMMAND} --pieces shows all that there are.

name: NAME
file: .FILE
numbers: decimal

set: <name> = <value> <line>
show: say <value> <line>
if: if <value> { <code> }
repeat: repeat <value> { <code> }
`;

const HELLO = `say "Hello from NAME!"

x = 1
repeat 3 {
  say "This is line " + x
  x = x + 1
}
`;

const say = message => {
  console.error(message);
  return 1;
};

function showPieces(compiler) {
  let title = '';
  for (const { name, kind, help, example } of compiler.pieces()) {
    if (kind !== title) console.log(`${title && '\n'}${kind}`);
    title = kind;
    console.log(`  ${`${name}: ${example}`.padEnd(64)} ${help}`);
  }
  return 0;
}

function start(file) {
  if (existsSync(file)) return say(`There already is a ${file}`);
  const name = path.basename(file, '.lang').replace(/[^\p{L}\p{N}_]/gu, '') || 'my';
  const title = name[0].toUpperCase() + name.slice(1);
  const program = path.join(path.dirname(file), `hello.${name.toLowerCase()}`);
  const isNew = !existsSync(program); // or it is someone's own
  writeFileSync(file, STARTER.replace('NAME', title).replace('FILE', name.toLowerCase()), { flag: 'wx' });
  if (isNew) writeFileSync(program, HELLO.replace('NAME', title), { flag: 'wx' });
  console.log(isNew ? `Made ${file}, a small language, and ${program}, a program in it.` : `Made ${file}, a small language. ${program} was already there, so it is still the same.`);
  console.log(`Run it with: ${COMMAND} ${file} ${program} --run`);
  return 0;
}

function main(given) {
  const known = ['--run', '--wat', '--pieces', '--new', '--pack', '--help'];
  const options = given.filter(word => word.startsWith('--'));
  const files = given.filter(word => !word.startsWith('--'));
  const strange = options.find(option => !known.includes(option));
  if (strange) return say(`There is no ${strange}. Try: ${COMMAND} --help`);
  const has = option => options.includes(option);
  const compiler = makeCompiler(readFileSync(new URL('compiler.wasm', import.meta.url)));
  if (has('--pieces')) return showPieces(compiler);
  if (has('--help') || !files.length) {
    console.log(HELP);
    return has('--help') ? 0 : 1;
  }
  if (has('--new')) return start(files[0]);

  const [look, program, ...others] = files;
  if (others.length) return say(`Say one language and one program, like: ${COMMAND} my.lang hello.my --run`);
  let source;
  try {
    source = readFileSync(look, 'utf8');
  } catch (error) {
    return say(`Can't read ${look}: ${error.code === 'ENOENT' ? 'there is no such file' : error.message}`);
  }
  if (has('--pack')) return pack(compiler, source, look);
  return work(compiler, { source, file: look }, program, { run: has('--run'), wat: has('--wat'), command: COMMAND });
}

process.exitCode = main(process.argv.slice(2));
