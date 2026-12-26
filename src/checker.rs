//! Checker: finds out what every name and every type is, and says what doesn't
//! fit. It gives back the program in a simpler form for writer.rs, where every
//! language is the same.
//!
//! A language doesn't need types in its functions. Then a function is checked
//! again for each combination of types that it is called with, and the program
//! gets a copy of it for each. What a function gives back can be known only after
//! checking it, also when it calls itself. So when someone needed that too early,
//! all of it is checked once more, with what was learned.

use std::collections::HashMap;
use std::rc::Rc;

use crate::language::{Language, Part, Place, Problem};
use crate::parser::Node;
use crate::text::closest;
use crate::wasm::{Name, Wasm};

/// Copies of functions in one program, and lists in lists
const MAX_COPIES: usize = 2000;
const MAX_LISTS: usize = 16;
const MAX_ROUNDS: usize = 100;
/// Errors to show at once
const MAX_PROBLEMS: usize = 20;

/// The place of a type in ``Types``
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Type(usize);

pub const WHOLE: Type = Type(0);
pub const DECIMAL: Type = Type(1);
pub const TEXT: Type = Type(2);
pub const TRUTH: Type = Type(3);
pub const NOTHING: Type = Type(4);
/// There was a mistake, or it isn't known yet. Everything fits with this one, so
/// that one mistake doesn't give ten messages
const UNKNOWN: Type = Type(5);

#[derive(Clone, Copy)]
enum Shape {
    Simple,
    List(Type),
    /// The items of an empty list, until something is put in there
    Open,
    Same(Type),
}

pub struct Types(Vec<Shape>);

impl Types {
    fn new() -> Types {
        Types(vec![Shape::Simple; 6])
    }

    /// Nobody put anything in the lists that are still open, so any type will do.
    fn close(&mut self) {
        for shape in &mut self.0 {
            if let Shape::Open = shape {
                *shape = Shape::Same(WHOLE);
            }
        }
    }

    fn add(&mut self, shape: Shape) -> Type {
        self.0.push(shape);
        Type(self.0.len() - 1)
    }

    fn list(&mut self, item: Type) -> Type {
        self.add(Shape::List(item))
    }

    fn real(&self, mut ty: Type) -> Type {
        while let Shape::Same(other) = self.0[ty.0] {
            ty = other;
        }
        ty
    }

    /// The type of the items, when it is a list
    pub fn item(&self, ty: Type) -> Option<Type> {
        match self.0[self.real(ty).0] { Shape::List(item) => Some(self.real(item)), _ => None }
    }

    fn is_open(&self, ty: Type) -> bool {
        matches!(self.0[self.real(ty).0], Shape::Open)
    }

    pub fn is_text(&self, ty: Type) -> bool {
        self.real(ty) == TEXT
    }

    pub fn is_address(&self, ty: Type) -> bool {
        self.is_text(ty) || self.item(ty).is_some()
    }

    pub fn wasm(&self, ty: Type) -> Wasm {
        match self.real(ty) {
            WHOLE => Wasm::I64,
            DECIMAL => Wasm::F64,
            _ => Wasm::I32,
        }
    }

    pub fn size(&self, ty: Type) -> u32 {
        if self.wasm(ty) == Wasm::I32 { 4 } else { 8 }
    }

    /// Makes two types the same, when they can be.
    fn unify(&mut self, a: Type, b: Type) -> bool {
        let (a, b) = (self.real(a), self.real(b));
        if a == b || a == UNKNOWN || b == UNKNOWN {
            return true;
        }
        match (self.0[a.0], self.0[b.0]) {
            (Shape::Open, _) if !self.has(b, a) => self.0[a.0] = Shape::Same(b),
            (_, Shape::Open) if !self.has(a, b) => self.0[b.0] = Shape::Same(a),
            (Shape::List(a), Shape::List(b)) => return self.unify(a, b),
            _ => return false,
        }
        true
    }

    fn has(&self, ty: Type, inside: Type) -> bool {
        let ty = self.real(ty);
        ty == inside || self.item(ty).is_some_and(|item| self.has(item, inside))
    }

    fn depth(&self, ty: Type) -> usize {
        self.item(ty).map_or(0, |item| 1 + self.depth(item))
    }

    /// For telling copies of a function apart
    pub fn key(&self, ty: Type) -> String {
        match self.item(ty) { Some(item) => format!("[{}]", self.key(item)), None => self.real(ty).0.to_string() }
    }
}

pub type VarId = usize;

pub struct Var {
    pub name: Name,
    pub ty: Type,
    /// Outside of every function
    pub is_global: bool,
    is_constant: bool,
    place: Place,
}

