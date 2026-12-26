// Classes, functions in a variable, imports and files
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import * as path from 'node:path';
import { after, before } from 'node:test';
import { Folder } from '../folder.mjs';
import { assert, compiler, describe, LANGUAGES, play, problem, run, shows, start, test } from './tools.mjs';

const SHIP = 'crate Ship { message name; doubloons gold = 5; doubloons[] loot; Ship next = nobody; }\n';
const pirate = (top, body, ...lines) => shows('pirate', top + start.pirate(body), lines);
const snake = (program, ...lines) => shows('snake', program, lines);
const wrong = (language, cases) => {
  for (const [program, message] of cases) assert.equal(problem(language, program), message);
};

describe('classes', () => {
  test('objects have fields, and start as the class says', () => {
    pirate(SHIP, 'Ship a = Ship("Anne"); Ship b; b.name = "Jack"; b.gold += 3; a.gold -= 1; stow 7 in a.loot; a.loot[0] += 1; shout(a.name, a.gold, a.loot, b.name, b.gold, b.loot);',
      'Anne 4 [8] Jack 8 []');
    snake('class Hero:\n    name = "?"\n    hp = 100\n\na = Hero()\nb = Hero("Ajax", 5)\na.hp -= 1\nprint(a.name, a.hp, b.name, b.hp)', '? 99 Ajax 5');
  });
  test('they are shared, and can be compared', () => {
    pirate(SHIP, 'Ship a = Ship("Anne"); Ship b = a; b.gold = 1; shout(a.gold, a == b, a == Ship("Anne"), a.next == nobody, a != nobody);', '1 aye nay aye aye');
  });
  test('objects in objects and in lists', () => {
    pirate('crate Flag { message color = "black"; }\ncrate Ship { Flag flag; }\n', 'Ship a; Ship b; a.flag.color = "red"; Ship[] all = [a, b]; each s in all { shout(s.flag.color); }', 'red', 'black');
    snake('class Node:\n    value = 0\n    next = None\n\nfirst = None\nfor i in range(0, 2000):\n    first = Node(i, first)\nsum = 0\nwhile first != None:\n    sum += first.value\n    first = first.next\nprint(sum)', '1999000');
  });
  test('as a text', () => {
    pirate(SHIP, 'Ship a = Ship("Anne"); shout(a, a.next); a.next = a; shout([a]);', 'Ship(name: Anne, gold: 5, loot: [], next: nobody) nobody', '[Ship(name: Anne, gold: 5, loot: [], next: Ship)]');
  });
  test('a function can be called on an object', () => {
    snake('class Ship:\n    gold = 0\n\ndef earn(self, amount):\n    self.gold += amount\n    return self\n\nprint(Ship().earn(5).earn(6).gold)', '11');
  });
  test('increase works out the object and the place only once', () => {
    snake('class A:\n    n = 1\n\na = A()\nlist = [1, 2]\ncalls = [0]\ndef get():\n    calls[0] += 1\n    return a\ndef at():\n    calls[0] += 1\n    return 1\nget().n += 5\nlist[at()] += 5\nprint(a.n, list, calls)',
      '6 [1, 7] [2]');
  });
  test('mistakes', () => {
    wrong('pirate', [
      [`${SHIP}set sail { Ship a; a.glod = 3; }`, '2:22 `Ship` has no `glod`. Did you mean `gold`?'],
      [`${SHIP}set sail { Ship a = Ship(1); }`, '2:26 `name` of `Ship` is `message`, and not `doubloons`'],
      [`${SHIP}set sail { Ship a = Ship("a", 1, [], a, 2); }`, '2:21 `Ship` has only name, gold, loot, next, and this gives it 5'],
      [`${SHIP}set sail { Shp a; }`, '2:12 There is no type `Shp`. Did you mean `Ship`?'],
      ['crate A { A other; }\nset sail { A a; }', '1:13 Each new `A` would make another one for `other`, and never stop. Let it start as `nobody`'],
      ['crate A { doubloons x = "a"; }\nset sail { }', "1:25 `x` is `doubloons`, so it can't start as `message`"],
      ['crate A { doubloons x; doubloons x; }\nset sail { }', '1:34 This class already has a `x`'],
      ['crate A { }\ncrate A { }\nset sail { }', '2:7 There already is a class `A`, on line 1'],
      ['set sail { doubloons x; x.y = 1; }', '1:25 Only an object has fields, and not `doubloons`']
    ]);
    wrong('snake', [
      ['x = None\nprint(x.name)', "2:7 I can't find out what this is, so nobody knows if it has a `name`"],
      ['class A:\n    x = input()', '2:9 A field can only start with something simple, like a number, a text, an empty list or a function']
    ]);
    assert.equal(run('snake', 'class A:\n    x = 1\n    next = None\n\na = A()\nprint(a.next.x)\na.next = a').error, '6: There is no object here, so it has no `x`');
  });
});

