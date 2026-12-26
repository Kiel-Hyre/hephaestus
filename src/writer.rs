//! Writer: turns a checked program into a WebAssembly module.
//!
//! WebAssembly is a stack machine: an instruction takes what it needs off the
//! stack and leaves its answer there. So `a + b` becomes: push a, push b, add.
//!
//! Memory that nothing uses any more is given back, see $collect in runtime.txt.
//! That only happens at the start of a function and of each round of a loop, and
//! it has to know every address that is still needed there. So each function
//! keeps the addresses in its variables in a frame, see ``root``.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::checker::*;
use crate::language::{Language, Part, Place};
use crate::runtime::{self, Settings, COLLECT_EVERY, DATA_START, FILE_STEP, ROOTS_SIZE, SCRATCH_END, STEP_TOO_SMALL};
use crate::wasm::{Arg, Function as Made, Global, Instruction, Module, Name, Wasm, PAGE};

/// These hand out memory
const ALLOCATING: [&str; 12] = ["$ask", "$read", "$new_object", "$text_join", "$text_at", "$text_character", "$whole_to_text", "$decimal_to_text",
    "$number_to_text", "$new_list", "$list_add", "$no_memory"];
const TO_TEXT: &str = "$to_text.";

/// These two aren't real instructions, see add_frames
const ROOT: &str = "root";
const SAFE_POINT: &str = "safe point";
/// Stands for any function that is in a variable
const TABLE: &str = "$table";

/// The function that is being made
#[derive(Default)]
struct Building {
    function: Made,
    /// Temporary locals that can be used again
    free: Vec<(Name, Wasm)>,
    /// And those that can't yet, until the statement is done
    held: Vec<(Name, Wasm)>,
    /// The locals with an address, by their place in the frame
    slots: Vec<Name>,
    /// Where `stop` and `skip` go to
    exits: Vec<(Name, Name)>,
}

/// Where the fields of an object are, see $new_object
struct Layout {
    size: u32,
    addresses: u32,
    offsets: Vec<u32>,
}

/// A finished function, and how many places its frame has
type Built = (Made, usize);

struct Writer<'a> {
    program: &'a Program,
    is_decimal: bool,
    /// How the language writes yes and no
    truths: [Name; 2],
    /// How it writes no object at all, when it can
    none: Option<Name>,
    layouts: Vec<Layout>,
    module: Module,
    now: Building,
    names: Vec<Name>,
    vars: HashMap<VarId, Name>,
    texts: HashMap<Name, u32>,
    data_end: u32,
    /// Functions that make a text of a type of list or object
    makers: Vec<Built>,
    maker_of: HashMap<String, Name>,
    labels: usize,
}

pub fn write(language: &Language, program: &Program, settings: Settings) -> Module {
    let word = |piece: &str, other: &str| -> Name {
        let words = language.looks_of(piece).next().map(|look| look.parts.iter().filter_map(|part| match part {
            Part::Word(text) | Part::Sign(text) => Some(&**text),
            Part::Hole(_) => None,
        }).collect::<Vec<_>>().join(" "));
        words.unwrap_or(other.into()).into()
    };
    let mut writer = Writer {
        program, is_decimal: language.is_decimal, truths: [word("yes", "yes"), word("no", "no")],
        none: language.has("none").then(|| word("none", "")), layouts: program.classes.iter().map(|class| layout(program, class)).collect(),
        module: Module { max_pages: settings.memory / PAGE, ..Module::default() }, now: Building::default(),
        names: program.functions.iter().enumerate().map(|(i, function)| format!("$own_{}.{i}", function.name).into()).collect(),
        vars: HashMap::new(), texts: HashMap::new(), data_end: DATA_START, makers: vec![], maker_of: HashMap::new(), labels: 0,
    };
    writer.write(settings);
    writer.module
}

fn zero(wasm: Wasm) -> Arg {
    if wasm == Wasm::F64 { 0.0.into() } else { 0.into() }
}

fn layout(program: &Program, class: &Class) -> Layout {
    let is_address = |field: &Field| program.types.is_address(field.ty);
    let addresses = class.fields.iter().filter(|field| is_address(field)).count() as u32;
    let (mut address, mut other) = (8, (8 + 4 * addresses).next_multiple_of(8));
    let offsets = class.fields.iter().map(|field| {
        let (next, step) = if is_address(field) { (&mut address, 4) } else { (&mut other, 8) };
        *next += step;
        *next - step
    }).collect();
    Layout { size: other, addresses, offsets }
}

/// Does this call a function of the program? Then memory can be given back meanwhile
fn calls(value: &Expr) -> bool {
    match &value.what {
        What::Call(..) | What::CallValue(..) => true,
        What::Binary(_, a, b) | What::Item(a, b) => calls(a) || calls(b),
        What::Not(a) | What::Negative(a) | What::Length(a) | What::Convert(a) | What::Cut(a) | What::Answer(Some(a)) | What::Field(a, _)
            | What::Read(a) | What::Exists(a) => calls(a),
        What::List(items) | What::New(_, items) => items.iter().any(calls),
        _ => false,
    }
}

