// What programs do, and what the compiler says when something is wrong with them
import { assert, describe, problem, run, shows, start, test } from './tools.mjs';

const ship = start.pirate;
const pirate = (body, ...lines) => shows('pirate', ship(body), lines);
const snake = (program, ...lines) => shows('snake', program, lines);

describe('values', () => {
  test('operators have the order that people know', () => {
    pirate('shout(1 + 2 * 3, (1 + 2) * 3, -2 ^ 2, 2 ^ 3 ^ 2, 7 % 4, 10 - 3 - 2);', '7 9 -4 512 3 5');
    pirate('shout(1 < 2 and not (2 < 1) or nay, 1 == 1, 1 != 1, "a" < "b");', 'aye aye nay aye');
  });
  test('whole numbers and decimals', () => {
    pirate('shout(7 / 2, 7 / 2.0, 2.0, doubloons(2.9), rum(2));', '3 3.5 2.0 2 2.0');
    snake('print(7 / 2, 4 / 2, 0.1 + 0.2, 10 % 4)', '3.5 2 0.3 2');
  });
  test('texts', () => {
    pirate('shout("a" + 1 + aye, size of "hé🏴", "hé🏴"[2], "tab\\tquote\\"");', 'a1aye 3 🏴 tab\tquote"');
    snake('print(\'it\\\'s\', "it\'s", int("12") + 1, float("1.5"), str(1) + "2")', "it's it's 13 1.5 12");
  });
  test('lists are shared, and can hold lists', () => {
    pirate('doubloons[][] a = [[1], []]; doubloons[] b = a[1]; stow 3 in b; a[0][0] = 9; toss 0 from a; shout(a, size of a);', '[[3]] 1');
    snake('a = []\nb = []\na.append(1)\nb.append("x")\nprint(a, b, [])', '[1] [x] []');
  });
});

describe('statements', () => {
  test('counting', () => {
    pirate('count i from 1 to 3 { shout(i); } count i from 3 to 1 by -2 { shout(i); } count i from 1 to 0 { shout("no"); }', '1', '2', '3', '3', '1');
    snake('for i in range(0, 2):\n    print(i)\nfor i in range(3, 0, -2):\n    print(i)', '0', '1', '3', '1');
  });
  test('stop and skip', () => {
    pirate('count i from 1 to 9 { if (i == 2) { sail on; } if (i == 4) { belay; } shout(i); }', '1', '3');
    pirate('each c in "ab" { while (aye) { belay; } shout(c); }', 'a', 'b');
  });
  test('asking reads what the variable can hold', () => {
    shows('pirate', ship('doubloons a; message b; truth c; parley(a); parley(b); parley(c); shout(a + 1, b, c);'), ['13 Anne aye'], { answers: ['12', 'Anne', 'aye'] });
    shows('robot', 'listen for x\nsay x plus "!"', ['hi!'], { answers: ['hi'] });
  });
  test('code by how far in it is', () => {
    snake('if 1 > 2:\n  print("a")\nelif 2 > 1:\n\n    # note\n    if True:\n     print("b")\n    print("c")\nelse:\n  print("d")\nprint("e")', 'b', 'c', 'e');
    snake('x = [1,\n  2,\n3]\nprint(x)', '[1, 2, 3]');
  });
});

describe('functions', () => {
  test('one without types works for every type', () => {
    snake('def same(x):\n    return x\nprint(same(1), same("a"), same([1]))', '1 a [1]');
  });
  test('they can call each other, in any order', () => {
    snake('def even(n):\n    if n == 0:\n        return True\n    return odd(n - 1)\ndef odd(n):\n    if n == 0:\n        return False\n    return even(n - 1)\nprint(even(10), odd(10))', 'True False');
  });
  test('variables of a function are gone after it, others can change in it', () => {
    snake('x = 1\ndef f():\n    x = 2\nf()\nprint(x)', '2');
    assert.equal(problem('snake', 'def f():\n    z = 1\nf()\nprint(z)'), '4:7 There is no variable `z`');
  });
});

