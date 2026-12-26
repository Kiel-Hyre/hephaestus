// Strange, deep and big programs get a normal message, or just work
import { assert, compiler, describe, LANGUAGES, play, problem, read, run, shows, start, test } from './tools.mjs';

const ship = start.pirate;

describe('limits', () => {
  test('too many things inside each other', () => {
    for (const make of [n => `shout(${'('.repeat(n)}1${')'.repeat(n)});`, n => `shout(${'['.repeat(n)}1${']'.repeat(n)});`,
      n => `${'if (aye) {'.repeat(n)}${'}'.repeat(n)}`, n => `shout(${'-'.repeat(n)}1);`, n => `shout(${'not '.repeat(n)}aye);`]) {
      assert.equal(run('pirate', ship(make(20))).error, null);
      assert.match(problem('pirate', ship(make(5000))), /too many things inside each other/);
    }
  });
  test('very long code', () => {
    shows('pirate', ship(`doubloons x;\n${'x = x + 1;\n'.repeat(20_000)}shout(x);`), ['20000']);
    shows('pirate', ship(`shout(${'1 + '.repeat(900)}1);`), ['901']);
    assert.match(problem('pirate', ship(`shout(${'1 + '.repeat(100_000)}1);`)), /too long for one statement/);
  });
  test('a program that never stops calling itself, or fills the memory', () => {
    const { wasm } = compiler.compile(LANGUAGES.snake, 'def f(n):\n    if n < 0:\n        return 0\n    return f(n + 1)\nprint(f(1))');
    assert.match(play(wasm).error, /waiting for each other/);
    const { wasm: big } = compiler.compile(LANGUAGES.snake, 'x = "x"\nwhile True:\n    x = x + x');
    assert.match(play(big).error, /ran out of memory/);
  });
  test('memory that nobody uses is given back', () => {
    const { wasm } = compiler.compile(LANGUAGES.snake, 'x = []\nfor i in range(0, 1000000):\n    x = [str(i), "a text of some length " + str(i)]\nprint(x)');
    assert.deepEqual(play(wasm), { shown: ['[999999, a text of some length 999999]'], error: null });
  });
});

test('scrambled programs never break the compiler', () => {
  const programs = [['pirate', 'treasure.pirate'], ['snake', 'primes.snake'], ['robot', 'kitchen.robot'], ['mythos', 'heroes.myth']]
    .map(([language, file]) => [language, read(`examples/${file}`).match(/"[^"\n]*"|\n[ \t]*|[ \t]+|\w+|[^\w\s]/g)]);
  let state = 1;
  const random = below => (state = state * 48271 % 2147483647) % below;
  const count = { refused: 0, ran: 0 };
  for (const end = Date.now() + 5000; Date.now() < end;) {
    const [language, tokens] = programs[random(programs.length)];
    const mixed = [...tokens];
    for (let times = 1 + random(3); times > 0; times--) mixed.splice(random(mixed.length), random(2), mixed[random(mixed.length)]);
    const source = mixed.join('');
    let answer;
    assert.doesNotThrow(() => { answer = compiler.compile(LANGUAGES[language], source); }, source);
    count[answer.problems.length ? 'refused' : 'ran']++;
    // Not run: some of them never end. Only the browser and Node.js decide if this is right
    if (answer.wasm) assert.ok(WebAssembly.validate(answer.wasm), source);
    else assert.ok(answer.problems[0].message, source);
  }
  assert.ok(count.refused > 100 && count.ran > 10, JSON.stringify(count));
});