pub struct Expr {
    pub what: What,
    pub ty: Type,
    pub place: Place,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op { Plus, Minus, Times, Divide, Rest, Power, Equal, NotEqual, Less, More, AtMost, AtLeast, And, Or }

pub enum What {
    Whole(i64),
    Decimal(f64),
    Text(Name),
    Truth(bool),
    Var(VarId),
    Binary(Op, Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Negative(Box<Expr>),
    /// A copy of a function, by its place in ``Program::functions``
    Call(usize, Vec<Expr>),
    List(Vec<Expr>),
    Item(Box<Expr>, Box<Expr>),
    Length(Box<Expr>),
    /// What someone types, after showing a question
    Answer(Option<Box<Expr>>),
    /// Into the type of the whole expression
    Convert(Box<Expr>),
    /// Drop the decimals of a number that stays a decimal
    Cut(Box<Expr>),
    Broken,
}

pub enum Do {
    Set(VarId, Expr),
    Show(Vec<Expr>),
    If(Vec<(Expr, Vec<Do>)>, Vec<Do>),
    While(Expr, Vec<Do>),
    /// Repeats the first part as long as the value is yes, and does the last part
    /// after every round, also after a `skip`
    For(Expr, Vec<Do>, Vec<Do>),
    Repeat(Expr, Vec<Do>),
    Count { var: VarId, from: Expr, to: Expr, step: Option<Expr>, has_last: bool, body: Vec<Do> },
    Each { var: VarId, list: Expr, body: Vec<Do> },
    Stop,
    Skip,
    Add { list: Expr, value: Expr },
    Remove { list: Expr, place: Expr },
    SetItem { list: Expr, place: Expr, value: Expr },
    Return(Option<Expr>),
    Run(Expr),
}

/// A function, for one combination of types
pub struct Function {
    pub name: Name,
    pub params: Vec<VarId>,
    pub reward: Type,
    pub body: Vec<Do>,
}

pub struct Program {
    pub types: Types,
    pub vars: Vec<Var>,
    pub functions: Vec<Function>,
    pub main: Vec<Do>,
}

struct Copy {
    key: String,
    node: Rc<Node>,
    /// What it gives back, once that is known
    reward: Option<Type>,
    is_declared: bool,
    is_done: bool,
    params: Vec<VarId>,
    body: Vec<Do>,
}

/// The function that is being checked, or None for the program itself
struct Now {
    copy: Option<usize>,
    /// The names in each block that is open
    scopes: Vec<HashMap<Name, VarId>>,
    loops: usize,
    /// It gives something back that isn't known yet
    is_unsure: bool,
}

struct Checker<'a> {
    language: &'a Language,
    functions: HashMap<Name, Rc<Node>>,
    types: Types,
    vars: Vec<Var>,
    globals: HashMap<Name, VarId>,
    copies: Vec<Copy>,
    copy_of: HashMap<String, usize>,
    now: Now,
    /// What functions give back, from this round and those before it
    learned: HashMap<String, Type>,
    /// Someone needed something that wasn't known yet, and where
    unsure: Option<(Place, Name)>,
    has_learned: bool,
    problems: Vec<Problem>,
}

pub fn check(language: &Language, tree: &[Rc<Node>]) -> Result<Program, Vec<Problem>> {
    let mut functions: HashMap<Name, Rc<Node>> = HashMap::new();
    let mut problems = vec![];
    for node in tree.iter().filter(|node| node.kind == "function") {
        let (name, place) = node.name();
        if let Some(other) = functions.insert(name.clone(), node.clone()) {
            problems.push(Problem::new(place, format!("There already is a function `{name}`, on line {}", other.name().1.line)));
        }
    }
    let mut checker = Checker {
        language, functions, types: Types::new(), vars: vec![], globals: HashMap::new(), copies: vec![], copy_of: HashMap::new(),
        now: Now { copy: None, scopes: vec![], loops: 0, is_unsure: false }, learned: HashMap::new(), unsure: None, has_learned: false, problems: vec![],
    };
    for _ in 0..MAX_ROUNDS {
        let main = checker.round(tree);
        if checker.unsure.is_some() && checker.has_learned {
            continue; // now it can be known
        }
        if let Some((place, name)) = checker.unsure.take().filter(|_| checker.problems.is_empty()) {
            checker.problems.push(Problem::new(place, format!("I can't find out what `{name}` gives back, because it only depends on itself")));
        }
        problems.append(&mut checker.problems);
        if !problems.is_empty() {
            break;
        }
        let functions = checker.copies.into_iter().map(|copy| Function {
            name: copy.node.name().0.clone(), params: copy.params, reward: copy.reward.unwrap_or(NOTHING), body: copy.body,
        }).collect();
        checker.types.close();
        return Ok(Program { types: checker.types, vars: checker.vars, functions, main });
    }
    if problems.is_empty() {
        problems.push(Problem::new(Place::default(), "These functions depend on each other in a way that is too hard to follow"));
    }
    problems.sort_by_key(|problem| problem.place);
    // Copies of a function have the same mistakes
    problems.dedup_by_key(|problem| problem.place);
    problems.truncate(MAX_PROBLEMS);
    Err(problems)
}

fn operator(kind: &str) -> Op {
    match kind {
        "plus" => Op::Plus, "minus" => Op::Minus, "times" => Op::Times, "divide" => Op::Divide, "rest" => Op::Rest, "power" => Op::Power,
        "equal" => Op::Equal, "not equal" => Op::NotEqual, "less" => Op::Less, "more" => Op::More, "at most" => Op::AtMost,
        "at least" => Op::AtLeast, "and" => Op::And, "or" => Op::Or,
        _ => unreachable!("{kind}"),
    }
}

impl Checker<'_> {
    /// Check everything once, from the start.
    fn round(&mut self, tree: &[Rc<Node>]) -> Vec<Do> {
        self.vars.clear();
        self.globals.clear();
        self.copies.clear();
        self.copy_of.clear();
        self.problems.clear();
        self.unsure = None;
        self.has_learned = false;
        self.now = Now { copy: None, scopes: vec![], loops: 0, is_unsure: false };

        let has_program = self.language.has("program");
        let mut main = vec![];
        let mut body: Option<&Rc<Node>> = None;
        for node in tree.iter().filter(|node| node.kind != "function") {
            if node.kind == "program" {
                if body.replace(node).is_some() {
                    self.problem(node.place, format!("A program can only have one `{}`", self.look("program")));
                }
            } else if has_program && !["variable", "constant"].contains(&node.kind) {
                self.problem(node.place, format!("This has to be inside `{}`. Only functions and variables can be outside of it", self.look("program")));
            } else {
                self.statement(node, &mut main);
            }
        }
        if let Some(body) = body {
            main.extend(self.block(body.nodes("block")));
        } else if has_program {
            self.problem(Place::default(), format!("A program needs `{}` to start in", self.look("program")));
        }
        // A function that nobody calls can still have mistakes. Without the types
        // of its parameters nobody can tell
        let mut unused: Vec<Rc<Node>> = self.functions.values().filter(|node| {
            node.nodes("params").iter().all(|param| param.has("type")) && !self.copies.iter().any(|copy| copy.node.place == node.place)
        }).cloned().collect();
        unused.sort_by_key(|node| node.place);
        for node in unused {
            let types = node.nodes("params").iter().map(|param| self.a_type(param.node("type").unwrap())).collect();
            self.copy(&node, types);
        }
        main
    }

