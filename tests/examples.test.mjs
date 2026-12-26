import { readdirSync } from 'node:fs';
import { assert, LANGUAGES, read, run, shows, test } from './tools.mjs';

const EXAMPLES = {
  'hello.tiny': { lines: ['Hello from my own language!', '2', '4', '8', '16', '32', '64', '128', '256', '512', '1024'] },
  'treasure.pirate': {
    lines: ['Chest 1 has 7 doubloons', 'Chest 2 has 14 doubloons', 'Chest 3 has 42 doubloons', 'Chest 4 has 18 doubloons',
      'Sorted: [7, 14, 18, 42]', 'Anne gets 40.5', 'Jack walks the plank', 'Mary gets 40.5 and the last chest of 42', 'Rich? aye']
  },
  'primes.snake': {
    lines: ['Primes: [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47]', 'There are 15 and the biggest is 47',
      'Last in the alphabet: zucchini', '[[1], [1691.25, 4]] 1024 3.5 single quotes too']
  },
  'guess.snake': {
    answers: ['3', '9', '7'],
    lines: ['Guess a number from 1 to 10: ', 'Higher!', 'Guess a number from 1 to 10: ', 'Lower!', 'Guess a number from 1 to 10: ', 'Yes! That took 3 tries']
  },
  'kitchen.robot': {
    lines: ['The egg is ready in 4 minutes', 'The soup takes long: 8', 'The toast takes long: 16', 'Beep', 'Beep', 'There were 3 dishes, first egg']
  },
  'boss.gg': { lines: ['Boss has 25 hp left', 'GG, boss is down'] },
  'heroes.myth': {
    lines: ['Perseus starts with 6', 'Atalanta wins with 24', 'Icarus flew too close to the sun', 'Total: 37.5']
  },
  'quest.myth': {
    imports: ['armory'],
    lines: ['Ajax hits with an axe, Hydra has 80 hp left', 'Ajax hits with an axe, Hydra has 20 hp left', 'Hydra hits with fists, Ajax has 95 hp left',
      'Ajax is now friends with Hydra']
  },
  'scores.snake': {
    imports: ['tools'],
    answers: ['Ana', '7'],
    lines: ['Who played? ', 'What was the score? ', 'Ana has 7']
  }
};
/** These are only for others to import */
const PARTS = ['armory.myth', 'tools.snake'];
const NAMES = { myth: 'mythos', gg: 'gamer' };

const importsOf = (names, end) => Object.fromEntries(names.map(name => [name, read(`examples/${name}.${end}`)]));

for (const [file, { lines, answers, imports = [] }] of Object.entries(EXAMPLES)) {
  const end = file.split('.')[1];
  test(`${file} shows what it should`, () => shows(NAMES[end] ?? end, read(`examples/${file}`), lines, { answers, imports: importsOf(imports, end) }));
}

test('scores.snake still knows the scores of the time before', () => {
  const again = run('snake', read('examples/scores.snake'), { answers: ['Bo', '9'], imports: importsOf(['tools'], 'snake'), disk: { 'scores.txt': 'Ana:7' } });
  assert.deepEqual(again.shown.slice(2), ['Bo has 9', 'Ana has 7']);
  assert.deepEqual(again.disk, { 'scores.txt': 'Bo:9\nAna:7' });
});

test('every example and every language has a test', () => {
  // Compiling and running them can leave other files there, like quest.wasm
  const ends = Object.values(LANGUAGES).map(look => /^file: (\S+)/m.exec(look)[1]);
  const programs = readdirSync(new URL('../examples', import.meta.url)).filter(file => ends.some(end => file.endsWith(end)));
  assert.deepEqual(programs.sort(), [...Object.keys(EXAMPLES), ...PARTS].sort());
  assert.deepEqual(readdirSync(new URL('../languages', import.meta.url)).sort(), Object.keys(LANGUAGES).map(name => `${name}.lang`).sort());
});
