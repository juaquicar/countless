//! Turn a feature model into CNF without changing its number of models.
//!
//! Feature `i` becomes variable `i + 1`. Every auxiliary variable introduced
//! here is defined by a full equivalence, so its value is fixed by the
//! features and the model count of the CNF equals the number of valid
//! configurations.

use crate::uvl::{Expr, FeatureModel, GroupKind};

pub type Lit = i32;

#[derive(Debug, Clone, Default)]
pub struct Cnf {
    pub nvars: usize,
    /// Variables 1..=n_features are features; the rest are auxiliary.
    pub n_features: usize,
    pub clauses: Vec<Vec<Lit>>,
}

impl Cnf {
    fn fresh(&mut self) -> Lit {
        self.nvars += 1;
        self.nvars as Lit
    }

    fn add(&mut self, c: Vec<Lit>) {
        self.clauses.push(c);
    }

    /// `t <=> (l1 & l2 & ...)`
    fn def_and(&mut self, ls: &[Lit]) -> Lit {
        let t = self.fresh();
        for &l in ls {
            self.add(vec![-t, l]);
        }
        let mut c: Vec<Lit> = ls.iter().map(|l| -l).collect();
        c.push(t);
        self.add(c);
        t
    }

    /// `t <=> (l1 | l2 | ...)`
    fn def_or(&mut self, ls: &[Lit]) -> Lit {
        let t = self.fresh();
        for &l in ls {
            self.add(vec![t, -l]);
        }
        let mut c = ls.to_vec();
        c.push(-t);
        self.add(c);
        t
    }

    pub fn to_dimacs(&self, names: &[String]) -> String {
        let mut s = String::new();
        for (i, n) in names.iter().enumerate() {
            s.push_str(&format!("c {} {}\n", i + 1, n));
        }
        s.push_str(&format!("p cnf {} {}\n", self.nvars, self.clauses.len()));
        for c in &self.clauses {
            for l in c {
                s.push_str(&l.to_string());
                s.push(' ');
            }
            s.push_str("0\n");
        }
        s
    }
}

/// Negation normal form with n-ary connectives.
#[derive(Debug, Clone)]
enum N {
    T,
    F,
    Lit(Lit),
    And(Vec<N>),
    Or(Vec<N>),
}

fn nnf(e: &Expr, pos: bool) -> N {
    match e {
        Expr::Var(v) => N::Lit(if pos { *v as Lit + 1 } else { -(*v as Lit + 1) }),
        Expr::Const(b) => {
            if *b == pos {
                N::T
            } else {
                N::F
            }
        }
        Expr::Not(a) => nnf(a, !pos),
        Expr::And(a, b) => {
            if pos {
                N::And(vec![nnf(a, true), nnf(b, true)])
            } else {
                N::Or(vec![nnf(a, false), nnf(b, false)])
            }
        }
        Expr::Or(a, b) => {
            if pos {
                N::Or(vec![nnf(a, true), nnf(b, true)])
            } else {
                N::And(vec![nnf(a, false), nnf(b, false)])
            }
        }
        Expr::Imp(a, b) => {
            if pos {
                N::Or(vec![nnf(a, false), nnf(b, true)])
            } else {
                N::And(vec![nnf(a, true), nnf(b, false)])
            }
        }
        Expr::Iff(a, b) => {
            if pos {
                N::And(vec![
                    N::Or(vec![nnf(a, false), nnf(b, true)]),
                    N::Or(vec![nnf(a, true), nnf(b, false)]),
                ])
            } else {
                N::And(vec![
                    N::Or(vec![nnf(a, true), nnf(b, true)]),
                    N::Or(vec![nnf(a, false), nnf(b, false)]),
                ])
            }
        }
    }
}

fn simplify(n: N) -> N {
    match n {
        N::And(xs) => {
            let mut out = Vec::new();
            for x in xs.into_iter().map(simplify) {
                match x {
                    N::T => {}
                    N::F => return N::F,
                    N::And(ys) => out.extend(ys),
                    y => out.push(y),
                }
            }
            match out.len() {
                0 => N::T,
                1 => out.pop().unwrap(),
                _ => N::And(out),
            }
        }
        N::Or(xs) => {
            let mut out = Vec::new();
            for x in xs.into_iter().map(simplify) {
                match x {
                    N::F => {}
                    N::T => return N::T,
                    N::Or(ys) => out.extend(ys),
                    y => out.push(y),
                }
            }
            match out.len() {
                0 => N::F,
                1 => out.pop().unwrap(),
                _ => N::Or(out),
            }
        }
        x => x,
    }
}

const LIMIT: usize = 64;

/// Tseitin literal equivalent to `n`.
fn define(cnf: &mut Cnf, n: &N) -> Lit {
    match n {
        N::Lit(l) => *l,
        N::T => {
            let t = cnf.fresh();
            cnf.add(vec![t]);
            t
        }
        N::F => {
            let t = cnf.fresh();
            cnf.add(vec![-t]);
            t
        }
        N::And(xs) => {
            let ls: Vec<Lit> = xs.iter().map(|x| define(cnf, x)).collect();
            cnf.def_and(&ls)
        }
        N::Or(xs) => {
            let ls: Vec<Lit> = xs.iter().map(|x| define(cnf, x)).collect();
            cnf.def_or(&ls)
        }
    }
}