describe('functions in a variable', () => {
  const MATHS = 'order plus(doubloons a, doubloons b) gives doubloons { give a + b; }\norder times(doubloons a, doubloons b) gives doubloons { give a * b; }\norder hello(message name) { shout("Ahoy", name); }\n';
  test('they can be changed, given to others, and kept in lists and objects', () => {
    pirate(MATHS, 'order(doubloons, doubloons) gives doubloons f = plus; shout(f(2, 3)); f = times; shout(f(2, 3)); order(message) h = hello; h("Anne");', '5', '6', 'Ahoy Anne');
    pirate(`${MATHS}crate Sum { message name; order(doubloons, doubloons) gives doubloons work = plus; }\n`,
      'Sum[] all = [Sum("plus"), Sum("times", times)]; each sum in all { shout(sum.name, sum.work(4, 5), sum); }', 'plus 9 Sum(name: plus, work: a function)', 'times 20 Sum(name: times, work: a function)');
  });
  test('without types they are found out', () => {
    snake('def map(f, items):\n    out = []\n    for x in items:\n        out.append(f(x))\n    return out\ndef double(x):\n    return x * 2\ndef loud(x):\n    return str(x) + "!"\nprint(map(double, [1, 2]), map(loud, [1, 2]), map(loud, ["a"]))',
      '[2, 4] [1!, 2!] [a!]');
    snake('def one(x):\n    return x + 1\ndef twice(f, x):\n    return f(f(x))\nall = [one, one]\nfor f in all:\n    print(twice(f, 5))', '7', '7');
    snake('def fold(f, items, at):\n    if at > 0:\n        return f(fold(f, items, at - 1), items[at])\n    return items[0]\ndef add(a, b):\n    return a + b\nprint(fold(add, [1, 2, 3], 2), fold(add, ["a", "b"], 1))', '6 ab');
  });
  test('a type can leave out what goes in, like in Mythos', () => {
    shows('mythos', 'QUEST plus(GOLD a, GOLD b) REWARD GOLD |<| BESTOW a + b; |>|\nQUEST both(QUEST<GOLD> f) REWARD GOLD |<| BESTOW f(1, 2); |>|\nQUEST hi() |<| ECHO("hi"); |>|\n'
      + 'OLYMPUS |<| QUEST<GOLD> add = plus; ECHO(add(2, 3)); ECHO(both(add)); QUEST h = hi; h(); |>|', ['5', '3', 'hi']);
    wrong('mythos', [
      ['QUEST a() REWARD SONG |<| BESTOW "a"; |>|\nOLYMPUS |<| QUEST<GOLD> f = a; |>|', "2:29 `f` is `QUEST<GOLD>`, so it can't be `QUEST<SONG>`"],
      ['QUEST a(GOLD n) REWARD GOLD |<| BESTOW n; |>|\nOLYMPUS |<| QUEST<GOLD> f = a; ECHO(f("x")); |>|', '2:39 Value 1 of `f` is `GOLD`, and not `SONG`']
    ]);
  });
  test('mistakes', () => {
    wrong('pirate', [
      [`${MATHS}set sail { order(message) f = plus; }`, "4:31 `f` is `order(message)`, so it can't be `order(doubloons, doubloons) gives doubloons`"],
      [`${MATHS}set sail { order(message) f; }`, '4:27 `f` is `order(message)`, so it needs a value to start with'],
      [`${MATHS}set sail { order(message) f = hello; f(); }`, '4:38 `f` needs 1 value. This gives it 0'],
      [`${MATHS}set sail { shout(plus); }`, "4:18 A function can't become a text. To call it, put its values behind it"],
      ['set sail { doubloons x; x(1); }', '1:25 `x` is `doubloons`, and not a function']
    ]);
    wrong('snake', [['def a(x):\n    return x * 2\ndef b(x):\n    return str(x)\nf = a\nprint(f(1))\nf = b', '7:5 `b` gives a text back, and here it has to give a number']]);
  });
});

