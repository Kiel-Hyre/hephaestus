//! Lexer: cuts the text of a program into words, signs, numbers and texts.

use crate::language::{is_in_word, is_letter, Language, Place, Problem};
use crate::wasm::Name;

#[derive(Clone, PartialEq, Debug)]
pub enum Token {
    /// A word of the language itself
    Word(Name),
    Sign(Name),
    /// Any other word
    Name(Name),
    Number(Name),
    Text(Name),
    /// The end of a line, and lines that go further in or back out
    Line,
    Indent,
    Dedent,
    End,
}

#[derive(Debug)]
pub struct Spot {
    pub token: Token,
    pub place: Place,
    /// Where it ends
    pub end: Place,
    /// How many ( [ and { are open here
    pub depth: u32,
}

struct Lexer<'a> {
    language: &'a Language,
    file: u32,
    letters: Vec<char>,
    at: usize,
    line: u32,
    col: u32,
    spots: Vec<Spot>,
    /// The spaces in front of the lines around this one
    indents: Vec<String>,
}

/// More lines than this don't fit in the messages of a running program
const MAX_LINES: u32 = 1_000_000;

pub fn cut(language: &Language, source: &str, file: u32) -> Result<Vec<Spot>, Problem> {
    let source = source.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut lexer = Lexer { language, file, letters: source.chars().collect(), at: 0, line: 1, col: 1, spots: vec![], indents: vec![String::new()] };
    lexer.cut()?;
    if lexer.line > MAX_LINES {
        return Err(Problem::new(Place { file, ..Place::default() }, "This file is too long"));
    }
    Ok(lexer.spots)
}

