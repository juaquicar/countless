//! A parser for the Boolean part of UVL, the Universal Variability Language.
//!
//! It reads the feature tree (mandatory, optional, alternative, or and
//! `[n..m]` groups) and the propositional cross-tree constraints. Feature
//! types, cardinalities and attributes are read and ignored; constraints that
//! use arithmetic or string functions are skipped and reported, because they
//! cannot be counted as plain Boolean formulas.

use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    Mandatory,
    Optional,
    Alternative,
    Or,
    /// `[min..max]`, with `None` for `*`.
    Card(u32, Option<u32>),
}

impl GroupKind {
    pub fn label(&self) -> String {
        match self {
            GroupKind::Mandatory => "mandatory".into(),
            GroupKind::Optional => "optional".into(),
            GroupKind::Alternative => "alternative".into(),
            GroupKind::Or => "or".into(),
            GroupKind::Card(a, Some(b)) => format!("[{a}..{b}]"),
            GroupKind::Card(a, None) => format!("[{a}..*]"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Group {
    pub kind: GroupKind,
    pub children: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Feature {
    pub name: String,
    pub parent: Option<usize>,
    /// Kind of the group this feature belongs to (None for the root).
    pub group: Option<GroupKind>,
    pub groups: Vec<Group>,
    pub is_abstract: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Var(usize),
    Const(bool),
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Imp(Box<Expr>, Box<Expr>),
    Iff(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Default)]
pub struct FeatureModel {
    pub namespace: Option<String>,
    pub features: Vec<Feature>,
    pub constraints: Vec<Expr>,
    pub constraint_text: Vec<String>,
    /// Constraints that could not be read as Boolean formulas.
    pub skipped: Vec<String>,
    /// Extra clauses given directly (DIMACS input).
    pub raw_clauses: Vec<Vec<i32>>,
    /// Number of Boolean variables when the model came from DIMACS.
    pub dimacs_vars: usize,
    /// The model came from DIMACS (possibly with no variables and no clauses).
    pub dimacs: bool,
}

#[derive(Debug)]
pub struct ParseError {
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.msg)
    }
}

impl std::error::Error for ParseError {}

fn err<T>(line: usize, msg: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError { line, msg: msg.into() })
}

/// Remove `//` and `/* */` comments while keeping line numbers.
fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let b: Vec<char> = src.chars().collect();
    let (mut i, mut in_str, mut in_block) = (0, None::<char>, false);
    while i < b.len() {
        let c = b[i];
        if in_block {
            if c == '*' && b.get(i + 1) == Some(&'/') {
                in_block = false;
                i += 2;
                continue;
            }
            if c == '\n' {
                out.push('\n');
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            match in_str {
                None => in_str = Some(c),
                Some(q) if q == c => in_str = None,
                _ => {}
            }
        } else if c == '\n' {
            in_str = None;
        } else if in_str.is_none() && c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            continue;
        } else if in_str.is_none() && c == '/' && b.get(i + 1) == Some(&'*') {
            in_block = true;
            i += 2;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn indent_of(line: &str) -> usize {
    let mut n = 0;
    for c in line.chars() {
        match c {
            ' ' => n += 1,
            '\t' => n += 4,
            _ => break,
        }
    }
    n
}

/// Read a feature or reference name at the start of `s`; returns (name, rest).
fn read_name(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    if let Some(rest) = s.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some((rest[..end].to_string(), &rest[end + 1..]));
    }
    let end = s
        .char_indices()
        .find(|(_, c)| !(c.is_alphanumeric() || *c == '_' || *c == '.' || *c == '-'))
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    Some((s[..end].to_string(), &s[end..]))
}

fn parse_card(s: &str) -> Option<GroupKind> {
    let s = s.trim();
    let inner = s.strip_prefix('[')?.strip_suffix(']')?.trim();
    let (a, b) = match inner.split_once("..") {
        Some((a, b)) => (a.trim(), b.trim()),
        None => (inner, inner),
    };
    let a: u32 = a.parse().ok()?;
    let b = if b == "*" { None } else { Some(b.parse().ok()?) };
    Some(GroupKind::Card(a, b))
}

fn group_keyword(s: &str) -> Option<GroupKind> {
    match s.trim() {
        "mandatory" => Some(GroupKind::Mandatory),
        "optional" => Some(GroupKind::Optional),
        "alternative" => Some(GroupKind::Alternative),
        "or" => Some(GroupKind::Or),
        t if t.starts_with('[') => parse_card(t),
        _ => None,
    }
}

enum Frame {
    Feature(usize),
    Group(usize, usize), // feature, group index
}

impl FeatureModel {
    pub fn parse(src: &str) -> Result<FeatureModel, ParseError> {
        let trimmed = src.trim_start();
        if trimmed.starts_with("p cnf") || trimmed.starts_with("c ") || src.lines().any(|l| l.starts_with("p cnf")) {
            return Self::parse_dimacs(src);
        }
        let text = strip_comments(src);
        let lines: Vec<&str> = text.lines().collect();
        let mut fm = FeatureModel::default();
        let mut section = "";
        let mut stack: Vec<(usize, Frame)> = Vec::new();
        let mut by_name: HashMap<String, usize> = HashMap::new();
        let mut pending: Vec<(usize, String)> = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            let lineno = i + 1;
            let raw = lines[i];
            i += 1;
            if raw.trim().is_empty() {
                continue;
            }
            let ind = indent_of(raw);
            let line = raw.trim();
            if ind == 0 {
                let (kw, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
                match kw {
                    "namespace" => {
                        fm.namespace = Some(rest.trim().trim_matches('"').to_string());
                        section = "";
                        continue;
                    }
                    "features" => {
                        section = "features";
                        continue;
                    }
                    "constraints" => {
                        section = "constraints";
                        continue;
                    }
                    "imports" => return err(lineno, "imports are not supported: merge the submodels into one file"),
                    "include" => {
                        section = "include";
                        continue;
                    }
                    _ => {}
                }
            }
            match section {
                "features" => {
                    // Attributes can span several lines: join until braces balance.
                    let mut line = line.to_string();
                    let depth = |s: &str| {
                        let (mut d, mut q) = (0i64, None::<char>);
                        for c in s.chars() {
                            match (q, c) {
                                (None, '\'' | '"') => q = Some(c),
                                (Some(x), c) if x == c => q = None,
                                (None, '{') => d += 1,
                                (None, '}') => d -= 1,
                                _ => {}
                            }
                        }
                        d
                    };
                    while depth(&line) > 0 && i < lines.len() {
                        line.push(' ');
                        line.push_str(lines[i].trim());
                        i += 1;
                    }
                    while let Some((top, _)) = stack.last() {
                        if *top >= ind {
                            stack.pop();
                        } else {
                            break;
                        }
                    }
                    if let Some(kind) = group_keyword(&line) {
                        let f = match stack.last() {
                            Some((_, Frame::Feature(f))) => *f,
                            _ => return err(lineno, format!("group '{line}' is not under a feature")),
                        };
                        fm.features[f].groups.push(Group { kind, children: vec![] });
                        let g = fm.features[f].groups.len() - 1;
                        stack.push((ind, Frame::Group(f, g)));
                        continue;
                    }
                    // Optional type prefix.
                    let mut rest = line.as_str();
                    for ty in ["Boolean ", "Integer ", "Real ", "String "] {
                        if let Some(r) = rest.strip_prefix(ty) {
                            rest = r;
                        }
                    }
                    let (name, after) = match read_name(rest) {
                        Some(x) => x,
                        None => return err(lineno, format!("cannot read a feature name in '{line}'")),
                    };
                    let is_abstract = after.contains("abstract");
                    let (parent, group) = match stack.last() {
                        None if fm.features.is_empty() => (None, None),
                        None => return err(lineno, "a second root feature; UVL allows only one"),
                        Some((_, Frame::Group(f, g))) => (Some(*f), Some((*f, *g))),
                        Some((_, Frame::Feature(_))) => {
                            return err(lineno, format!("feature '{name}' must be inside a group (mandatory, optional, ...)"))
                        }
                    };
                    if by_name.contains_key(&name) {
                        return err(lineno, format!("feature '{name}' is declared twice"));
                    }
                    let id = fm.features.len();
                    let gkind = group.map(|(f, g)| fm.features[f].groups[g].kind);
                    fm.features.push(Feature { name: name.clone(), parent, group: gkind, groups: vec![], is_abstract });
                    by_name.insert(name, id);
                    if let Some((f, g)) = group {
                        fm.features[f].groups[g].children.push(id);
                    }
                    stack.push((ind, Frame::Feature(id)));
                }
                "constraints" => {
                    let mut c = line.to_string();
                    let open = |s: &str| s.matches('(').count() as i64 - s.matches(')').count() as i64;
                    let dangling = |s: &str| {
                        let t = s.trim_end();
                        t.ends_with('&') || t.ends_with('|') || t.ends_with("=>") || t.ends_with('!')
                    };
                    while (open(&c) > 0 || dangling(&c)) && i < lines.len() {
                        c.push(' ');
                        c.push_str(lines[i].trim());
                        i += 1;
                    }
                    pending.push((lineno, c));
                }
                _ => {}
            }
        }
        if fm.features.is_empty() {
            return err(1, "no features found (is there a 'features' section?)");
        }
        // Constraints may be referenced with or without the namespace prefix.
        for (_lineno, c) in pending {
            match parse_expr(&c, &by_name) {
                Some(e) => {
                    fm.constraints.push(e);
                    fm.constraint_text.push(c);
                }
                None => fm.skipped.push(c),
            }
        }
        Ok(fm)
    }

    /// DIMACS CNF, with optional `c <var> <name>` comments naming the features.
    pub fn parse_dimacs(src: &str) -> Result<FeatureModel, ParseError> {
        let mut names: HashMap<usize, String> = HashMap::new();
        let mut nvars = 0usize;
        let mut clauses = Vec::new();
        let mut cur = Vec::new();
        for (n, line) in src.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('%') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('c') {
                let mut it = rest.split_whitespace();
                if let (Some(v), Some(name)) = (it.next(), it.next()) {
                    if let Ok(v) = v.trim_end_matches('$').parse::<usize>() {
                        names.insert(v, name.to_string());
                    }
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("p cnf") {
                let mut it = rest.split_whitespace();
                nvars = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                continue;
            }
            for tok in line.split_whitespace() {
                let l: i32 = match tok.parse() {
                    Ok(l) => l,
                    Err(_) => return err(n + 1, format!("bad literal '{tok}'")),
                };
                if l == 0 {
                    clauses.push(std::mem::take(&mut cur));
                } else {
                    nvars = nvars.max(l.unsigned_abs() as usize);
                    cur.push(l);
                }
            }
        }
        if !cur.is_empty() {
            clauses.push(cur);
        }
        let mut fm = FeatureModel { dimacs_vars: nvars, raw_clauses: clauses, dimacs: true, ..Default::default() };
        for v in 1..=nvars {
            fm.features.push(Feature {
                name: names.remove(&v).unwrap_or_else(|| format!("x{v}")),
                parent: None,
                group: None,
                groups: vec![],
                is_abstract: false,
            });
        }
        Ok(fm)
    }

    pub fn is_dimacs(&self) -> bool {
        self.dimacs || self.dimacs_vars > 0 || !self.raw_clauses.is_empty()
    }

    pub fn depth(&self, mut f: usize) -> usize {
        let mut d = 0;
        while let Some(p) = self.features[f].parent {
            d += 1;
            f = p;
        }
        d
    }
}

// ---------------------------------------------------------------- constraints

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Quoted(String),
    LParen,
    RParen,
    Not,
    And,
    Or,
    Imp,
    Iff,
}

fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let mut rest = s.trim();
    while !rest.is_empty() {
        let c = rest.chars().next().unwrap();
        if c.is_whitespace() {
            rest = rest.trim_start();
            continue;
        }
        let (tok, n) = if rest.starts_with("<=>") {
            (Tok::Iff, 3)
        } else if rest.starts_with("=>") {
            (Tok::Imp, 2)
        } else if c == '(' {
            (Tok::LParen, 1)
        } else if c == ')' {
            (Tok::RParen, 1)
        } else if c == '!' {
            (Tok::Not, 1)
        } else if c == '&' {
            (Tok::And, 1)
        } else if c == '|' {
            (Tok::Or, 1)
        } else if c == '"' || c.is_alphabetic() || c == '_' {
            let (name, after) = read_name(rest)?;
            // A name followed by '(' is a function call such as sum(...).
            if after.trim_start().starts_with('(') {
                return None;
            }
            out.push(if c == '"' { Tok::Quoted(name) } else { Tok::Name(name) });
            rest = after;
            continue;
        } else {
            return None; // arithmetic, comparisons, numbers ...
        };
        out.push(tok);
        rest = &rest[n..];
    }
    Some(out)
}

struct P<'a> {
    toks: Vec<Tok>,
    pos: usize,
    names: &'a HashMap<String, usize>,
}

impl<'a> P<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn iff(&mut self) -> Option<Expr> {
        let mut l = self.imp()?;
        while self.peek() == Some(&Tok::Iff) {
            self.pos += 1;
            let r = self.imp()?;
            l = Expr::Iff(Box::new(l), Box::new(r));
        }
        Some(l)
    }
    fn imp(&mut self) -> Option<Expr> {
        let l = self.or()?;
        if self.peek() == Some(&Tok::Imp) {
            self.pos += 1;
            let r = self.imp()?; // right associative
            return Some(Expr::Imp(Box::new(l), Box::new(r)));
        }
        Some(l)
    }
    fn or(&mut self) -> Option<Expr> {
        let mut l = self.and()?;
        while self.peek() == Some(&Tok::Or) {
            self.pos += 1;
            let r = self.and()?;
            l = Expr::Or(Box::new(l), Box::new(r));
        }
        Some(l)
    }
    fn and(&mut self) -> Option<Expr> {
        let mut l = self.unary()?;
        while self.peek() == Some(&Tok::And) {
            self.pos += 1;
            let r = self.unary()?;
            l = Expr::And(Box::new(l), Box::new(r));
        }
        Some(l)
    }
    fn unary(&mut self) -> Option<Expr> {
        match self.peek()?.clone() {
            Tok::Not => {
                self.pos += 1;
                Some(Expr::Not(Box::new(self.unary()?)))
            }
            Tok::LParen => {
                self.pos += 1;
                let e = self.iff()?;
                if self.peek() != Some(&Tok::RParen) {
                    return None;
                }
                self.pos += 1;
                Some(e)
            }
            Tok::Name(n) | Tok::Quoted(n) => {
                let quoted = matches!(self.peek(), Some(Tok::Quoted(_)));
                self.pos += 1;
                if !quoted && !self.names.contains_key(&n) {
                    match n.as_str() {
                        "true" => return Some(Expr::Const(true)),
                        "false" => return Some(Expr::Const(false)),
                        _ => {}
                    }
                }
                if let Some(&v) = self.names.get(&n) {
                    return Some(Expr::Var(v));
                }
                // Try without a namespace prefix ("Model.Feature").
                if let Some((_, tail)) = n.split_once('.') {
                    if let Some(&v) = self.names.get(tail) {
                        return Some(Expr::Var(v));
                    }
                }
                None
            }
            _ => None,
        }
    }
}

pub fn parse_expr(s: &str, names: &HashMap<String, usize>) -> Option<Expr> {
    let toks = tokenize(s)?;
    let mut p = P { toks, pos: 0, names };
    let e = p.iff()?;
    if p.pos != p.toks.len() {
        return None;
    }
    Some(e)
}
