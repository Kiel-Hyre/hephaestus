//! Every piece that a language can have. A .lang file says how each one looks,
//! and this says what can be in it. What a piece does is in checker.rs.

/// What kind of piece it is, which tells where it can be used
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Setting, Literal, Top, Part, Type, Statement, Value, Operator }

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Kind::Setting => "About the language",
            Kind::Literal => "Signs",
            Kind::Top => "Around everything else",
            Kind::Part => "Parts of others",
            Kind::Type => "Types",
            Kind::Statement => "Statements",
            Kind::Value => "Values",
            Kind::Operator => "Operators",
        }
    }
}

#[derive(Debug)]
pub struct Piece {
    pub name: &'static str,
    pub kind: Kind,
    /// What it does
    pub help: &'static str,
    /// The holes that it has to have, and those that it can have
    pub needs: &'static [&'static str],
    pub can: &'static [&'static str],
    pub example: &'static str,
}

const fn piece(name: &'static str, kind: Kind, help: &'static str, needs: &'static [&'static str], can: &'static [&'static str],
    example: &'static str) -> Piece {
    Piece { name, kind, help, needs, can, example }
}

use Kind::*;

/// When two looks fit the same text, the one that is first in here wins.
pub const PIECES: &[Piece] = &[
    piece("name", Setting, "what your language is called", &[], &[], "Pirate"),
    piece("file", Setting, "how the names of its files end", &[], &[], ".pirate"),
    piece("numbers", Setting, "`whole and decimal` has two types of number, so 7 / 2 is 3. `decimal` has one, so it is 3.5", &[], &[], "decimal"),

    piece("comment", Literal, "starts a comment, until the end of the line", &[], &[], "//"),
    piece("long comment", Literal, "starts and ends a comment of several lines", &[], &[], "/* */"),
    piece("quote", Literal, "is around a text", &[], &[], "\""),
    piece("between", Literal, "is between values, and between parameters", &[], &[], ","),

    piece("program", Top, "is where a program starts. Without it, a file runs from top to bottom", &["block"], &[], "set sail <block>"),
    piece("function", Top, "makes a function. The type is what it gives back", &["name", "block"], &["params", "type"],
        "order <name> ( <params> ) gives <type> <block>"),

    piece("class", Top, "makes a type of your own, with things in it", &["name", "fields"], &[], "crate <name> { <fields> }"),
    piece("import", Top, "uses the functions, classes and variables of another file. The name can have quotes around it", &["file"], &[], "bring <file> ;"),

    piece("block", Part, "holds a few lines together", &["code"], &[], "{ <code> }"),
    piece("param", Part, "is one parameter of a function", &["name"], &["type"], "<type> <name>"),
    piece("field", Part, "is one thing in a class. It can leave out the type or the value that it starts with", &["name"], &["type", "value"], "<type> <name> ;"),
    piece("else if", Part, "comes behind an `if`", &["value", "block"], &[], "or if ( <value> ) <block>"),
    piece("else", Part, "comes last behind an `if`", &["block"], &[], "or else <block>"),
    piece("end if", Part, "ends an `if` with everything behind it, when its blocks don't", &[], &[], "end"),

    piece("whole type", Type, "is a number without decimals", &[], &[], "doubloons"),
    piece("decimal type", Type, "is a number with decimals", &[], &[], "rum"),
    piece("text type", Type, "is a text", &[], &[], "message"),
    piece("truth type", Type, "is yes or no", &[], &[], "truth"),
    piece("list type", Type, "is a list with many values of one type", &["type"], &[], "<type> [ ]"),
    piece("function type", Type, "is a function in a variable. The first type is what it gives back", &[], &["type", "types"], "order < <type> > ( <types> )"),

    piece("variable", Statement, "makes a variable. It can leave out the type or the value", &["name"], &["type", "value"], "<type> <name> = <value> ;"),
    piece("constant", Statement, "makes a variable that never changes", &["name", "value"], &["type"], "always <name> = <value> ;"),
    piece("set", Statement, "makes a variable the first time, and changes it after that", &["name", "value"], &[], "<name> = <value> <line>"),
    piece("change", Statement, "gives a variable another value", &["name", "value"], &[], "<name> = <value> ;"),
    piece("increase", Statement, "adds something to a variable, an item or a field. Without a value it adds 1", &["name"], &["value"], "<name> += <value> ;"),
    piece("decrease", Statement, "takes something off a variable, an item or a field. Without a value it takes off 1", &["name"], &["value"], "<name> -= <value> ;"),
    piece("show", Statement, "shows a value, or more of them. Without one it shows an empty line", &[], &["value", "values"], "shout <value> ;"),
    piece("ask", Statement, "puts what someone types in a variable", &["name"], &[], "ask <name> ;"),
    piece("if", Statement, "only does its block when the value is yes", &["value", "block"], &[], "if ( <value> ) <block>"),
    piece("while", Statement, "repeats as long as the value is yes", &["value", "block"], &[], "while ( <value> ) <block>"),
    piece("for", Statement, "does the start once, and repeats as long as the value is yes. After every round it does what is in `<after>`",
        &["value", "after", "block"], &["start"], "for ( <start> ; <value> ; <after> ) <block>"),
    piece("repeat", Statement, "repeats a number of times", &["value", "block"], &[], "repeat <value> times <block>"),
    piece("count to", Statement, "counts. The last number is included", &["name", "from", "to", "block"], &["type", "step"],
        "count <name> from <from> to <to> <block>"),
    piece("count below", Statement, "counts. It stops before the last number", &["name", "from", "to", "block"], &["type", "step"],
        "for <name> in range ( <from> , <to> ) <block>"),
    piece("each", Statement, "goes through a list or a text", &["name", "list", "block"], &["type"], "for <name> in <list> <block>"),
    piece("stop", Statement, "leaves a loop", &[], &[], "belay ;"),
    piece("skip", Statement, "goes on with the next round of a loop", &[], &[], "skip ;"),
    piece("add", Statement, "puts a value at the end of a list", &["value", "list"], &[], "stow <value> in <list> ;"),
    piece("remove", Statement, "takes an item out of a list. The first one is 0", &["place", "list"], &[], "drop <place> from <list> ;"),
    piece("change item", Statement, "gives an item of a list another value", &["list", "place", "value"], &[], "<list> [ <place> ] = <value> ;"),
    piece("change field", Statement, "gives a field another value", &["object", "name", "value"], &[], "<object> . <name> = <value> ;"),
    piece("save", Statement, "puts a text in a file, in place of what was in there", &["value", "file"], &[], "write <value> to <file> ;"),
    piece("return", Statement, "ends a function, and can give a value back", &[], &["value"], "give <value> ;"),
    piece("action", Statement, "calls a function, and does nothing with what it gives back", &["value"], &[], "<value> ;"),

    piece("yes", Value, "is a truth that is so", &[], &[], "aye"),
    piece("no", Value, "is a truth that isn't so", &[], &[], "nay"),
    piece("none", Value, "is no object at all, for a variable or a field that has none yet", &[], &[], "nothing"),
    piece("call", Value, "calls a function. A `<value>` in it becomes the first parameter. With the name of a class it makes an object", &["name"], &["values", "value"], "<name> ( <values> )"),
    piece("new", Value, "makes an object of a class. The values are for its fields, and those without one start as the class says", &["name"], &["values"],
        "build <name> ( <values> )"),
    piece("get field", Value, "is what is in a field of an object", &["object", "name"], &[], "<object> . <name>"),
    piece("list", Value, "is a list with these items", &["values"], &[], "[ <values> ]"),
    piece("item", Value, "is an item of a list, or a character of a text. The first one is 0", &["list", "place"], &[], "<list> [ <place> ]"),
    piece("length", Value, "is how many items or characters there are", &["value"], &[], "size of <value>"),
    piece("answer", Value, "is the text that someone types", &[], &["value"], "listen ( )"),
    piece("read", Value, "is the text that is in a file", &["file"], &[], "contents of <file>"),
    piece("exists", Value, "says if a file is there", &["file"], &[], "there is <file>"),
    piece("to whole", Value, "turns a text or a decimal into a whole number", &["value"], &[], "whole ( <value> )"),
    piece("to decimal", Value, "turns a text or a whole number into a decimal", &["value"], &[], "decimal ( <value> )"),
    piece("to text", Value, "turns any value into a text", &["value"], &[], "text ( <value> )"),
    piece("group", Value, "is worked out before the rest", &["value"], &[], "( <value> )"),

    piece("or", Operator, "one of them is yes", &[], &[], "or"),
    piece("and", Operator, "both are yes", &[], &[], "and"),
    piece("not", Operator, "turns yes into no", &[], &[], "not"),
    piece("equal", Operator, "they are the same", &[], &[], "=="),
    piece("not equal", Operator, "they are not the same", &[], &[], "!="),
    piece("less", Operator, "less than", &[], &[], "<"),
    piece("more", Operator, "more than", &[], &[], ">"),
    piece("at most", Operator, "less than, or the same", &[], &[], "<="),
    piece("at least", Operator, "more than, or the same", &[], &[], ">="),
    piece("plus", Operator, "adds numbers, and joins texts", &[], &[], "+"),
    piece("minus", Operator, "subtracts, and makes a number negative", &[], &[], "-"),
    piece("times", Operator, "multiplies", &[], &[], "*"),
    piece("divide", Operator, "divides", &[], &[], "/"),
    piece("rest", Operator, "what is left after dividing", &[], &[], "%"),
    piece("power", Operator, "to the power of", &[], &[], "^"),
];

