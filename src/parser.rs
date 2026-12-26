//! Parser: makes a tree of the words of a program, by trying the looks of the
//! language. When several fit, the longest one wins: `x ( 1 )` is a call and not
//! only the name x.
//!
//! What was found at a place is remembered, so trying another look there costs
//! nothing. And when nothing fits, the place where the best try got stuck is what
//! the message is about.

use std::collections::HashMap;
use std::rc::Rc;

use crate::language::{Language, Look, Part, Place, Problem};
use crate::lexer::{Spot, Token};
use crate::pieces::{self, Kind, LEVELS};
use crate::text::closest;
use crate::wasm::Name;

/// How deep things can be inside each other, so that no program can break the compiler
const MAX_NESTED: u32 = 100;
/// 1 + 1 + 1 + … is also deep in the tree, but costs less
const MAX_DEPTH: u32 = 1000;
/// Places to try for the end of a value, see ``values_at``
const MAX_TRIES: usize = 50;

/// A piece of a program. Besides those of the language there are "number",
/// "text", "variable name" and "negative".
#[derive(Debug)]
pub struct Node {
    pub kind: &'static str,
    pub place: Place,
    /// What is in the holes of its look
    pub kids: Vec<(&'static str, Kid)>,
    depth: u32,
}

#[derive(Clone, Debug)]
pub enum Kid {
    Node(Rc<Node>),
    Nodes(Rc<[Rc<Node>]>),
    Name(Name, Place),
}

type Kids = Vec<(&'static str, Kid)>;

impl Node {
    fn new(kind: &'static str, place: Place, kids: Kids) -> Rc<Node> {
        let deepest = kids.iter().map(|(_, kid)| match kid {
            Kid::Node(node) => node.depth,
            Kid::Nodes(nodes) => nodes.iter().map(|node| node.depth).max().unwrap_or(0),
            Kid::Name(..) => 0,
        }).max();
        Rc::new(Node { kind, place, kids, depth: deepest.unwrap_or(0) + 1 })
    }

    fn kid(&self, hole: &str) -> Option<&Kid> {
        self.kids.iter().find(|(own, _)| *own == hole).map(|(_, kid)| kid)
    }

    pub fn node(&self, hole: &str) -> Option<&Rc<Node>> {
        match self.kid(hole) { Some(Kid::Node(node)) => Some(node), _ => None }
    }

    pub fn nodes(&self, hole: &str) -> &[Rc<Node>] {
        match self.kid(hole) { Some(Kid::Nodes(nodes)) => nodes, _ => &[] }
    }

    pub fn has(&self, hole: &str) -> bool {
        self.kid(hole).is_some()
    }

    pub fn name(&self) -> (&Name, Place) {
        match self.kid("name") { Some(Kid::Name(name, place)) => (name, *place), _ => unreachable!("{}", self.kind) }
    }

    /// The name of the file of an import
    pub fn file(&self) -> (&Name, Place) {
        match self.kid("file") { Some(Kid::Name(name, place)) => (name, *place), _ => unreachable!("{}", self.kind) }
    }

    /// Where one of these kinds is in here, when there is one
    pub fn find(&self, kinds: &[&str]) -> Option<Place> {
        if kinds.contains(&self.kind) {
            return Some(self.place);
        }
        self.kids.iter().find_map(|(_, kid)| match kid {
            Kid::Node(node) => node.find(kinds),
            Kid::Nodes(nodes) => nodes.iter().find_map(|node| node.find(kinds)),
            Kid::Name(..) => None,
        })
    }

    /// How many nodes there are in here
    pub fn count(&self) -> usize {
        1 + self.kids.iter().map(|(_, kid)| match kid {
            Kid::Node(node) => node.count(),
            Kid::Nodes(nodes) => nodes.iter().map(|node| node.count()).sum(),
            Kid::Name(..) => 0,
        }).sum::<usize>()
    }
}

/// What would have fitted at the place where it got stuck
#[derive(Clone, PartialEq)]
enum Wanted { Part(Part), Statement }

type Found = Option<(Rc<Node>, usize)>;

const FULL: u8 = 0;
const NOT: u8 = 2;
/// For `size of <value>`, where + 1 behind it isn't a part of the value
const TIGHT: u8 = 6;
const POWER: u8 = 7;
const CHAIN: u8 = 8;
const NO_LIMIT: usize = usize::MAX;

pub struct Parser<'a> {
    language: &'a Language,
    spots: &'a [Spot],
    /// Which looks to try for what, as places in language.looks
    statements: Vec<usize>,
    /// Statements without their ending, for the holes of a `for`
    shorts: Vec<usize>,
    /// Those that start with a value, like <list> [ <place> ], and the others
    first: Vec<usize>,
    behind: Vec<usize>,
    operators: Vec<usize>,
    values: HashMap<(usize, u8, usize), Found>,
    known: HashMap<usize, Found>,
    /// Where the statements start that aren't done yet
    trying: Vec<usize>,
    blocks: HashMap<usize, Option<(Rc<[Rc<Node>]>, usize)>>,
    /// Where the best try got stuck, and what it wanted there
    farthest: usize,
    wanted: Vec<(Wanted, Option<usize>)>,
    nested: u32,
    broken: Option<Problem>,
}

pub fn parse(language: &Language, spots: &[Spot]) -> Result<Vec<Rc<Node>>, Problem> {
    let starts_with_value = |look: &Look| matches!(look.parts[0], Part::Hole(hole) if pieces::is_value(hole));
    let some = |fits: &dyn Fn(&Look) -> bool| -> Vec<usize> {
        language.looks.iter().enumerate().filter(|(_, look)| fits(look)).map(|(i, _)| i).collect()
    };
    let mut parser = Parser {
        language, spots,
        statements: some(&|look| matches!(look.piece.kind, Kind::Statement | Kind::Top) && !look.is_short),
        shorts: some(&|look| look.is_short),
        first: some(&|look| look.piece.kind == Kind::Value && !starts_with_value(look)),
        behind: some(&|look| look.piece.kind == Kind::Value && starts_with_value(look)),
        operators: some(&|look| look.piece.kind == Kind::Operator),
        values: HashMap::new(), known: HashMap::new(), trying: vec![], blocks: HashMap::new(), farthest: 0, wanted: vec![], nested: 0, broken: None,
    };
    match parser.code(0, &[]) {
        Some((nodes, end)) if spots[end].token == Token::End => Ok(nodes),
        found => {
            if let Some((_, end)) = found {
                parser.stuck(end, NO_LIMIT, Wanted::Statement, None);
            }
            Err(parser.problem())
        }
    }
}

impl<'a> Parser<'a> {
    fn token(&self, at: usize, limit: usize) -> &'a Token {
        if at >= limit { &Token::End } else { &self.spots[at.min(self.spots.len() - 1)].token }
    }

