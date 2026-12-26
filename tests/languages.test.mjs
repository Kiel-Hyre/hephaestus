// What a language file can say, and the mistakes in one
import { assert, compiler, LANGUAGES, problem, shows, test } from './tools.mjs';

const BASE = 'name: My\nfile: .my\nnumbers: decimal\n';
const SHOW = 'show: say <value> <line>\n';

test('mistakes in a language file', () => {
  for (const [look, message] of [
    ['', "0 This language can't do anything yet. Start with: show: print <value> ;"],
    ['hello', '4 Write the name of a piece, a `:` and how it looks, like: show: print <value> ;'],
    ['shw: say <value>', '4 There is no piece named `shw`. Did you mean `show`?'],
    ['show: say <vale>', "4 `show` can't have <vale>, it can have <value>, <values>. Did you mean `value`?"],
    ['show: say <value', '4 Put a `>` behind this, like: <value>'],
    ['show: say value', '4 No `show` has a <value>, so nothing can be shown. Say where it goes, like: show: print <value> ;'],
    ['show: <value>', '4 `show` needs a word or a sign, like: shout <value> ;'],
    [`${SHOW}if: if <value> <block>`, '5 To use <block>, also say how a block looks, like: block: { <code> }'],
    [`${SHOW}while: while <value> <code>`, '5 Nothing says where this <code> ends. Put a word or a sign behind it'],
    [`${SHOW}function: def <name> ( <params> ) { <code> }`, '5 To use <params>, also say how one looks, like: param: <name>'],
    [`${SHOW}plus: and`, '5 `plus` looks the same as `and`, so nobody can tell them apart'],
    [`${SHOW}comment: say`, "4 `show` can't have `say`, because that starts a comment"],
    [`${SHOW}numbers: both`, '5 `numbers` is `decimal` or `whole and decimal`']
  ]) {
    const { problems: [first] } = compiler.check(BASE + look);
    assert.equal(first.file, 'language');
    assert.ok(`${first.line} ${first.message}`.includes(message), `${first.line} ${first.message}`);
  }
});

test('every piece looks like its own example', () => {
  for (const { name, example, help } of compiler.pieces()) {
    assert.ok(help, name);
    const others = LANGUAGES.pirate.split('\n').filter(line => !line.startsWith(`${name}:`)).join('\n');
    const { problems } = compiler.check(`${others}\n${name}: ${example}`);
    // Pirate has two types of number, so it can't also have one
    if (example !== 'decimal') assert.deepEqual(problems, [], `${name}: ${example}`);
  }
});

test('one piece can have several looks', () => {
  shows(`${BASE}show: say <value> <line>\nshow: <value> ! <line>`, 'say 1\n2 !', ['1', '2']);
});

test('operators can be words or other signs, and can be turned off', () => {
  shows(`${BASE}${SHOW}plus: with\ntimes: x\nequal: ===`, 'say 2 with 3 x 4\nsay 1 === 1', ['14', 'yes']);
  assert.match(problem(`${BASE}${SHOW}power:`, 'say 2 ^ 3'), /`\^` means nothing in My/);
});

test('a for like in C', () => {
  const look = `name: C\nfile: .c\nnumbers: whole and decimal\nwhole type: int\nblock: { <code> }\nshow: print ( <value> ) ;
variable: <type> <name> = <value> ;\nchange: <name> = <value> ;\nincrease: <name> += <value> ;\nincrease: <name> ++ ;
if: if ( <value> ) <block>\nstop: break ;\nskip: continue ;
for: for ( <start> ; <value> ; <after> ) <block>\nfor: for ( ; <value> ; <after> ) <block>`;
  shows(look, 'for (int i = 0; i < 5; i++) { print(i); }', ['0', '1', '2', '3', '4']);
  shows(look, 'for (int i = 9; i > 0; i += -3) { if (i == 6) { continue; } print(i); }', ['9', '3']);
  shows(look, 'int i = 2; for (; 1 == 1; i++) { if (i == 4) { break; } } print(i);', ['4']);
  assert.equal(problem(look, 'for (int i = 0; i < 5; i++) { }\nprint(i);'), '2:7 There is no variable `i`. Did you mean `if`?');
  assert.equal(problem(look, 'for (int i = 0; i < 5; break) { }'),
    '1:24 Expected something like `<name> = <value>` but found `break`. `for` looks like: for ( <start> ; <value> ; <after> ) <block>');
  // The end of a line isn't needed in there either
  shows(`${BASE}${SHOW}set: <name> = <value> <line>\nfor: for <start> ; <value> ; <after> { <code> }`, 'for i = 0; i < 6; i = i + 2 { say i }', ['0', '2', '4']);
});

test('words can be in any alphabet', () => {
  shows(`${BASE}show: ipakita <value> <line>\nset: <name> は <value> <line>`, 'número は 5\nipakita número', ['5']);
});

test('a statement can start with a value', () => {
  shows(`${BASE}${SHOW}set: <value> -> <name> <line>`, '1 + 2 -> x\nsay x', ['3']);
});

test('Windows files work', () => {
  shows((BASE + SHOW).replaceAll('\n', '\r\n'), '\ufeffsay 1\r\nsay 2\r\n', ['1', '2']);
});