    fn problem(&mut self, place: Place, message: impl Into<String>) {
        self.problems.push(Problem::new(place, message));
    }

    /// The words of a piece, like `set sail`
    fn look(&self, piece: &str) -> String {
        self.language.looks_of(piece).next().map_or(piece.into(), |look| words(look.literals(0)))
    }

    /// What a type is called in messages
    fn name(&self, ty: Type) -> String {
        let ty = self.types.real(ty);
        self.own_name(ty).map(|name| format!("`{name}`")).unwrap_or_else(|| match ty {
            WHOLE => "a whole number".into(),
            DECIMAL if self.language.is_decimal => "a number".into(),
            DECIMAL => "a number with decimals".into(),
            TEXT => "a text".into(),
            TRUTH if self.language.has("yes") => format!("`{}` or `{}`", self.look("yes"), self.look("no")),
            TRUTH => "yes or no".into(),
            NOTHING => "nothing".into(),
            _ => match self.types.item(ty) {
                Some(item) if self.types.is_open(item) => "an empty list".into(),
                Some(item) => format!("a list of {}", self.name(item).trim_start_matches("a ")),
                None => "something".into(),
            },
        })
    }

    /// The name that the language itself has for it
    fn own_name(&self, ty: Type) -> Option<String> {
        let ty = self.types.real(ty);
        if let Some(item) = self.types.item(ty) {
            let item = self.own_name(item)?;
            let look = self.language.looks_of("list type").next()?;
            return Some(look.text.replace("<type>", &item).replace(" [ ]", "[]").replace(" []", "[]"));
        }
        let piece = match ty { WHOLE => "whole type", DECIMAL => "decimal type", TEXT => "text type", TRUTH => "truth type", _ => return None };
        self.language.looks_of(piece).next().map(|look| look.text.clone())
    }

    fn a_type(&mut self, node: &Node) -> Type {
        match node.kind {
            "whole type" => WHOLE,
            "decimal type" => DECIMAL,
            "text type" => TEXT,
            "truth type" => TRUTH,
            _ => {
                let item = self.a_type(node.node("type").unwrap());
                self.types.list(item)
            }
        }
    }

    // Names

    fn find(&self, name: &str) -> Option<VarId> {
        self.now.scopes.iter().rev().chain([&self.globals]).find_map(|scope| scope.get(name)).copied()
    }

    /// Make a variable in the innermost block, or in the whole function.
    fn declare(&mut self, (name, place): (&Name, Place), ty: Type, is_constant: bool, in_function: bool) -> VarId {
        let id = self.vars.len();
        let is_main = self.now.copy.is_none();
        let is_global = self.now.scopes.is_empty() || (in_function && is_main);
        let scopes = &mut self.now.scopes;
        let innermost = scopes.len().saturating_sub(1);
        let scope = if is_global { &mut self.globals } else { &mut scopes[if in_function { 0 } else { innermost }] };
        if let Some(&other) = scope.get(name) {
            let line = self.vars[other].place.line;
            self.problem(place, format!("There already is something named `{name}` here, from line {line}"));
        } else {
            scope.insert(name.clone(), id);
        }
        self.vars.push(Var { name: name.clone(), ty, is_global, is_constant, place });
        id
    }

    fn existing(&mut self, (name, place): (&Name, Place)) -> Option<VarId> {
        let found = self.find(name);
        if found.is_none() {
            let names = self.now.scopes.iter().chain([&self.globals]).flat_map(|scope| scope.keys()).chain(&self.language.words).map(|name| name.to_string()).collect::<Vec<_>>();
            let hint = if self.functions.contains_key(name) { ". There is a function with that name".into() } else {
                closest(name, names).map_or(String::new(), |close| format!(". Did you mean `{close}`?"))
            };
            self.problem(place, format!("There is no variable `{name}`{hint}"));
        }
        found
    }

    // Statements

    fn block(&mut self, nodes: &[Rc<Node>]) -> Vec<Do> {
        self.now.scopes.push(HashMap::new());
        let mut body = vec![];
        for node in nodes {
            self.statement(node, &mut body);
        }
        self.now.scopes.pop();
        body
    }

    fn loop_block(&mut self, nodes: &[Rc<Node>]) -> Vec<Do> {
        self.now.loops += 1;
        let body = self.block(nodes);
        self.now.loops -= 1;
        body
    }

