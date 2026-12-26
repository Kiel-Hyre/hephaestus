//! The WebAssembly functions that every compiled program carries with it, from
//! runtime.txt. That is the text format of WebAssembly, with one instruction per
//! line.
//!
//! How values are kept in memory:
//!   text  [byte length: i32] [UTF-8 bytes]
//!   list  see $new_list
//!   object  see $new_object
//! A value of these types is the address of that block. Address 0 holds a zero,
//! so it reads as an empty text.
//!
//! The 8 bytes in front of a block belong to the collector, see $collect.
//! First in memory come the texts of the program, then the roots, then the
//! blocks.

use crate::wasm::{Arg, Function, Import, Instruction, Name, Wasm};

const SOURCE: &str = include_str!("runtime.txt");

/// What the program needs from outside, see runner.mjs
const IMPORTS: [&str; 7] = [
    "show (param $text i32)",
    "ask (result i32)",
    "pow (param $a f64) (param $b f64) (result f64)",
    "read (param $file i32) (param $line i32) (param $col i32) (result i32)",
    "exists (param $file i32) (param $line i32) (param $col i32) (result i32)",
    "save (param $file i32) (param $text i32) (param $line i32) (param $col i32)",
    "fail (param $code i32) (param $line i32) (param $col i32) (param $text i32)",
];

/// Numbers are written backwards from here, down to 16
pub const SCRATCH_END: u32 = 96;
/// A TEXT for each of the first 128 characters, 8 bytes apart
const LETTERS: u32 = 96;
pub const DATA_START: u32 = LETTERS + 128 * 8;
/// The address of the first free run of memory is kept here
const RUNS: u32 = 8;
/// 256 MB
pub const MEMORY_SIZE: u32 = 1 << 28;
/// Room for the addresses that waiting functions still use
pub const ROOTS_SIZE: u32 = 1 << 20;
/// Bytes to hand out before looking for unused ones
pub const COLLECT_EVERY: u32 = 1 << 20;

/// A line and its file go outside as one number, see runner.mjs
pub const FILE_STEP: u32 = 1 << 20;
/// Reasons for calling $fail. runner.mjs has the message for each one.
pub const STEP_TOO_SMALL: u32 = 10;
const FAILURES: [(&str, u32); 15] = [
    ("DIVIDE_BY_ZERO", 1), ("OUT_OF_RANGE", 2), ("OUT_OF_MEMORY", 5), ("NEGATIVE_POWER", 6), ("NOT_WHOLE", 7), ("NOT_DECIMAL", 8),
    ("NOT_TRUTH", 9), ("STEP_TOO_SMALL", STEP_TOO_SMALL), ("TOO_BIG", 11), ("WHOLE_OVERFLOW", 12), ("DECIMAL_OVERFLOW", 13),
    ("NO_ANSWER", 14), ("TOO_DEEP", 15), ("NOT_WHOLE_ENOUGH", 16), ("NOTHING_THERE", 17),
];

/// How to make a program
#[derive(Clone, Copy)]
pub struct Settings {
    /// How many bytes it can use at most
    pub memory: u32,
    /// Collect at every chance, and write over the memory that is given back, so
    /// that using it after that can't go unnoticed. Only for the tests.
    pub stress: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { memory: MEMORY_SIZE, stress: false }
    }
}

/// These change the runtime for the tests, see Settings
const STRESS: [(&str, &str); 2] = [
    ("call $next_budget", "i32.const 0
        i32.mul"),
    (";; the tests write over it here", "local.get $at
        i32.const 8
        i32.add
        i32.const 170
        local.get $size
        i32.const 8
        i32.sub
        memory.fill"),
];

/// The imports, and the functions that every program has
pub fn load(settings: Settings) -> (Vec<Import>, Vec<Function>) {
    let mut functions: Vec<Function> = vec![];
    let stressed = |line: &'static str| match STRESS.iter().find(|(plain, _)| settings.stress && line.trim() == *plain) {
        Some((_, instead)) => *instead,
        None => line,
    };
    for line in SOURCE.lines().flat_map(|line| stressed(line).lines()) {
        let line = line.split(";;").next().unwrap().trim();
        if let Some(header) = line.strip_prefix("func ") {
            functions.push(read_header(header));
        } else if !line.is_empty() {
            functions.last_mut().unwrap().body.push(read_instruction(line, settings.memory));
        }
    }
    let imports = IMPORTS.iter().map(|line| {
        let mut function = read_header(line);
        let field = function.name.to_string();
        function.name = format!("${field}").into();
        Import { module: "outside".into(), field, function }
    }).collect();
    (imports, functions)
}

fn wasm(name: &str) -> Wasm {
    match name { "i32" => Wasm::I32, "i64" => Wasm::I64, _ => Wasm::F64 }
}

/// Read ``$name (param $a i32) (result i64) (local $b f64)``.
fn read_header(line: &str) -> Function {
    let mut parts = line.split('(');
    let mut function = Function::new(parts.next().unwrap().trim(), vec![], None);
    for part in parts {
        let words: Vec<&str> = part.trim_end_matches([' ', ')']).split(' ').collect();
        match words[..] {
            ["result", result] => function.result = Some(wasm(result)),
            ["param", name, own] => function.params.push((name.into(), wasm(own))),
            ["local", name, own] => function.locals.push((name.into(), wasm(own))),
            _ => unreachable!("{line}"),
        }
    }
    function
}

fn read_instruction(line: &'static str, memory: u32) -> Instruction {
    let words: Vec<&'static str> = line.split_whitespace().collect();
    let op = words[0];
    let arg = match words[1..] {
        [] => Arg::Nothing,
        [label] if matches!(op, "block" | "loop" | "if") => Arg::Block(label.into(), None),
        [label, _, result] => Arg::Block(label.into(), Some(wasm(result.trim_end_matches(')')))),
        [value] if op == "f64.const" => Arg::Decimal(value.parse().unwrap()),
        [value] if op.ends_with(".const") => Arg::Whole(number(value, memory)),
        [name] => match name.strip_prefix("offset=") {
            Some(offset) => Arg::Whole(offset.parse().unwrap()),
            None => Arg::Name(Name::from(name)),
        },
        _ => unreachable!("{line}"),
    };
    Instruction { op, arg }
}

fn number(text: &str, memory: u32) -> i64 {
    let known = match text {
        "SCRATCH_END" => SCRATCH_END,
        "LETTERS" => LETTERS,
        "RUNS" => RUNS,
        "MEMORY_SIZE" => memory,
        "ROOTS_SIZE" => ROOTS_SIZE,
        "COLLECT_EVERY" => COLLECT_EVERY,
        _ => match FAILURES.iter().find(|(name, _)| *name == text) {
            Some((_, code)) => *code,
            None => return text.parse().unwrap(),
        },
    };
    known.into()
}
