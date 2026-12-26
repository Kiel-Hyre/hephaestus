// The forge command, in a folder of its own
import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import * as path from 'node:path';
import { after, before } from 'node:test';
import { fileURLToPath } from 'node:url';
import { fingerprint, pieceDocs } from '../build.mjs';
import { assert, compiler, read, test } from './tools.mjs';

const FORGE = fileURLToPath(new URL('../forge.mjs', import.meta.url));
let folder;
before(() => { folder = mkdtempSync(path.join(tmpdir(), 'forge-')); });
after(() => rmSync(folder, { recursive: true }));

const node = (args, input = '') => {
  const { status, stdout, stderr } = spawnSync(process.execPath, args, { cwd: folder, input, encoding: 'utf8' });
  return { status, out: stdout.trim(), wrong: stderr.trim() };
};
const forge = (...args) => node([FORGE, ...args]);
const write = (name, text) => writeFileSync(path.join(folder, name), text);

test('a new language works right away, and can be packed for others', () => {
  assert.equal(forge('--new', 'elf.lang').status, 0);
  assert.match(forge('--new', 'elf.lang').wrong, /already is/);
  assert.deepEqual(forge('elf.lang', 'hello.elf', '--run'), { status: 0, out: 'Hello from Elf!\nThis is line 1\nThis is line 2\nThis is line 3', wrong: '' });
  write('hello.elf', 'x = 1 / 2\nif x < 1 {\n  say "Hello " + x\n}\n');
  assert.deepEqual(forge('elf.lang', 'hello.elf', '--run'), { status: 0, out: 'Hello 0.5', wrong: '' });

  const made = forge('elf.lang', 'hello.elf');
  for (const step of ['Lexer', 'Parser', 'Checker', 'Writer', 'Made hello.wasm']) assert.ok(made.out.includes(step), made.out);
  assert.ok(WebAssembly.validate(readFileSync(path.join(folder, 'hello.wasm'))));

  assert.equal(forge('elf.lang', '--pack').status, 0);
  rmSync(path.join(folder, 'elf.lang'));
  assert.deepEqual(node(['elf.mjs', 'hello.elf', '--run']), { status: 0, out: 'Hello 0.5', wrong: '' });
  assert.match(node(['elf.mjs', '--language']).out, /name: Elf/);
  write('bad.elf', 'say y');
  assert.match(node(['elf.mjs', 'bad.elf']).wrong, /^bad\.elf:1:5 There is no variable `y`/);
});

test('a new language leaves a program alone that is already there', () => {
  mkdirSync(path.join(folder, 'mine'));
  write('mine/hello.orc', 'say "my own"');
  assert.match(forge('--new', 'mine/orc.lang').out, /hello\.orc was already there/);
  assert.equal(forge('mine/orc.lang', 'mine/hello.orc', '--run').out, 'my own');
});

test('it says where a mistake is, and tells the shell', () => {
  write('my.lang', 'name: My\nfile: .my\nnumbers: decimal\nshow: say <vale> <line>\n');
  const { status, wrong } = forge('my.lang');
  assert.equal(status, 1);
  assert.equal(wrong, "my.lang:4:11 `show` can't have <vale>, it can have <value>, <values>. Did you mean `value`?\n\n  4 | show: say <vale> <line>\n    |           ^");
  assert.match(forge('nope.lang').wrong, /there is no such file/);
  assert.match(forge('--fast').wrong, /There is no --fast/);
});

test('a program can ask for answers', () => {
  write('snake.lang', read('languages/snake.lang'));
  write('ask.snake', 'name = input("Name? ")\nage = int(input("Age? "))\nprint(name, age + 1)');
  assert.equal(node([FORGE, 'snake.lang', 'ask.snake', '--run'], 'Zoë\r\n41\r\n').out, 'Name? \nAge? \nZoë 42');
  const none = node([FORGE, 'snake.lang', 'ask.snake', '--run']);
  assert.deepEqual([none.status, /nobody is there/.test(none.wrong)], [1, true]);
  assert.ok(!existsSync(path.join(folder, 'ask.wasm')));
});

test('imports and files are looked for next to the program, and where it runs', () => {
  write('snake.lang', read('languages/snake.lang'));
  mkdirSync(path.join(folder, 'game/parts'), { recursive: true });
  write('game/main.snake', 'import "parts/tools"\nsave("note.txt", hello())\nprint(read("note.txt"))\nprint(1 / nothing())');
  write('game/parts/tools.snake', 'def hello():\n    return "hi"\ndef nothing():\n    return 0');
  const { out, wrong } = forge('snake.lang', 'game/main.snake', '--run');
  assert.equal(out, 'hi');
  assert.match(wrong, /^game.main\.snake:4:9 Can't divide by zero/);
  assert.equal(readFileSync(path.join(folder, 'note.txt'), 'utf8'), 'hi');
  assert.equal(forge('snake.lang', '--pack').status, 0);
  assert.equal(node(['snake.mjs', 'game/main.snake', '--run']).out, 'hi');
  write('game/parts/tools.snake', 'def hello():\n    return x\ndef nothing():\n    return 0');
  assert.match(forge('snake.lang', 'game/main.snake', '--run').wrong, /^game.parts.tools\.snake:2:12 There is no variable `x`\n\n {2}2 \|     return x/);
});

test('messages say `forge` when npm installed it', () => {
  const { files } = JSON.parse(read('package.json'));
  const from = fileURLToPath(new URL('..', import.meta.url));
  const to = path.join(folder, 'node_modules/hephaestus');
  const names = readdirSync(from).filter(name => files.some(file => file === name || (file === '*.mjs' && name.endsWith('.mjs'))));
  for (const name of [...names, 'package.json']) cpSync(path.join(from, name), path.join(to, name), { recursive: true });
  const installed = (...args) => node([path.join(to, 'forge.mjs'), ...args]);
  assert.match(installed('--help').out, /^ {2}forge my\.lang hello\.my --run {2,}compile it and run it$/m);
  assert.match(forge('--help').out, /^ {2}node forge\.mjs my\.lang hello\.my --run {2,}compile it and run it$/m);
  const made = installed('--new', 'gnome.lang').out;
  assert.match(made, /^Run it with: forge gnome\.lang hello\.gnome --run$/m);
  assert.match(installed('gnome.lang').out, /run it with: forge gnome\.lang hello\.gnome --run/);
});

test('--pieces shows all of them', () => {
  const { out } = forge('--pieces');
  for (const { name } of compiler.pieces()) assert.ok(out.includes(`  ${name}: `), name);
});

test('compiler.wasm and docs/pieces.md belong to the code in src', () => {
  const wasm = new WebAssembly.Module(readFileSync(new URL('../compiler.wasm', import.meta.url)));
  const [sources] = WebAssembly.Module.customSections(wasm, 'sources');
  assert.equal(new TextDecoder().decode(sources), fingerprint(), 'Run: node build.mjs');
  assert.equal(read('docs/pieces.md'), pieceDocs(compiler.pieces()), 'Run: node build.mjs');
});