    /// A loop with a variable of its own
    fn loop_with(&mut self, node: &Node, ty: Type) -> (VarId, Vec<Do>) {
        self.now.scopes.push(HashMap::new());
        let ty = match node.node("type") {
            Some(own) => {
                let own = self.a_type(own);
                if self.types.real(ty) != own && !(ty == WHOLE && own == DECIMAL) && !self.types.unify(ty, own) {
                    self.problem(node.name().1, format!("`{}` gets {} here, so it can't be {}", node.name().0, self.name(ty), self.name(own)));
                }
                own
            }
            None => ty,
        };
        let var = self.declare(node.name(), ty, false, false);
        let body = self.loop_block(node.nodes("block"));
        self.now.scopes.pop();
        (var, body)
    }

    fn statement(&mut self, node: &Rc<Node>, out: &mut Vec<Do>) {
        let done = match node.kind {
            "variable" | "constant" => self.variable(node),
            "set" | "change" => self.change(node),
            "increase" | "decrease" => {
                let Some(var) = self.existing(node.name()) else { return };
                let right = match node.node("value") {
                    Some(value) => self.value(value),
                    None if self.language.is_decimal => Expr { what: What::Decimal(1.0), ty: DECIMAL, place: node.place },
                    None => Expr { what: What::Whole(1), ty: WHOLE, place: node.place },
                };
                let op = if node.kind == "increase" { Op::Plus } else { Op::Minus };
                let left = Expr { what: What::Var(var), ty: self.vars[var].ty, place: node.name().1 };
                let sum = self.math(node.place, op, left, right);
                self.put(var, node.name().1, sum)
            }
            "show" => {
                let nodes: Vec<&Rc<Node>> = node.node("value").into_iter().chain(node.nodes("values")).collect();
                let values = nodes.into_iter().map(|node| {
                    let value = self.value(node);
                    self.to_text(value)
                }).collect();
                Some(Do::Show(values))
            }
            "ask" => {
                let (name, place) = node.name();
                let var = if self.language.has("set") && self.find(name).is_none() {
                    Some(self.declare(node.name(), TEXT, false, true))
                } else {
                    self.existing(node.name())
                };
                var.and_then(|var| {
                    let ty = self.vars[var].ty;
                    let answer = Expr { what: What::Answer(None), ty: TEXT, place };
                    let answer = self.convert(answer, ty, place);
                    self.put(var, place, answer)
                })
            }
            "if" => {
                let mut branches = vec![];
                for part in [node].into_iter().chain(node.nodes("else if")) {
                    let test = self.condition(part.node("value").unwrap());
                    branches.push((test, self.block(part.nodes("block"))));
                }
                Some(Do::If(branches, self.block(node.nodes("else"))))
            }
            "while" => {
                let test = self.condition(node.node("value").unwrap());
                Some(Do::While(test, self.loop_block(node.nodes("block"))))
            }
            "for" => {
                // What it starts with is only there in the loop
                self.now.scopes.push(HashMap::new());
                if let Some(start) = node.node("start") {
                    self.statement(start, out);
                }
                let test = self.condition(node.node("value").unwrap());
                let body = self.loop_block(node.nodes("block"));
                let mut after = vec![];
                self.statement(node.node("after").unwrap(), &mut after);
                self.now.scopes.pop();
                Some(Do::For(test, body, after))
            }
            "repeat" => {
                let times = self.whole(node.node("value").unwrap(), "The number of times");
                Some(Do::Repeat(times, self.loop_block(node.nodes("block"))))
            }
            "count to" | "count below" => self.count(node),
            "each" => {
                let list = self.value(node.node("list").unwrap());
                let ty = self.types.item(list.ty).unwrap_or(if self.types.is_text(list.ty) { TEXT } else { UNKNOWN });
                if ty == UNKNOWN && list.ty != UNKNOWN {
                    self.problem(list.place, format!("This goes through a list or a text, and not through {}", self.name(list.ty)));
                }
                let (var, body) = self.loop_with(node, ty);
                Some(Do::Each { var, list, body })
            }
            "stop" | "skip" => {
                if self.now.loops == 0 {
                    self.problem(node.place, format!("`{}` only works inside a loop", self.look(node.kind)));
                }
                Some(if node.kind == "stop" { Do::Stop } else { Do::Skip })
            }
            "add" => {
                let list = self.a_list(node.node("list").unwrap());
                let item = self.types.item(list.ty).unwrap_or(UNKNOWN);
                let value = self.value_for(node.node("value").unwrap(), item, |to, found| {
                    format!("This list has {} in it, so {} can't go in there", to.name(item), to.name(found))
                });
                Some(Do::Add { list, value })
            }
            "remove" => {
                let list = self.a_list(node.node("list").unwrap());
                Some(Do::Remove { list, place: self.whole(node.node("place").unwrap(), "A place in a list") })
            }
            "change item" => {
                let list = self.value(node.node("list").unwrap());
                if self.types.is_text(list.ty) {
                    self.problem(list.place, "The characters of a text can't be changed. Make a new text instead");
                } else {
                    self.expect_list(&list);
                }
                let place = self.whole(node.node("place").unwrap(), "A place in a list");
                let item = self.types.item(list.ty).unwrap_or(UNKNOWN);
                let value = self.value_for(node.node("value").unwrap(), item, |to, found| {
                    format!("This list has {} in it, so {} can't go in there", to.name(item), to.name(found))
                });
                Some(Do::SetItem { list, place, value })
            }
            "return" => self.give(node),
            "action" => {
                let value = self.value(node.node("value").unwrap());
                if !matches!(value.what, What::Call(..) | What::Answer(_) | What::Broken) {
                    self.problem(value.place, "This works out a value and then does nothing with it");
                }
                Some(Do::Run(value))
            }
            "function" => {
                self.problem(node.place, "A function can't be inside something else. Put it at the start of a line of its own, outside of everything");
                None
            }
            _ => {
                self.problem(node.place, format!("`{}` can't be inside something else", self.look(node.kind)));
                None
            }
        };
        out.extend(done);
    }

