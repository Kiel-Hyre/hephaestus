// The files that a program can use: those in one folder and what is below it,
// because a program can be someone else's.
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';

const MAX_READ = 50_000_000; // bytes of one file
const MAX_SAVED = 2 ** 30; // bytes in one run, so that a loop can't fill the disk

const WORDS = {
  ENOTDIR: 'a part of it is not a folder',
  EISDIR: 'it is a folder',
  EACCES: 'you are not allowed to',
  EPERM: 'you are not allowed to',
  EBUSY: 'another program is using it',
  ENAMETOOLONG: 'the name is too long',
  ENOSPC: 'the disk is full'
};

const isBelow = (folder, file) => {
  const way = path.relative(folder, file);
  return way !== '..' && !way.startsWith(`..${path.sep}`) && !path.isAbsolute(way);
};

const isLink = file => {
  try {
    return fs.lstatSync(file).isSymbolicLink();
  } catch {
    return false;
  }
};

/** Where other programs keep passwords and such, for who runs one at home. */
const PRIVATE = ['AppData', 'Library'].map(name => path.join(os.homedir(), name));
/** Windows has names with a meaning, like NUL, C:x and //server */
const STRANGE = /:|^[\\/]{2}|(^|[\\/])(con|prn|aux|nul|com\d|lpt\d|conin\$|conout\$)[ .]*(\.|[\\/]|$)/i;

export class Folder {
  constructor(folder = '.') {
    this.folder = path.resolve(folder);
    this.saved = 0;
  }

  /** The real place of a file, or an error when that is somewhere else. */
  place(name) {
    if (!name) throw new Error('The name of the file is empty');
    // eslint-disable-next-line no-control-regex
    if (/[\0-\x1f]/.test(name)) throw new Error(`"${name}" is not a name for a file`);
    const refuse = () => {
      throw new Error(`"${name}" is not in this folder, so a program can't use it`);
    };
    if (path.sep === '\\' && STRANGE.test(name.replace(/^[a-z]:[\\/]/i, ''))) refuse();
    const home = fs.realpathSync.native(this.folder);
    let real = path.resolve(this.folder, name);
    if (!isBelow(this.folder, real) && !isBelow(home, real)) refuse();
    // A link can point to somewhere else, so look where it really is
    const rest = [];
    for (;;) {
      try {
        real = fs.realpathSync.native(real);
        break;
      } catch (error) {
        if (error.code !== 'ENOENT' && error.code !== 'ENOTDIR') refuse();
        // A link to a place that isn't there yet is one too
        if (isLink(real) || path.dirname(real) === real) refuse();
        rest.unshift(path.basename(real));
        real = path.dirname(real);
      }
    }
    const found = path.join(real, ...rest);
    if (!isBelow(home, found)) refuse();
    if (path.relative(home, found).split(path.sep).some(part => part.startsWith('.'))) {
      throw new Error(`"${name}" starts with a dot, and those files often have secrets. So a program can't use it`);
    }
    if (PRIVATE.some(folder => isBelow(folder, found) && !isBelow(folder, home))) refuse();
    return found;
  }

  exists(name) {
    return fs.statSync(this.place(name), { throwIfNoEntry: false })?.isFile() ?? false;
  }

  read(name) {
    const file = this.place(name);
    return this.try(name, 'read', () => {
      const about = fs.statSync(file);
      if (about.isDirectory()) throw new Error(`"${name}" can't be read: it is a folder`);
      if (!about.isFile()) throw new Error(`"${name}" can't be read: it is not a file`);
      if (about.size > MAX_READ) throw new Error(`"${name}" is too big to read, it has ${about.size.toLocaleString('en')} bytes`);
      // Windows has two characters at the end of a line
      return new TextDecoder('utf-8', { fatal: true }).decode(fs.readFileSync(file)).replace(/\r\n?/g, '\n');
    });
  }

  save(name, text) {
    const file = this.place(name);
    this.saved += Buffer.byteLength(text);
    if (this.saved > MAX_SAVED) throw new Error(`This program has saved more than ${MAX_SAVED.toLocaleString('en')} bytes, so it was stopped`);
    this.try(name, 'saved', () => {
      fs.mkdirSync(path.dirname(file), { recursive: true });
      fs.writeFileSync(file, text);
    });
  }

  /** Says what is wrong with a file in plain words. */
  try(name, action, work) {
    try {
      return work();
    } catch (error) {
      if (!error.code) throw error;
      if (error.code === 'ENOENT') throw new Error(`There is no file "${name}"`, { cause: error });
      if (error.code === 'ERR_ENCODING_INVALID_ENCODED_DATA') throw new Error(`"${name}" is not a text file`, { cause: error });
      throw new Error(`"${name}" can't be ${action}: ${WORDS[error.code] || error.message}`, { cause: error });
    }
  }
}
