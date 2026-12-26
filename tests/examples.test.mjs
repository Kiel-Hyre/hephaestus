import { readdirSync } from 'node:fs';
import { assert, LANGUAGES, read, shows, test } from './tools.mjs';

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
  }
};
const NAMES = { myth: 'mythos', gg: 'gamer' };

for (const [file, { lines, answers }] of Object.entries(EXAMPLES)) {
  const end = file.split('.')[1];
  test(`${file} shows what it should`, () => shows(NAMES[end] ?? end, read(`examples/${file}`), lines, answers));
}

test('every example and every language has a test', () => {
  assert.deepEqual(readdirSync(new URL('../examples', import.meta.url)).sort(), Object.keys(EXAMPLES).sort());
  assert.deepEqual(readdirSync(new URL('../languages', import.meta.url)).sort(), Object.keys(LANGUAGES).map(name => `${name}.lang`).sort());
});