    fn variable(&mut self, node: &Rc<Node>) -> Option<Do> {
        let (name, place) = node.name();
        let ty = node.node("type").map(|own| self.a_type(own));
        let value = match (node.node("value"), ty) {
            (Some(value), Some(ty)) => self.value_for(value, ty, |to, found| format!("`{name}` is {}, so it can't be {}", to.name(ty), to.name(found))),
            (Some(value), None) => self.value(value),
            (None, ty) => {
                let ty = ty.unwrap();
                let what = match ty {
                    WHOLE => What::Whole(0),
                    DECIMAL => What::Decimal(0.0),
                    TEXT => What::Text("".into()),
                    TRUTH => What::Truth(false),
                    _ => What::List(vec![]),
                };
                Expr { what, ty, place }
            }
        };
        let value = self.something(value);
        // After its value, because `x = x + 1` is about the x before it
        let var = self.declare((name, place), ty.unwrap_or(value.ty), node.kind == "constant", false);
        Some(Do::Set(var, value))
    }

    fn change(&mut self, node: &Rc<Node>) -> Option<Do> {
        let (name, place) = node.name();
        let value = node.node("value").unwrap();
        if node.kind == "set" && self.find(name).is_none() {
            let value = self.value(value);
            let value = self.something(value);
            let var = self.declare((name, place), value.ty, false, true);
            return Some(Do::Set(var, value));
        }
        let var = self.existing((name, place));
        let ty = var.map_or(UNKNOWN, |var| self.vars[var].ty);
        let value = self.value_for(value, ty, |to, found| {
            let line = to.vars[var.unwrap()].place.line;
            format!("`{name}` is {} since line {line}, so it can't become {}", to.name(ty), to.name(found))
        });
        self.put(var?, place, value)
    }

    /// Give a value to a variable that is there already.
    fn put(&mut self, var: VarId, place: Place, value: Expr) -> Option<Do> {
        let Var { is_constant, ty, place: made, .. } = self.vars[var];
        let name = self.vars[var].name.clone();
        if is_constant {
            self.problem(place, format!("`{name}` never changes, see line {}", made.line));
        }
        let found = value.ty;
        let value = self.fit(value, ty).unwrap_or_else(|value| {
            let message = format!("`{name}` is {} since line {}, so it can't become {}", self.name(ty), made.line, self.name(found));
            self.problem(value.place, message);
            value
        });
        Some(Do::Set(var, value))
    }

    fn count(&mut self, node: &Rc<Node>) -> Option<Do> {
        let mut parts: Vec<Expr> = ["from", "to", "step"].iter().filter_map(|hole| node.node(hole)).map(|part| {
            let value = self.value(part);
            if ![WHOLE, DECIMAL, UNKNOWN].contains(&value.ty) {
                self.problem(value.place, format!("Counting needs a number, and not {}", self.name(value.ty)));
            }
            value
        }).collect();
        let ty = if parts.iter().any(|part| part.ty == DECIMAL) { DECIMAL } else { WHOLE };
        parts = parts.into_iter().map(|part| self.fit(part, ty).unwrap_or_else(|part| part)).collect();
        let step = if node.has("step") { parts.pop() } else { None };
        let (to, from) = (parts.pop().unwrap(), parts.pop().unwrap());
        let (var, body) = self.loop_with(node, ty);
        Some(Do::Count { var, from, to, step, has_last: node.kind == "count to", body })
    }

    fn give(&mut self, node: &Rc<Node>) -> Option<Do> {
        let value = node.node("value");
        let Some(copy) = self.now.copy else {
            if let Some(value) = value {
                self.problem(value.place, "Only a function can give a value back");
            }
            return Some(Do::Return(None));
        };
        let known = self.copies[copy].reward;
        let is_declared = self.copies[copy].is_declared;
        let name = self.copies[copy].node.name().0.clone();
        let Some(value) = value else {
            if known.is_some_and(|ty| ty != NOTHING) {
                self.problem(node.place, format!("`{name}` gives {} back, so say which one", self.name(known.unwrap())));
            }
            self.reward(copy, NOTHING);
            return Some(Do::Return(None));
        };
        let value = match known.filter(|ty| *ty != NOTHING) {
            Some(ty) if is_declared => {
                self.value_for(value, ty, |to, found| format!("`{name}` gives {} back, and not {}", to.name(ty), to.name(found)))
            }
            Some(ty) => {
                let value = self.value(value);
                let (found, place) = (value.ty, value.place);
                self.fit(value, ty).unwrap_or_else(|value| {
                    if found == DECIMAL && ty == WHOLE {
                        // Then all of them are decimals, also those from before this one
                        self.reward(copy, DECIMAL);
                        self.unsure.get_or_insert((place, name.clone()));
                    } else {
                        self.problem(place, format!("`{name}` gives {} back somewhere else, and {} here", self.name(ty), self.name(found)));
                    }
                    value
                })
            }
            None => {
                let value = self.value(value);
                let value = self.something(value);
                if known == Some(NOTHING) {
                    self.problem(value.place, format!("`{name}` gives nothing back somewhere else, and {} here", self.name(value.ty)));
                } else if value.ty == UNKNOWN {
                    self.now.is_unsure = true;
                } else {
                    self.reward(copy, value.ty);
                }
                value
            }
        };
        Some(Do::Return(Some(value)))
    }