/// Clauses equivalent to `n` (introducing defined auxiliaries when the
/// distributive expansion would be too large).
fn clausify(cnf: &mut Cnf, n: &N) -> Vec<Vec<Lit>> {
    match n {
        N::T => vec![],
        N::F => vec![vec![]],
        N::Lit(l) => vec![vec![*l]],
        N::And(xs) => xs.iter().flat_map(|x| clausify(cnf, x)).collect(),
        N::Or(xs) => {
            let parts: Vec<Vec<Vec<Lit>>> = xs.iter().map(|x| clausify(cnf, x)).collect();
            let size: usize = parts.iter().map(|p| p.len().max(1)).try_fold(1usize, |a, b| a.checked_mul(b)).unwrap_or(usize::MAX);
            if size <= LIMIT {
                let mut acc: Vec<Vec<Lit>> = vec![vec![]];
                for p in parts {
                    let mut next = Vec::new();
                    for a in &acc {
                        for c in &p {
                            let mut m = a.clone();
                            m.extend_from_slice(c);
                            next.push(m);
                        }
                    }
                    acc = next;
                }
                acc
            } else {
                let mut clause = Vec::new();
                for x in xs {
                    clause.push(define(cnf, x));
                }
                vec![clause]
            }
        }
    }
}

/// Normalise a clause: sort, deduplicate; `None` for a tautology.
pub fn normalise(mut c: Vec<Lit>) -> Option<Vec<Lit>> {
    c.sort_by_key(|l| (l.abs(), *l));
    c.dedup();
    for w in c.windows(2) {
        if w[0] == -w[1] {
            return None;
        }
    }
    Some(c)
}

pub fn encode(fm: &FeatureModel) -> Cnf {
    let nf = fm.features.len();
    let mut cnf = Cnf { nvars: nf.max(fm.dimacs_vars), n_features: nf, clauses: vec![] };
    if fm.is_dimacs() {
        cnf.clauses = fm.raw_clauses.clone();
    } else {
        let var = |f: usize| f as Lit + 1;
        if nf > 0 {
            cnf.add(vec![var(0)]); // the root is always selected
        }
        for (f, feat) in fm.features.iter().enumerate() {
            if let Some(p) = feat.parent {
                cnf.add(vec![-var(f), var(p)]);
            }
            for g in &feat.groups {
                let kids: Vec<Lit> = g.children.iter().map(|&c| var(c)).collect();
                if kids.is_empty() {
                    continue;
                }
                let (lo, hi) = match g.kind {
                    GroupKind::Mandatory => {
                        for &k in &kids {
                            cnf.add(vec![-var(f), k]);
                        }
                        continue;
                    }
                    GroupKind::Optional => continue,
                    GroupKind::Alternative => (1, Some(1)),
                    GroupKind::Or => (1, None),
                    GroupKind::Card(a, b) => (a as usize, b.map(|b| b as usize)),
                };
                cardinality(&mut cnf, var(f), &kids, lo, hi);
            }
        }
        for e in &fm.constraints {
            let n = simplify(nnf(e, true));
            let cs = clausify(&mut cnf, &n);
            for c in cs {
                cnf.add(c);
            }
        }
    }
    cnf.clauses = std::mem::take(&mut cnf.clauses).into_iter().filter_map(normalise).collect();
    cnf
}

/// `parent => lo <= sum(kids) <= hi`.
fn cardinality(cnf: &mut Cnf, parent: Lit, kids: &[Lit], lo: usize, hi: Option<usize>) {
    let n = kids.len();
    let hi = hi.unwrap_or(n).min(n);
    if lo > hi {
        cnf.add(vec![-parent]);
        return;
    }
    if lo == 0 && hi == n {
        return;
    }
    if lo == 1 && (hi == n || hi == 1) {
        let mut c = kids.to_vec();
        c.push(-parent);
        cnf.add(c);
        if hi == 1 {
            if n <= 64 {
                for i in 0..n {
                    for j in i + 1..n {
                        cnf.add(vec![-kids[i], -kids[j]]);
                    }
                }
            } else {
                at_most(cnf, kids, 1, None);
            }
        }
        return;
    }
    // General case with a defined sequential counter.
    let reach = counter(cnf, kids, hi + 1);
    // reach[j] <=> at least j+1 kids selected
    if lo >= 1 {
        cnf.add(vec![-parent, reach[lo - 1]]);
    }
    if hi < n {
        cnf.add(vec![-reach[hi]]);
    }
}

fn at_most(cnf: &mut Cnf, kids: &[Lit], k: usize, _p: Option<Lit>) {
    let reach = counter(cnf, kids, k + 1);
    cnf.add(vec![-reach[k]]);
}

/// Defined literals `r[j] <=> sum(kids) >= j + 1` for j < upto.
fn counter(cnf: &mut Cnf, kids: &[Lit], upto: usize) -> Vec<Lit> {
    // s[j] after processing i kids
    let mut prev: Vec<Option<Lit>> = vec![None; upto]; // None = false
    for &x in kids {
        let mut cur = vec![None; upto];
        for j in 0..upto {
            // cur[j] = prev[j] | (x & prev[j-1])  (prev[-1] = true)
            let carry = if j == 0 { Some(x) } else { prev[j - 1].map(|p| cnf.def_and(&[x, p])) };
            cur[j] = match (prev[j], carry) {
                (None, None) => None,
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (Some(a), Some(b)) => Some(cnf.def_or(&[a, b])),
            };
        }
        prev = cur;
    }
    prev.into_iter()
        .map(|o| {
            o.unwrap_or_else(|| {
                let t = cnf.fresh();
                cnf.add(vec![-t]);
                t
            })
        })
        .collect()
}