    fn place(&self, at: usize) -> Place {
        self.spots[at.min(self.spots.len() - 1)].place
    }

    fn stuck(&mut self, at: usize, limit: usize, wanted: Wanted, look: Option<usize>) {
        if at >= limit || at < self.farthest || self.broken.is_some() {
            return;
        }
        if at > self.farthest {
            self.farthest = at;
            self.wanted.clear();
        }
        match self.wanted.iter_mut().find(|(own, _)| *own == wanted) {
            Some((_, known)) => *known = known.or(look),
            None => self.wanted.push((wanted, look)),
        }
    }

    fn is_part(&self, part: &Part, at: usize, limit: usize) -> bool {
        match (part, self.token(at, limit)) {
            (Part::Word(wanted), Token::Word(found)) | (Part::Sign(wanted), Token::Sign(found)) => wanted == found,
            _ => false,
        }
    }

    fn are_parts(&self, parts: &[Part], at: usize, limit: usize) -> bool {
        parts.iter().enumerate().all(|(i, part)| self.is_part(part, at + i, limit))
    }

    /// Goes one level deeper, unless that is too deep.
    fn deeper<T>(&mut self, at: usize, body: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        if self.nested >= MAX_NESTED && self.broken.is_none() {
            self.broken = Some(Problem::new(self.place(at), "There are too many things inside each other here. Split this up"));
        }
        if self.broken.is_some() {
            return None;
        }
        self.nested += 1;
        let found = body(self);
        self.nested -= 1;
        found
    }

