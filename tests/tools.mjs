// Compiles programs and runs them, for the tests
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { makeCompiler } from '../compiler.mjs';
import { ProgramError, runProgram } from '../runner.mjs';

export { describe, test } from 'node:test';
export { assert };

export const read = file => readFileSync(new URL(`../${file}`, import.meta.url), 'utf8').replaceAll('\r\n', '\n');
export const compiler = makeCompiler(readFileSync(new URL('../compiler.wasm', import.meta.url)));
export const LANGUAGES = Object.fromEntries(['tiny', 'pirate', 'snake', 'robot', 'gamer', 'saga', 'mythos'].map(name => [name, read(`languages/${name}.lang`)]));

export const start = { pirate: body => `set sail {\n${body}\n}` };

/** A folder that is only in here, with the text of each file */
export class Disk {
  constructor(files = {}) {
    this.files = { ...files };
  }

  read(name) {
    if (!this.exists(name)) throw new Error(`There is no file "${name}"`);
    return this.files[name];
  }

  exists(name) {
    return Object.hasOwn(this.files, name);
  }

  save(name, text) {
    this.files[name] = text;
  }
}

/** What a compiled program shows, and with what it stops */
export function play(wasm, { answers = [], folder, most = Infinity } = {}) {
  const shown = [];
  const left = [...answers];
  try {
    runProgram(wasm, {
      show: line => {
        if (shown.push(line) > most) throw new ProgramError('enough');
      },
      ask: () => left.shift() ?? '',
      folder
    });
  } catch (error) {
    if (!(error instanceof ProgramError)) throw error;
    return { shown, error: `${error.file ? `${error.file}/` : ''}${error.line}: ${error.message}` };
  }
  return { shown, error: null };
}

/** Runs a program as normal, and once more with memory given back at every
 * chance, which has to make no difference. `imports` has the text of each file
 * that it can import, and `disk` of those that it can read. */
export function run(language, program, { answers, imports = {}, disk } = {}) {
  const [first, second] = ['compile', 'stressed'].map(way => {
    const { problems, wasm } = compiler.compile(LANGUAGES[language] ?? language, program, { way, load: name => imports[name] });
    assert.deepEqual(problems, [], program);
    const folder = new Disk(disk);
    const result = play(wasm, { answers, folder });
    return disk ? { ...result, disk: folder.files } : result;
  });
  assert.deepEqual(first, second, program);
  return first;
}

export function shows(language, program, lines, given) {
  const { shown, error } = run(language, program, given);
  assert.deepEqual({ shown, error }, { shown: lines, error: null }, program);
}

/** The first problem of a program, as `line:column message` */
export function problem(language, program, imports = {}) {
  const { problems: [first] } = compiler.compile(LANGUAGES[language] ?? language, program, { load: name => imports[name] });
  assert.ok(first, `Nothing is wrong with:\n${program}`);
  assert.equal(first.file, 'program', first.message);
  return `${first.import ? `${first.import}/` : ''}${first.line}:${first.col} ${first.message}`;
}
