//! The compiler that has no language of its own. It gets two texts, one that
//! tells what a language looks like and one with a program in it, and it makes
//! WebAssembly. Node loads this as compiler.wasm, see compiler.mjs. It can't do
//! anything else: it has no files, no network and no other imports than a clock.

pub mod checker;
pub mod language;
pub mod lexer;
pub mod parser;
pub mod pieces;
pub mod runtime;
pub mod text;
pub mod wasm;
pub mod writer;

use language::{Language, Problem};
use runtime::{Settings, MEMORY_SIZE};
use text::{json, json_list};

/// What came out, with the program itself apart from the rest
struct Answer {
    json: String,
    wasm: Vec<u8>,
}

/// What went well, with the time that it took
struct Steps {
    done: Vec<String>,
    clock: fn() -> f64,
    since: f64,
}

impl Steps {
    fn add(&mut self, name: &str, detail: String) {
        let now = (self.clock)();
        self.done.push(format!("{{\"name\":{},\"detail\":{},\"ms\":{:.2}}}", json(name), json(&detail), now - self.since));
        self.since = now;
    }
}

fn number(count: usize, name: &str) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    format!("{text} {name}{}", if count == 1 { "" } else { "s" })
}

/// ``way`` is for the tests: "stressed" gives memory back at every chance.
fn compile(look: &str, program: Option<&str>, way: &str, clock: fn() -> f64) -> Answer {
    let mut steps = Steps { done: vec![], clock, since: clock() };
    let mut about = "null".to_string();
    let (mut wat, mut wasm) = (String::new(), vec![]);
    let result = work(look, program, way, &mut steps, &mut about, &mut wat, &mut wasm);
    let (file, problems) = result.err().unwrap_or(("", vec![]));
    let problems = problems.iter().map(|problem| {
        format!("{{\"file\":{},\"line\":{},\"col\":{},\"message\":{}}}", json(file), problem.place.line, problem.place.col, json(&problem.message))
    });
    Answer {
        json: format!("{{\"language\":{about},\"problems\":{},\"steps\":{},\"wat\":{}}}", json_list(problems), json_list(steps.done), json(&wat)),
        wasm,
    }
}

/// The problems come with the file that they are in, "language" or "program".
fn work(look: &str, program: Option<&str>, way: &str, steps: &mut Steps, about: &mut String, wat: &mut String, wasm: &mut Vec<u8>)
    -> Result<(), (&'static str, Vec<Problem>)> {
    let language = Language::read(look).map_err(|problem| ("language", vec![problem]))?;
    *about = format!("{{\"name\":{},\"file\":{}}}", json(&language.name), json(&language.file));
    let own = language.looks.iter().filter(|look| look.place.line > 0 && !look.is_short).count();
    steps.add("Language", format!("{}: {} with a look of their own", language.name, number(own, "piece")));
    let Some(program) = program else { return Ok(()) };

    let wrong = |problem: Problem| ("program", vec![problem]);
    let spots = lexer::cut(&language, program).map_err(wrong)?;
    steps.add("Lexer", number(spots.len() - 1, "token"));
    let tree = parser::parse(&language, &spots).map_err(wrong)?;
    steps.add("Parser", format!("a tree of {}", number(tree.iter().map(|node| node.count()).sum(), "node")));
    let checked = checker::check(&language, &tree).map_err(|problems| ("program", problems))?;
    steps.add("Checker", format!("names and types fit, with {}", number(checked.functions.len(), "function")));
    let settings = Settings { memory: MEMORY_SIZE, stress: way == "stressed" };
    let module = writer::write(&language, &checked, settings);
    let too_big = |message: String| ("program", vec![Problem::new(language::Place::default(), message)]);
    *wasm = module.encode().map_err(too_big)?;
    *wat = module.text();
    steps.add("Writer", format!("{} of WebAssembly", number(wasm.len(), "byte")));
    Ok(())
}

fn answer(asked: &[String], clock: fn() -> f64) -> Answer {
    match asked {
        [action, look, program] if action != "pieces" => compile(look, Some(program), action, clock),
        [_, look] => compile(look, None, "", clock),
        _ => Answer { json: pieces::json(), wasm: vec![] },
    }
}

/// What compiler.mjs calls
#[cfg(target_arch = "wasm32")]
mod outside {
    #[link(wasm_import_module = "outside")]
    extern "C" {
        fn now() -> f64;
    }

    fn clock() -> f64 {
        unsafe { now() }
    }

    /// Room for what goes in
    #[no_mangle]
    pub extern "C" fn room(size: usize) -> *mut u8 {
        Box::leak(vec![0; size].into_boxed_slice()).as_mut_ptr()
    }

    /// Takes texts that each have their size in front, and gives back the size
    /// of the JSON, the size of the program, and then both of them.
    #[no_mangle]
    pub extern "C" fn answer(at: *mut u8, size: usize) -> *const u8 {
        let given = unsafe { std::slice::from_raw_parts(at, size) };
        let (mut asked, mut rest) = (vec![], given);
        while let Some((size, after)) = rest.split_first_chunk::<4>() {
            let (text, after) = after.split_at(u32::from_le_bytes(*size) as usize);
            asked.push(String::from_utf8_lossy(text).into_owned());
            rest = after;
        }
        let crate::Answer { json, wasm } = crate::answer(&asked, clock);
        let mut out = vec![];
        for part in [json.as_bytes(), &wasm] {
            out.extend((part.len() as u32).to_le_bytes());
        }
        out.extend(json.as_bytes());
        out.extend(wasm);
        out.leak().as_ptr()
    }
}