impl Lexer<'_> {
    fn place(&self) -> Place {
        Place { file: self.file, line: self.line, col: self.col }
    }

    fn step(&mut self, count: usize) {
        for _ in 0..count {
            if self.letters[self.at] == '\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
            self.at += 1;
        }
    }

    fn sees(&self, text: &str) -> bool {
        let mut count = 0;
        let is_same = text.chars().enumerate().all(|(i, c)| {
            count += 1;
            self.letters.get(self.at + i) == Some(&c)
        });
        // The comment of "rem this" isn't in "remember"
        let is_word = text.chars().last().is_some_and(is_in_word);
        is_same && !(is_word && self.letters.get(self.at + count).copied().is_some_and(is_in_word))
    }

    fn push(&mut self, token: Token, place: Place, depth: u32) {
        self.spots.push(Spot { token, place, end: self.place(), depth });
    }

    fn cut(&mut self) -> Result<(), Problem> {
        let language = self.language;
        let cares = language.has_lines || language.has_indents;
        // Open brackets, and how many of them make a line go on
        let (mut depth, mut joined) = (0u32, 0u32);
        let mut is_new_line = true;
        while self.at < self.letters.len() {
            let c = self.letters[self.at];
            let place = self.place();
            if c == '\n' {
                if cares && joined == 0 && !is_new_line {
                    self.push(Token::Line, place, depth);
                    is_new_line = true;
                }
                self.step(1);
                continue;
            }
            if c.is_whitespace() {
                self.step(1);
                continue;
            }
            if language.comments.iter().any(|start| self.sees(start)) {
                while self.at < self.letters.len() && self.letters[self.at] != '\n' {
                    self.step(1);
                }
                continue;
            }
            if let Some((start, end)) = language.long_comments.iter().find(|(start, _)| self.sees(start)) {
                self.step(start.chars().count());
                while self.at < self.letters.len() && !self.sees(end) {
                    self.step(1);
                }
                if self.at == self.letters.len() {
                    return Err(Problem::new(place, format!("This comment never ends. Put `{end}` behind it")));
                }
                self.step(end.chars().count());
                continue;
            }
            if is_new_line && language.has_indents {
                self.indent(depth)?;
            }
            is_new_line = false;

            if language.quotes.contains(&c) {
                let text = self.text(c)?;
                self.push(Token::Text(text), place, depth);
            } else if c.is_ascii_digit() {
                let number = self.number()?;
                self.push(Token::Number(number), place, depth);
            } else if is_letter(c) {
                let length = self.letters[self.at..].iter().take_while(|c| is_in_word(**c)).count();
                let word: Name = self.letters[self.at..self.at + length].iter().collect::<String>().into();
                self.step(length);
                let token = if language.words.contains(&word) { Token::Word(word) } else { Token::Name(word) };
                self.push(token, place, depth);
            } else if let Some(sign) = language.signs.iter().find(|sign| self.sees(sign)) {
                self.step(sign.chars().count());
                if let "}" | ")" | "]" = &**sign {
                    depth = depth.saturating_sub(1);
                }
                self.push(Token::Sign(sign.clone()), place, depth);
                if let "{" | "(" | "[" = &**sign {
                    depth += 1;
                }
                for (open, close) in &language.joins {
                    if sign.chars().eq([*open]) {
                        joined += 1;
                    } else if sign.chars().eq([*close]) {
                        joined = joined.saturating_sub(1);
                    }
                }
            } else {
                return Err(Problem::new(place, format!("`{c}` means nothing in {}", language.name)));
            }
        }
        let place = self.place();
        if cares && !is_new_line {
            self.push(Token::Line, place, depth);
        }
        for _ in 1..self.indents.len() {
            self.push(Token::Dedent, place, depth);
        }
        self.push(Token::End, place, 0);
        Ok(())
    }

    /// At the first word of a line: is it further in than the one above it?
    fn indent(&mut self, depth: u32) -> Result<(), Problem> {
        let start = self.at - (self.col as usize - 1);
        let spaces: String = self.letters[start..self.at].iter().take_while(|c| c.is_whitespace()).collect();
        let place = self.place();
        let current = self.indents.last().unwrap();
        if spaces == *current {
            return Ok(());
        }
        if spaces.starts_with(current.as_str()) {
            self.indents.push(spaces);
            self.push(Token::Indent, place, depth);
            return Ok(());
        }
        while self.indents.last().unwrap().len() > spaces.len() {
            self.indents.pop();
            self.push(Token::Dedent, place, depth);
        }
        if *self.indents.last().unwrap() != spaces {
            return Err(Problem::new(place, "The spaces in front of this line are not the same as those of any line above it"));
        }
        Ok(())
    }

    fn text(&mut self, quote: char) -> Result<Name, Problem> {
        let start = self.place();
        self.step(1);
        let mut text = String::new();
        loop {
            match self.letters.get(self.at) {
                None | Some('\n') => return Err(Problem::new(start, format!("This text never ends. Put a `{quote}` behind it"))),
                Some(c) if *c == quote => {
                    self.step(1);
                    return Ok(text.into());
                }
                Some('\\') => {
                    let place = self.place();
                    let next = self.letters.get(self.at + 1).copied().unwrap_or('\n');
                    text.push(match next {
                        'n' => '\n',
                        't' => '\t',
                        '\\' => '\\',
                        c if self.language.quotes.contains(&c) => c,
                        _ => return Err(Problem::new(place, format!("After a `\\` in a text comes `n` for a new line, `t` for a tab, `\\` or `{quote}`"))),
                    });
                    self.step(2);
                }
                Some(c) => {
                    text.push(*c);
                    self.step(1);
                }
            }
        }
    }

    fn number(&mut self) -> Result<Name, Problem> {
        let place = self.place();
        let rest = &self.letters[self.at..];
        let digits = |from: usize| rest[from..].iter().take_while(|c| c.is_ascii_digit()).count();
        let mut length = digits(0);
        if rest.get(length) == Some(&'.') && rest.get(length + 1).is_some_and(char::is_ascii_digit) {
            length += 1 + digits(length + 1);
        }
        if rest.get(length).copied().is_some_and(is_in_word) {
            return Err(Problem::new(place, "A name can't start with a number, and a number can't have letters in it"));
        }
        let number = rest[..length].iter().collect::<String>().into();
        self.step(length);
        Ok(number)
    }
}