impl Writer<'_> {
    fn write(&mut self, settings: Settings) {
        let (imports, mut functions) = runtime::load(settings);
        self.module.imports = imports;
        let program = self.program;
        for (id, var) in program.vars.iter().enumerate().filter(|(_, var)| var.is_global) {
            let name: Name = format!("$outer_{}.{id}", var.name).into();
            let wasm = program.types.wasm(var.ty);
            self.vars.insert(id, name.clone());
            self.module.globals.push(Global { name, wasm, first: zero(wasm) });
        }
        let mut own: Vec<Built> = program.functions.iter().enumerate().map(|(i, function)| self.function(i, function)).collect();
        own.push(self.building(Made::new("$main", vec![], None), |to| {
            let start = to.now.function.body.len();
            to.block(&program.main);
            to.add_safe_point(start);
        }));
        own.append(&mut self.makers);

        let has_frames = self.add_frames(&mut own);
        let roots = self.data_end.next_multiple_of(8);
        self.module.start = roots + if has_frames { ROOTS_SIZE } else { 0 };
        functions.push(self.building(Made::new("$mark_globals", vec![], None), |to| {
            for (id, _) in program.vars.iter().enumerate().filter(|(_, var)| var.is_global && program.types.is_address(var.ty)) {
                to.emit("global.get", to.vars[&id].clone());
                to.emit("call", "$mark");
            }
        }).0);
        functions.extend(own.into_iter().map(|(function, _)| function));
        self.module.functions = functions;
        for (name, first) in [("$roots_start", roots), ("$roots", roots), ("$heap_start", self.module.start), ("$heap", self.module.start),
            ("$free", 0), ("$limit", 0), ("$budget", if settings.stress { 0 } else { COLLECT_EVERY }), ("$queue", 0),
            ("$cursor", SCRATCH_END), ("$stopped", 0)] {
            self.module.globals.push(Global { name: name.into(), wasm: Wasm::I32, first: first.into() });
        }
        self.module.globals.push(Global { name: "$scale".into(), wasm: Wasm::F64, first: 1.0.into() });
        self.module.exports = vec![("main", "$main".into()), ("alloc", "$alloc".into())];
        self.module.leave_out_unused();
    }

    fn wasm(&self, ty: Type) -> Wasm {
        self.program.types.wasm(ty)
    }

    fn is_address(&self, ty: Type) -> bool {
        self.program.types.is_address(ty)
    }

    // Working with the collector

    /// Tell the collector about the address in a local, from here on.
    fn root(&mut self, name: &Name) {
        let slot = self.now.slots.iter().position(|own| own == name).unwrap_or_else(|| {
            self.now.slots.push(name.clone());
            self.now.slots.len() - 1
        });
        self.emit(ROOT, slot);
        self.emit(ROOT, name);
    }

    /// Push a value that is needed after ``later`` has run. If that calls a
    /// function the collector has to know, because it can't see the stack.
    fn operand(&mut self, value: &Expr, later: &[&Expr]) {
        self.value(value);
        if self.is_address(value.ty) && later.iter().any(|later| calls(later)) {
            let name = self.hold(Wasm::I32);
            self.emit("local.tee", &name);
            self.root(&name);
        }
    }

    /// Let the collector run at ``start`` if the code after it uses memory.
    /// Nothing may be on the stack there.
    fn add_safe_point(&mut self, start: usize) {
        let body = &mut self.now.function.body;
        let allocates = body[start..].iter().any(|i| match &i.arg {
            Arg::Name(name) if i.op == "call" => ALLOCATING.contains(&&**name) || name.starts_with(TO_TEXT),
            _ => false,
        });
        if allocates {
            body.insert(start, Instruction { op: SAFE_POINT, arg: Arg::Nothing });
        }
    }

    /// Write out ``root`` and ``safe point``, which aren't real instructions.
    /// Only a function that can be busy while the collector runs has to tell
    /// what it uses. Returns whether there are any.
    fn add_frames(&mut self, functions: &mut [Built]) -> bool {
        let mut collecting: HashSet<Name> = functions.iter()
            .filter(|(function, _)| function.body.iter().any(|i| i.op == SAFE_POINT)).map(|(function, _)| function.name.clone()).collect();
        // Who calls each function, to go from those to the ones that use them
        let mut callers: HashMap<Name, Vec<Name>> = HashMap::new();
        for (function, _) in functions.iter() {
            for i in &function.body {
                if let (Arg::Name(name), "call") = (&i.arg, i.op) {
                    callers.entry(name.clone()).or_default().push(function.name.clone());
                }
                // Nobody knows which function of the table that will be
                if i.op == "call_indirect" {
                    callers.entry(TABLE.into()).or_default().push(function.name.clone());
                }
            }
        }
        for name in &self.module.table {
            callers.entry(name.clone()).or_default().push(TABLE.into());
        }
        let mut waiting: Vec<Name> = collecting.iter().cloned().collect();
        while let Some(name) = waiting.pop() {
            for caller in callers.remove(&name).unwrap_or_default() {
                if collecting.insert(caller.clone()) {
                    waiting.push(caller);
                }
            }
        }
        let mut has_frames = false;
        for (function, slots) in functions {
            let framed = *slots > 0 && collecting.contains(&function.name);
            has_frames |= framed;
            self.now.function = Made::default();
            let leave = |to: &mut Self| if framed {
                to.emit("local.get", "$frame");
                to.emit("global.set", "$roots");
            };
            if framed {
                function.locals.push(("$frame".into(), Wasm::I32));
                self.emit("i32.const", 4 * *slots);
                self.emit("call", "$enter");
                self.emit("local.set", "$frame");
                for slot in 0..*slots {
                    self.emit("local.get", "$frame");
                    self.emit("i32.const", 0);
                    self.emit("i32.store", 4 * slot);
                }
            }
            let mut body = std::mem::take(&mut function.body).into_iter();
            while let Some(instruction) = body.next() {
                match (instruction.op, &instruction.arg) {
                    (ROOT, Arg::Whole(slot)) => {
                        let name = body.next().unwrap().arg;
                        if framed {
                            self.emit("local.get", "$frame");
                            self.emit("local.get", name);
                            self.emit("i32.store", 4 * slot);
                        }
                    }
                    (SAFE_POINT, _) => {
                        self.emit("global.get", "$budget");
                        self.emit("i32.const", 0);
                        self.emit("i32.lt_s", ());
                        let label = self.label("collect");
                        self.emit("if", Arg::Block(label, None));
                        self.emit("call", "$collect");
                        self.emit("end", ());
                    }
                    (op, _) => {
                        if op == "return" {
                            leave(self);
                        }
                        self.now.function.body.push(instruction);
                    }
                }
            }
            if self.now.function.body.last().map(|last| last.op) != Some("unreachable") {
                leave(self);
            }
            function.body = std::mem::take(&mut self.now.function.body);
        }
        has_frames
    }

    // Helpers

    fn emit(&mut self, op: &'static str, arg: impl Into<Arg>) {
        self.now.function.body.push(Instruction { op, arg: arg.into() });
    }

    /// i64.add and the like, with the type in front
    fn emit_for(&mut self, wasm: Wasm, op: &str, arg: impl Into<Arg>) {
        const OPS: [&str; 11] = ["load", "store", "const", "eq", "ne", "lt", "gt", "le", "ge", "add", "sub"];
        let names = match wasm {
            Wasm::I32 => ["i32.load", "i32.store", "i32.const", "i32.eq", "i32.ne", "i32.lt_s", "i32.gt_s", "i32.le_s", "i32.ge_s", "i32.add", "i32.sub"],
            Wasm::I64 => ["i64.load", "i64.store", "i64.const", "i64.eq", "i64.ne", "i64.lt_s", "i64.gt_s", "i64.le_s", "i64.ge_s", "i64.add", "i64.sub"],
            Wasm::F64 => ["f64.load", "f64.store", "f64.const", "f64.eq", "f64.ne", "f64.lt", "f64.gt", "f64.le", "f64.ge", "f64.add", "f64.sub"],
        };
        self.emit(names[OPS.iter().position(|own| *own == op).unwrap()], arg);
    }

    fn label(&mut self, name: &str) -> Name {
        self.labels += 1;
        format!("${name}_{}", self.labels).into()
    }

    fn open(&mut self, op: &'static str, label: &Name) {
        self.emit(op, Arg::Block(label.clone(), None));
    }

    /// An if that may leave something on the stack
    fn open_if(&mut self, name: &str, result: Option<Wasm>) {
        let label = self.label(name);
        self.emit("if", Arg::Block(label, result));
    }

    fn end(&mut self) {
        self.emit("end", ());
    }

    /// Send ``emit`` to another function for a while.
    fn building(&mut self, function: Made, body: impl FnOnce(&mut Self)) -> Built {
        let outer = std::mem::replace(&mut self.now, Building { function, ..Building::default() });
        body(self);
        let done = std::mem::replace(&mut self.now, outer);
        (done.function, done.slots.len())
    }

    fn local(&mut self, name: &str, wasm: Wasm) -> Name {
        let function = &mut self.now.function;
        let name: Name = format!("${name}_{}", function.params.len() + function.locals.len()).into();
        function.locals.push((name.clone(), wasm));
        name
    }

    /// A temporary local that is taken until the statement is done
    fn hold(&mut self, wasm: Wasm) -> Name {
        let found = match self.now.free.iter().position(|(_, own)| *own == wasm) {
            Some(i) => self.now.free.remove(i),
            None => (self.local("temp", wasm), wasm),
        };
        self.now.held.push(found.clone());
        found.0
    }

    fn position(&mut self, place: Place) {
        self.emit("i32.const", place.file * FILE_STEP + place.line);
        self.emit("i32.const", place.col);
    }

    /// Address of a text that is stored inside the module
    fn text(&mut self, text: &Name) -> u32 {
        if text.is_empty() {
            return 0;
        }
        if let Some(&known) = self.texts.get(text) {
            return known;
        }
        let address = self.data_end.next_multiple_of(4);
        let mut data = (text.len() as u32).to_le_bytes().to_vec();
        data.extend(text.as_bytes());
        self.data_end = address + data.len() as u32;
        self.module.data.push((address, data));
        self.texts.insert(text.clone(), address);
        address
    }

    fn push_text(&mut self, text: &str) {
        let address = self.text(&text.into());
        self.emit("i32.const", address);
    }

    fn fail_if(&mut self, failure: u32, place: Place) {
        self.open_if("wrong", None);
        self.emit("i32.const", failure);
        self.position(place);
        self.emit("i32.const", 0);
        self.emit("call", "$fail");
        self.emit("unreachable", ());
        self.end();
    }

    // Functions and statements

    fn function(&mut self, id: usize, function: &Function) -> Built {
        let mut params = vec![];
        for (i, &var) in function.params.iter().enumerate() {
            let name: Name = format!("${}_{i}", self.program.vars[var].name).into();
            self.vars.insert(var, name.clone());
            params.push((name, self.wasm(self.program.vars[var].ty)));
        }
        let gives = (self.program.types.real(function.reward) != NOTHING).then(|| self.wasm(function.reward));
        self.building(Made::new(self.names[id].clone(), params.clone(), gives), |to| {
            for (&var, (name, _)) in function.params.iter().zip(&params) {
                if to.is_address(to.program.vars[var].ty) {
                    to.root(name);
                }
            }
            let start = to.now.function.body.len();
            to.block(&function.body);
            to.add_safe_point(start);
            if gives.is_some() {
                to.emit("unreachable", ()); // the checker made sure of this
            }
        })
    }

    /// Take a value off the stack and put it in a variable.
    fn set(&mut self, var: VarId) {
        let Var { ty, is_global, ref name, .. } = self.program.vars[var];
        let own = match self.vars.get(&var) {
            Some(own) => own.clone(),
            None => {
                let own = self.local(name, self.wasm(ty));
                self.vars.insert(var, own.clone());
                own
            }
        };
        self.emit(if is_global { "global.set" } else { "local.set" }, &own);
        if self.is_address(ty) && !is_global {
            self.root(&own);
        }
    }

    fn block(&mut self, body: &[Do]) {
        for part in body {
            let count = self.now.held.len();
            self.statement(part);
            let done: Vec<_> = self.now.held.drain(count..).collect();
            self.now.free.extend(done);
        }
    }

    fn statement(&mut self, part: &Do) {
        match part {
            Do::Set(var, value) => {
                self.value(value);
                self.set(*var);
            }
            Do::Show(values) => {
                if values.is_empty() {
                    self.emit("i32.const", 0);
                }
                for (i, value) in values.iter().enumerate() {
                    // What is there already is needed after all that comes next
                    let later: Vec<&Expr> = values[i + 1..].iter().collect();
                    if i > 0 {
                        self.push_text(" ");
                        self.emit("call", "$text_join");
                        self.keep_joined(&values[i..]);
                    }
                    self.operand(value, if i == 0 { &later } else { &[] });
                    if i > 0 {
                        self.emit("call", "$text_join");
                    }
                }
                self.emit("call", "$show");
            }
            Do::If(branches, other) => {
                for (test, body) in branches {
                    let label = self.label("if");
                    self.value(test);
                    self.open("if", &label);
                    self.block(body);
                    self.emit("else", ());
                }
                self.block(other);
                branches.iter().for_each(|_| self.end());
            }
            Do::While(test, body) => self.repeat(|to, stop, skip| {
                to.value(test);
                to.emit("i32.eqz", ());
                to.emit("br_if", stop);
                to.loop_body(stop, skip, body);
            }),
            Do::For(test, body, after) => self.repeat(|to, stop, skip| {
                to.value(test);
                to.emit("i32.eqz", ());
                to.emit("br_if", stop);
                to.loop_body(stop, skip, body);
                to.block(after);
            }),
            Do::Repeat(times, body) => {
                let left = self.local("left", Wasm::I64);
                self.whole(times);
                self.emit("local.set", &left);
                self.repeat(|to, stop, skip| {
                    to.emit("local.get", &left);
                    to.emit("i64.const", 0);
                    to.emit("i64.le_s", ());
                    to.emit("br_if", stop);
                    to.emit("local.get", &left);
                    to.emit("i64.const", 1);
                    to.emit("i64.sub", ());
                    to.emit("local.set", &left);
                    to.loop_body(stop, skip, body);
                });
            }
            Do::Count { var, from, to, step, has_last, body } => self.count(*var, [from, to], step.as_ref(), *has_last, body),
            Do::Each { var, list, body } => self.each(*var, list, body),
            Do::Stop => {
                let (stop, _) = self.now.exits.last().unwrap().clone();
                self.emit("br", stop);
            }
            Do::Skip => {
                let (_, skip) = self.now.exits.last().unwrap().clone();
                self.emit("br", skip);
            }
            Do::Add { list, value } => {
                self.operand(list, &[value]);
                let wasm = self.wasm(value.ty);
                self.value(value);
                let kept = self.hold(wasm);
                self.emit("local.set", &kept);
                self.item_kind(value.ty);
                self.emit("call", "$list_add");
                self.emit("local.get", &kept);
                self.emit_for(wasm, "store", 0);
            }
            Do::Remove { list, place } => {
                self.operand(list, &[place]);
                self.whole(place);
                let item = self.program.types.item(list.ty).unwrap();
                self.emit("i32.const", self.program.types.size(item));
                self.position(place.place);
                self.emit("call", "$list_remove");
            }
            Do::SetItem { list, place, value } => {
                // The value can make the list longer, and then its items move.
                // So look for the item after that
                self.operand(list, &[place, value]);
                self.whole(place);
                let wasm = self.wasm(value.ty);
                self.value(value);
                let kept = self.hold(wasm);
                self.emit("local.set", &kept);
                self.emit("i32.const", self.program.types.size(value.ty));
                self.position(place.place);
                self.emit("call", "$list_item");
                self.emit("local.get", &kept);
                self.emit_for(wasm, "store", 0);
            }
            Do::SetField { object, field, value } => {
                self.operand(object, &[value]);
                let class = self.there(object, *field);
                self.value(value);
                let offset = self.layouts[class].offsets[*field];
                self.emit_for(self.wasm(value.ty), "store", offset);
            }
            Do::Save { file, value } => {
                self.operand(file, &[value]);
                self.value(value);
                self.position(file.place);
                self.emit("call", "$save");
            }
            Do::Return(value) => {
                if let Some(value) = value {
                    self.value(value);
                }
                self.emit("return", ());
            }
            Do::Run(value) => {
                self.value(value);
                if self.program.types.real(value.ty) != NOTHING {
                    self.emit("drop", ());
                }
            }
        }
    }

    /// A text on the stack is still needed after these.
    fn keep_joined(&mut self, later: &[Expr]) {
        if later.iter().any(calls) {
            let name = self.hold(Wasm::I32);
            self.emit("local.tee", &name);
            self.root(&name);
        }
    }

    /// A loop. The body pushes code that runs each round, and gets the places to
    /// go to for `stop` and `skip`.
    fn repeat(&mut self, body: impl FnOnce(&mut Self, &Name, &Name)) {
        let (stop, again, skip) = (self.label("stop"), self.label("again"), self.label("skip"));
        self.open("block", &stop);
        self.open("loop", &again);
        let start = self.now.function.body.len();
        body(self, &stop, &skip);
        self.emit("br", &again);
        self.add_safe_point(start);
        self.end();
        self.end();
    }

    fn loop_body(&mut self, stop: &Name, skip: &Name, body: &[Do]) {
        self.open("block", skip);
        self.now.exits.push((stop.clone(), skip.clone()));
        self.block(body);
        self.now.exits.pop();
        self.end();
    }

    /// The counter is not the variable itself, so a program can change that one
    /// without getting lost.
    fn count(&mut self, var: VarId, [from, to]: [&Expr; 2], step: Option<&Expr>, has_last: bool, body: &[Do]) {
        let wasm = self.wasm(from.ty);
        let [counter, last, by] = ["counter", "last", "step"].map(|name| self.local(name, wasm));
        for (value, name) in [(from, &counter), (to, &last)] {
            self.value(value);
            self.emit("local.set", name);
        }
        match step {
            Some(step) => self.value(step),
            None if wasm == Wasm::F64 => self.emit("f64.const", 1.0),
            None => self.emit("i64.const", 1),
        }
        self.emit("local.set", &by);
        let place = step.unwrap_or(from).place;
        if step.is_some() {
            self.emit("local.get", &by);
            self.emit_for(wasm, "const", zero(wasm));
            self.emit_for(wasm, "eq", ());
            self.fail_if(STEP_TOO_SMALL, place);
        }
        if wasm == Wasm::F64 {
            // 0.1 + 0.1 + 0.1 is a tiny bit more than 0.3, and still has to count
            // as the last one. So move the end by a millionth of a step
            self.emit("local.get", &last);
            self.emit("local.get", &by);
            self.emit("f64.const", if has_last { 1e-6 } else { -1e-6 });
            self.emit("f64.mul", ());
            self.emit("f64.add", ());
            self.emit("local.set", &last);
        }
        let past = if has_last || wasm == Wasm::F64 { ["gt", "lt"] } else { ["ge", "le"] };
        self.repeat(|to, stop, skip| {
            // Counting up it stops above the end, counting down below it
            for op in past {
                to.emit("local.get", &counter);
                to.emit("local.get", &last);
                to.emit_for(wasm, op, ());
            }
            to.emit("local.get", &by);
            to.emit_for(wasm, "const", zero(wasm));
            to.emit_for(wasm, "gt", ());
            to.emit("select", ());
            to.emit("br_if", stop);
            to.emit("local.get", &counter);
            if wasm == Wasm::I64 && to.program.types.real(to.program.vars[var].ty) == DECIMAL {
                to.emit("f64.convert_i64_s", ());
            }
            to.set(var);
            to.loop_body(stop, skip, body);
            let next = to.local("next", wasm);
            to.emit("local.get", &counter);
            to.emit("local.get", &by);
            to.emit_for(wasm, "add", ());
            to.emit("local.tee", &next);
            to.emit("local.get", &counter);
            to.emit_for(wasm, "eq", ());
            to.fail_if(STEP_TOO_SMALL, place);
            if wasm == Wasm::I64 {
                // Past the biggest number there is, so past the end too
                for (a, b) in [(&next, &counter), (&next, &by)] {
                    to.emit("local.get", a);
                    to.emit("local.get", b);
                    to.emit("i64.xor", ());
                }
                to.emit("i64.and", ());
                to.emit("i64.const", 0);
                to.emit("i64.lt_s", ());
                to.emit("br_if", stop);
            }
            to.emit("local.get", &next);
            to.emit("local.set", &counter);
        });
    }

    fn each(&mut self, var: VarId, list: &Expr, body: &[Do]) {
        let from = self.local("from", Wasm::I32);
        self.value(list);
        self.emit("local.set", &from);
        self.root(&from);
        let position = self.local("position", Wasm::I32);
        self.emit("i32.const", 0);
        self.emit("local.set", &position);
        let item = self.program.types.item(list.ty);
        self.repeat(|to, stop, skip| {
            to.emit("local.get", &position);
            to.emit("local.get", &from);
            // The size of a list is in its fourth number, and that of a text in its first
            to.emit("i32.load", if item.is_some() { 12 } else { 0 });
            to.emit("i32.ge_u", ());
            to.emit("br_if", stop);
            if let Some(item) = item {
                to.push_item(&from, &position, item);
                if item == WHOLE && to.program.vars[var].ty == DECIMAL {
                    to.emit("f64.convert_i64_s", ());
                }
                to.set(var);
                to.emit("i32.const", 1);
            } else {
                to.emit("local.get", &from);
                to.emit("local.get", &position);
                to.emit("call", "$text_character");
                let character = to.hold(Wasm::I32);
                to.emit("local.tee", &character);
                to.set(var);
                to.emit("local.get", &character);
                to.emit("i32.load", 0);
            }
            // How far to go is on the stack: one item, or the bytes of a character
            to.emit("local.get", &position);
            to.emit("i32.add", ());
            to.emit("local.set", &position);
            to.loop_body(stop, skip, body);
        });
    }

    /// An item of a list that is there for sure
    fn push_item(&mut self, list: &Name, position: &Name, item: Type) {
        self.emit("local.get", list);
        self.emit("i32.load", 8);
        self.emit("local.get", position);
        self.emit("i32.const", self.program.types.size(item));
        self.emit("i32.mul", ());
        self.emit("i32.add", ());
        self.emit_for(self.wasm(item), "load", 8);
    }

    // Values

    /// A number that has to be whole: a place, or a number of times
    fn whole(&mut self, value: &Expr) {
        self.value(value);
        if self.wasm(value.ty) == Wasm::F64 {
            self.position(value.place);
            self.emit("call", "$exact");
        }
    }

    /// The size of an item, and whether that is an address
    fn item_kind(&mut self, ty: Type) {
        self.emit("i32.const", self.program.types.size(ty));
        self.emit("i32.const", i32::from(self.is_address(ty)));
    }

    /// The object on the stack has to be one. Returns its class.
    fn there(&mut self, object: &Expr, field: usize) -> usize {
        let class = self.program.types.class(object.ty).unwrap();
        if self.none.is_some() {
            self.push_text(&self.program.classes[class].fields[field].name);
            self.position(object.place);
            self.emit("call", "$there");
        }
        class
    }

    fn value(&mut self, value: &Expr) {
        let ty = self.program.types.real(value.ty);
        match &value.what {
            What::Whole(number) => self.emit("i64.const", *number),
            What::Decimal(number) => self.emit("f64.const", *number),
            What::Text(text) => self.push_text(text),
            What::Truth(truth) => self.emit("i32.const", i32::from(*truth)),
            What::Var(var) => match self.vars.get(var).cloned() {
                Some(name) => self.emit(if self.program.vars[*var].is_global { "global.get" } else { "local.get" }, name),
                // Made in a branch that was left out, so it still has its first value
                None => {
                    let wasm = self.wasm(ty);
                    self.emit_for(wasm, "const", zero(wasm));
                }
            },
            What::Binary(op, left, right) => self.binary(*op, left, right, value),
            What::Not(inside) => {
                self.value(inside);
                self.emit("i32.eqz", ());
            }
            What::Negative(inside) if ty == DECIMAL => {
                self.value(inside);
                self.emit("f64.neg", ());
            }
            What::Negative(inside) => {
                self.emit("i64.const", 0);
                self.value(inside);
                self.position(value.place);
                self.emit("call", "$whole_sub");
            }
            What::Call(function, args) => {
                for (i, arg) in args.iter().enumerate() {
                    self.operand(arg, &args[i + 1..].iter().collect::<Vec<_>>());
                }
                self.emit("call", self.names[*function].clone());
            }
            What::Function(place) => {
                let name = self.program.values[*place].map(|copy| self.names[copy].clone());
                let table = &mut self.module.table;
                let number = name.map_or(0, |name| 1 + table.iter().position(|own| *own == name).unwrap_or_else(|| {
                    table.push(name);
                    table.len() - 1
                }));
                self.emit("i32.const", number);
            }
            What::CallValue(function, args) => {
                for (i, arg) in args.iter().enumerate() {
                    self.operand(arg, &args[i + 1..].iter().chain([&**function]).collect::<Vec<_>>());
                }
                self.value(function);
                let params = args.iter().map(|arg| self.wasm(arg.ty)).collect();
                self.emit("call_indirect", Arg::Signature(Rc::new((params, (ty != NOTHING).then(|| self.wasm(ty))))));
            }
            What::None => self.emit("i32.const", 0),
            What::New(class, fields) => self.object(*class, fields),
            What::Field(object, field) => {
                self.value(object);
                let class = self.there(object, *field);
                let offset = self.layouts[class].offsets[*field];
                self.emit_for(self.wasm(ty), "load", offset);
            }
            What::Read(file) | What::Exists(file) => {
                self.value(file);
                self.position(file.place);
                self.emit("call", if matches!(value.what, What::Read(_)) { "$read" } else { "$exists" });
            }
            What::List(items) => self.list(items, self.program.types.item(ty).unwrap_or(WHOLE), items.iter().any(calls)),
            What::Item(list, place) => {
                self.operand(list, &[place]);
                self.whole(place);
                if self.program.types.is_text(list.ty) {
                    self.position(place.place);
                    self.emit("call", "$text_at");
                } else {
                    self.emit("i32.const", self.program.types.size(ty));
                    self.position(place.place);
                    self.emit("call", "$list_item");
                    self.emit_for(self.wasm(ty), "load", 0);
                }
            }
            What::Length(inside) => {
                self.value(inside);
                if self.program.types.is_text(inside.ty) {
                    self.emit("call", "$text_length");
                } else {
                    self.emit("i32.load", 12);
                    self.emit("i64.extend_i32_u", ());
                }
                if ty == DECIMAL {
                    self.emit("f64.convert_i64_s", ());
                }
            }
            What::Answer(question) => {
                if let Some(question) = question {
                    self.value(question);
                    self.emit("call", "$show");
                }
                self.emit("call", "$ask");
            }
            What::Convert(inside) => {
                self.value(inside);
                self.convert(inside.ty, ty, value.place, false);
            }
            What::Cut(inside) => {
                self.value(inside);
                self.emit("f64.trunc", ());
            }
            What::Broken => unreachable!(),
        }
    }

    fn list(&mut self, items: &[Expr], item: Type, is_busy: bool) {
        self.emit("i32.const", items.len());
        self.item_kind(item);
        self.emit("call", "$new_list");
        if items.is_empty() {
            return;
        }
        let list = self.hold(Wasm::I32);
        self.emit("local.set", &list);
        if is_busy {
            self.root(&list);
        }
        let size = self.program.types.size(item);
        for (i, value) in items.iter().enumerate() {
            self.emit("local.get", &list);
            self.emit("i32.load", 8);
            self.value(value);
            self.emit_for(self.wasm(item), "store", 8 + i as u32 * size);
        }
        self.emit("local.get", &list);
    }

    fn object(&mut self, class: usize, fields: &[Expr]) {
        let Layout { size, addresses, .. } = self.layouts[class];
        self.emit("i32.const", size);
        self.emit("i32.const", addresses);
        self.emit("call", "$new_object");
        let object = self.hold(Wasm::I32);
        self.emit("local.set", &object);
        if fields.iter().any(calls) {
            self.root(&object);
        }
        for (i, value) in fields.iter().enumerate() {
            self.emit("local.get", &object);
            self.value(value);
            self.emit_for(self.wasm(value.ty), "store", self.layouts[class].offsets[i]);
        }
        self.emit("local.get", &object);
    }

    fn binary(&mut self, op: Op, left: &Expr, right: &Expr, value: &Expr) {
        self.operand(left, &[right]);
        match op {
            // The right side only runs when the left side didn't decide it
            Op::And => {
                self.open_if("and", Some(Wasm::I32));
                self.value(right);
                self.emit("else", ());
                self.emit("i32.const", 0);
                return self.end();
            }
            Op::Or => {
                self.open_if("or", Some(Wasm::I32));
                self.emit("i32.const", 1);
                self.emit("else", ());
                self.value(right);
                return self.end();
            }
            _ => self.value(right),
        }
        let compare = match op {
            Op::Equal => "eq", Op::NotEqual => "ne", Op::Less => "lt", Op::More => "gt", Op::AtMost => "le", Op::AtLeast => "ge",
            _ => return self.operate(op, value),
        };
        if self.program.types.is_text(left.ty) {
            self.emit("call", "$text_compare");
            self.emit("i32.const", 0);
            self.emit_for(Wasm::I32, compare, ());
        } else {
            self.emit_for(self.wasm(left.ty), compare, ());
        }
    }

    /// + - * / % ^ with the two values on the stack
    fn operate(&mut self, op: Op, value: &Expr) {
        let ty = self.program.types.real(value.ty);
        if self.program.types.is_text(value.ty) {
            return self.emit("call", "$text_join");
        }
        if ty == WHOLE {
            self.position(value.place);
            return self.emit("call", match op {
                Op::Plus => "$whole_add",
                Op::Minus => "$whole_sub",
                Op::Times => "$whole_mul",
                Op::Divide => "$whole_div",
                Op::Rest => "$whole_mod",
                _ => "$whole_pow",
            });
        }
        match op {
            Op::Plus => self.emit("f64.add", ()),
            Op::Minus => self.emit("f64.sub", ()),
            Op::Times => self.emit("f64.mul", ()),
            Op::Power => self.emit("call", "$pow"),
            _ => {
                self.position(value.place);
                self.emit("call", if op == Op::Divide { "$decimal_div" } else { "$decimal_mod" });
            }
        }
        self.position(value.place);
        self.emit("call", "$decimal_check");
    }

    /// Turn the value on the stack into another type. Inside of an object another
    /// object is only its name, because two of them can be in each other.
    fn convert(&mut self, found: Type, wanted: Type, place: Place, is_inside: bool) {
        let types = &self.program.types;
        let found = types.real(found);
        if types.signature(found).is_some() {
            self.emit("drop", ());
            return self.push_text("a function");
        }
        if types.is_object(found) && (is_inside || types.class(found).is_none()) {
            let none = self.none.clone().unwrap_or("".into());
            let name = types.class(found).map_or(none.clone(), |class| self.program.classes[class].name.clone());
            self.open_if("object", Some(Wasm::I32));
            self.push_text(&name);
            self.emit("else", ());
            self.push_text(&none);
            return self.end();
        }
        if found == TEXT {
            match wanted {
                TRUTH => for truth in self.truths.clone() {
                    self.push_text(&truth);
                },
                TEXT => return,
                _ => {}
            }
            self.position(place);
            return self.emit("call", match wanted { WHOLE => "$text_to_whole", DECIMAL => "$text_to_decimal", _ => "$text_to_truth" });
        }
        match (found, wanted) {
            (WHOLE, DECIMAL) => self.emit("f64.convert_i64_s", ()),
            (DECIMAL, WHOLE) => {
                self.position(place);
                self.emit("call", "$decimal_to_whole");
            }
            (WHOLE, _) => self.emit("call", "$whole_to_text"),
            (DECIMAL, _) => self.emit("call", if self.is_decimal { "$number_to_text" } else { "$decimal_to_text" }),
            (TRUTH, _) => {
                let [yes, no] = self.truths.clone();
                self.open_if("truth", Some(Wasm::I32));
                self.push_text(&yes);
                self.emit("else", ());
                self.push_text(&no);
                self.end();
            }
            _ => {
                let maker = self.maker(found, is_inside);
                self.emit("call", maker);
            }
        }
    }

    /// The function that makes a text of a type of list, or of a class
    fn maker(&mut self, ty: Type, is_inside: bool) -> Name {
        let key = format!("{} {is_inside}", self.program.types.key(ty));
        if let Some(known) = self.maker_of.get(&key) {
            return known.clone();
        }
        let name: Name = format!("{TO_TEXT}{}", self.maker_of.len()).into();
        self.maker_of.insert(key, name.clone());
        // Nothing in there gives memory back, so the addresses are safe
        let built = match self.program.types.item(ty) {
            Some(item) => self.list_to_text(name.clone(), item, is_inside),
            None => self.object_to_text(name.clone(), self.program.types.class(ty).unwrap()),
        };
        self.makers.push(built);
        name
    }

    /// Ship(name: Anne, gold: 5)
    fn object_to_text(&mut self, name: Name, class: usize) -> Built {
        let program = self.program;
        let Class { name: own, fields } = &program.classes[class];
        let object: Name = "$object".into();
        self.building(Made::new(name, vec![(object.clone(), Wasm::I32)], Some(Wasm::I32)), |to| {
            if let Some(none) = to.none.clone() {
                to.emit("local.get", &object);
                to.emit("i32.eqz", ());
                to.open_if("nothing", None);
                to.push_text(&none);
                to.emit("return", ());
                to.end();
            }
            to.push_text(&format!("{own}("));
            for (i, field) in fields.iter().enumerate() {
                to.push_text(&format!("{}{}: ", if i > 0 { ", " } else { "" }, field.name));
                to.emit("call", "$text_join");
                to.emit("local.get", &object);
                to.emit_for(to.wasm(field.ty), "load", to.layouts[class].offsets[i]);
                to.convert(field.ty, TEXT, Place::default(), true);
                to.emit("call", "$text_join");
            }
            to.push_text(")");
            to.emit("call", "$text_join");
        })
    }

    /// [1, 2, 3]
    fn list_to_text(&mut self, name: Name, item: Type, is_inside: bool) -> Built {
        let (list, text, i): (Name, Name, Name) = ("$list".into(), "$text".into(), "$i".into());
        let mut function = Made::new(name, vec![(list.clone(), Wasm::I32)], Some(Wasm::I32));
        function.locals = vec![(text.clone(), Wasm::I32), (i.clone(), Wasm::I32)];
        self.building(function, |to| {
            to.push_text("[");
            to.emit("local.set", &text);
            let (done, again) = (to.label("done"), to.label("again"));
            to.open("block", &done);
            to.open("loop", &again);
            to.emit("local.get", &i);
            to.emit("local.get", &list);
            to.emit("i32.load", 12);
            to.emit("i32.ge_u", ());
            to.emit("br_if", &done);
            to.emit("local.get", &text);
            to.emit("local.get", &i);
            to.open_if("others", Some(Wasm::I32));
            to.push_text(", ");
            to.emit("else", ());
            to.push_text("");
            to.end();
            to.emit("call", "$text_join");
            to.push_item(&list, &i, item);
            to.convert(item, TEXT, Place::default(), is_inside);
            to.emit("call", "$text_join");
            to.emit("local.set", &text);
            to.emit("local.get", &i);
            to.emit("i32.const", 1);
            to.emit("i32.add", ());
            to.emit("local.set", &i);
            to.emit("br", &again);
            to.end();
            to.end();
            to.emit("local.get", &text);
            to.push_text("]");
            to.emit("call", "$text_join");
        })
    }
}