/// From weak to strong: 1 + 2 * 3 does the * first
pub const LEVELS: [&[&str]; 5] = [
    &["or"], &["and"], &["equal", "not equal", "less", "more", "at most", "at least"], &["plus", "minus"], &["times", "divide", "rest"],
];

/// These are there without asking for them, and look like their example
pub fn is_given(piece: &Piece) -> bool {
    piece.kind == Operator || ["quote", "between", "group"].contains(&piece.name)
}

pub fn find(name: &str) -> Option<&'static Piece> {
    PIECES.iter().find(|piece| piece.name == name)
}

/// Holes with a value in them, which can be anything from 1 to a whole sum
pub fn is_value(hole: &str) -> bool {
    ["value", "from", "to", "step", "list", "place", "object", "file"].contains(&hole)
}

/// What can be in `<start>` and `<after>` of a `for`: one statement, without the
/// `;` or the end of the line that is behind it anywhere else
pub fn is_short(piece: &Piece) -> bool {
    ["variable", "set", "change", "increase", "decrease", "add", "remove", "change item", "change field", "action"].contains(&piece.name)
}

/// Holes for a few lines of code. They can stand in for each other: a block that
/// looks like all the others, code up to the next word, or lines that are
/// further in
pub fn is_code(hole: &str) -> bool {
    ["block", "code", "indented"].contains(&hole)
}

/// All of it in JSON, for the table in the README and for forge --pieces
pub fn json() -> String {
    use crate::text::{json, json_list};
    json_list(PIECES.iter().map(|piece| format!("{{\"name\":{},\"kind\":{},\"help\":{},\"example\":{},\"isGiven\":{}}}",
        json(piece.name), json(piece.kind.title()), json(piece.help), json(piece.example), is_given(piece))))
}
