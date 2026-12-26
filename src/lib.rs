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

use std::collections::HashMap;
use std::rc::Rc;

use language::{is_in_word, Language, Place, Problem};
use parser::Node;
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

const MAX_FILES: usize = 1000;

/// A program can be in several files. This puts them together: what an `import`
/// brings comes in its place, and only once, also when others import it too.
struct Files<'a> {
    language: &'a Language,
    /// The text of each file that whoever calls the compiler could find
    given: HashMap<&'a str, &'a str>,
    /// The names, with the program itself as the first. A ``Place`` has the number
    names: Vec<String>,
    /// Those that weren't given, and where they are needed
    missing: Vec<(String, Place)>,
}

impl Files<'_> {
    fn add(&mut self, name: &str, text: &str, steps: &mut Steps, out: &mut Vec<Rc<Node>>) -> Result<(), Problem> {
        let file = self.names.len() as u32;
        self.names.push(name.into());
        let spots = lexer::cut(self.language, text, file)?;
        if file == 0 {
            steps.add("Lexer", number(spots.len() - 1, "token"));
        }
        let tree = parser::parse(self.language, &spots)?;
        let count = number(tree.iter().map(|node| node.count()).sum(), "node");
        if file == 0 {
            steps.add("Parser", format!("a tree of {count}"));
        } else {
            steps.add("Import", format!("{name}: {}, a tree of {count}", number(spots.len() - 1, "token")));
        }
        for node in tree {
            let Some((name, place)) = (node.kind == "import").then(|| node.file()) else {
                out.push(node);
                continue;
            };
            let name = self.name(name, place)?;
            if self.names.contains(&name) || self.missing.iter().any(|(own, _)| *own == name) {
                continue;
            }
            if self.names.len() >= MAX_FILES {
                return Err(Problem::new(place, "This program has too many files"));
            }
            match self.given.get(&*name).copied() {
                Some(text) => self.add(&name, text, steps, out)?,
                None => self.missing.push((name, place)),
            }
        }
        Ok(())
    }

    /// tools and "tools.pirate" are the same. No name can lead to another folder
    /// than the one of the program, or what is below it.
    fn name(&self, name: &str, place: Place) -> Result<String, Problem> {
        let own = name.strip_suffix(self.language.file.as_str()).unwrap_or(name);
        let is_good = |part: &str| !part.is_empty() && part.chars().all(|c| is_in_word(c) || c == '-');
        if own.split('/').all(is_good) {
            return Ok(own.into());
        }
        Err(Problem::new(place, format!("`{name}` can't be the name of a file here. Write it like \"tools\", or \"parts/tools\" when it is in a folder")))
    }
}

/// ``way`` is for the tests: "stressed" gives memory back at every chance.
fn compile(look: &str, program: Option<(&str, &str)>, files: &[String], way: &str, clock: fn() -> f64) -> Answer {
    let mut steps = Steps { done: vec![], clock, since: clock() };
    let mut about = "null".to_string();
    let (mut wat, mut wasm) = (String::new(), vec![]);
    let (mut names, mut missing) = (vec![], vec![]);
    let given = files.chunks_exact(2).map(|pair| (&*pair[0], &*pair[1])).collect();
    let result = work(look, program, given, way, &mut steps, &mut about, &mut wat, &mut wasm, (&mut names, &mut missing));
    let (file, problems) = result.err().unwrap_or(("", vec![]));
    let name_of = |place: Place| names.get(place.file as usize).filter(|_| place.file > 0).map_or("null".into(), |name| json(name));
    let problems = problems.iter().map(|problem| {
        format!("{{\"file\":{},\"import\":{},\"line\":{},\"col\":{},\"message\":{}}}", json(file), name_of(problem.place), problem.place.line, problem.place.col, json(&problem.message))
    });
    Answer {
        json: format!("{{\"language\":{about},\"problems\":{},\"steps\":{},\"imports\":{},\"missing\":{},\"wat\":{}}}",
            json_list(problems), json_list(steps.done), json_list(names.iter().skip(1).map(|name| json(name))), json_list(missing.iter().map(|name| json(name))), json(&wat)),
        wasm,
    }
}

/// The problems come with the file that they are in, "language" or "program".
#[allow(clippy::too_many_arguments)]
fn work(look: &str, program: Option<(&str, &str)>, given: HashMap<&str, &str>, way: &str, steps: &mut Steps, about: &mut String, wat: &mut String,
    wasm: &mut Vec<u8>, (names, missing): (&mut Vec<String>, &mut Vec<String>)) -> Result<(), (&'static str, Vec<Problem>)> {
    let language = Language::read(look).map_err(|problem| ("language", vec![problem]))?;
    *about = format!("{{\"name\":{},\"file\":{}}}", json(&language.name), json(&language.file));
    let own = language.looks.iter().filter(|look| look.place.line > 0 && !look.is_short).count();
    steps.add("Language", format!("{}: {} with a look of their own", language.name, number(own, "piece")));
    let Some((name, program)) = program else { return Ok(()) };

    let mut files = Files { language: &language, given, names: vec![], missing: vec![] };
    let mut tree = vec![];
    let done = files.add(name, program, steps, &mut tree);
    *names = files.names;
    done.map_err(|problem| ("program", vec![problem]))?;
    if !files.missing.is_empty() {
        *missing = files.missing.iter().map(|(name, _)| name.clone()).collect();
        let problems = files.missing.into_iter().map(|(name, place)| Problem::new(place, format!("There is no file {name}{}", language.file)));
        return Err(("program", problems.collect()));
    }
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
        [way, look, name, program, files @ ..] => compile(look, Some((name, program)), files, way, clock),
        [_, look] => compile(look, None, &[], "", clock),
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