    /// Now it is known what a function gives back.
    fn reward(&mut self, copy: usize, ty: Type) {
        self.copies[copy].reward = Some(ty);
        let key = self.copies[copy].key.clone();
        let before = self.learned.insert(key, ty);
        self.has_learned |= !before.is_some_and(|before| before == ty || self.types.real(before) == self.types.real(ty) || self.types.unify(before, ty));
    }

    // Functions

    /// The copy of a function for these types. It is checked the first time.
    fn copy(&mut self, node: &Rc<Node>, types: Vec<Type>) -> usize {
        let name = node.name().0;
        let key = format!("{name} {}", types.iter().map(|ty| self.types.key(*ty)).collect::<Vec<_>>().join(" "));
        if let Some(&known) = self.copy_of.get(&key) {
            return known;
        }
        let declared = node.node("type").map(|own| self.a_type(own));
        let copy = self.copies.len();
        let reward = declared.or(self.learned.get(&key).copied());
        self.copy_of.insert(key.clone(), copy);
        self.copies.push(Copy { key, node: node.clone(), reward, is_declared: declared.is_some(), is_done: false, params: vec![], body: vec![] });

        let outer = std::mem::replace(&mut self.now, Now { copy: Some(copy), scopes: vec![HashMap::new()], loops: 0, is_unsure: false });
        let params = node.nodes("params").iter().zip(types).map(|(param, ty)| self.declare(param.name(), ty, false, false)).collect();
        self.copies[copy].params = params;
        let mut body = vec![];
        for node in node.nodes("block") {
            self.statement(node, &mut body);
        }
        let is_unsure = self.now.is_unsure;
        self.now = outer;
        match self.copies[copy].reward {
            None if !is_unsure => self.reward(copy, NOTHING),
            Some(ty) if ty != NOTHING && !always_ends(&body) => {
                self.problem(node.name().1, format!("`{name}` has to give {} back, but it can get to its end without doing that", self.name(ty)));
            }
            _ => {}
        }
        self.copies[copy].body = body;
        self.copies[copy].is_done = true;
        copy
    }

    fn call(&mut self, node: &Rc<Node>) -> Expr {
        let (name, place) = node.name();
        let args: Vec<&Rc<Node>> = node.node("value").into_iter().chain(node.nodes("values")).collect();
        let broken = Expr { what: What::Broken, ty: UNKNOWN, place };
        let Some(function) = self.functions.get(name).cloned() else {
            args.iter().for_each(|arg| _ = self.value(arg));
            let hint = closest(name, self.functions.keys().chain(&self.language.words).map(|name| name.to_string())).map_or(String::new(), |close| format!(". Did you mean `{close}`?"));
            self.problem(place, format!("There is no function `{name}`{hint}"));
            return broken;
        };
        let params = function.nodes("params");
        if params.len() != args.len() {
            let names: Vec<&str> = params.iter().map(|param| &**param.name().0).collect();
            let wanted = if names.is_empty() { "no values".into() } else { format!("{} value{}: {}", names.len(), if names.len() == 1 { "" } else { "s" }, names.join(", ")) };
            self.problem(place, format!("`{name}` needs {wanted}. This gives it {}", args.len()));
            args.iter().for_each(|arg| _ = self.value(arg));
            return broken;
        }
        let mut values = vec![];
        for (param, arg) in params.iter().zip(args) {
            values.push(match param.node("type") {
                Some(own) => {
                    let ty = self.a_type(own);
                    self.value_for(arg, ty, |to, found| format!("`{}` of `{name}` is {}, and not {}", param.name().0, to.name(ty), to.name(found)))
                }
                None => {
                    let value = self.value(arg);
                    self.something(value)
                }
            });
        }
        let types: Vec<Type> = params.iter().zip(&values).map(|(param, value)| match param.node("type") {
            Some(own) => self.a_type(own),
            None => value.ty,
        }).collect();
        if types.contains(&UNKNOWN) {
            return broken; // there is a message about it, or it is known in the next round
        }
        if self.copies.len() >= MAX_COPIES || types.iter().any(|ty| self.types.depth(*ty) > MAX_LISTS) {
            self.problem(place, format!("`{name}` is called with too many different types. Does it call itself with a list in a list in a list?"));
            return broken;
        }
        let copy = self.copy(&function, types);
        let ty = match self.copies[copy].reward {
            Some(ty) => ty,
            None => {
                self.unsure.get_or_insert((place, name.clone()));
                UNKNOWN
            }
        };
        Expr { what: What::Call(copy, values), ty, place }
    }

    // Values

    /// A value of this type. A whole number can become a decimal by itself.
    fn fit(&mut self, value: Expr, ty: Type) -> Result<Expr, Expr> {
        let place = value.place;
        match (self.types.real(value.ty), self.types.real(ty)) {
            (WHOLE, DECIMAL) => Ok(match value.what {
                What::Whole(number) => Expr { what: What::Decimal(number as f64), ty: DECIMAL, place },
                _ => Expr { what: What::Convert(Box::new(value)), ty: DECIMAL, place },
            }),
            (found, wanted) if self.types.unify(found, wanted) => Ok(value),
            _ => Err(value),
        }
    }

