//! Reads a .lang file. Each line has the name of a piece, a colon, and how that
//! piece looks: `while: while ( <value> ) <block>`. The parts between < and > are
//! holes for something else, and everything around them is written like that in a
//! program.

use std::collections::{HashMap, HashSet};

use crate::pieces::{self, Kind, Piece, PIECES};
use crate::text::closest;
use crate::wasm::Name;

/// A place in a file. Line 0 is for none. File 0 is the program itself, and the
/// others are those that it imports.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Place { pub file: u32, pub line: u32, pub col: u32 }

/// Something wrong in a file, for people to read.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem { pub place: Place, pub message: String }

impl Problem {
    pub fn new(place: Place, message: impl Into<String>) -> Problem {
        Problem { place, message: message.into() }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    Word(Name),
    Sign(Name),
    Hole(&'static str),
}

/// One way that a piece can look
#[derive(Debug)]
pub struct Look {
    pub piece: &'static Piece,
    pub parts: Vec<Part>,
    /// The same as someone wrote it
    pub text: String,
    pub place: Place,
    /// One without its ending, which only a `for` can use
    pub is_short: bool,
}

impl Look {
    pub fn has(&self, hole: &str) -> bool {
        self.parts.iter().any(|part| matches!(part, Part::Hole(own) if *own == hole))
    }

    /// The words and signs from here to the next hole
    pub fn literals(&self, from: usize) -> &[Part] {
        let rest = &self.parts[from.min(self.parts.len())..];
        &rest[..rest.iter().position(|part| matches!(part, Part::Hole(_))).unwrap_or(rest.len())]
    }
}

pub struct Language {
    pub name: String,
    pub file: String,
    /// There is only one type of number
    pub is_decimal: bool,
    pub looks: Vec<Look>,
    /// Nothing in a program can have one of these as its name
    pub words: HashSet<Name>,
    /// The longest first, so that <= is never read as < and =
    pub signs: Vec<Name>,
    pub quotes: Vec<char>,
    pub comments: Vec<String>,
    pub long_comments: Vec<(String, String)>,
    /// Does the end of a line mean something? And spaces at the start of one?
    pub has_lines: bool,
    pub has_indents: bool,
    /// What can come behind code, so where it ends
    pub closers: HashSet<Part>,
    /// A line in one of these goes on after its end
    pub joins: Vec<(char, char)>,
}

pub fn is_letter(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

pub fn is_in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn did_you_mean(word: &str, options: impl IntoIterator<Item = String>) -> String {
    closest(word, options).map_or(String::new(), |found| format!(". Did you mean `{found}`?"))
}

impl Language {
    pub fn looks_of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Look> {
        self.looks.iter().filter(move |look| look.piece.name == name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.looks_of(name).next().is_some()
    }

    pub fn read(source: &str) -> Result<Language, Problem> {
        let mut language = Language {
            name: "Your language".into(), file: String::new(), is_decimal: false, looks: vec![], words: HashSet::new(), signs: vec![],
            quotes: vec![], comments: vec![], long_comments: vec![], has_lines: false, has_indents: false, closers: HashSet::new(), joins: vec![],
        };
        // The ones that were turned off, by a name with nothing behind it
        let mut given: HashSet<&'static str> = HashSet::new();
        let source = source.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
        for (i, line) in source.split('\n').enumerate() {
            let text = line.trim();
            if text.is_empty() || text.starts_with('#') {
                continue;
            }
            let start = line.chars().take_while(|c| c.is_whitespace()).count() as u32;
            let place = Place { file: 0, line: i as u32 + 1, col: start + 1 };
            let Some((name, looks)) = text.split_once(':') else {
                return Err(Problem::new(place, "Write the name of a piece, a `:` and how it looks, like: show: print <value> ;"));
            };
            let name = name.trim();
            let Some(piece) = pieces::find(name) else {
                let names = PIECES.iter().map(|piece| piece.name.to_string());
                return Err(Problem::new(place, format!("There is no piece named `{name}`{}", did_you_mean(name, names))));
            };
            let behind = line.chars().position(|c| c == ':').unwrap() + 1;
            let spaces = line.chars().skip(behind).take_while(|c| c.is_whitespace()).count();
            let place = Place { col: (behind + spaces) as u32 + 1, ..place };
            given.insert(piece.name);
            language.add(piece, looks.trim(), place)?;
        }
        for piece in PIECES.iter().filter(|piece| pieces::is_given(piece) && !given.contains(piece.name)) {
            language.add(piece, piece.example, Place::default())?;
        }
        // Looks of the same piece stay in the order of the file
        language.looks.sort_by_key(|look| PIECES.iter().position(|piece| std::ptr::eq(piece, look.piece)));
        language.check()?;
        language.finish();
        language.check_signs()?;
        language.shorten();
        Ok(language)
    }

    /// In `for ( i = 0 ; i < 5 ; i += 1 )`, the last `;` of `i += 1 ;` is gone. So
    /// add those statements once more, without their ending. That is `<line>`, or
    /// what is behind the value where a variable gets one.
    fn shorten(&mut self) {
        if !self.has("for") {
            return;
        }
        let endings: Vec<Part> = self.looks.iter().filter(|look| ["variable", "set", "change", "constant"].contains(&look.piece.name)).filter_map(|look| {
            match &look.parts[..] {
                [.., Part::Hole("value"), Part::Sign(sign)] if ")]}".contains(&**sign) => None,
                [.., Part::Hole("value"), end @ (Part::Sign(_) | Part::Word(_))] => Some(end.clone()),
                _ => None,
            }
        }).chain([Part::Hole("line")]).collect();
        let shorts: Vec<Look> = self.looks.iter().filter(|look| pieces::is_short(look.piece)).filter_map(|look| {
            let has_ending = look.parts.last().is_some_and(|last| endings.contains(last));
            let parts = look.parts[..look.parts.len() - has_ending as usize].to_vec();
            let ending = match look.parts.last()? { Part::Word(text) | Part::Sign(text) => text.to_string(), Part::Hole(hole) => format!("<{hole}>") };
            let text = if has_ending { look.text.trim_end_matches(ending.as_str()).trim_end().to_string() } else { look.text.clone() };
            (!parts.is_empty()).then_some(Look { piece: look.piece, parts, text, place: look.place, is_short: true })
        }).collect();
        self.looks.extend(shorts);
    }

    fn add(&mut self, piece: &'static Piece, text: &str, place: Place) -> Result<(), Problem> {
        let problem = |message: String| Err(Problem::new(place, message));
        let parts: Vec<&str> = text.split_whitespace().collect();
        if parts.is_empty() {
            if pieces::is_given(piece) {
                return Ok(()); // this language doesn't have it
            }
            return problem(format!("How does `{}` look? For example: {}", piece.name, piece.example));
        }
        match piece.name {
            "name" => self.name = text.into(),
            "file" => {
                let end = text.strip_prefix('.').unwrap_or(text);
                if end.is_empty() || !end.chars().all(is_in_word) {
                    return problem("`file` is how the names of files end, like: .pirate".into());
                }
                self.file = format!(".{end}");
            }
            "numbers" => match text {
                "decimal" => self.is_decimal = true,
                "whole and decimal" => self.is_decimal = false,
                _ => return problem("`numbers` is `decimal` or `whole and decimal`".into()),
            },
            "quote" => {
                for part in parts {
                    let mut letters = part.chars();
                    let quote = letters.next().unwrap();
                    if letters.next().is_some() || is_in_word(quote) || quote == '\\' {
                        return problem("`quote` is one sign, like: \"".into());
                    }
                    self.quotes.push(quote);
                }
            }
            "comment" => {
                if parts.len() != 1 {
                    return problem("`comment` is what a comment starts with, like: //".into());
                }
                self.comments.push(text.into());
            }
            "long comment" => {
                let [start, end] = parts[..] else {
                    return problem("`long comment` needs a start and an end, like: /* */".into());
                };
                self.long_comments.push((start.into(), end.into()));
            }
            _ => {
                let look = read_look(piece, text, place)?;
                self.looks.push(look);
            }
        }
        Ok(())
    }

    /// Do the pieces fit together?
    fn check(&self) -> Result<(), Problem> {
        let mut known: HashMap<Vec<Part>, &'static str> = HashMap::new();
        let has_indents = self.looks.iter().any(|look| look.has("indented"));
        for look in &self.looks {
            let piece = look.piece.name;
            let problem = |message: String| Err(Problem::new(look.place, message));
            for (i, part) in look.parts.iter().enumerate() {
                match part {
                    Part::Hole("block") if !self.has("block") => {
                        return problem("To use <block>, also say how a block looks, like: block: { <code> }".into());
                    }
                    Part::Hole("params") if !self.has("param") => {
                        return problem("To use <params>, also say how one looks, like: param: <name>".into());
                    }
                    Part::Hole("fields") if !self.has("field") => {
                        return problem("To use <fields>, also say how one looks, like: field: <type> <name> ;".into());
                    }
                    Part::Hole("fields") if look.literals(i + 1).is_empty() && !has_indents => {
                        return problem("Nothing says where these <fields> end. Put a word or a sign behind them".into());
                    }
                    Part::Hole("type" | "types") if !["list type", "function type"].contains(&piece) && !self.has("class") && !self.looks.iter().any(|look| look.piece.kind == Kind::Type && !look.has("type")) => {
                        return problem("To use <type>, also give a type its name, like: text type: string".into());
                    }
                    // An `if` ends where its `else` or `end if` starts
                    Part::Hole("code") if look.literals(i + 1).is_empty()
                        && !(["if", "else if", "else"].contains(&piece) && self.has("end if")) => {
                        return problem(format!("Nothing says where this <code> ends. Put a word or a sign behind it{}",
                            if ["if", "else if", "else"].contains(&piece) { ", or say how `end if` looks" } else { "" }));
                    }
                    _ => {}
                }
            }
            // Two that look the same, where nobody can tell which one it is
            let looks_like: Vec<Part> = look.parts.iter().map(|part| match part {
                Part::Hole(hole) if pieces::is_value(hole) => Part::Hole("value"),
                other => other.clone(),
            }).collect();
            if let Some(other) = known.insert(looks_like, piece) {
                let kinds = [piece, other].map(|name| pieces::find(name).unwrap().kind);
                let is_apart = kinds[0] != kinds[1] || kinds[0] == Kind::Part;
                if other != piece && !is_apart {
                    return problem(format!("`{piece}` looks the same as `{other}`, so nobody can tell them apart{}",
                        if ["variable", "change"].contains(&piece) && ["variable", "change"].contains(&other) { ". Use `set` to do both" } else { "" }));
                }
            }
        }
        if let (Some(look), false) = (self.looks_of("for").next(), self.looks.iter().any(|look| pieces::is_short(look.piece) && look.piece.name != "action")) {
            return Err(Problem::new(look.place, "With `for`, your language also needs a way to change a variable, like: set: <name> = <value> <line>"));
        }
        for (piece, first) in [("else if", "if"), ("else", "if"), ("end if", "if"), ("yes", "no"), ("no", "yes"),
            ("field", "class"), ("new", "class"), ("get field", "class"), ("change field", "class"), ("none", "class")] {
            if let (Some(look), false) = (self.looks_of(piece).next(), self.has(first)) {
                return Err(Problem::new(look.place, format!("With `{piece}`, your language needs `{first}` too")));
            }
        }
        if let (true, Some(look)) = (self.is_decimal, self.looks_of("whole type").next()) {
            return Err(Problem::new(look.place, "With `numbers: decimal` there is one type of number, so only say how `decimal type` looks"));
        }
        if !self.looks.iter().any(|look| look.piece.kind == Kind::Statement) {
            return Err(Problem::new(Place::default(), "This language can't do anything yet. Start with: show: print <value> ;"));
        }
        if let Some(look) = self.looks_of("show").next().filter(|_| !self.looks_of("show").any(|look| look.has("value") || look.has("values"))) {
            return Err(Problem::new(look.place, "No `show` has a <value>, so nothing can be shown. Say where it goes, like: show: print <value> ;"));
        }
        Ok(())
    }

    /// Work out what the lexer and the parser want to know.
    fn finish(&mut self) {
        let mut opens_code = HashSet::new();
        for look in &self.looks {
            for (i, part) in look.parts.iter().enumerate() {
                match part {
                    Part::Word(word) => _ = self.words.insert(word.clone()),
                    Part::Sign(sign) => if !self.signs.contains(sign) { self.signs.push(sign.clone()) },
                    Part::Hole("line") => self.has_lines = true,
                    Part::Hole("indented") => self.has_indents = true,
                    Part::Hole("code" | "fields") => {
                        self.closers.extend(look.parts.get(i + 1).cloned());
                        opens_code.extend(look.parts[..i].last().cloned());
                    }
                    Part::Hole(_) => {}
                }
            }
        }
        self.signs.sort_by_key(|sign| std::cmp::Reverse(sign.chars().count()));
        self.joins = [('(', ')'), ('[', ']')].into_iter().filter(|(open, _)| {
            let open: Name = open.to_string().into();
            self.signs.contains(&open) && !opens_code.contains(&Part::Sign(open))
        }).collect();
    }

    fn check_signs(&self) -> Result<(), Problem> {
        let word = |word: &Name| self.comments.iter().chain(self.long_comments.iter().map(|(start, _)| start)).any(|start| **start == **word);
        for look in &self.looks {
            for part in &look.parts {
                if let Part::Word(name) = part {
                    if word(name) {
                        return Err(Problem::new(look.place, format!("`{}` can't have `{name}`, because that starts a comment", look.piece.name)));
                    }
                }
                let Part::Sign(sign) = part else { continue };
                let starts = self.comments.iter().chain(self.long_comments.iter().map(|(start, _)| start));
                let hidden = if let Some(quote) = self.quotes.iter().find(|quote| sign.contains(**quote)) {
                    format!("`{quote}` starts a text")
                } else if let Some(start) = starts.into_iter().find(|start| sign.contains(start.as_str())) {
                    format!("`{start}` starts a comment")
                } else {
                    continue;
                };
                let place = if look.place.line > 0 { look.place } else { Place::default() };
                return Err(Problem::new(place, format!("`{}` can't have `{sign}`, because {hidden}", look.piece.name)));
            }
        }
        Ok(())
    }
}

/// The parts of a look. ( ) [ ] { } ; and , are always signs by themselves, so
/// `()` and `( )` are the same.
fn read_look(piece: &'static Piece, text: &str, place: Place) -> Result<Look, Problem> {
    let letters: Vec<char> = text.chars().collect();
    let (mut parts, mut i) = (vec![], 0);
    let at = |i: usize| Place { col: if place.line > 0 { place.col + i as u32 } else { 0 }, ..place };
    let is_single = |c: char| "()[]{};,".contains(c);
    // <value>, but not the < of <= or a lonely <
    let hole_at = |i: usize| {
        let name: String = letters[i..].iter().skip(1).take_while(|c| c.is_ascii_lowercase()).collect();
        (letters[i] == '<' && !name.is_empty() && letters.get(i + 1 + name.len()) == Some(&'>')).then_some(name)
    };
    while i < letters.len() {
        let c = letters[i];
        let start = i;
        if c.is_whitespace() {
            i += 1;
        } else if let Some(name) = hole_at(i) {
            i += name.chars().count() + 2;
            let mut known: Vec<&'static str> = piece.needs.iter().chain(piece.can).copied().collect();
            if known.iter().any(|hole| pieces::is_code(hole)) {
                known.retain(|hole| !pieces::is_code(hole));
                known.extend(if piece.name == "block" { &["code", "indented"][..] } else { &["block", "code", "indented"] });
            }
            let hole = if name == "line" && piece.kind != Kind::Operator { Some("line") } else { known.iter().find(|own| **own == name).copied() };
            let Some(hole) = hole else {
                let why = if known.is_empty() { "only words and signs".into() } else {
                    let names: Vec<String> = known.iter().map(|name| format!("<{name}>")).collect();
                    format!("it can have {}{}", names.join(", "), did_you_mean(&name, known.iter().map(|name| name.to_string())))
                };
                return Err(Problem::new(at(start), format!("`{}` can't have <{name}>, {why}", piece.name)));
            };
            let part = Part::Hole(hole);
            if hole != "line" && parts.contains(&part) {
                return Err(Problem::new(at(start), format!("`{}` has <{hole}> twice", piece.name)));
            }
            parts.push(part);
        } else if is_letter(c) {
            while i < letters.len() && is_in_word(letters[i]) {
                i += 1;
            }
            parts.push(Part::Word(letters[start..i].iter().collect::<String>().into()));
        } else if let Some(hole) = piece.needs.iter().chain(piece.can).chain(&["line"]).find(|hole| c == '<' && letters[i + 1..].starts_with(&hole.chars().collect::<Vec<_>>())) {
            return Err(Problem::new(at(start), format!("Put a `>` behind this, like: <{hole}>")));
        } else if c.is_numeric() {
            return Err(Problem::new(at(start), "A look can't have a number in it"));
        } else if is_single(c) {
            i += 1;
            parts.push(Part::Sign(c.to_string().into()));
        } else {
            while i < letters.len() && !letters[i].is_whitespace() && !is_in_word(letters[i]) && !is_single(letters[i]) && (i == start || hole_at(i).is_none()) {
                i += 1;
            }
            parts.push(Part::Sign(letters[start..i].iter().collect::<String>().into()));
        }
    }

    let problem = |message: String| Err(Problem::new(place, message));
    let has = |wanted: &str| parts.iter().any(|part| matches!(part, Part::Hole(hole) if *hole == wanted || (pieces::is_code(hole) && pieces::is_code(wanted))));
    if let Some(missing) = piece.needs.iter().find(|hole| !has(hole)) {
        return problem(format!("`{}` needs <{missing}> somewhere, like: {}", piece.name, piece.example));
    }
    if parts.iter().filter(|part| matches!(part, Part::Hole(hole) if pieces::is_code(hole))).count() > 1 {
        return problem(format!("`{}` can only have code in one place", piece.name));
    }
    let is_plain = |part: &Part| !matches!(part, Part::Hole(_));
    let is_open = |part: &Part| matches!(part, Part::Hole(hole) if pieces::is_value(hole) || ["values", "params", "start", "after", "fields", "types"].contains(hole));
    if parts.windows(2).any(|pair| is_open(&pair[0]) && is_open(&pair[1])) {
        return problem("Put a word or a sign between these two, or nobody can tell where the first one ends".into());
    }
    let can_be_bare = ["action", "param", "field", "block"].contains(&piece.name);
    if !can_be_bare && !parts.iter().any(is_plain) && !(piece.name == "variable" && has("type")) {
        return problem(format!("`{}` needs a word or a sign, like: {}", piece.name, piece.example));
    }
    match piece.name {
        "variable" | "field" if !has("type") && !has("value") => {
            return problem(format!("`{}` needs a <type> or a <value>, or nobody knows what it can hold", piece.name));
        }
        "between" if parts.len() != 1 || !is_plain(&parts[0]) => return problem("`between` is one word or sign, like: ,".into()),
        _ => {}
    }
    Ok(Look { piece, parts, text: text.into(), place, is_short: false })
}
