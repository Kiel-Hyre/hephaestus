// Runs the compiler, which is written in Rust in the folder src. Every call gets
// a new copy of it, so nothing of one program is left when the next one comes.

/** @param {Uint8Array} bytes what is in compiler.wasm */
export function makeCompiler(bytes) {
  const compiler = new WebAssembly.Module(bytes);

  const ask = (...texts) => {
    const { exports } = new WebAssembly.Instance(compiler, { outside: { now: () => performance.now() } });
    const parts = texts.map(text => new TextEncoder().encode(text));
    const size = parts.reduce((sum, part) => sum + 4 + part.length, 0);
    const start = exports.room(size);
    let at = start;
    for (const part of parts) {
      new DataView(exports.memory.buffer).setUint32(at, part.length, true);
      new Uint8Array(exports.memory.buffer).set(part, at + 4);
      at += 4 + part.length;
    }
    let answer;
    try {
      answer = exports.answer(start, size) >>> 0;
    } catch (error) {
      const isFull = exports.memory.buffer.byteLength > 200_000_000;
      throw new Error(isFull ? 'This program is too big to compile'
        : 'The compiler broke down. That is a mistake in the compiler, not in your program', { cause: error });
    }
    const view = new DataView(exports.memory.buffer);
    const [text, program] = [view.getUint32(answer, true), view.getUint32(answer + 4, true)];
    const json = new TextDecoder().decode(new Uint8Array(exports.memory.buffer, answer + 8, text));
    return { ...JSON.parse(json), wasm: program ? new Uint8Array(exports.memory.buffer.slice(answer + 8 + text, answer + 8 + text + program)) : null };
  };

  return {
    /** Compiles a program in the language that `look` describes, which is the text
     * of a .lang file. For the tests, `way` can be "stressed", which gives memory
     * back at every chance. */
    compile: (look, program, way = 'compile') => ask(way, look, program),
    /** Only looks for mistakes in the language itself. */
    check: look => ask('check', look),
    /** Every piece that a language can have */
    pieces: () => {
      const { wasm, ...pieces } = ask('pieces');
      return Object.values(pieces);
    }
  };
}

/** The message of a problem, with the line that it is about. */
export function explain({ message, line, col }, source, file) {
  const text = source.replace(/^\ufeff/, '').split(/\r\n?|\n/)[line - 1];
  if (!line || text === undefined) return `${file}: ${message}`;
  const from = Math.max(0, col - 80);
  const mark = text.slice(from, col - 1).replace(/[^\t]/g, ' ');
  return `${file}:${line}:${col} ${message}\n\n  ${line} | ${text.slice(from, from + 120)}\n  ${' '.repeat(String(line).length)} | ${mark}^\n`;
}