describe('imports', () => {
  const imports = {
    tools: 'import "parts/more"\nSTART = 10\ndef twice(n):\n    return more(n) * 2\nclass Box:\n    size = 0',
    'parts/more': 'import tools\ndef more(n):\n    return n + 1'
  };
  test('they bring functions, classes and variables, and each file only once', () => {
    shows('snake', 'import tools\nimport "parts/more"\nimport "tools.snake"\nimport parts.more\nprint(twice(4), more(1), START, Box(3))', ['10 2 10 Box(size: 3)'], { imports });
  });
  test('a file can import the program that imports it', () => {
    const { wasm, problems } = compiler.compile(LANGUAGES.snake, 'import other\ndef a():\n    return 1\nprint(b())', { name: 'main', load: name => ({ other: 'import main\ndef b():\n    return a() + 1' })[name] });
    assert.deepEqual([problems, play(wasm).shown], [[], ['2']]);
  });
  test('mistakes say which file they are in', () => {
    assert.equal(problem('snake', 'import nope'), '1:8 There is no file nope.snake');
    assert.equal(problem('snake', 'import tools\nimport "nope"', { tools: 'import nope2' }), 'tools/1:8 There is no file nope2.snake');
    for (const name of ['../up', '/etc/up', 'C:/up', '.hidden', 'a//b', '']) assert.match(problem('snake', `import "${name}"`), /can't be the name of a file here/, name);
    assert.equal(problem('snake', 'import tools', { tools: '\nx = y' }), 'tools/2:5 There is no variable `y`');
    assert.equal(problem('snake', 'import tools', { tools: 'x = 1\nretrn 5' }), 'tools/2:1 `retrn` means nothing here. Did you mean `return`?');
    assert.equal(problem('snake', 'import tools\ndef a():\n    return 1', { tools: 'def a():\n    return 1' }), '2:5 There already is a function `a`, on line 1 of another file');
    assert.equal(problem('pirate', 'bring tools;\nset sail { }', { tools: 'set sail { }' }), 'tools/1:1 Only the file that you run can have a `set sail`, and not one that it uses');
    assert.equal(run('snake', 'import tools\nprint(half(0))', { imports: { tools: '\ndef half(n):\n    return 1 / n' } }).error, "1/3: Can't divide by zero");
  });
});

describe('files', () => {
  test('a program can read, save and look for them', () => {
    const { shown, error, disk } = run('pirate', start.pirate('shout(buried "a.txt", buried "b.txt"); bury unearth "a.txt" + 1 in "b.txt"; bury 5 in "a.txt"; shout(unearth "b.txt", unearth "a.txt");\nshout(unearth "c.txt");'),
      { disk: { 'a.txt': 'Zoë\n' } });
    assert.deepEqual([shown, error, disk], [['aye nay', 'Zoë\n1 5'], '3: There is no file "c.txt"', { 'a.txt': '5', 'b.txt': 'Zoë\n1' }]);
  });
  test('only when it gets a folder', () => {
    const { wasm } = compiler.compile(LANGUAGES.snake, 'print(read("a.txt"))');
    assert.equal(play(wasm).error, "1: This program can't use files here");
  });

  let outside;
  before(() => { outside = mkdtempSync(path.join(tmpdir(), 'folder-')); });
  after(() => rmSync(outside, { recursive: true }));
  test('only in the folder that it runs in', () => {
    const own = path.join(outside, 'own');
    mkdirSync(path.join(own, 'sub'), { recursive: true });
    writeFileSync(path.join(outside, 'secret.txt'), 'secret');
    writeFileSync(path.join(own, '.env'), 'secret');
    writeFileSync(path.join(own, 'photo'), Buffer.from([0xff, 0xd8, 0xff]));
    writeFileSync(path.join(own, 'windows.txt'), 'a\r\nb');
    // A junction is a link to a folder that Windows allows everyone to make
    symlinkSync(outside, path.join(own, 'link'), 'junction');
    const folder = new Folder(own);

    folder.save('new/deep/a.txt', 'hi');
    assert.equal(readFileSync(path.join(own, 'new/deep/a.txt'), 'utf8'), 'hi');
    assert.deepEqual([folder.read('new/../new/deep/a.txt'), folder.exists('new'), folder.exists('nope/a'), folder.read('windows.txt')], ['hi', false, false, 'a\nb']);
    for (const name of ['../secret.txt', path.join(outside, 'secret.txt'), 'link/secret.txt', 'link/new.txt', 'sub/../../secret.txt', '.env', '.git/hooks/x', '', 'a\0b',
      ...(path.sep === '\\' ? ['a.txt:hidden', 'NUL', 'sub/con.txt', '//server/share/a', 'C:secret.txt'] : ['/etc/passwd'])]) {
      for (const use of [() => folder.read(name), () => folder.save(name, 'x'), () => folder.exists(name)]) assert.throws(use, /can't use it|not a name|is empty/, name);
    }
    assert.equal(readFileSync(path.join(outside, 'secret.txt'), 'utf8'), 'secret');
    assert.throws(() => folder.read('nope.txt'), { message: 'There is no file "nope.txt"' });
    assert.throws(() => folder.read('sub'), { message: '"sub" can\'t be read: it is a folder' });
    assert.throws(() => folder.save('sub', ''), { message: /^"sub" can't be saved: / });
    assert.throws(() => folder.read('photo'), { message: '"photo" is not a text file' });
  });
});
