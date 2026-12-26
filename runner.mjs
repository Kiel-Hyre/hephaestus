// Runs a compiled program. It can only show texts, ask for them, use files when it
// gets a Folder for them, and stop with a message. It can't use the network or
// anything else of the computer.

const FAILURES = {
  1: () => "Can't divide by zero",
  2: value => `There is no item ${value} here. The first one is 0`,
  5: () => 'The program ran out of memory',
  6: () => "A whole number can't be raised to a negative power",
  7: value => `Expected a whole number but got "${value}"`,
  8: value => `Expected a number but got "${value}"`,
  9: value => `Expected yes or no but got "${value}"`,
  10: () => 'With this step, counting would never end',
  11: value => `${value} is too big for a whole number`,
  12: () => 'This answer is too big for a whole number, which goes from -9223372036854775808 to 9223372036854775807',
  13: () => 'This answer is too big',
  14: () => 'This has no answer, like a root of a number below zero',
  15: () => TOO_DEEP,
  16: value => `This has to be a whole number, and not ${value}`,
  17: value => `There is no object here, so it has no \`${value}\``
};
const TOO_DEEP = 'Too many functions are waiting for each other. Does one call itself forever?';
const MAX_SHOWN = 200;
const FILE_STEP = 2 ** 20;

/** Something the program did wrong while running. Line 0 means unknown. The file
 * is 0 for the program itself, or a place in the list of its imports from 1 on. */
export class ProgramError extends Error {
  constructor(message, line = 0, col = 0) {
    super(message);
    this.file = Math.floor(line / FILE_STEP);
    this.line = line % FILE_STEP;
    this.col = col;
  }
}

/**
 * @param {Uint8Array} wasm the compiled program
 * @param {(text: string) => void} show called for every line to show
 * @param {() => string} ask called for every answer that it wants
 * @param {import('./folder.mjs').Folder} [folder] where it can use files
 */
export function runProgram(wasm, { show, ask, folder }) {
  let exports;
  const read = at => {
    const { buffer } = exports.memory;
    const size = new DataView(buffer).getUint32(at, true);
    return new TextDecoder('utf-8', { ignoreBOM: true }).decode(new Uint8Array(buffer, at + 4, size));
  };
  const write = text => {
    const bytes = new TextEncoder().encode(text);
    const at = exports.alloc(bytes.length + 4);
    // Look at the memory after alloc: growing it replaces the buffer
    new DataView(exports.memory.buffer).setUint32(at, bytes.length, true);
    new Uint8Array(exports.memory.buffer).set(bytes, at + 4);
    return at;
  };
  const withFile = work => (...values) => {
    const [line, col] = values.splice(-2);
    try {
      if (!folder) throw new Error("This program can't use files here");
      return work(...values.map(read));
    } catch (error) {
      throw new ProgramError(error.message, line, col);
    }
  };
  const outside = {
    show: at => show(read(at)),
    ask: () => write(ask()),
    pow: Math.pow,
    read: withFile(name => write(folder.read(name))),
    exists: withFile(name => Number(folder.exists(name))),
    save: withFile((name, text) => folder.save(name, text)),
    fail: (code, line, col, at) => {
      const value = read(at);
      throw new ProgramError(FAILURES[code](value.length > MAX_SHOWN ? `${value.slice(0, MAX_SHOWN)}...` : value), line, col);
    }
  };
  exports = new WebAssembly.Instance(new WebAssembly.Module(wasm), { outside }).exports;
  try {
    exports.main();
  } catch (error) {
    if (error instanceof RangeError && /call stack/.test(error.message)) throw new ProgramError(TOO_DEEP);
    throw error;
  }
}
