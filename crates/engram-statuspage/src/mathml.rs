//! 본문의 수식(`$…$`, `$$…$$`)을 MathML 로 옮긴다. 그리는 일은 브라우저가 한다(스크립트·글꼴 파일 없음).
//!
//! LaTeX 수식 글의 자주 쓰는 부분만 안다. 모르는 명령은 `<merror>` 로 그 글자를 그대로 보여 준다.
//! `mdhtml` 과 같은 약속을 지킨다: 입력 글자는 모두 `e` 를 한 번 지나고, 태그와 속성은 이 파일의 고정 글자에서만 나온다.
//! 왼쪽부터 한 번만 읽고, 겹친 깊이가 `MAX_DEPTH` 를 넘으면 그리지 않는다(`None`, 부른 쪽이 원문을 그대로 보여 준다).

use crate::v::e;

const MAX_DEPTH: usize = 40;
const MAX_INDEX: usize = 40;
const EMPTY: &str = "<mrow></mrow>";

#[derive(Clone, Copy, PartialEq)]
enum Stop {
    Close,
    Amp,
    Break,
    Right,
    End,
}

#[derive(Clone, Copy, PartialEq)]
enum Sym {
    /// `<mi>`
    Ident,
    /// `<mo>`
    Op,
    /// 위아래에 범위를 다는 큰 연산자(∑). `<mo>`
    Big,
    /// 옆에 범위를 다는 큰 연산자(∫). `<mo>`
    Side,
}

/// 이름 → 글자.
const SYMBOLS: [(&str, Sym, &str); 137] = [
    ("Delta", Sym::Ident, "Δ"),
    ("Gamma", Sym::Ident, "Γ"),
    ("Im", Sym::Ident, "ℑ"),
    ("Lambda", Sym::Ident, "Λ"),
    ("Leftarrow", Sym::Op, "⇐"),
    ("Leftrightarrow", Sym::Op, "⇔"),
    ("Omega", Sym::Ident, "Ω"),
    ("Phi", Sym::Ident, "Φ"),
    ("Pi", Sym::Ident, "Π"),
    ("Psi", Sym::Ident, "Ψ"),
    ("Re", Sym::Ident, "ℜ"),
    ("Rightarrow", Sym::Op, "⇒"),
    ("Sigma", Sym::Ident, "Σ"),
    ("Theta", Sym::Ident, "Θ"),
    ("Xi", Sym::Ident, "Ξ"),
    ("aleph", Sym::Ident, "ℵ"),
    ("alpha", Sym::Ident, "α"),
    ("angle", Sym::Op, "∠"),
    ("approx", Sym::Op, "≈"),
    ("because", Sym::Op, "∵"),
    ("beta", Sym::Ident, "β"),
    ("bigcap", Sym::Big, "⋂"),
    ("bigcup", Sym::Big, "⋃"),
    ("bigoplus", Sym::Big, "⨁"),
    ("bigotimes", Sym::Big, "⨂"),
    ("bullet", Sym::Op, "∙"),
    ("cap", Sym::Op, "∩"),
    ("cdot", Sym::Op, "⋅"),
    ("cdots", Sym::Op, "⋯"),
    ("chi", Sym::Ident, "χ"),
    ("circ", Sym::Op, "∘"),
    ("cong", Sym::Op, "≅"),
    ("coprod", Sym::Big, "∐"),
    ("cup", Sym::Op, "∪"),
    ("ddots", Sym::Op, "⋱"),
    ("degree", Sym::Ident, "°"),
    ("delta", Sym::Ident, "δ"),
    ("div", Sym::Op, "÷"),
    ("dots", Sym::Op, "…"),
    ("ell", Sym::Ident, "ℓ"),
    ("emptyset", Sym::Ident, "∅"),
    ("epsilon", Sym::Ident, "ϵ"),
    ("equiv", Sym::Op, "≡"),
    ("eta", Sym::Ident, "η"),
    ("exists", Sym::Op, "∃"),
    ("forall", Sym::Op, "∀"),
    ("gamma", Sym::Ident, "γ"),
    ("ge", Sym::Op, "≥"),
    ("geq", Sym::Op, "≥"),
    ("gets", Sym::Op, "←"),
    ("gg", Sym::Op, "≫"),
    ("hbar", Sym::Ident, "ℏ"),
    ("iff", Sym::Op, "⟺"),
    ("iiint", Sym::Side, "∭"),
    ("iint", Sym::Side, "∬"),
    ("implies", Sym::Op, "⟹"),
    ("in", Sym::Op, "∈"),
    ("infty", Sym::Ident, "∞"),
    ("int", Sym::Side, "∫"),
    ("iota", Sym::Ident, "ι"),
    ("kappa", Sym::Ident, "κ"),
    ("lambda", Sym::Ident, "λ"),
    ("land", Sym::Op, "∧"),
    ("langle", Sym::Op, "⟨"),
    ("lceil", Sym::Op, "⌈"),
    ("ldots", Sym::Op, "…"),
    ("le", Sym::Op, "≤"),
    ("leftarrow", Sym::Op, "←"),
    ("leftrightarrow", Sym::Op, "↔"),
    ("leq", Sym::Op, "≤"),
    ("lfloor", Sym::Op, "⌊"),
    ("ll", Sym::Op, "≪"),
    ("lnot", Sym::Op, "¬"),
    ("lor", Sym::Op, "∨"),
    ("mapsto", Sym::Op, "↦"),
    ("mid", Sym::Op, "∣"),
    ("mp", Sym::Op, "∓"),
    ("mu", Sym::Ident, "μ"),
    ("nabla", Sym::Ident, "∇"),
    ("ne", Sym::Op, "≠"),
    ("neg", Sym::Op, "¬"),
    ("neq", Sym::Op, "≠"),
    ("ni", Sym::Op, "∋"),
    ("notin", Sym::Op, "∉"),
    ("nu", Sym::Ident, "ν"),
    ("oint", Sym::Side, "∮"),
    ("omega", Sym::Ident, "ω"),
    ("oplus", Sym::Op, "⊕"),
    ("otimes", Sym::Op, "⊗"),
    ("parallel", Sym::Op, "∥"),
    ("partial", Sym::Ident, "∂"),
    ("perp", Sym::Op, "⊥"),
    ("phi", Sym::Ident, "ϕ"),
    ("pi", Sym::Ident, "π"),
    ("pm", Sym::Op, "±"),
    ("prime", Sym::Op, "′"),
    ("prod", Sym::Big, "∏"),
    ("propto", Sym::Op, "∝"),
    ("psi", Sym::Ident, "ψ"),
    ("rangle", Sym::Op, "⟩"),
    ("rceil", Sym::Op, "⌉"),
    ("rfloor", Sym::Op, "⌋"),
    ("rho", Sym::Ident, "ρ"),
    ("rightarrow", Sym::Op, "→"),
    ("setminus", Sym::Op, "∖"),
    ("sigma", Sym::Ident, "σ"),
    ("sim", Sym::Op, "∼"),
    ("simeq", Sym::Op, "≃"),
    ("star", Sym::Op, "⋆"),
    ("subset", Sym::Op, "⊂"),
    ("subseteq", Sym::Op, "⊆"),
    ("sum", Sym::Big, "∑"),
    ("supset", Sym::Op, "⊃"),
    ("supseteq", Sym::Op, "⊇"),
    ("tau", Sym::Ident, "τ"),
    ("therefore", Sym::Op, "∴"),
    ("theta", Sym::Ident, "θ"),
    ("times", Sym::Op, "×"),
    ("to", Sym::Op, "→"),
    ("upsilon", Sym::Ident, "υ"),
    ("varepsilon", Sym::Ident, "ε"),
    ("varphi", Sym::Ident, "φ"),
    ("vartheta", Sym::Ident, "ϑ"),
    ("vdots", Sym::Op, "⋮"),
    ("vee", Sym::Op, "∨"),
    ("wedge", Sym::Op, "∧"),
    ("xi", Sym::Ident, "ξ"),
    ("zeta", Sym::Ident, "ζ"),
    ("{", Sym::Op, "{"),
    ("|", Sym::Op, "‖"),
    ("}", Sym::Op, "}"),
    // 글자 그대로 쓰는 것
    ("#", Sym::Op, "#"),
    ("$", Sym::Op, "$"),
    ("%", Sym::Op, "%"),
    ("&", Sym::Op, "&"),
    ("_", Sym::Op, "_"),
    ("backslash", Sym::Op, "\\"),
];

