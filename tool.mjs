// Compiles and runs a file, for the forge command and for a packed language.
import { readFileSync, readSync, writeFileSync } from 'node:fs';
import * as path from 'node:path';
import { explain } from './compiler.mjs';
import { Folder } from './folder.mjs';
import { ProgramError, runProgram } from './runner.mjs';

const say = message => {
  console.error(message);
  return 1;
};

/** Reads what someone types, a line at a time. The program waits meanwhile. */
function makeReader() {
  const chunk = Buffer.alloc(4096);
  let rest = Buffer.alloc(0);
  let isDone = false;
  return () => {
    while (!rest.includes(10) && !isDone) {
      let size = 0;
      try {
        size = readSync(0, chunk);
      } catch (error) {
        if (error.code === 'EAGAIN') {
          Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20);
          continue;
        }
        if (error.code !== 'EOF') throw error;
      }
      if (size) rest = Buffer.concat([rest, chunk.subarray(0, size)]);
      else isDone = true;
    }
    if (isDone && !rest.length) throw new ProgramError('The program waits for an answer, but nobody is there to give one');
    const end = rest.includes(10) ? rest.indexOf(10) : rest.length;
    const line = rest.toString('utf8', 0, end).replace(/\r$/, '');
    rest = rest.subarray(end + 1);
    return line;
  };
}

/**
 * @param {object} compiler see compiler.mjs
 * @param {{source: string, file: string}} look the language
 * @param {string} [file] the program, or none to only look at the language
 * @returns {number} 0 when all went well, for the shell
 */
export function work(compiler, look, file, { run = false, wat = false, command = 'node forge.mjs' } = {}) {
  let source = '';
  if (file) {
    try {
      source = readFileSync(file, 'utf8');
    } catch (error) {
      return say(`Can't read ${file}: ${error.code === 'ENOENT' ? 'there is no such file' : error.message}`);
    }
  }
  // What it imports has to be in the same folder, or below it
  const load = (name, end) => {
    const near = new Folder(path.dirname(file));
    return near.exists(name + end) ? near.read(name + end) : undefined;
  };
  const { language, problems, steps, wat: text, wasm, files, imports } = file ? compiler.compile(look.source, source, { name: path.parse(file).name, load }) : compiler.check(look.source);
  const explainIn = (problem, name) => (name
    ? explain(problem, files.get(name), path.join(path.dirname(file), name + language.file))
    : explain(problem, source, file));
  for (const problem of problems) {
    say(problem.file === 'language' ? explain(problem, look.source, look.file) : explainIn(problem, problem.import));
  }
  if (problems.length) return 1;
  if (wat) console.log(text);
  if (!run && !wat) for (const { name, detail } of steps) console.log(name.padEnd(12) + detail);
  if (!file) {
    console.log(`\nNow write a program in ${language.name}, and run it with: ${command} ${look.file} hello${language.file || '.txt'} --run`);
    return 0;
  }
  if (!run) {
    if (wat) return 0;
    const out = `${file.slice(0, file.length - path.extname(file).length)}.wasm`;
    writeFileSync(out, wasm);
    console.log(`\nMade ${out}`);
    return 0;
  }
  try {
    runProgram(wasm, { show: line => console.log(line), ask: makeReader(), folder: new Folder('.') });
  } catch (error) {
    if (!(error instanceof ProgramError)) throw error;
    return say(explainIn(error, imports[error.file - 1]));
  }
  return 0;
}
