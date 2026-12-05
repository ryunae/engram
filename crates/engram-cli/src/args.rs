//! argparse 해석을 옮겼다. 줄인 플래그, `-1` 과 공백 든 값, `--`, `-h` 의 순서가 종료 코드를 바꾼다. argparse 3.15 의 `_parse_known_args` 와 같은 순서로 간다.

use std::collections::{HashMap, HashSet};

use engram_core::json::Value;
use engram_core::py;
use regex::Regex;

pub type Conv = fn(&str) -> Result<Value, String>;

#[derive(Clone, Copy, PartialEq)]
pub enum Nargs {
    One,
    Optional,
    ZeroOrMore,
    OneOrMore,
    Zero,
    Parser,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Store,
    True,
    Append,
    Help,
    Sub,
}

#[derive(Clone)]
pub struct Arg {
    pub flags: Vec<&'static str>,
    pub dest: String,
    pub nargs: Nargs,
    pub act: Act,
    pub conv: Option<Conv>,
    pub required: bool,
    pub choices: Vec<&'static str>,
    pub default: Value,
    pub mutex: bool,
    /// 참이면 앞글자 줄임을 받지 않는다. 전체 글자와 `--flag=` 만 맞는다.
    pub exact: bool,
    pub help: &'static str,
}

impl Arg {
    fn base(flags: Vec<&'static str>, dest: &str) -> Arg {
        Arg {
            flags,
            dest: dest.to_owned(),
            nargs: Nargs::One,
            act: Act::Store,
            conv: None,
            required: false,
            choices: Vec::new(),
            default: Value::Null,
            mutex: false,
            exact: false,
            help: "",
        }
    }

    /// 자리 인자. 기본은 꼭 있어야 한다.
    pub fn pos(dest: &str) -> Arg {
        Arg { required: true, ..Arg::base(Vec::new(), dest) }
    }

    /// `--source-key` 의 dest 는 `source_key` 다.
    pub fn opt(flag: &'static str) -> Arg {
        Arg::base(vec![flag], &flag.trim_start_matches('-').replace('-', "_"))
    }

    pub fn flag(flag: &'static str) -> Arg {
        Arg { nargs: Nargs::Zero, act: Act::True, default: Value::Bool(false), ..Arg::opt(flag) }
    }

    pub fn dest(mut self, dest: &str) -> Arg {
        self.dest = dest.to_owned();
        self
    }

    pub fn conv(mut self, f: Conv) -> Arg {
        self.conv = Some(f);
        self
    }

    pub fn req(mut self) -> Arg {
        self.required = true;
        self
    }

    pub fn req_if(mut self, yes: bool) -> Arg {
        self.required = yes;
        self
    }

    pub fn choices(mut self, c: &[&'static str]) -> Arg {
        self.choices = c.to_vec();
        self
    }

    pub fn nargs(mut self, n: Nargs) -> Arg {
        self.nargs = n;
        self.required = matches!(n, Nargs::One | Nargs::OneOrMore);
        self
    }

    pub fn append(mut self) -> Arg {
        self.act = Act::Append;
        self
    }

    pub fn default(mut self, v: Value) -> Arg {
        self.default = v;
        self
    }

    pub fn mutex(mut self) -> Arg {
        self.mutex = true;
        self
    }

    /// 잘린 글자로는 켜지지 않게 한다. 지우기의 `--apply` 처럼 잘못 맞으면 안 되는 플래그에 쓴다.
    pub fn exact(mut self) -> Arg {
        self.exact = true;
        self
    }

    pub fn help(mut self, h: &'static str) -> Arg {
        self.help = h;
        self
    }
}

pub struct Parser {
    pub prog: String,
    pub about: &'static str,
    pub args: Vec<Arg>,
    /// `Act::Sub` 인자의 이름에서 다음 해석기를 만든다.
    pub sub: Option<fn(&str, &str) -> Option<Parser>>,
}

/// 해석이 멈춘 까닭.
pub enum Halt {
    /// `parser.error`, 종료 2
    Usage(String),
    /// `--help`, 종료 0
    Help(String),
}

#[derive(Default)]
pub struct Ns {
    vals: HashMap<String, Value>,
    extras: Vec<String>,
}

impl Ns {
    pub fn set(&mut self, k: &str, v: Value) {
        self.vals.insert(k.to_owned(), v);
    }

