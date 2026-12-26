// Makes compiler.wasm from the Rust code in src, and docs/pieces.md from the
// table of pieces in there, with: node build.mjs
// Only needed after changing that code. It needs Rust from https://rustup.rs,
// and once this: rustup target add wasm32-unknown-unknown
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import * as path from 'node:path';
import { fileURLToPath } from 'node:url';
import { makeCompiler } from './compiler.mjs';

const here = import.meta.dirname;
const TARGET = 'wasm32-unknown-unknown';
const MAX_MEMORY = 1024 ** 3; // so a strange program can't use all of a computer
const STACK = 16 * 1024 ** 2;

/** A number for all that compiler.wasm is made of. It is saved in there, so a
 * test can tell when someone changed the Rust code but forgot this. */
export function fingerprint() {
  const hash = createHash('sha256');
  for (const file of ['Cargo.toml', ...readdirSync(path.join(here, 'src')).sort().map(name => `src/${name}`)]) {
    hash.update(`${file}\n${readFileSync(path.join(here, file), 'utf8').replaceAll('\r\n', '\n')}\n`);
  }
  return hash.digest('hex');
}

/** A part of a WebAssembly file that is only information */
function section(name, text) {
  const size = number => (number < 128 ? [number] : [(number % 128) + 128, ...size(Math.floor(number / 128))]);
  const inside = [...size(name.length), ...Buffer.from(name), ...Buffer.from(text)];
  return Buffer.from([0, ...size(inside.length), ...inside]);
}

/** The page with every piece, for docs/pieces.md */
export function pieceDocs(pieces) {
  const code = text => `\`${text.replaceAll('|', '\\|')}\``;
  const kinds = [...new Set(pieces.map(piece => piece.kind))];
  return `# Every piece

<!-- node build.mjs writes this page, so change src/pieces.rs instead -->

A language is made of these. Leave out what you don't want. A piece marked with \\*
is always there: write it to change how it looks, or write nothing behind the \`:\`
to turn it off. Most pieces can have several looks, each on a line of its own.
${kinds.map(kind => `
## ${kind}

| Piece | What it does | Example |
| --- | --- | --- |
${pieces.filter(piece => piece.kind === kind).map(({ name, help, example, isGiven }) => `| ${code(name)}${isGiven ? ' \\*' : ''} | ${help.replaceAll('|', '\\|')} | ${code(`${name}: ${example}`)} |`).join('\n')}
`).join('')}`;
}

function build() {
  const made = process.env.CARGO_TARGET_DIR || path.join(here, 'target');
  const { status, error } = spawnSync('cargo', ['build', '--release', '--lib', '--target', TARGET], {
    cwd: here,
    stdio: 'inherit',
    env: { ...process.env, CARGO_TARGET_DIR: made, RUSTFLAGS: `-C link-arg=--max-memory=${MAX_MEMORY} -C link-arg=-zstack-size=${STACK}` }
  });
  if (error) console.error("Can't start cargo. Get Rust from https://rustup.rs");
  if (status !== 0) return 1;
  const wasm = readFileSync(path.join(made, TARGET, 'release/hephaestus.wasm'));
  writeFileSync(path.join(here, 'compiler.wasm'), Buffer.concat([wasm, section('sources', fingerprint())]));
  mkdirSync(path.join(here, 'docs'), { recursive: true });
  writeFileSync(path.join(here, 'docs/pieces.md'), pieceDocs(makeCompiler(readFileSync(path.join(here, 'compiler.wasm'))).pieces()));
  console.log('Made compiler.wasm and docs/pieces.md');
  return 0;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) process.exitCode = build();