/// 곧게 쓰는 함수 이름. 뒤 넷은 범위를 아래에 단다.
const FUNCS: [&str; 26] = [
    "arccos", "arcsin", "arctan", "arg", "cos", "cosh", "cot", "csc", "deg", "det", "dim", "exp", "gcd", "hom", "ker", "lg", "ln", "log",
    "sec", "sin", "sinh", "tan", "tanh", "Pr", "mod", "sgn",
];
const LIMITS: [&str; 5] = ["lim", "max", "min", "sup", "inf"];

/// 띄우기 명령 → 너비(em).
const SPACES: [(&str, &str); 7] =
    [(",", "0.167"), (":", "0.222"), (">", "0.222"), (";", "0.278"), (" ", "0.278"), ("quad", "1"), ("qquad", "2")];

/// 위에 얹는 표시.
const ACCENTS: [(&str, &str); 10] = [
    ("hat", "^"),
    ("widehat", "^"),
    ("bar", "‾"),
    ("overline", "‾"),
    ("vec", "→"),
    ("overrightarrow", "→"),
    ("tilde", "~"),
    ("widetilde", "~"),
    ("dot", "˙"),
    ("ddot", "¨"),
];

/// 아무것도 그리지 않고 넘기는 명령.
const SILENT: [&str; 7] = ["limits", "nolimits", "displaystyle", "textstyle", "!", "big", "Big"];

/// 여러 줄 식(`aligned`, 환경 없이 쓴 `&`)의 칸 맞춤. 오른쪽·왼쪽이 번갈아 온다(`a &= b`).
const PAIRS: &str = "rl";

/// 표 모양 환경 → 양쪽 괄호와 칸 맞춤(`l`·`c`·`r` 이 칸마다 돌아가며 쓰인다. 비면 가운데).
const ENVS: [(&str, &str, &str, &str); 11] = [
    ("matrix", "", "", ""),
    ("pmatrix", "(", ")", ""),
    ("bmatrix", "[", "]", ""),
    ("Bmatrix", "{", "}", ""),
    ("vmatrix", "|", "|", ""),
    ("Vmatrix", "‖", "‖", ""),
    ("cases", "{", "", "l"),
    ("aligned", "", "", PAIRS),
    ("align", "", "", PAIRS),
    ("equation", "", "", ""),
    ("array", "", "", ""),
];

