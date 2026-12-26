# Every piece

<!-- node build.mjs writes this page, so change src/pieces.rs instead -->

A language is made of these. Leave out what you don't want. A piece marked with \*
is always there: write it to change how it looks, or write nothing behind the `:`
to turn it off. Most pieces can have several looks, each on a line of its own.

## About the language

| Piece | What it does | Example |
| --- | --- | --- |
| `name` | what your language is called | `name: Pirate` |
| `file` | how the names of its files end | `file: .pirate` |
| `numbers` | `whole and decimal` has two types of number, so 7 / 2 is 3. `decimal` has one, so it is 3.5 | `numbers: decimal` |

## Signs

| Piece | What it does | Example |
| --- | --- | --- |
| `comment` | starts a comment, until the end of the line | `comment: //` |
| `long comment` | starts and ends a comment of several lines | `long comment: /* */` |
| `quote` \* | is around a text | `quote: "` |
| `between` \* | is between values, and between parameters | `between: ,` |

## Around everything else

| Piece | What it does | Example |
| --- | --- | --- |
| `program` | is where a program starts. Without it, a file runs from top to bottom | `program: set sail <block>` |
| `function` | makes a function. The type is what it gives back | `function: order <name> ( <params> ) gives <type> <block>` |
| `class` | makes a type of your own, with things in it | `class: crate <name> { <fields> }` |
| `import` | uses the functions, classes and variables of another file. The name can have quotes around it | `import: bring <file> ;` |

## Parts of others

| Piece | What it does | Example |
| --- | --- | --- |
| `block` | holds a few lines together | `block: { <code> }` |
| `param` | is one parameter of a function | `param: <type> <name>` |
| `field` | is one thing in a class. It can leave out the type or the value that it starts with | `field: <type> <name> ;` |
| `else if` | comes behind an `if` | `else if: or if ( <value> ) <block>` |
| `else` | comes last behind an `if` | `else: or else <block>` |
| `end if` | ends an `if` with everything behind it, when its blocks don't | `end if: end` |

## Types

| Piece | What it does | Example |
| --- | --- | --- |
| `whole type` | is a number without decimals | `whole type: doubloons` |
| `decimal type` | is a number with decimals | `decimal type: rum` |
| `text type` | is a text | `text type: message` |
| `truth type` | is yes or no | `truth type: truth` |
| `list type` | is a list with many values of one type | `list type: <type> [ ]` |
| `function type` | is a function in a variable. The first type is what it gives back | `function type: order < <type> > ( <types> )` |

## Statements

| Piece | What it does | Example |
| --- | --- | --- |
| `variable` | makes a variable. It can leave out the type or the value | `variable: <type> <name> = <value> ;` |
| `constant` | makes a variable that never changes | `constant: always <name> = <value> ;` |
| `set` | makes a variable the first time, and changes it after that | `set: <name> = <value> <line>` |
| `change` | gives a variable another value | `change: <name> = <value> ;` |
| `increase` | adds something to a variable, an item or a field. Without a value it adds 1 | `increase: <name> += <value> ;` |
| `decrease` | takes something off a variable, an item or a field. Without a value it takes off 1 | `decrease: <name> -= <value> ;` |
| `show` | shows a value, or more of them. Without one it shows an empty line | `show: shout <value> ;` |
| `ask` | puts what someone types in a variable | `ask: ask <name> ;` |
| `if` | only does its block when the value is yes | `if: if ( <value> ) <block>` |
| `while` | repeats as long as the value is yes | `while: while ( <value> ) <block>` |
| `for` | does the start once, and repeats as long as the value is yes. After every round it does what is in `<after>` | `for: for ( <start> ; <value> ; <after> ) <block>` |
| `repeat` | repeats a number of times | `repeat: repeat <value> times <block>` |
| `count to` | counts. The last number is included | `count to: count <name> from <from> to <to> <block>` |
| `count below` | counts. It stops before the last number | `count below: for <name> in range ( <from> , <to> ) <block>` |
| `each` | goes through a list or a text | `each: for <name> in <list> <block>` |
| `stop` | leaves a loop | `stop: belay ;` |
| `skip` | goes on with the next round of a loop | `skip: skip ;` |
| `add` | puts a value at the end of a list | `add: stow <value> in <list> ;` |
| `remove` | takes an item out of a list. The first one is 0 | `remove: drop <place> from <list> ;` |
| `change item` | gives an item of a list another value | `change item: <list> [ <place> ] = <value> ;` |
| `change field` | gives a field another value | `change field: <object> . <name> = <value> ;` |
| `save` | puts a text in a file, in place of what was in there | `save: write <value> to <file> ;` |
| `return` | ends a function, and can give a value back | `return: give <value> ;` |
| `action` | calls a function, and does nothing with what it gives back | `action: <value> ;` |

## Values

| Piece | What it does | Example |
| --- | --- | --- |
| `yes` | is a truth that is so | `yes: aye` |
| `no` | is a truth that isn't so | `no: nay` |
| `none` | is no object at all, for a variable or a field that has none yet | `none: nothing` |
| `call` | calls a function. A `<value>` in it becomes the first parameter. With the name of a class it makes an object | `call: <name> ( <values> )` |
| `new` | makes an object of a class. The values are for its fields, and those without one start as the class says | `new: build <name> ( <values> )` |
| `get field` | is what is in a field of an object | `get field: <object> . <name>` |
| `list` | is a list with these items | `list: [ <values> ]` |
| `item` | is an item of a list, or a character of a text. The first one is 0 | `item: <list> [ <place> ]` |
| `length` | is how many items or characters there are | `length: size of <value>` |
| `answer` | is the text that someone types | `answer: listen ( )` |
| `read` | is the text that is in a file | `read: contents of <file>` |
| `exists` | says if a file is there | `exists: there is <file>` |
| `to whole` | turns a text or a decimal into a whole number | `to whole: whole ( <value> )` |
| `to decimal` | turns a text or a whole number into a decimal | `to decimal: decimal ( <value> )` |
| `to text` | turns any value into a text | `to text: text ( <value> )` |
| `group` \* | is worked out before the rest | `group: ( <value> )` |

## Operators

| Piece | What it does | Example |
| --- | --- | --- |
| `or` \* | one of them is yes | `or: or` |
| `and` \* | both are yes | `and: and` |
| `not` \* | turns yes into no | `not: not` |
| `equal` \* | they are the same | `equal: ==` |
| `not equal` \* | they are not the same | `not equal: !=` |
| `less` \* | less than | `less: <` |
| `more` \* | more than | `more: >` |
| `at most` \* | less than, or the same | `at most: <=` |
| `at least` \* | more than, or the same | `at least: >=` |
| `plus` \* | adds numbers, and joins texts | `plus: +` |
| `minus` \* | subtracts, and makes a number negative | `minus: -` |
| `times` \* | multiplies | `times: *` |
| `divide` \* | divides | `divide: /` |
| `rest` \* | what is left after dividing | `rest: %` |
| `power` \* | to the power of | `power: ^` |