    /// Check a value that has to have this type. The message is for when it hasn't.
    fn value_for(&mut self, node: &Rc<Node>, ty: Type, message: impl FnOnce(&Self, Type) -> String) -> Expr {
        // [1, 2] can be a list of decimals, when that is what is needed
        let item = self.types.item(ty).filter(|_| node.kind == "list");
        let value = match item {
            Some(item) => self.list(node, Some(item)),
            None => self.value(node),
        };
        let found = value.ty;
        self.fit(value, ty).unwrap_or_else(|value| {
            let message = message(self, found);
            self.problem(value.place, message);
            value
        })
    }

    /// Not the nothing of a function that gives nothing back
    fn something(&mut self, value: Expr) -> Expr {
        if value.ty != NOTHING {
            return value;
        }
        self.problem(value.place, "This gives nothing back, so there is no value to use");
        Expr { ty: UNKNOWN, ..value }
    }

    fn condition(&mut self, node: &Rc<Node>) -> Expr {
        self.value_for(node, TRUTH, |to, found| {
            let example = to.language.looks_of("equal").next().map_or("==".into(), |look| look.text.clone());
            format!("This has to be {}, like something with `{example}`, and not {}", to.name(TRUTH), to.name(found))
        })
    }

    /// For places and times. A language with one type of number finds out while it runs
    fn whole(&mut self, node: &Rc<Node>, what: &str) -> Expr {
        let ty = if self.language.is_decimal { DECIMAL } else { WHOLE };
        self.value_for(node, ty, |to, found| format!("{what} has to be {}, and not {}", to.name(ty), to.name(found)))
    }

    fn a_list(&mut self, node: &Rc<Node>) -> Expr {
        let list = self.value(node);
        self.expect_list(&list);
        list
    }

    fn expect_list(&mut self, list: &Expr) {
        if self.types.item(list.ty).is_none() && list.ty != UNKNOWN {
            self.problem(list.place, format!("This has to be a list, and not {}", self.name(list.ty)));
        }
    }

    fn to_text(&mut self, value: Expr) -> Expr {
        let value = self.something(value);
        if self.types.is_text(value.ty) {
            return value;
        }
        let place = value.place;
        Expr { what: What::Convert(Box::new(value)), ty: TEXT, place }
    }

    /// What `to whole` and the like do
    fn convert(&mut self, value: Expr, ty: Type, place: Place) -> Expr {
        let value = self.something(value);
        if ty == TEXT {
            return self.to_text(value);
        }
        let can = match self.types.real(value.ty) {
            UNKNOWN => true,
            TEXT => [WHOLE, DECIMAL, TRUTH].contains(&ty),
            WHOLE | DECIMAL => [WHOLE, DECIMAL].contains(&ty),
            _ => false,
        };
        if !can {
            self.problem(value.place, format!("{} can't become {}", capital(self.name(value.ty)), self.name(ty)));
        } else if value.ty == ty {
            return value;
        }
        Expr { what: What::Convert(Box::new(value)), ty, place }
    }

    fn number(&mut self, text: &str, place: Place, is_negative: bool) -> Expr {
        let sign = if is_negative { "-" } else { "" };
        let full = format!("{sign}{text}");
        if !self.language.is_decimal && !text.contains('.') {
            return match full.parse() {
                Ok(number) => Expr { what: What::Whole(number), ty: WHOLE, place },
                Err(_) => {
                    self.problem(place, "This number is too big. A whole number goes up to 9223372036854775807");
                    Expr { what: What::Broken, ty: UNKNOWN, place }
                }
            };
        }
        let number: f64 = full.parse().unwrap();
        if number.is_infinite() {
            self.problem(place, "This number is too big");
        }
        Expr { what: What::Decimal(number), ty: DECIMAL, place }
    }

    fn list(&mut self, node: &Rc<Node>, wanted: Option<Type>) -> Expr {
        let mut items: Vec<Expr> = vec![];
        for item in node.nodes("values") {
            // [[], [1]]: what is in the second tells about the first
            let wanted = wanted.or(items.first().map(|first| first.ty)).filter(|ty| self.types.item(*ty).is_some());
            let value = match wanted {
                Some(ty) if item.kind == "list" => self.list(item, self.types.item(ty)),
                _ => self.value(item),
            };
            items.push(self.something(value));
        }
        let has_decimal = wanted == Some(DECIMAL) || items.iter().any(|item| item.ty == DECIMAL);
        let first = wanted.or(items.first().map(|item| item.ty)).filter(|ty| *ty != UNKNOWN);
        let ty = match first {
            Some(WHOLE) if has_decimal => DECIMAL,
            Some(ty) => ty,
            None => self.types.add(Shape::Open),
        };
        let items = items.into_iter().map(|item| self.fit(item, ty).unwrap_or_else(|item| {
            self.problem(item.place, format!("The items of a list have the same type. This one is {}, and not {}", self.name(item.ty), self.name(ty)));
            item
        })).collect();
        Expr { what: What::List(items), ty: self.types.list(ty), place: node.place }
    }