/// `\color`, `\textcolor` 의 색 이름 → 화면 색 토큰을 쓰는 클래스(밝은·어두운 화면 모두에서 읽힌다).
const TONES: [(&str, &str); 7] =
    [("red", "red"), ("green", "green"), ("blue", "blue"), ("orange", "orange"), ("yellow", "orange"), ("gray", "gray"), ("grey", "gray")];

/// 토큰이 없어 브라우저의 색 이름을 그대로 쓰는 것.
const PLAIN_COLORS: [&str; 8] = ["purple", "violet", "cyan", "teal", "magenta", "pink", "brown", "black"];

/// 색 이름이나 `#rgb`·`#rrggbb` → 여는 태그. 모르는 색이면 `None`(색 없이 그린다).
fn color_open(name: &str) -> Option<String> {
    let name = name.trim();
    if let Some((_, class)) = TONES.iter().find(|t| t.0 == name) {
        return Some(format!("<mrow class=\"tc-{class}\">"));
    }
    let hex = name.strip_prefix('#').is_some_and(|h| matches!(h.len(), 3 | 6) && h.chars().all(|c| c.is_ascii_hexdigit()));
    (hex || PLAIN_COLORS.contains(&name)).then(|| format!("<mrow mathcolor=\"{}\">", e(name)))
}

fn colored(name: &str, body: &str) -> String {
    let body = if body.is_empty() { EMPTY } else { body };
    match color_open(name) {
        Some(open) => format!("{open}{body}</mrow>"),
        None => format!("<mrow>{body}</mrow>"),
    }
}

struct Atom {
    html: String,
    /// 첨자를 위아래에 단다.
    limits: bool,
    /// 뒤에 인수가 바로 오면 조금 띄운다(sin x).
    func: bool,
}

fn atom(html: String) -> Option<Atom> {
    Some(Atom { html, limits: false, func: false })
}

fn tag(name: &str, text: &str) -> String {
    format!("<{name}>{}</{name}>", e(text))
}

fn mo(text: &str) -> String {
    if text.is_empty() { String::new() } else { tag("mo", text) }
}

fn mrow(items: &[String]) -> String {
    match items {
        [] => EMPTY.to_owned(),
        [one] => one.clone(),
        _ => format!("<mrow>{}</mrow>", items.concat()),
    }
}

fn error(text: &str) -> String {
    format!("<merror>{}</merror>", tag("mtext", text))
}

/// `\mathbb`, `\mathbf`, `\mathcal` 의 글자. 유니코드 수학 글자 자리로 옮긴다.
fn styled(kind: &str, c: char) -> char {
    let shift = |base: u32, from: char| char::from_u32(base + (c as u32 - from as u32)).unwrap_or(c);
    match (kind, c) {
        ("mathbb", 'C') => 'ℂ',
        ("mathbb", 'H') => 'ℍ',
        ("mathbb", 'N') => 'ℕ',
        ("mathbb", 'P') => 'ℙ',
        ("mathbb", 'Q') => 'ℚ',
        ("mathbb", 'R') => 'ℝ',
        ("mathbb", 'Z') => 'ℤ',
        ("mathbb", 'A'..='Z') => shift(0x1D538, 'A'),
        ("mathbb", 'a'..='z') => shift(0x1D552, 'a'),
        ("mathbb", '0'..='9') => shift(0x1D7D8, '0'),
        ("mathbf", 'A'..='Z') => shift(0x1D400, 'A'),
        ("mathbf", 'a'..='z') => shift(0x1D41A, 'a'),
        ("mathbf", '0'..='9') => shift(0x1D7CE, '0'),
        ("mathcal", 'B') => 'ℬ',
        ("mathcal", 'E') => 'ℰ',
        ("mathcal", 'F') => 'ℱ',
        ("mathcal", 'H') => 'ℋ',
        ("mathcal", 'I') => 'ℐ',
        ("mathcal", 'L') => 'ℒ',
        ("mathcal", 'M') => 'ℳ',
        ("mathcal", 'R') => 'ℛ',
        ("mathcal", 'A'..='Z') => shift(0x1D49C, 'A'),
        _ => c,
    }
}

struct Parser<'a> {
    t: &'a [char],
    i: usize,
    depth: usize,
    /// 열려 있는 `{`, `\left`, `\begin` 의 수. 주인 없는 닫는 글자는 버린다.
    groups: usize,
    lefts: usize,
    envs: usize,
    failed: bool,
    /// `\tag{…}` 로 적은 수식 번호(처음 것).
    label: Option<String>,
    /// `equation` 환경이라 번호를 차례로 매긴다.
    numbered: bool,
    /// `\nonumber`, `\notag`, `equation*`.
    unnumbered: bool,
}

impl<'a> Parser<'a> {
    fn new(t: &'a [char], depth: usize) -> Self {
        Parser { t, i: 0, depth, groups: 0, lefts: 0, envs: 0, failed: false, label: None, numbered: false, unnumbered: false }
    }

