# Hephaestus

**Say what your programming language looks like, and you have a compiler for it.**

You write one small text file. No lexer, no parser, no code. This is a whole
language:

```
name: Tiny
file: .tiny
numbers: decimal

set: <name> = <value> <line>
show: say <value> <line>
repeat: repeat <value> { <code> }
```

And this is a program in it, which compiles to WebAssembly and runs:

```
say "Hello from my own language!"

number = 1
repeat 10 {
  number = number * 2
  say number
}
```

## Try it

You need [Node.js](https://nodejs.org) 20.11 or newer, and nothing else. Install the
`forge` command from the [releases](https://github.com/Kiel-Hyre/hephaestus/releases):

```
npm install -g https://github.com/Kiel-Hyre/hephaestus/releases/download/v0.2.1/hephaestus-0.2.1.tgz
```

If PowerShell says that scripts are turned off, use `npm.cmd` and `forge.cmd`.

Or download this repository. `node forge.mjs` in its folder does the same as
`forge`, and this runs an example:

```
node forge.mjs languages/tiny.lang examples/hello.tiny --run
```

There are seven languages in [languages](languages), and all of them go through
the same compiler:

| Language | Looks like | A program |
| --- | --- | --- |
| [Tiny](languages/tiny.lang) | the smallest one, to start from | [hello.tiny](examples/hello.tiny) |
| [Pirate](languages/pirate.lang) | C and Java, with types, `;` and `{ }` | [treasure.pirate](examples/treasure.pirate) |
| [Snake](languages/snake.lang) | Python, where the spaces in front of a line count | [primes.snake](examples/primes.snake), [guess.snake](examples/guess.snake), [scores.snake](examples/scores.snake) |
| [Robot](languages/robot.lang) | plain words, without brackets | [kitchen.robot](examples/kitchen.robot) |
| [Gamer](languages/gamer.lang) | words from games, in ten lines | [boss.gg](examples/boss.gg) |
| [Saga](languages/saga.lang) | words from the Norse myths, with classes and a `for` like in C | [ragnarok.saga](examples/ragnarok.saga), a game |
| [Mythos](languages/mythos.lang) | a part of [Mythos](https://github.com/Kiel-Hyre/automata-mythos), where this compiler comes from | [heroes.myth](examples/heroes.myth), [quest.myth](examples/quest.myth) |

## Make your own

**1. Start a language.** This makes a small one, `elf.lang`, and a program in it,
`hello.elf`. They already work:

```
forge --new elf.lang
forge elf.lang hello.elf --run
```

**2. Change how it looks.** Each line is `piece: how it looks`. What is between
`<` and `>` is a hole that a program fills in. All else is a word or sign of your
language:

```
if: if <value> { <code> }              if x > 5 { say x }
if: when <value> then <code> done      when x > 5 then say x done
if: if ( <value> ) <block>             if (x > 5) { say x }
```

A piece can have several looks, each on a line of its own. Leave out the pieces
that you don't want. [docs/pieces.md](docs/pieces.md) has all of them, and so has
`forge --pieces`.

**3. Look for mistakes in it.** It says what is wrong and where:

```
forge elf.lang
```

**4. Write programs and run them.**

```
forge elf.lang hello.elf --run
```

**5. Share it.** This makes one file, `elf.mjs`, that is the compiler of your
language. Others only need that file and Node.js:

```
forge elf.lang --pack
node elf.mjs hello.elf --run
```

### The holes

| Hole | What a program writes there |
| --- | --- |
| `<value>` | anything with a value, like `5`, `x` or `f(2) + 1` |
| `<values>` | none, one or more of those, with a `,` between them |
| `<name>` | a name that the program makes up |
| `<type>` | one of your types |
| `<params>` | the parameters of a function, which look like your `param` |
| `<code>` | statements. Something behind it has to say where they end |
| `<block>` | your `block`, so you only say once how code is held together |
| `<indented>` | statements that are further in than the line above, like in Python |
| `<line>` | the end of the line |
| `<list>` `<place>` `<from>` `<to>` `<step>` | a value too, for one use |
| `<start>` `<after>` | one statement in a `for`, like `i = 0` and `i += 1` |
| `<fields>` | the things in a class, which look like your `field` |
| `<object>` | a value that is an object of a class |
| `<types>` | what a function in a variable takes |
| `<file>` | the name of a file |

### With types or without

Give your types a name (`whole type: int`) and use `<type>` in `variable`, `param`
and `function`, and programs have to write them. Leave them out, and the compiler
finds the types out by itself. Both ways it checks them **before** a program runs.

With `numbers: decimal` there is one type of number, so `7 / 2` is `3.5`. With
`numbers: whole and decimal` there are two, so `7 / 2` is `3`, like in C.

### Bigger programs

These are pieces like all others: leave them out, and your language doesn't have
them.

**Classes**, for your own types with things in them:

```
class: class <name> { <fields> }
field: <type> <name> ;
field: <type> <name> = <value> ;
new: new <name> ( <values> )
get field: <object> . <name>
change field: <object> . <name> = <value> ;
```

```
class Hero {
  string name;
  int hp = 100;
}

Hero ajax = new Hero("Ajax");
ajax.hp = 50;
print(ajax.name, ajax.hp);
```

**Functions in a variable**, to keep one or to give it to another function:

```
function type: fn < <type> > ( <types> )    fn<int>(int, int) add = plus;
                                            print(add(2, 3));
```

Without types it needs nothing extra: `add = plus` just works.

**Imports**, to use what is in another file. All files share their names, so two
functions with the same name are a mistake, and it says where they are:

```
import: import <file> ;                import "tools";
```

**Files**:

```
read: read ( <file> )                  string text = read("notes.txt");
exists: exists ( <file> )              if (exists("notes.txt")) { ... }
save: save ( <file> , <value> ) ;      save("notes.txt", "hello");
```

[scores.snake](examples/scores.snake) uses all four of them.

## What you get for free

- Messages with the line, and a guess at what was meant:

  ```
  ship.pirate:3:3 There is no function `shuot`. Did you mean `shout`?

    3 |   shuot("a");
      |   ^
  ```
- Memory is given back by itself. There are no pointers.
- Safe programs: a wrong place in a list, dividing by zero or a number that gets
  too big stops with a message. A program can only use files in the folder where
  you run it, and only when its language has `read` or `save`. It can't use the
  network or anything else of your computer.

## What it can't do

Two rules are the same in every language:

- The items of a list all have the same type.
- The order of operators is fixed: `*` always goes before `+`.

And there is only what is in [docs/pieces.md](docs/pieces.md). For a new piece,
change the Rust code.

## How it works

The compiler is written in Rust and compiled to `compiler.wasm`, so it runs
anywhere that Node.js does. Leave out `--run` to see its steps, and add `--wat` to
see the WebAssembly that comes out.

| Step | What it does | Code |
| --- | --- | --- |
| Language | reads your `.lang` file | [pieces.rs](src/pieces.rs), [language.rs](src/language.rs) |
| Lexer | cuts the program into words, numbers and signs | [lexer.rs](src/lexer.rs) |
| Parser | puts those in a tree, by trying your looks | [parser.rs](src/parser.rs) |
| Checker | finds out what the names and types are | [checker.rs](src/checker.rs) |
| Writer | writes WebAssembly | [writer.rs](src/writer.rs), [wasm.rs](src/wasm.rs) |

From the checker on, nothing knows what your language looks like anymore. That is
why one compiler can do all of them.

To change it you also need [Rust](https://rustup.rs), and once
`rustup target add wasm32-unknown-unknown`. Then:

```
npm run build
npm test
```