test('mistakes that are found before a program runs', () => {
  for (const [program, message] of [
    ['shout("a")', '2:11 Expected `;` but found `}`. `show` looks like: shout ( <values> ) ;'],
    ['shuot("a");', '2:1 There is no function `shuot`. Did you mean `shout`?'],
    ['doublons x = 5;', '2:1 There is no type `doublons`. Did you mean `doubloons`?'],
    ['doubloons gold; shout(glod);', '2:23 There is no variable `glod`. Did you mean `gold`?'],
    ['doubloons x = "a";', "2:15 `x` is `doubloons`, so it can't be `message`"],
    ['doubloons x = 1;\nx = 2.5;', "3:5 `x` is `doubloons` since line 2, so it can't become `rum`"],
    ['always doubloons X = 1;\nX = 2;', '3:1 `X` never changes, see line 2'],
    ['doubloons size = 5;', '2:11 `size` is a word of Pirate itself, so nothing else can have that name'],
    ['shout("a" - 1);', "2:11 `message` and `doubloons` can't be subtracted"],
    ['if (1) { }', '2:5 This has to be `truth`, like something with `==`, and not `doubloons`'],
    ['if (1 == 1) shout("a");', '2:13 Expected `{` but found `shout`'],
    ['belay;', '2:1 `belay` only works inside a loop'],
    ['shout("a);', '2:7 This text never ends. Put a `"` behind it'],
    ['/* x', '2:1 This comment never ends. Put `*/` behind it'],
    ['$', '2:1 `$` means nothing in Pirate'],
    ['doubloons x = 99999999999999999999;', '2:15 This number is too big. A whole number goes up to 9223372036854775807']
  ]) assert.equal(problem('pirate', ship(program)), message);
  for (const [program, message] of [
    ['if True\n    print("a")', '1:8 Expected `:` but found the end of the line'],
    ['if True:\nprint("a")', '1:9 Expected a line below this that is further in but found the end of the line'],
    ['if True:\n    print("a")\n  print("b")', '3:3 The spaces in front of this line are not the same as those of any line above it'],
    ['print("a")\n  print("b")', '2:3 This line is further in than the one above it, and nothing needs that'],
    ['x = 1\nx = "a"', "2:5 `x` is a number since line 1, so it can't become a text"],
    ['fro i in range(0, 3):\n    print(i)', '1:1 `fro` means nothing here. Did you mean `for`?'],
    ['def f(n):\n    return f(n)\nf(1)', "2:12 I can't find out what `f` gives back, because it only depends on itself"],
    ['def f(x):\n    f([x])\nf(1)', '2:5 `f` is called with too many different types. Does it call itself with a list in a list in a list?'],
    ['a = []\na.append(a)', "2:10 This list has something in it, so an empty list can't go in there"]
  ]) assert.equal(problem('snake', program), message);
  assert.equal(problem('pirate', ''), '0:0 A program needs `set sail` to start in');
  assert.equal(problem('pirate', 'order f() gives doubloons { }\nset sail { }'), '1:7 `f` has to give `doubloons` back, but it can get to its end without doing that');
});

test('mistakes that only show while it runs say their line too', () => {
  for (const [program, message] of [
    ['doubloons z;\nshout(1 / z);', "3: Can't divide by zero"],
    ['message[] a = ["x"];\nshout(a[3]);', '3: There is no item 3 here. The first one is 0'],
    ['message[] a = ["x"];\ntoss 1 from a;', '3: There is no item 1 here. The first one is 0'],
    ['shout(9223372036854775807 + 1);', '2: This answer is too big for a whole number, which goes from -9223372036854775808 to 9223372036854775807'],
    ['shout(doubloons("x"));', '2: Expected a whole number but got "x"'],
    ['count i from 1 to 2 by 0 { }', '2: With this step, counting would never end']
  ]) assert.equal(run('pirate', ship(program)).error, message);
});