    fn peek(&self) -> Option<char> {
        self.t.get(self.i).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    /// `i` 에서 시작하는 명령 이름과 그 끝. 글자가 아니면 한 글자가 이름이다.
    fn command(&self, i: usize) -> Option<(String, usize)> {
        if self.t.get(i) != Some(&'\\') {
            return None;
        }
        let mut q = i + 1;
        while self.t.get(q).is_some_and(char::is_ascii_alphabetic) {
            q += 1;
        }
        if q == i + 1 && q < self.t.len() {
            q += 1;
        }
        Some((self.t[i + 1..q].iter().collect(), q))
    }

    /// 줄을 끝내는 글자와 그 끝.
    fn stop(&self) -> Option<(Stop, usize)> {
        match self.peek()? {
            '}' => Some((Stop::Close, self.i + 1)),
            '&' => Some((Stop::Amp, self.i + 1)),
            '\\' => {
                let (name, end) = self.command(self.i)?;
                match name.as_str() {
                    "\\" => Some((Stop::Break, end)),
                    "right" => Some((Stop::Right, end)),
                    "end" => Some((Stop::End, end)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn wanted(&self, stop: Stop) -> bool {
        match stop {
            Stop::Close => self.groups > 0,
            Stop::Amp | Stop::Break => true,
            Stop::Right => self.lefts > 0,
            Stop::End => self.envs > 0,
        }
    }

    /// 줄을 끝내는 글자 앞까지. 그 글자는 먹지 않는다.
    fn row(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        loop {
            self.skip_space();
            if let Some((stop, end)) = self.stop() {
                if self.wanted(stop) {
                    return out;
                }
                self.i = end;
                continue;
            }
            if self.peek().is_none() || self.failed {
                return out;
            }
            let html = self.item();
            if !html.is_empty() {
                out.push(html);
            }
        }
    }

    /// `&` 와 `\\` 로 나눈 칸들. 다른 끝 글자 앞에서 멈춘다.
    fn table(&mut self) -> Vec<Vec<Vec<String>>> {
        let (mut rows, mut cells) = (Vec::new(), Vec::new());
        loop {
            cells.push(self.row());
            match self.stop() {
                Some((Stop::Amp, end)) => self.i = end,
                Some((Stop::Break, end)) => {
                    self.i = end;
                    rows.push(std::mem::take(&mut cells));
                }
                _ => break,
            }
        }
        if cells.len() > 1 || cells.iter().any(|c| !c.is_empty()) || rows.is_empty() {
            rows.push(cells);
        }
        rows
    }

    /// 원자 하나와 뒤에 붙은 첨자.
    fn item(&mut self) -> String {
        let Some(base) = self.atom() else { return String::new() };
        let (mut sub, mut sup, mut primes) = (None, None, String::new());
        loop {
            self.skip_space();
            match self.peek() {
                Some('^') if sup.is_none() => {
                    self.i += 1;
                    sup = Some(self.arg());
                }
                Some('_') if sub.is_none() => {
                    self.i += 1;
                    sub = Some(self.arg());
                }
                Some('\'') if sup.is_none() => {
                    self.i += 1;
                    primes += "<mo>′</mo>";
                }
                _ => break,
            }
        }
        if !primes.is_empty() {
            sup = Some(match sup {
                Some(s) => format!("<mrow>{primes}{s}</mrow>"),
                None => primes,
            });
        }
        let body = if base.html.is_empty() { EMPTY } else { &base.html };
        let (under, over, both) = if base.limits { ("munder", "mover", "munderover") } else { ("msub", "msup", "msubsup") };
        let mut out = match (sub, sup) {
            (None, None) => base.html.clone(),
            (Some(a), None) => format!("<{under}>{body}{a}</{under}>"),
            (None, Some(b)) => format!("<{over}>{body}{b}</{over}>"),
            (Some(a), Some(b)) => format!("<{both}>{body}{a}{b}</{both}>"),
        };
        if base.func && self.peek().is_some_and(|c| !matches!(c, '(' | '[' | ')' | ']' | '}' | ',' | '&')) {
            out += "<mspace width=\"0.167em\"></mspace>";
        }
        out
    }

    /// 첨자나 명령의 인수 하나. `{…}` 이거나 글자 하나다.
    fn arg(&mut self) -> String {
        self.skip_space();
        let html = match self.peek() {
            None => String::new(),
            Some(c) if c.is_ascii_digit() => {
                self.i += 1;
                tag("mn", &c.to_string())
            }
            Some('^' | '_') => String::new(),
            Some(_) if self.stop().is_some() => String::new(),
            Some(_) => self.atom().map(|a| a.html).unwrap_or_default(),
        };
        if html.is_empty() { EMPTY.to_owned() } else { html }
    }

    /// `{…}` 안의 글자를 그대로. 여는 괄호가 없으면 `None`.
    fn raw(&mut self) -> Option<String> {
        self.skip_space();
        if self.peek() != Some('{') {
            return None;
        }
        let (from, mut depth) = (self.i + 1, 0usize);
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                '{' => depth += 1,
                '}' if depth == 1 => return Some(self.t[from..self.i - 1].iter().collect()),
                '}' => depth -= 1,
                _ => {}
            }
        }
        Some(self.t[from..].iter().collect())
    }

    fn atom(&mut self) -> Option<Atom> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.failed = true;
            self.i = self.t.len();
        }
        let got = if self.failed { None } else { self.atom_inner() };
        self.depth -= 1;
        got
    }

    fn atom_inner(&mut self) -> Option<Atom> {
        self.skip_space();
        let c = self.peek()?;
        match c {
            '{' => {
                self.i += 1;
                self.groups += 1;
                let items = self.row();
                self.groups -= 1;
                if let Some((Stop::Close, end)) = self.stop() {
                    self.i = end;
                }
                atom(mrow(&items))
            }
            '\\' => self.named(),
            // 밑 없이 온 첨자. 먹지 않고 빈 밑을 준다
            '^' | '_' => atom(String::new()),
            '0'..='9' => {
                let from = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_digit())
                    || (self.peek() == Some('.') && self.t.get(self.i + 1).is_some_and(char::is_ascii_digit))
                {
                    self.i += 1;
                }
                atom(tag("mn", &self.t[from..self.i].iter().collect::<String>()))
            }
            _ => {
                self.i += 1;
                if c.is_ascii_alphabetic() {
                    return atom(tag("mi", &c.to_string()));
                }
                if c.is_alphanumeric() {
                    // 한글 같은 글자는 이어서 글로 둔다
                    let from = self.i - 1;
                    while self.peek().is_some_and(|c| c.is_alphanumeric() && !c.is_ascii()) {
                        self.i += 1;
                    }
                    return atom(tag("mtext", &self.t[from..self.i].iter().collect::<String>()));
                }
                atom(tag(
                    "mo",
                    &(match c {
                        '-' => '−',
                        '*' => '∗',
                        _ => c,
                    })
                    .to_string(),
                ))
            }
        }
    }

    /// `\이름` 으로 시작하는 원자.
    fn named(&mut self) -> Option<Atom> {
        let (name, end) = self.command(self.i)?;
        self.i = end;
        let name = name.as_str();
        if let Some(&(_, kind, glyph)) = SYMBOLS.iter().find(|s| s.0 == name) {
            let html = tag(if kind == Sym::Ident { "mi" } else { "mo" }, glyph);
            return Some(Atom { html, limits: kind == Sym::Big, func: false });
        }
        if FUNCS.contains(&name) {
            return Some(Atom { html: tag("mi", name), limits: false, func: true });
        }
        if LIMITS.contains(&name) {
            return Some(Atom { html: format!("<mo movablelimits=\"true\">{name}</mo>"), limits: true, func: false });
        }
        if let Some((_, width)) = SPACES.iter().find(|s| s.0 == name) {
            return atom(format!("<mspace width=\"{width}em\"></mspace>"));
        }
        if let Some((_, mark)) = ACCENTS.iter().find(|a| a.0 == name) {
            return atom(format!("<mover accent=\"true\">{}{}</mover>", self.arg(), tag("mo", mark)));
        }
        if SILENT.contains(&name) {
            return atom(String::new());
        }
        match name {
            "nonumber" | "notag" => {
                self.unnumbered = true;
                atom(String::new())
            }
            "tag" => {
                let text = self.raw();
                if self.label.is_none() {
                    self.label = text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
                }
                atom(String::new())
            }
            // 색은 이 묶음(칸)의 끝까지 간다
            "color" => {
                let name = self.raw().unwrap_or_default();
                let items = self.row();
                if items.is_empty() { atom(String::new()) } else { atom(colored(&name, &items.concat())) }
            }
            "textcolor" => {
                let name = self.raw().unwrap_or_default();
                atom(colored(&name, &self.arg()))
            }
            "frac" | "dfrac" | "tfrac" => atom(format!("<mfrac>{}{}</mfrac>", self.arg(), self.arg())),
            "binom" => atom(format!("<mrow><mo>(</mo><mfrac linethickness=\"0\">{}{}</mfrac><mo>)</mo></mrow>", self.arg(), self.arg())),
            "sqrt" => {
                self.skip_space();
                let index = if self.peek() == Some('[') { self.bracket() } else { None };
                let body = self.arg();
                atom(match index {
                    Some(n) => format!("<mroot>{body}{n}</mroot>"),
                    None => format!("<msqrt>{body}</msqrt>"),
                })
            }
            "underline" => atom(format!("<munder>{}<mo>_</mo></munder>", self.arg())),
            "text" | "textrm" | "textbf" | "mbox" => match self.raw() {
                Some(text) => atom(tag("mtext", &text)),
                None => atom(error(&format!("\\{name}"))),
            },
            "mathrm" | "operatorname" => match self.raw() {
                Some(text) => atom(format!("<mi mathvariant=\"normal\">{}</mi>", e(text.trim()))),
                None => atom(error(&format!("\\{name}"))),
            },
            "mathbb" | "mathbf" | "mathcal" => match self.raw() {
                Some(text) => {
                    let items: Vec<String> =
                        text.chars().filter(|c| !c.is_whitespace()).map(|c| tag("mi", &styled(name, c).to_string())).collect();
                    atom(mrow(&items))
                }
                None => atom(error(&format!("\\{name}"))),
            },
            "left" => {
                let open = self.delimiter();
                self.lefts += 1;
                let items = self.row();
                self.lefts -= 1;
                let close = match self.stop() {
                    Some((Stop::Right, end)) => {
                        self.i = end;
                        self.delimiter()
                    }
                    _ => String::new(),
                };
                atom(format!("<mrow>{}{}{}</mrow>", mo(&open), items.concat(), mo(&close)))
            }
            "begin" => {
                let env = self.raw().unwrap_or_default();
                let kind = env.trim_end_matches('*');
                let Some(&(_, open, close, cols)) = ENVS.iter().find(|x| x.0 == kind) else {
                    return atom(error(&format!("\\begin{{{env}}}")));
                };
                // `array` 는 칸 맞춤을 `{lcr}` 로 적는다. 세로줄 같은 다른 글자는 버린다
                let spec: String = if kind == "array" {
                    self.raw().unwrap_or_default().chars().filter(|c| matches!(c, 'l' | 'c' | 'r')).take(MAX_INDEX).collect()
                } else {
                    cols.to_owned()
                };
                if kind == "equation" {
                    if env.ends_with('*') {
                        self.unnumbered = true;
                    } else {
                        self.numbered = true;
                    }
                }
                self.envs += 1;
                let rows = self.table();
                self.envs -= 1;
                if let Some((Stop::End, end)) = self.stop() {
                    self.i = end;
                    self.raw();
                }
                let body = match rows.as_slice() {
                    [row] if row.len() == 1 && kind == "equation" => row[0].concat(),
                    _ => table_html(&rows, &spec),
                };
                atom(format!("<mrow>{}{body}{}</mrow>", mo(open), mo(close)))
            }
            _ => atom(error(&format!("\\{name}"))),
        }
    }

    /// `\sqrt[…]` 의 `[…]`. 가까이(`MAX_INDEX` 글자 안)에 닫는 괄호가 없으면 `None` 이고 아무것도 먹지 않는다.
    fn bracket(&mut self) -> Option<String> {
        let (from, mut depth) = (self.i + 1, 0usize);
        let mut q = from;
        loop {
            if q - from > MAX_INDEX {
                return None;
            }
            match self.t.get(q)? {
                '{' => depth += 1,
                '}' => depth = depth.checked_sub(1)?,
                ']' if depth == 0 => break,
                _ => {}
            }
            q += 1;
        }
        let mut inner = Parser::new(&self.t[from..q], self.depth);
        let items = inner.row();
        self.failed |= inner.failed;
        self.i = q + 1;
        Some(mrow(&items))
    }

    /// `\left`, `\right` 뒤의 괄호 글자. `.` 은 빈 괄호다.
    fn delimiter(&mut self) -> String {
        self.skip_space();
        match self.peek() {
            None | Some('.') => {
                self.i = (self.i + 1).min(self.t.len());
                String::new()
            }
            Some('\\') => {
                let Some((name, end)) = self.command(self.i) else { return String::new() };
                self.i = end;
                SYMBOLS.iter().find(|s| s.0 == name && s.1 == Sym::Op).map(|s| s.2.to_owned()).unwrap_or_default()
            }
            Some(c) => {
                self.i += 1;
                c.to_string()
            }
        }
    }
}

/// `cols` 는 칸마다 돌아가며 쓰는 맞춤 글자다. 클래스는 Chrome 이, `columnalign` 은 Firefox·Safari 가 읽는다.
fn table_html(rows: &[Vec<Vec<String>>], cols: &str) -> String {
    let cols = cols.as_bytes();
    let mut out = String::from(if cols == PAIRS.as_bytes() { "<mtable class=\"eqs\">" } else { "<mtable>" });
    for row in rows {
        out += "<mtr>";
        for (n, cell) in row.iter().enumerate() {
            let open = match cols.get(n % cols.len().max(1)) {
                Some(b'l') => "<mtd class=\"l\" columnalign=\"left\">",
                Some(b'r') => "<mtd class=\"r\" columnalign=\"right\">",
                _ => "<mtd>",
            };
            out += &format!("{open}{}</mtd>", cell.concat());
        }
        out += "</mtr>";
    }
    out + "</mtable>"
}

/// 수식 글을 `<math>…</math>` 로. `block` 이면 따로 선 줄로 그린다. 빈 글이거나 너무 깊으면 `None`.
pub fn render(tex: &str, block: bool) -> Option<String> {
    let t: Vec<char> = tex.chars().collect();
    let mut p = Parser::new(&t, 0);
    let rows = p.table();
    if p.failed {
        return None;
    }
    let body = match rows.as_slice() {
        [row] if row.len() == 1 => row[0].concat(),
        // `&` 없이 줄만 나눈 식은 가운데로 둔다
        _ => table_html(&rows, if rows.iter().all(|r| r.len() < 2) { "" } else { PAIRS }),
    };
    if body.is_empty() {
        return None;
    }
    if !block {
        return Some(format!("<math>{body}</math>"));
    }
    // 번호는 식 오른쪽에 둔다. 적은 번호가 없는 `equation` 은 화면(CSS 세기)이 차례로 매긴다
    let math = format!("<math display=\"block\">{body}</math>");
    Some(match (p.label, p.numbered && !p.unnumbered) {
        (Some(label), _) => format!("<span class=\"eq\">{math}<span class=\"eqn\">({})</span></span>", e(&label)),
        (None, true) => format!("<span class=\"eq\">{math}<span class=\"eqn auto\"></span></span>"),
        (None, false) => math,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(s: &str) -> String {
        render(s, false).unwrap_or_default()
    }

    #[test]
    fn every_symbol_renders() {
        for (name, _, _) in SYMBOLS {
            assert!(!m(&format!("\\{name}")).contains("merror"), "{name}");
        }
    }

    #[test]
    fn scripts_and_fractions() {
        assert_eq!(m("x^2"), "<math><msup><mi>x</mi><mn>2</mn></msup></math>");
        assert_eq!(m("a_i^{n+1}"), "<math><msubsup><mi>a</mi><mi>i</mi><mrow><mi>n</mi><mo>+</mo><mn>1</mn></mrow></msubsup></math>");
        assert_eq!(m("x^12"), "<math><msup><mi>x</mi><mn>1</mn></msup><mn>2</mn></math>");
        assert_eq!(m("f'"), "<math><msup><mi>f</mi><mo>′</mo></msup></math>");
        assert_eq!(m("\\frac{1}{2}"), "<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>");
        assert_eq!(m("\\frac12"), "<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>");
        assert_eq!(m("\\sqrt{x}+\\sqrt[3]{y}"), "<math><msqrt><mi>x</mi></msqrt><mo>+</mo><mroot><mi>y</mi><mn>3</mn></mroot></math>");
        assert_eq!(m("3.14 - a"), "<math><mn>3.14</mn><mo>−</mo><mi>a</mi></math>");
        assert_eq!(m("^2"), "<math><msup><mrow></mrow><mn>2</mn></msup></math>");
    }

    #[test]
    fn operators_and_functions() {
        assert_eq!(
            m("\\sum_{i=1}^n i"),
            "<math><munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><mi>i</mi></math>"
        );
        assert_eq!(m("\\int_0^1"), "<math><msubsup><mo>∫</mo><mn>0</mn><mn>1</mn></msubsup></math>");
        assert_eq!(
            m("\\lim_{x\\to 0}"),
            "<math><munder><mo movablelimits=\"true\">lim</mo><mrow><mi>x</mi><mo>→</mo><mn>0</mn></mrow></munder></math>"
        );
        assert_eq!(m("\\sin x"), "<math><mi>sin</mi><mspace width=\"0.167em\"></mspace><mi>x</mi></math>");
        assert_eq!(m("\\sin(x)"), "<math><mi>sin</mi><mo>(</mo><mi>x</mi><mo>)</mo></math>");
        assert_eq!(m("\\alpha\\le\\infty"), "<math><mi>α</mi><mo>≤</mo><mi>∞</mi></math>");
        assert_eq!(m("\\mathbb{R}\\,\\mathbf{v}"), "<math><mi>ℝ</mi><mspace width=\"0.167em\"></mspace><mi>𝐯</mi></math>");
        assert_eq!(m("\\hat{x}"), "<math><mover accent=\"true\"><mi>x</mi><mo>^</mo></mover></math>");
        assert_eq!(m("x \\text{ 이면 } 값"), "<math><mi>x</mi><mtext> 이면 </mtext><mtext>값</mtext></math>");
    }

    #[test]
    fn fences_and_tables() {
        assert_eq!(m("\\left(\\frac ab\\right]"), "<math><mrow><mo>(</mo><mfrac><mi>a</mi><mi>b</mi></mfrac><mo>]</mo></mrow></math>");
        assert_eq!(
            m("\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}"),
            "<math><mrow><mo>(</mo><mtable><mtr><mtd><mi>a</mi></mtd><mtd><mi>b</mi></mtd></mtr><mtr><mtd><mi>c</mi></mtd><mtd><mi>d</mi></mtd></mtr></mtable><mo>)</mo></mrow></math>"
        );
        assert_eq!(
            render("a&=b\\\\c&=d", true).unwrap(),
            "<math display=\"block\"><mtable class=\"eqs\"><mtr>{R}<mi>a</mi></mtd>{L}<mo>=</mo><mi>b</mi></mtd></mtr><mtr>{R}<mi>c</mi></mtd>{L}<mo>=</mo><mi>d</mi></mtd></mtr></mtable></math>"
                .replace("{R}", R)
                .replace("{L}", L)
        );
    }

    const L: &str = "<mtd class=\"l\" columnalign=\"left\">";
    const R: &str = "<mtd class=\"r\" columnalign=\"right\">";

    #[test]
    fn table_columns_align() {
        // 여러 줄 식은 오른쪽·왼쪽이 번갈아, 경우 나누기는 왼쪽, 행렬은 가운데(표시 없음)
        let aligned = m("\\begin{aligned}a&=b&c&=d\\end{aligned}");
        assert_eq!(aligned.matches(R).count(), 2, "{aligned}");
        assert_eq!(aligned.matches(L).count(), 2, "{aligned}");
        assert!(aligned.contains("<mtable class=\"eqs\">"), "{aligned}");
        let cases = m("\\begin{cases}1&x>0\\\\0&\\text{그 밖}\\end{cases}");
        assert_eq!((cases.matches(L).count(), cases.matches(R).count()), (4, 0), "{cases}");
        let matrix = m("\\begin{pmatrix}a&b\\end{pmatrix}");
        assert!(!matrix.contains("class=") && !matrix.contains("columnalign"), "{matrix}");
        // array 는 적은 대로. 세로줄 같은 글자는 버리고, 칸이 더 많으면 처음부터 다시 쓴다
        assert_eq!(
            m("\\begin{array}{l|cr}a&b&c&d\\end{array}"),
            format!(
                "<math><mrow><mtable><mtr>{L}<mi>a</mi></mtd><mtd><mi>b</mi></mtd>{R}<mi>c</mi></mtd>{L}<mi>d</mi></mtd></mtr></mtable></mrow></math>"
            )
        );
        assert!(!m("\\begin{array}a&b\\end{array}").contains("merror"));
        // & 없이 줄만 나눈 식은 가운데
        assert_eq!(m("a\\\\b"), "<math><mtable><mtr><mtd><mi>a</mi></mtd></mtr><mtr><mtd><mi>b</mi></mtd></mtr></mtable></math>");
    }

    #[test]
    fn colors() {
        assert_eq!(m("\\textcolor{red}{x}+y"), "<math><mrow class=\"tc-red\"><mi>x</mi></mrow><mo>+</mo><mi>y</mi></math>");
        // \color 는 묶음 끝까지
        assert_eq!(m("{\\color{blue}a+b}c"), "<math><mrow class=\"tc-blue\"><mi>a</mi><mo>+</mo><mi>b</mi></mrow><mi>c</mi></math>");
        assert_eq!(m("\\color{grey}x"), "<math><mrow class=\"tc-gray\"><mi>x</mi></mrow></math>");
        assert_eq!(m("\\textcolor{#1a2B3c}x"), "<math><mrow mathcolor=\"#1a2B3c\"><mi>x</mi></mrow></math>");
        assert_eq!(m("\\textcolor{purple}x"), "<math><mrow mathcolor=\"purple\"><mi>x</mi></mrow></math>");
        // 모르는 색, 속성을 깨려는 글자는 색 없이 그린다
        for bad in ["nope", "#12", "#12345g", "red\" onclick=\"x", "url(x)", ""] {
            let out = m(&format!("\\textcolor{{{bad}}}{{x}}"));
            assert_eq!(out, "<math><mrow><mi>x</mi></mrow></math>", "{bad}");
        }
        assert_eq!(m("\\color{red}"), "");
        assert_eq!(m("a\\color{red}"), "<math><mi>a</mi></math>");
    }

    #[test]
    fn equation_numbers() {
        let b = |s: &str| render(s, true).unwrap_or_default();
        let math = "<math display=\"block\"><mi>x</mi></math>";
        assert_eq!(b("x\\tag{1}"), format!("<span class=\"eq\">{math}<span class=\"eqn\">(1)</span></span>"));
        assert_eq!(b("x \\tag{ 2.1a } \\tag{3}"), format!("<span class=\"eq\">{math}<span class=\"eqn\">(2.1a)</span></span>"));
        assert_eq!(b("x\\tag{<b>}"), format!("<span class=\"eq\">{math}<span class=\"eqn\">(&lt;b&gt;)</span></span>"));
        // equation 은 화면이 차례로 매긴다. 별표·\nonumber 는 번호가 없고, 적은 번호가 먼저다
        let auto = "<span class=\"eq\"><math display=\"block\"><mrow><mi>x</mi></mrow></math><span class=\"eqn auto\"></span></span>";
        assert_eq!(b("\\begin{equation}x\\end{equation}"), auto);
        for plain in [
            "\\begin{equation*}x\\end{equation*}",
            "\\begin{equation}x\\nonumber\\end{equation}",
            "\\begin{equation}x\\notag\\end{equation}",
        ] {
            assert_eq!(b(plain), "<math display=\"block\"><mrow><mi>x</mi></mrow></math>", "{plain}");
        }
        assert!(b("\\begin{equation}x\\tag{A}\\end{equation}").ends_with("<span class=\"eqn\">(A)</span></span>"));
        // 글 속 수식에는 번호를 달지 않는다
        assert_eq!(m("x\\tag{1}"), "<math><mi>x</mi></math>");
        assert_eq!(b("x\\tag{}"), math);
        assert_eq!(b("\\tag{1}"), "");
    }

    #[test]
    fn input_never_becomes_markup() {
        assert_eq!(m("a<b>\"\\&"), "<math><mi>a</mi><mo>&lt;</mo><mi>b</mi><mo>&gt;</mo><mo>&quot;</mo><mo>&amp;</mo></math>");
        assert_eq!(m("\\text{<script>}"), "<math><mtext>&lt;script&gt;</mtext></math>");
        assert_eq!(m("\\foo<"), "<math><merror><mtext>\\foo</mtext></merror><mo>&lt;</mo></math>");
        assert_eq!(m("\\begin{<i>}"), "<math><merror><mtext>\\begin{&lt;i&gt;}</mtext></merror></math>");
        assert_eq!(m("\\left<x\\right>"), "<math><mrow><mo>&lt;</mo><mi>x</mi><mo>&gt;</mo></mrow></math>");
    }

    #[test]
    fn broken_input_still_closes() {
        for s in [
            "{",
            "}",
            "\\frac",
            "\\left(",
            "\\right)",
            "\\begin{matrix}",
            "\\end{matrix}",
            "x^",
            "x_^",
            "\\sqrt[",
            "\\",
            "a}b{c",
            "\\text{a",
        ] {
            let out = m(s);
            let opens = out.matches('<').count() - out.matches("</").count();
            assert_eq!(opens, out.matches("</").count(), "{s}: {out}");
        }
        assert_eq!(render("", false), None);
        assert_eq!(render("  ", true), None);
        assert_eq!(render(&"{".repeat(MAX_DEPTH + 1), false), None);
        assert_eq!(render(&"\\frac".repeat(MAX_DEPTH + 1), false), None);
        assert!(render(&"{".repeat(MAX_DEPTH - 1), false).is_some());
    }

    #[test]
    fn long_input_is_linear() {
        for s in [
            "x^".repeat(50_000),
            "{}".repeat(50_000),
            "\\\\&".repeat(50_000),
            "\\left(".repeat(50_000),
            "}".repeat(100_000),
            "\\sqrt[".repeat(20_000),
        ] {
            let _ = render(&s, false);
        }
    }

    /// 입력 도우미(`compose.js`)가 권하는 명령은 모두 그릴 수 있어야 한다.
    #[test]
    fn helper_commands_render() {
        let js = crate::assets::COMPOSE;
        let list = js.split("const TEX=\"").nth(1).and_then(|s| s.split('"').next()).expect("compose.js 의 TEX 목록");
        let names: Vec<&str> = list.split(' ').map(|x| x.split(':').next().unwrap_or("")).collect();
        assert!(names.len() >= 30, "{names:?}");
        for name in names {
            let tail = list.split(' ').find(|x| x.split(':').next() == Some(name)).and_then(|x| x.split(':').nth(2)).unwrap_or("");
            let out = m(&format!("\\{name}{tail}"));
            assert!(!out.is_empty() && !out.contains("merror"), "{name}: {out}");
        }
    }
}
