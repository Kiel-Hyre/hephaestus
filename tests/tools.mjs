// Compiles programs and runs them, for the tests
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { makeCompiler } from '../compiler.mjs';
import { ProgramError, runProgram } from '../runner.mjs';

export { describe, test } from 'node:test';
export { assert };

export const read = file => readFileSync(new URL(`../${file}`, import.meta.url), 'utf8').replaceAll('\r\n', '\n');
export const compiler = makeCompiler(readFileSync(new URL('../compiler.wasm', import.meta.url)));
export const LANGUAGES = Object.fromEntries(['tiny', 'pirate', 'snake', 'robot', 'gamer', 'mythos'].map(name => [name, read(`languages/${name}.lang`)]));

export const start = { pirate: body => `set sail {\n${body}\n}` };

/** What a compiled program shows, and with what it stops */
export function play(wasm, answers = [], most = Infinity) {
  const shown = [];
  const left = [...answers];
  try {
    runProgram(wasm, {
      show: line => {
        if (shown.push(line) > most) throw new ProgramError('enough');
      },
      ask: () => left.shift() ?? ''
    });
  } catch (error) {
    if (!(error instanceof ProgramError)) throw error;
    return { shown, error: `${error.line}: ${error.message}` };
  }
  return { shown, error: null };
}

/** Runs a program as normal, and once more with memory given back at every
 * chance, which has to make no difference. */
export function run(language, program, answers) {
  const [first, second] = ['compile', 'stressed'].map(way => {
    const { problems, wasm } = compiler.compile(LANGUAGES[language] ?? language, program, way);
    assert.deepEqual(problems, [], program);
    return play(wasm, answers);
  });
  assert.deepEqual(first, second, program);
  return first;
}

export function shows(language, program, lines, answers) {
  assert.deepEqual(run(language, program, answers), { shown: lines, error: null }, program);
}

/** The first problem of a program, as `line:column message` */
export function problem(language, program) {
  const { problems: [first] } = compiler.compile(LANGUAGES[language] ?? language, program);
  assert.ok(first, `Nothing is wrong with:\n${program}`);
  assert.equal(first.file, 'program', first.message);
  return `${first.line}:${first.col} ${first.message}`;
}