    fn make(&mut self, kind: &'static str, at: usize, kids: Kids) -> Rc<Node> {
        let node = Node::new(kind, self.place(at), kids);
        if node.depth > MAX_DEPTH && self.broken.is_none() {
            self.broken = Some(Problem::new(node.place, "This is too long for one statement. Split it up with variables"));
        }
        node
    }

    // Statements

    fn skip_lines(&self, mut at: usize) -> usize {
        while *self.token(at, NO_LIMIT) == Token::Line {
            at += 1;
        }
        at
    }

    /// Statements, up to one of these or to where nothing can come any more
    fn code(&mut self, at: usize, stops: &[&[Part]]) -> Option<(Vec<Rc<Node>>, usize)> {
        let (mut nodes, mut at) = (vec![], at);
        loop {
            at = self.skip_lines(at);
            let is_done = matches!(self.token(at, NO_LIMIT), Token::End | Token::Dedent);
            if is_done || stops.iter().any(|stop| self.are_parts(stop, at, NO_LIMIT)) {
                return Some((nodes, at));
            }
            let (node, end) = self.statement(at)?;
            nodes.push(node);
            at = end;
        }
    }

    fn statement(&mut self, at: usize) -> Found {
        if let Some(found) = self.known.get(&at) {
            return found.clone();
        }
        let found = self.deeper(at, |to| {
            let mut best: Option<(&'static str, Kids, usize)> = None;
            to.trying.push(at);
            for i in 0..to.statements.len() {
                let look = to.statements[i];
                let piece = to.language.looks[look].piece.name;
                let mut kids = vec![];
                let mut end = to.parts(look, 0, at, NO_LIMIT, &mut kids);
                if piece == "if" {
                    end = end.and_then(|end| to.behind_if(end, &mut kids));
                }
                if let Some(end) = end {
                    if best.as_ref().is_none_or(|(_, _, longest)| end > *longest) {
                        best = Some((piece, kids, end));
                    }
                }
            }
            to.trying.pop();
            if best.is_none() {
                to.stuck(at, NO_LIMIT, Wanted::Statement, None);
            }
            best.map(|(kind, kids, end)| (to.make(kind, at, kids), end))
        });
        self.known.insert(at, found.clone());
        found
    }

    /// The statements that fit in a `<start>` or an `<after>`, the longest first
    fn short(&mut self, at: usize, limit: usize, is_start: bool) -> Vec<(Rc<Node>, usize)> {
        let mut found: Vec<(Rc<Node>, usize)> = vec![];
        for i in 0..self.shorts.len() {
            let look = self.shorts[i];
            let piece = self.language.looks[look].piece.name;
            let mut kids = vec![];
            // A variable that is made after every round is gone again right away
            if piece == "variable" && !is_start {
                continue;
            }
            if let Some(end) = self.parts(look, 0, at, limit, &mut kids) {
                found.push((self.make(piece, at, kids), end));
            }
        }
        // When two are as long, the first one of the table stays first
        found.sort_by_key(|(_, end)| std::cmp::Reverse(*end));
        found
    }

    /// The `else if`s, the `else` and the `end if`
    fn behind_if(&mut self, at: usize, kids: &mut Kids) -> Option<usize> {
        let (mut at, mut others) = (at, vec![]);
        while let Some((node, end)) = self.one_of("else if", self.skip_lines(at)) {
            others.push(node);
            at = end;
        }
        if let Some((node, end)) = self.one_of("else", self.skip_lines(at)) {
            kids.push(("else", Kid::Nodes(node.nodes("block").into())));
            at = end;
        }
        kids.push(("else if", Kid::Nodes(others.into())));
        if self.language.has("end if") {
            at = self.one_of("end if", self.skip_lines(at))?.1;
        }
        Some(at)
    }

    fn one_of(&mut self, piece: &'static str, at: usize) -> Found {
        for look in 0..self.language.looks.len() {
            if self.language.looks[look].piece.name != piece {
                continue;
            }
            let mut kids = vec![];
            if let Some(end) = self.parts(look, 0, at, NO_LIMIT, &mut kids) {
                return Some((self.make(piece, at, kids), end));
            }
        }
        None
    }

    fn block(&mut self, at: usize) -> Option<(Rc<[Rc<Node>]>, usize)> {
        if let Some(found) = self.blocks.get(&at) {
            return found.clone();
        }
        let found = self.one_of("block", at).map(|(node, end)| (node.nodes("block").into(), end));
        self.blocks.insert(at, found.clone());
        found
    }

    // Looks

    /// Fill the holes of a look from part i on. Returns where it ends.
    fn parts(&mut self, look: usize, i: usize, at: usize, limit: usize, kids: &mut Kids) -> Option<usize> {
        let language = self.language;
        let own = &language.looks[look];
        let Some(part) = own.parts.get(i) else { return Some(at) };
        let is_begun = own.parts[..i].iter().any(|part| !matches!(part, Part::Hole(_)));
        // A name can always be only a name, so nobody has to know that a call was tried
        let is_shown = is_begun || (i > 0 && own.piece.kind != Kind::Value) || ["block", "end if"].contains(&own.piece.name);
        let hole = match part {
            Part::Hole(hole) => *hole,
            literal => {
                if self.is_part(literal, at, limit) {
                    return self.parts(look, i + 1, at + 1, limit, kids);
                }
                if is_shown {
                    self.stuck(at, limit, Wanted::Part(literal.clone()), is_begun.then_some(look));
                }
                return None;
            }
        };
        // A block only looks like code from here on
        let key = if pieces::is_code(hole) { "block" } else { hole };
        let mut go_on = |to: &mut Self, kid: Option<Kid>, end: usize| {
            let count = kids.len();
            kids.extend(kid.map(|kid| (key, kid)));
            let done = to.parts(look, i + 1, end, limit, kids);
            if done.is_none() {
                kids.truncate(count);
            }
            done
        };
        match hole {
            "line" => {
                let token = self.token(at, limit);
                let is_closed = language.closers.iter().any(|part| self.is_part(part, at, limit));
                if *token == Token::Line {
                    return go_on(self, None, at + 1);
                }
                if is_closed || matches!(token, Token::End | Token::Dedent) {
                    return go_on(self, None, at);
                }
            }
            "name" => {
                if let Token::Name(name) = self.token(at, limit) {
                    let done = go_on(self, Some(Kid::Name(name.clone(), self.place(at))), at + 1);
                    if done.is_some() || !["increase", "decrease"].contains(&own.piece.name) {
                        return done;
                    }
                    // Those also work for `ship.gold` and `list[0]`
                    let (node, end) = self.value(at, CHAIN, limit)?;
                    let can_change = ["item", "get field"].contains(&node.kind);
                    return if can_change { go_on(self, Some(Kid::Node(node)), end) } else { None };
                }
            }
            "type" => {
                if let Some((node, end)) = self.a_type(at, limit) {
                    return go_on(self, Some(Kid::Node(node)), end);
                }
            }
            "params" | "values" | "types" => {
                let (nodes, end) = self.several(hole, at, limit);
                return go_on(self, Some(Kid::Nodes(nodes.into())), end);
            }
            // The name of a file has to be known before the program runs
            "file" if own.piece.name == "import" => {
                if let Some((name, end)) = self.file_name(at, limit) {
                    return go_on(self, Some(Kid::Name(name, self.place(at))), end);
                }
            }
            "fields" => {
                let (nodes, end) = self.fields(at, limit)?;
                return go_on(self, Some(Kid::Nodes(nodes.into())), end);
            }
            "block" => {
                let (nodes, end) = self.block(at)?;
                return go_on(self, Some(Kid::Nodes(nodes)), end);
            }
            "code" => {
                let own_stop = own.literals(i + 1);
                let stops: Vec<&[Part]> = if own_stop.is_empty() {
                    ["else if", "else", "end if"].iter().flat_map(|piece| language.looks_of(piece)).map(|look| look.literals(0)).collect()
                } else {
                    vec![own_stop]
                };
                let (nodes, end) = self.code(at, &stops)?;
                return go_on(self, Some(Kid::Nodes(nodes.into())), end);
            }
            "start" | "after" => {
                for (node, end) in self.short(at, limit, hole == "start") {
                    if let Some(done) = go_on(self, Some(Kid::Node(node)), end) {
                        return Some(done);
                    }
                }
            }
            "indented" => {
                if (self.token(at, limit), self.token(at + 1, limit)) == (&Token::Line, &Token::Indent) {
                    let (nodes, end) = self.code(at + 2, &[])?;
                    if *self.token(end, limit) == Token::Dedent {
                        return go_on(self, Some(Kid::Nodes(nodes.into())), end + 1);
                    }
                }
            }
            _ => {
                let is_last = i + 1 == own.parts.len();
                let level = if own.piece.kind == Kind::Value && is_last { TIGHT } else { FULL };
                return self.values_at(look, i, at, limit, level, go_on);
            }
        }
        if is_shown {
            self.stuck(at, limit, Wanted::Part(part.clone()), is_begun.then_some(look));
        }
        None
    }

    /// The value for a hole. Usually that is the longest one that fits. But in
    /// `<list> [ <place> ] = <value>` the last `[` isn't a part of the list, so when
    /// the rest doesn't fit, try to end the value where the next part could start.
    fn values_at(&mut self, look: usize, i: usize, at: usize, limit: usize, level: u8,
        mut go_on: impl FnMut(&mut Self, Option<Kid>, usize) -> Option<usize>) -> Option<usize> {
        let Some((node, end)) = self.value(at, level, limit) else {
            if i > 0 {
                self.stuck(at, limit, Wanted::Part(Part::Hole("value")), Some(look));
            }
            return None;
        };
        let done = go_on(self, Some(Kid::Node(node)), end);
        if done.is_some() || self.broken.is_some() {
            return done;
        }
        let language = self.language;
        let next: Vec<&Part> = match language.looks[look].parts.get(i + 1) {
            Some(Part::Hole("block")) => language.looks_of("block").map(|look| &look.parts[0]).collect(),
            Some(part @ (Part::Word(_) | Part::Sign(_))) => vec![part],
            _ => return None,
        };
        let depth = self.spots[at].depth;
        let places: Vec<usize> = (at + 1..end).rev().filter(|&place| {
            self.spots[place].depth == depth && next.iter().any(|part| self.is_part(part, place, limit))
        }).take(MAX_TRIES).collect();
        places.into_iter().find_map(|place| match self.value(at, level, place) {
            Some((node, end)) if end == place => go_on(self, Some(Kid::Node(node)), end),
            _ => None,
        })
    }

    /// Parameters or values with a sign between them. It can also be none.
    fn several(&mut self, hole: &str, at: usize, limit: usize) -> (Vec<Rc<Node>>, usize) {
        let language = self.language;
        let between = language.looks_of("between").next().map(|look| &look.parts[0]);
        let (mut nodes, mut end) = (vec![], at);
        let mut next = at;
        loop {
            let found = match hole {
                "params" => self.param(next, limit),
                "types" => self.a_type(next, limit),
                _ => self.value(next, FULL, limit),
            };
            let Some((node, after)) = found else { return (nodes, end) };
            nodes.push(node);
            end = after;
            if !between.is_some_and(|part| self.is_part(part, end, limit)) {
                return (nodes, end);
            }
            next = end + 1;
        }
    }

    /// The things in a class. They end where nothing fits any more, or where the
    /// lines are less far in.
    fn fields(&mut self, at: usize, limit: usize) -> Option<(Vec<Rc<Node>>, usize)> {
        let is_indented = (self.token(at, limit), self.token(at + 1, limit)) == (&Token::Line, &Token::Indent);
        let (mut nodes, mut at) = (vec![], if is_indented { at + 2 } else { at });
        loop {
            at = self.skip_lines(at);
            if is_indented && *self.token(at, limit) == Token::Dedent {
                return Some((nodes, at + 1));
            }
            match self.one_of("field", at) {
                Some((node, end)) if end > at => {
                    nodes.push(node);
                    at = end;
                }
                _ if is_indented => return None,
                _ => return Some((nodes, at)),
            }
        }
    }

    /// tools, "tools", parts.tools or "parts/tools"
    fn file_name(&self, at: usize, limit: usize) -> Option<(Name, usize)> {
        match self.token(at, limit) {
            Token::Text(name) => Some((name.clone(), at + 1)),
            Token::Name(name) => {
                let (mut name, mut at) = (name.to_string(), at + 1);
                while let (Token::Sign(sign), Token::Name(next)) = (self.token(at, limit), self.token(at + 1, limit)) {
                    if &**sign != "." {
                        break;
                    }
                    name += &format!("/{next}");
                    at += 2;
                }
                Some((name.into(), at))
            }
            _ => None,
        }
    }

    fn param(&mut self, at: usize, limit: usize) -> Found {
        for look in 0..self.language.looks.len() {
            let mut kids = vec![];
            if self.language.looks[look].piece.name != "param" {
                continue;
            }
            if let Some(end) = self.parts(look, 0, at, limit, &mut kids) {
                return Some((self.make("param", at, kids), end));
            }
        }
        None
    }

    fn a_type(&mut self, at: usize, limit: usize) -> Found {
        self.deeper(at, |to| {
            let language = to.language;
            let types: Vec<usize> = (0..language.looks.len()).filter(|&look| language.looks[look].piece.kind == Kind::Type).collect();
            let is_behind = |look: &usize| language.looks[*look].parts[0] == Part::Hole("type");
            let mut best: Found = None;
            for &look in types.iter().filter(|look| !is_behind(look)) {
                let mut kids = vec![];
                if let Some(end) = to.parts(look, 0, at, limit, &mut kids) {
                    if best.as_ref().is_none_or(|(_, longest)| end > *longest) {
                        best = Some((to.make(language.looks[look].piece.name, at, kids), end));
                    }
                }
            }
            // Any other name can be a class
            if let (Token::Name(name), true, true) = (to.token(at, limit), best.is_none(), language.has("class")) {
                let name = Kid::Name(name.clone(), to.place(at));
                best = Some((to.make("class type", at, vec![("name", name)]), at + 1));
            }
            let (mut node, mut end) = best?;
            while let Some((kind, kids, after)) = types.iter().filter(|look| is_behind(look)).find_map(|&look| {
                let mut kids = vec![("type", Kid::Node(node.clone()))];
                to.parts(look, 1, end, limit, &mut kids).map(|end| (language.looks[look].piece.name, kids, end))
            }) {
                node = to.make(kind, at, kids);
                end = after;
                if to.broken.is_some() {
                    return None;
                }
            }
            Some((node, end))
        })
    }

    // Values

    fn value(&mut self, at: usize, level: u8, limit: usize) -> Found {
        let key = (at, level, limit);
        if let Some(found) = self.values.get(&key) {
            return found.clone();
        }
        let found = match level {
            FULL | TIGHT => self.deeper(at, |to| to.find_value(at, level, limit)),
            _ => self.find_value(at, level, limit),
        };
        self.values.insert(key, found.clone());
        found
    }

    fn find_value(&mut self, at: usize, level: u8, limit: usize) -> Found {
        let before = self.operator(at, limit).filter(|(kind, _)| ["minus", "not"].contains(kind));
        match (level, before) {
            // `not` as a word is for everything up to `and`, and ! only for what is right behind it
            (NOT, Some(("not", end))) if matches!(self.token(at, limit), Token::Word(_)) => {
                let (node, end) = self.deeper(at, |to| to.value(end, NOT, limit))?;
                Some((self.make("not", at, vec![("value", Kid::Node(node))]), end))
            }
            (TIGHT, Some((kind, end))) if kind == "minus" || matches!(self.token(at, limit), Token::Sign(_)) => {
                let (node, end) = self.value(end, TIGHT, limit)?;
                Some((self.make(if kind == "minus" { "negative" } else { "not" }, at, vec![("value", Kid::Node(node))]), end))
            }
            (NOT | TIGHT, _) => self.value(at, level + 1, limit),
            (POWER, _) => {
                let (left, end) = self.value(at, CHAIN, limit)?;
                let Some(("power", after)) = self.operator(end, limit) else { return Some((left, end)) };
                let Some((right, last)) = self.value(after, TIGHT, limit) else { return Some((left, end)) };
                Some((self.make("power", end, vec![("left", Kid::Node(left)), ("right", Kid::Node(right))]), last))
            }
            (CHAIN, _) => self.chain(at, limit),
            _ => {
                let own = LEVELS[if level > NOT { level as usize - 1 } else { level as usize }];
                let (mut left, mut end) = self.value(at, level + 1, limit)?;
                while let Some((kind, after)) = self.operator(end, limit).filter(|(kind, _)| own.contains(kind)) {
                    let Some((right, last)) = self.value(after, level + 1, limit) else { break };
                    left = self.make(kind, end, vec![("left", Kid::Node(left)), ("right", Kid::Node(right))]);
                    end = last;
                    if self.broken.is_some() {
                        return None;
                    }
                }
                Some((left, end))
            }
        }
    }

    /// The longest operator here, so `is not` is never only `is`. When two look
    /// the same, like a word for both `minus` and `not`, the first one counts.
    fn operator(&self, at: usize, limit: usize) -> Option<(&'static str, usize)> {
        let mut best: Option<(&'static str, usize)> = None;
        for &look in &self.operators {
            let look = &self.language.looks[look];
            let end = at + look.parts.len();
            if best.is_none_or(|(_, longest)| end > longest) && self.are_parts(&look.parts, at, limit) {
                best = Some((look.piece.name, end));
            }
        }
        best
    }

    /// One thing, with everything that is stuck to it: grid[1][2]
    fn chain(&mut self, at: usize, limit: usize) -> Found {
        let mut best: Found = match self.token(at, limit) {
            Token::Name(name) => Some((self.make("variable name", at, vec![("name", Kid::Name(name.clone(), self.place(at)))]), at + 1)),
            Token::Number(number) => Some((self.make("number", at, vec![("name", Kid::Name(number.clone(), self.place(at)))]), at + 1)),
            Token::Text(text) => Some((self.make("text", at, vec![("name", Kid::Name(text.clone(), self.place(at)))]), at + 1)),
            _ => None,
        };
        for i in 0..self.first.len() {
            let look = self.first[i];
            let mut kids = vec![];
            if let Some(end) = self.parts(look, 0, at, limit, &mut kids) {
                if best.as_ref().is_none_or(|(_, longest)| end > *longest) {
                    best = Some((self.make(self.language.looks[look].piece.name, at, kids), end));
                }
            }
        }
        let Some((mut node, mut end)) = best else {
            if !self.known.contains_key(&at) && !self.trying.contains(&at) {
                self.stuck(at, limit, Wanted::Part(Part::Hole("value")), None);
            }
            return None;
        };
        loop {
            let mut next: Option<(&'static str, Kids, usize)> = None;
            for i in 0..self.behind.len() {
                let look = self.behind[i];
                let own = &self.language.looks[look];
                let Part::Hole(hole) = own.parts[0] else { unreachable!() };
                let mut kids = vec![(hole, Kid::Node(node.clone()))];
                if let Some(after) = self.parts(look, 1, end, limit, &mut kids) {
                    if next.as_ref().is_none_or(|(_, _, longest)| after > *longest) {
                        next = Some((own.piece.name, kids, after));
                    }
                }
            }
            let Some((kind, kids, after)) = next else { return Some((node, end)) };
            node = self.make(kind, end, kids);
            end = after;
            if self.broken.is_some() {
                return None;
            }
        }
    }

    // When it doesn't fit

    /// What can be in a `<start>` or an `<after>`, for messages
    fn short_example(&self) -> String {
        let looks: Vec<&Look> = self.shorts.iter().map(|&look| &self.language.looks[look]).collect();
        let best = ["set", "change", "increase"].iter().find_map(|piece| looks.iter().find(|look| look.piece.name == *piece));
        best.or(looks.first()).map_or("a statement".into(), |look| format!("something like `{}`", look.text))
    }

    fn problem(&mut self) -> Problem {
        if let Some(problem) = self.broken.take() {
            return problem;
        }
        let language = self.language;
        let at = self.farthest;
        let spot = &self.spots[at];
        let before = at.checked_sub(1).map(|before| &self.spots[before]);

        // Is it a word that is almost right? That can be one that was needed here,
        // or the first one of this statement
        let fitting: Vec<String> = self.wanted.iter().filter_map(|(wanted, _)| match wanted {
            Wanted::Part(Part::Word(word)) => Some(word.to_string()),
            _ => None,
        }).collect();
        let is_free = self.wanted.iter().any(|(wanted, _)| matches!(wanted, Wanted::Statement | Wanted::Part(Part::Hole("type"))));
        let words = || language.words.iter().map(|word| word.to_string()).collect::<Vec<_>>();
        let first = before.filter(|_| self.known.contains_key(&(at - 1)));
        for (spot, options) in [(Some(spot), if is_free { words() } else { fitting }), (first, words())] {
            let Some(Spot { token: Token::Name(name), place, .. }) = spot else { continue };
            // A name of one letter is hardly ever a mistake
            if let Some(close) = closest(name, options).filter(|_| name.chars().nth(1).is_some()) {
                return Problem::new(*place, format!("`{name}` means nothing here. Did you mean `{close}`?"));
            }
        }

        let found = match &spot.token {
            Token::Word(text) | Token::Sign(text) | Token::Name(text) | Token::Number(text) => format!("`{text}`"),
            Token::Text(_) => "a text".into(),
            Token::Line => "the end of the line".into(),
            Token::Indent => "a line that is further in".into(),
            Token::Dedent => "a line that is less far in".into(),
            Token::End => "the end of the file".into(),
        };
        let wants_name = self.wanted.iter().any(|(wanted, _)| *wanted == Wanted::Part(Part::Hole("name")));
        if let (Token::Word(word), true) = (&spot.token, wants_name) {
            return Problem::new(spot.place, format!("`{word}` is a word of {} itself, so nothing else can have that name", language.name));
        }
        let mut names: Vec<String> = vec![];
        for (wanted, _) in &self.wanted {
            names.extend(match wanted {
                Wanted::Statement => None,
                Wanted::Part(Part::Word(text) | Part::Sign(text)) => Some(format!("`{text}`")),
                Wanted::Part(Part::Hole(hole)) => Some(match *hole {
                    "name" => "a name".into(),
                    "type" => "a type".into(),
                    "line" => "the end of the line".into(),
                    "indented" => "a line below this that is further in".into(),
                    "start" | "after" => self.short_example(),
                    "file" if self.wanted.iter().any(|(own, look)| own == wanted && look.is_some_and(|look| language.looks[look].piece.name == "import")) => {
                        "the name of a file".into()
                    }
                    _ => "a value".into(),
                }),
            });
        }
        names.dedup();
        if names.is_empty() && spot.token == Token::Indent {
            return Problem::new(spot.place, "This line is further in than the one above it, and nothing needs that");
        }
        if names.is_empty() {
            return Problem::new(spot.place, format!("Nothing in {} starts with {found}", language.name));
        }
        // A missing ; belongs at the end of the line above
        let place = match before {
            Some(before) if before.end.line < spot.place.line || matches!(spot.token, Token::Line | Token::End | Token::Dedent) => before.end,
            _ => spot.place,
        };
        let last = names.pop().unwrap();
        let wanted = if names.is_empty() { last } else if names.len() > 3 { "something else".into() } else { format!("{} or {last}", names.join(", ")) };
        let looks: Vec<usize> = self.wanted.iter().filter_map(|(_, look)| *look).collect();
        let hint = match looks[..] {
            [look] | [look, ..] if looks.iter().all(|other| *other == look) => {
                let look = &language.looks[look];
                if look.piece.name == "block" { String::new() } else { format!(". `{}` looks like: {}", look.piece.name, look.text) }
            }
            _ => String::new(),
        };
        Problem::new(place, format!("Expected {wanted} but found {found}{hint}"))
    }
}