    fn value(&mut self, node: &Rc<Node>) -> Expr {
        let place = node.place;
        let one = |to: &mut Self| {
            let value = to.value(node.node("value").unwrap());
            to.something(value)
        };
        let made = |what: What, ty: Type| Expr { what, ty, place };
        match node.kind {
            "number" => self.number(node.name().0, place, false),
            "text" => made(What::Text(node.name().0.clone()), TEXT),
            "yes" | "no" => made(What::Truth(node.kind == "yes"), TRUTH),
            "variable name" => match self.existing(node.name()) {
                Some(var) => made(What::Var(var), self.vars[var].ty),
                None => made(What::Broken, UNKNOWN),
            },
            "group" => one(self),
            "list" => self.list(node, None),
            "call" => self.call(node),
            "answer" => {
                let question = node.has("value").then(|| one(self)).map(|question| Box::new(self.to_text(question)));
                made(What::Answer(question), TEXT)
            }
            "to text" => {
                let value = one(self);
                self.to_text(value)
            }
            "to decimal" => {
                let value = one(self);
                self.convert(value, DECIMAL, place)
            }
            "to whole" => {
                let value = one(self);
                if !self.language.is_decimal {
                    return self.convert(value, WHOLE, place);
                }
                let value = self.convert(value, DECIMAL, place);
                made(What::Cut(Box::new(value)), DECIMAL)
            }
            "length" => {
                let value = one(self);
                if self.types.item(value.ty).is_none() && ![TEXT, UNKNOWN].contains(&value.ty) {
                    self.problem(value.place, format!("Only a list and a text have a length, and not {}", self.name(value.ty)));
                }
                let ty = if self.language.is_decimal { DECIMAL } else { WHOLE };
                made(What::Length(Box::new(value)), ty)
            }
            "item" => {
                let list = self.value(node.node("list").unwrap());
                let index = self.whole(node.node("place").unwrap(), "A place in a list");
                let ty = match self.types.item(list.ty) {
                    Some(item) => item,
                    None if [TEXT, UNKNOWN].contains(&list.ty) => list.ty,
                    None => {
                        self.problem(list.place, format!("Only a list and a text have items, and not {}", self.name(list.ty)));
                        UNKNOWN
                    }
                };
                made(What::Item(Box::new(list), Box::new(index)), ty)
            }
            "not" => {
                let value = self.condition(node.node("value").unwrap());
                made(What::Not(Box::new(value)), TRUTH)
            }
            "negative" => {
                let inside = node.node("value").unwrap();
                if inside.kind == "number" {
                    return self.number(inside.name().0, place, true);
                }
                let value = one(self);
                if ![WHOLE, DECIMAL, UNKNOWN].contains(&value.ty) {
                    self.problem(value.place, format!("Only a number can be negative, and not {}", self.name(value.ty)));
                }
                let ty = value.ty;
                made(What::Negative(Box::new(value)), ty)
            }
            "and" | "or" => {
                let left = self.condition(node.node("left").unwrap());
                let right = self.condition(node.node("right").unwrap());
                made(What::Binary(operator(node.kind), Box::new(left), Box::new(right)), TRUTH)
            }
            kind => {
                let left = self.value(node.node("left").unwrap());
                let right = self.value(node.node("right").unwrap());
                self.math(place, operator(kind), left, right)
            }
        }
    }

    fn math(&mut self, place: Place, op: Op, left: Expr, right: Expr) -> Expr {
        let (left, right) = (self.something(left), self.something(right));
        let (a, b) = (self.types.real(left.ty), self.types.real(right.ty));
        let is_comparing = !matches!(op, Op::Plus | Op::Minus | Op::Times | Op::Divide | Op::Rest | Op::Power);
        let ty = match (a, b) {
            _ if a == UNKNOWN || b == UNKNOWN => UNKNOWN,
            (WHOLE | DECIMAL, WHOLE | DECIMAL) => if a == b { a } else { DECIMAL },
            _ if op == Op::Plus && (a == TEXT || b == TEXT) => TEXT,
            (TEXT, TEXT) if is_comparing => TEXT,
            (TRUTH, TRUTH) if matches!(op, Op::Equal | Op::NotEqual) => TRUTH,
            _ => {
                let doing = match op {
                    Op::Plus => "be added",
                    Op::Minus => "be subtracted",
                    Op::Times => "be multiplied",
                    Op::Divide | Op::Rest => "be divided",
                    Op::Power => "be raised to a power",
                    _ => "be compared",
                };
                let what = if a == b { format!("Two of {}", self.name(a)) } else { format!("{} and {}", capital(self.name(a)), self.name(b)) };
                self.problem(place, format!("{what} can't {doing}"));
                UNKNOWN
            }
        };
        let mut both = [left, right].map(|side| match ty {
            TEXT => self.to_text(side),
            _ => self.fit(side, ty).unwrap_or_else(|side| side),
        }).into_iter().map(Box::new);
        let ty = if is_comparing { TRUTH } else { ty };
        Expr { what: What::Binary(op, both.next().unwrap(), both.next().unwrap()), ty, place }
    }
}

/// Does code after this never run?
fn always_ends(body: &[Do]) -> bool {
    body.iter().any(|part| match part {
        Do::Return(_) => true,
        Do::If(branches, other) => branches.iter().all(|(_, body)| always_ends(body)) && always_ends(other),
        // A loop that only a `return` can end
        Do::While(Expr { what: What::Truth(true), .. }, body) | Do::For(Expr { what: What::Truth(true), .. }, body, _) => !can_stop(body),
        _ => false,
    })
}

fn can_stop(body: &[Do]) -> bool {
    body.iter().any(|part| match part {
        Do::Stop => true,
        Do::If(branches, other) => branches.iter().any(|(_, body)| can_stop(body)) || can_stop(other),
        _ => false,
    })
}

/// `belay ;` is just `belay` in a message, but `!` stays what it is
fn words(parts: &[Part]) -> String {
    let words: Vec<&str> = parts.iter().filter_map(|part| match part { Part::Word(text) => Some(&**text), _ => None }).collect();
    let signs = parts.iter().filter_map(|part| match part { Part::Sign(text) => Some(&**text), _ => None });
    if words.is_empty() { signs.collect::<Vec<_>>().join(" ") } else { words.join(" ") }
}

fn capital(text: String) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}