    /// `a.x`. 없으면 None 처럼 본다.
    pub fn get(&self, k: &str) -> &Value {
        self.vals.get(k).unwrap_or(&Value::Null)
    }

    pub fn str(&self, k: &str) -> Option<&str> {
        match self.get(k) {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn on(&self, k: &str) -> bool {
        py::truthy(self.get(k))
    }

    pub fn has(&self, k: &str) -> bool {
        !matches!(self.get(k), Value::Null)
    }
}

type Tuple = (Option<usize>, String, Option<String>, Option<String>);

fn usage_of(p: &Parser) -> String {
    let parts: Vec<String> = p
        .args
        .iter()
        .map(|a| match (a.flags.first(), a.act) {
            (Some(f), Act::True | Act::Help) => format!("[{f}]"),
            (Some(f), _) if a.required => format!("{f} {}", a.dest.to_uppercase()),
            (Some(f), _) => format!("[{f} {}]", a.dest.to_uppercase()),
            (None, Act::Sub) => "<명령>".to_owned(),
            (None, _) => match a.nargs {
                Nargs::Optional => format!("[{}]", a.dest),
                Nargs::ZeroOrMore => format!("[{} ...]", a.dest),
                Nargs::OneOrMore => format!("{} ...", a.dest),
                _ => a.dest.clone(),
            },
        })
        .collect();
    format!("usage: {} {}", p.prog, parts.join(" "))
}

impl Parser {
    fn fail(&self, msg: impl AsRef<str>) -> Halt {
        Halt::Usage(format!("{}\n{}: error: {}", usage_of(self), self.prog, py::plain(msg.as_ref())))
    }

    fn help_text(&self) -> String {
        let mut out = format!("{}\n", usage_of(self));
        if !self.about.is_empty() {
            out += &format!("\n{}\n", self.about);
        }
        for a in &self.args {
            let name = if a.flags.is_empty() { a.dest.clone() } else { a.flags.join(", ") };
            out += &format!("  {name}  {}\n", a.help);
            if a.act == Act::Sub {
                for c in &a.choices {
                    let about = (self.sub.expect("Sub 에는 다음 해석기가 있다"))(&self.prog, c).map_or("", |p| p.about);
                    out += &format!("    {c}  {about}\n");
                }
            }
        }
        out
    }

    fn option_index(&self, flag: &str) -> Option<usize> {
        self.args.iter().position(|a| a.flags.contains(&flag))
    }

    /// 앞글자로 찾을 수 있는 플래그. `exact` 는 뺀다.
    fn prefix_flags(&self) -> impl Iterator<Item = (usize, &'static str)> + '_ {
        self.args.iter().enumerate().filter(|(_, a)| !a.exact).flat_map(|(i, a)| a.flags.iter().map(move |f| (i, *f)))
    }

    fn parse_optional(&self, s: &str) -> Option<Vec<Tuple>> {
        if !s.starts_with('-') {
            return None;
        }
        if let Some(i) = self.option_index(s) {
            return Some(vec![(Some(i), s.to_owned(), None, None)]);
        }
        if s.chars().count() == 1 {
            return None;
        }
        if let Some((flag, val)) = s.split_once('=')
            && let Some(i) = self.option_index(flag)
        {
            return Some(vec![(Some(i), flag.to_owned(), Some("=".to_owned()), Some(val.to_owned()))]);
        }
        let tuples = self.option_tuples(s);
        if !tuples.is_empty() {
            return Some(tuples);
        }
        let mut rest = s.chars().skip(1).peekable();
        if rest.peek() == Some(&'.') {
            rest.next();
        }
        // `-\.?\d`. re 의 \d 는 유니코드 숫자다
        if rest.next().is_some_and(|c| engram_core::decimal(c).is_some()) {
            return None;
        }
        if s.contains(' ') {
            return None;
        }
        Some(vec![(None, s.to_owned(), None, None)])
    }

    fn option_tuples(&self, s: &str) -> Vec<Tuple> {
        let (prefix, sep, explicit) = match s.split_once('=') {
            Some((p, v)) => (p, Some("=".to_owned()), Some(v.to_owned())),
            None => (s, None, None),
        };
        let mut out = Vec::new();
        if s.starts_with("--") {
            for (i, f) in self.prefix_flags() {
                if f.starts_with(prefix) {
                    out.push((Some(i), f.to_owned(), sep.clone(), explicit.clone()));
                }
            }
        } else {
            let short: String = s.chars().take(2).collect();
            let tail: String = s.chars().skip(2).collect();
            for (i, f) in self.prefix_flags() {
                if f == short {
                    out.push((Some(i), f.to_owned(), Some(String::new()), Some(tail.clone())));
                } else if f.starts_with(prefix) {
                    out.push((Some(i), f.to_owned(), sep.clone(), explicit.clone()));
                }
            }
        }
        out
    }

    fn nargs_pattern(&self, a: &Arg) -> &'static str {
        let option = !a.flags.is_empty();
        match a.nargs {
            Nargs::One => {
                if option {
                    "([A])"
                } else {
                    "(-*A-*)"
                }
            }
            Nargs::Optional => {
                if option {
                    "(A?)"
                } else {
                    "(-*A?-*)"
                }
            }
            Nargs::ZeroOrMore => {
                if option {
                    "(A*)"
                } else {
                    "(-*[A-]*)"
                }
            }
            Nargs::OneOrMore => {
                if option {
                    "(A+)"
                } else {
                    "(-*A[A-]*)"
                }
            }
            Nargs::Zero => "([AO]{0})",
            Nargs::Parser => "(-*A[-AO]*)",
        }
    }

    fn match_argument(&self, a: &Arg, pattern: &str) -> Result<usize, Halt> {
        let re = Regex::new(&format!("^{}", self.nargs_pattern(a))).expect("고정 패턴");
        match re.captures(pattern) {
            Some(c) => Ok(c.get(1).map_or(0, |m| m.len())),
            None => Err(self.fail(format!("argument {}: expected one argument", a.flags.join("/")))),
        }
    }

    fn match_partial(&self, actions: &[usize], pattern: &str) -> Vec<usize> {
        for i in (1..=actions.len()).rev() {
            let joined: String = actions[..i].iter().map(|&a| self.nargs_pattern(&self.args[a])).collect();
            let re = Regex::new(&format!("^{joined}")).expect("고정 패턴");
            if let Some(c) = re.captures(pattern) {
                let mut result: Vec<usize> = c.iter().skip(1).map(|m| m.map_or(0, |x| x.len())).collect();
                let end = c.get(0).expect("전체 일치").end();
                if pattern.as_bytes().get(end) == Some(&b'O') {
                    while result.last() == Some(&0) {
                        result.pop();
                    }
                }
                return result;
            }
        }
        Vec::new()
    }

    fn value(&self, a: &Arg, s: &str) -> Result<Value, Halt> {
        let v = match a.conv {
            Some(f) => f(s).map_err(|m| self.fail(format!("argument {}: {m}", name_of(a))))?,
            None => Value::str(s),
        };
        if !a.choices.is_empty() && !matches!(&v, Value::Str(x) if a.choices.contains(&x.as_str())) {
            return Err(self.fail(format!("argument {}: invalid choice: {}", name_of(a), py::repr(&v))));
        }
        Ok(v)
    }

    fn take(&self, st: &mut State, at: usize, strings: Vec<String>, ns: &mut Ns) -> Result<(), Halt> {
        let a = &self.args[at];
        st.seen.insert(at);
        let values = match a.nargs {
            Nargs::Optional if strings.is_empty() => a.default.clone(),
            Nargs::ZeroOrMore if strings.is_empty() => {
                if matches!(a.default, Value::Null) {
                    Value::List(Vec::new())
                } else {
                    a.default.clone()
                }
            }
            Nargs::One | Nargs::Optional if strings.len() == 1 => self.value(a, &strings[0])?,
            Nargs::Parser => {
                let name = &strings[0];
                if !a.choices.contains(&name.as_str()) {
                    return Err(self.fail(format!("argument {}: invalid choice: {}", a.dest, py::repr(&Value::str(name)))));
                }
                Value::List(strings.iter().cloned().map(Value::Str).collect())
            }
            _ => Value::List(strings.iter().map(|s| self.value(a, s)).collect::<Result<_, _>>()?),
        };
        if !a.flags.is_empty() || !strings.is_empty() {
            st.non_default.insert(at);
            if a.mutex {
                for (other, b) in self.args.iter().enumerate() {
                    if other != at && b.mutex && st.non_default.contains(&other) {
                        return Err(self.fail(format!("argument {}: not allowed with argument {}", name_of(a), name_of(b))));
                    }
                }
            }
        }
        match a.act {
            Act::Store => ns.set(&a.dest, values),
            Act::True => ns.set(&a.dest, Value::Bool(true)),
            Act::Append => {
                let mut items = match ns.get(&a.dest) {
                    Value::List(x) => x.clone(),
                    _ => Vec::new(),
                };
                items.push(values);
                ns.set(&a.dest, Value::List(items));
            }
            Act::Help => return Err(Halt::Help(self.help_text())),
            Act::Sub => {
                let name = &strings[0];
                ns.set(&a.dest, Value::str(name));
                let make = self.sub.expect("Sub 에는 다음 해석기가 있다");
                let parser = make(&self.prog, name).ok_or_else(|| self.fail("unknown parser"))?;
                let mut extras = parser.parse_known(&strings[1..], ns)?;
                ns.extras.append(&mut extras);
            }
        }
        Ok(())
    }

    fn consume_optional(&self, st: &mut State, start: usize, strings: &[String], ns: &mut Ns) -> Result<usize, Halt> {
        let tuples = &st.options[&start];
        if tuples.len() > 1 {
            return Err(self.fail(format!("ambiguous option: {}", strings[start])));
        }
        let (mut action, mut flag, mut sep, mut explicit) = tuples[0].clone();
        let mut todo: Vec<(usize, Vec<String>)> = Vec::new();
        let stop;
        loop {
            let Some(at) = action else {
                st.extras.push(strings[start].clone());
                return Ok(start + 1);
            };
            let a = &self.args[at];
            if let Some(ex) = explicit.clone() {
                let count = self.match_argument(a, "A")?;
                if count == 0 && !flag[1..].starts_with('-') && !ex.is_empty() {
                    if sep.as_deref().is_some_and(|x| !x.is_empty()) || ex.starts_with('-') {
                        return Err(self.fail(format!(
                            "argument {}: ignored explicit argument {}",
                            name_of(a),
                            py::repr(&Value::str(&ex))
                        )));
                    }
                    todo.push((at, Vec::new()));
                    let first = ex.chars().next().expect("비어 있지 않다");
                    flag = format!("-{first}");
                    if let Some(next) = self.option_index(&flag) {
                        action = Some(next);
                        let tail = &ex[first.len_utf8()..];
                        if tail.is_empty() {
                            sep = None;
                            explicit = None;
                        } else if let Some(v) = tail.strip_prefix('=') {
                            sep = Some("=".to_owned());
                            explicit = Some(v.to_owned());
                        } else {
                            sep = Some(String::new());
                            explicit = Some(tail.to_owned());
                        }
                    } else {
                        st.extras.push(format!("-{ex}"));
                        stop = start + 1;
                        break;
                    }
                } else if count == 1 {
                    stop = start + 1;
                    todo.push((at, vec![ex]));
                    break;
                } else {
                    return Err(self.fail(format!("argument {}: ignored explicit argument {}", name_of(a), py::repr(&Value::str(&ex)))));
                }
            } else {
                let from = start + 1;
                let count = self.match_argument(a, &st.pattern[from..])?;
                stop = from + count;
                todo.push((at, strings[from..stop].to_vec()));
                break;
            }
        }
        for (at, args) in todo {
            self.take(st, at, args, ns)?;
        }
        Ok(stop)
    }

    fn consume_positionals(&self, st: &mut State, mut start: usize, strings: &[String], ns: &mut Ns) -> Result<usize, Halt> {
        let positionals = st.positionals.clone();
        let counts = self.match_partial(&positionals, &st.pattern[start..]);
        for (&at, &count) in positionals.iter().zip(&counts) {
            let mut args = strings[start..start + count].to_vec();
            if self.args[at].nargs == Nargs::Parser {
                if st.pattern.as_bytes()[start] == b'-' {
                    args.remove(0);
                }
            } else if st.pattern[start..start + count].contains('-')
                && let Some(i) = args.iter().position(|s| s == "--")
            {
                args.remove(i);
            }
            start += count;
            self.take(st, at, args, ns)?;
        }
        st.positionals = positionals[counts.len()..].to_vec();
        Ok(start)
    }

    /// `parse_known_args`. 하위 해석기의 값은 같은 Ns 에 넣는다.
    pub fn parse_known(&self, strings: &[String], ns: &mut Ns) -> Result<Vec<String>, Halt> {
        for a in &self.args {
            if a.act != Act::Help && !ns.vals.contains_key(&a.dest) {
                ns.set(&a.dest, a.default.clone());
            }
        }
        let mut st = State {
            options: HashMap::new(),
            pattern: String::new(),
            seen: HashSet::new(),
            non_default: HashSet::new(),
            extras: Vec::new(),
            positionals: (0..self.args.len()).filter(|&i| self.args[i].flags.is_empty()).collect(),
        };
        let mut it = strings.iter().enumerate();
        while let Some((i, s)) = it.next() {
            if s == "--" {
                st.pattern.push('-');
                for _ in it.by_ref() {
                    st.pattern.push('A');
                }
                break;
            }
            match self.parse_optional(s) {
                None => st.pattern.push('A'),
                Some(t) => {
                    st.options.insert(i, t);
                    st.pattern.push('O');
                }
            }
        }
        let max_option = st.options.keys().max().map_or(-1, |&m| m as isize);
        let mut start = 0usize;
        while start as isize <= max_option {
            let mut next = start;
            while next as isize <= max_option && !st.options.contains_key(&next) {
                next += 1;
            }
            if start != next {
                let end = self.consume_positionals(&mut st, start, strings, ns)?;
                if end > start {
                    start = end;
                    continue;
                }
                start = end;
            }
            if !st.options.contains_key(&start) {
                st.extras.extend_from_slice(&strings[start..next]);
                start = next;
            }
            start = self.consume_optional(&mut st, start, strings, ns)?;
        }
        let stop = self.consume_positionals(&mut st, start, strings, ns)?;
        st.extras.extend_from_slice(&strings[stop..]);
        let missing: Vec<String> =
            self.args.iter().enumerate().filter(|(i, a)| a.required && !st.seen.contains(i)).map(|(_, a)| name_of(a)).collect();
        if !missing.is_empty() {
            return Err(self.fail(format!("the following arguments are required: {}", missing.join(", "))));
        }
        st.extras.append(&mut ns.extras);
        Ok(st.extras)
    }

    /// `parse_args`.
    pub fn parse(&self, strings: &[String]) -> Result<Ns, Halt> {
        let mut ns = Ns::default();
        let extras = self.parse_known(strings, &mut ns)?;
        if !extras.is_empty() {
            return Err(self.fail(format!("unrecognized arguments: {}", extras.join(" "))));
        }
        Ok(ns)
    }
}

struct State {
    options: HashMap<usize, Vec<Tuple>>,
    pattern: String,
    seen: HashSet<usize>,
    non_default: HashSet<usize>,
    extras: Vec<String>,
    positionals: Vec<usize>,
}

fn name_of(a: &Arg) -> String {
    if a.flags.is_empty() { a.dest.clone() } else { a.flags.join("/") }
}
