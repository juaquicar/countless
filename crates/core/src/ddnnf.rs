//! The compiled circuit and the queries it answers in linear time.
//!
//! A node is either a constant, a decomposable AND (children over disjoint
//! variables) or a deterministic decision whose edges are mutually exclusive.
//! Each edge fixes some literals (the decision and what it implied), frees
//! some variables (no remaining clause mentions them), and continues into a
//! child that covers the rest of the variables.

use crate::rng::Rng;
use num_bigint::BigUint;
use num_traits::{One, ToPrimitive, Zero};

pub type NodeId = u32;
pub const FALSE: NodeId = 0;
pub const TRUE: NodeId = 1;

#[derive(Debug, Clone)]
pub struct Edge {
    pub lits: Vec<i32>,
    pub free: Vec<u32>,
    pub child: NodeId,
}

#[derive(Debug, Clone)]
pub enum Node {
    False,
    True,
    And(Vec<NodeId>),
    Dec(Vec<Edge>),
}

#[derive(Debug, Clone)]
pub struct Dnnf {
    pub nvars: usize,
    pub nodes: Vec<Node>,
    pub root: NodeId,
}

/// Per-variable assumption: 0 = open, 1 = must be true, -1 = must be false.
pub type Assume = [i8];

#[inline]
fn lit_ok(a: &Assume, l: i32) -> bool {
    let v = a[l.unsigned_abs() as usize];
    v == 0 || (v > 0) == (l > 0)
}

fn open_free(a: &Assume, free: &[u32]) -> usize {
    free.iter().filter(|&&v| a[v as usize] == 0).count()
}

pub struct Analysis {
    pub count: BigUint,
    /// `with[v]` = number of models with variable v true (index 1..=n).
    pub with: Vec<BigUint>,
}

impl Dnnf {
    pub fn open(&self) -> Vec<i8> {
        vec![0; self.nvars + 1]
    }

    pub fn n_edges(&self) -> usize {
        self.nodes
            .iter()
            .map(|n| match n {
                Node::And(k) => k.len(),
                Node::Dec(e) => e.len(),
                _ => 0,
            })
            .sum()
    }

    /// Estimated bytes of the circuit plus one bottom-up pass over it (`count`,
    /// `sample`), and plus the top-down pass as well (`analyze`). A count over
    /// `k` variables takes at most `k + 1` bits.
    pub fn query_bytes(&self) -> (u64, u64) {
        let num = |bits: u64| 40 + bits / 64 * 8 + 8;
        let all = self.nvars as u64;
        let mut scope: Vec<u64> = Vec::with_capacity(self.nodes.len());
        let (mut up, mut down) = (0, 0);
        for n in &self.nodes {
            let k = match n {
                Node::And(kids) => kids.iter().map(|&k| scope[k as usize]).sum(),
                Node::Dec(edges) => edges
                    .iter()
                    .map(|e| (e.lits.len() + e.free.len()) as u64 + scope[e.child as usize])
                    .max()
                    .unwrap_or(0),
                _ => 0,
            };
            scope.push(k);
            up += std::mem::size_of::<Node>() as u64 + crate::compile::node_heap(n) + num(k);
            down += num(all.saturating_sub(k));
        }
        (up, up + down + all * num(all))
    }

    /// Model count of every node under the assumptions (bottom-up).
    pub fn up(&self, a: &Assume) -> Vec<BigUint> {
        let mut up: Vec<BigUint> = Vec::with_capacity(self.nodes.len());
        for n in &self.nodes {
            let c = match n {
                Node::False => BigUint::zero(),
                Node::True => BigUint::one(),
                Node::And(kids) => {
                    let mut p = BigUint::one();
                    for &k in kids {
                        if up[k as usize].is_zero() {
                            p = BigUint::zero();
                            break;
                        }
                        p *= &up[k as usize];
                    }
                    p
                }
                Node::Dec(edges) => {
                    let mut s = BigUint::zero();
                    for e in edges {
                        if e.lits.iter().all(|&l| lit_ok(a, l)) {
                            let c = &up[e.child as usize];
                            if !c.is_zero() {
                                s += c << open_free(a, &e.free);
                            }
                        }
                    }
                    s
                }
            };
            up.push(c);
        }
        up
    }

    pub fn count(&self, a: &Assume) -> BigUint {
        self.up(a)[self.root as usize].clone()
    }

    /// Count plus, for every variable, the number of models where it is
    /// true: one pass up and one pass down (the circuit's derivatives).
    pub fn analyze(&self, a: &Assume) -> Analysis {
        let up = self.up(a);
        let count = up[self.root as usize].clone();
        let mut with = vec![BigUint::zero(); self.nvars + 1];
        if count.is_zero() {
            return Analysis { count, with };
        }
        let mut outer = vec![BigUint::zero(); self.nodes.len()];
        outer[self.root as usize] = BigUint::one();
        for id in (0..self.nodes.len()).rev() {
            if outer[id].is_zero() {
                continue;
            }
            let o = std::mem::take(&mut outer[id]);
            match &self.nodes[id] {
                Node::And(kids) => {
                    let k = kids.len();
                    // prefix/suffix products of the siblings
                    let mut suffix = vec![BigUint::one(); k + 1];
                    for i in (0..k).rev() {
                        suffix[i] = &suffix[i + 1] * &up[kids[i] as usize];
                    }
                    let mut prefix = o.clone();
                    for i in 0..k {
                        let w = &prefix * &suffix[i + 1];
                        outer[kids[i] as usize] += w;
                        prefix *= &up[kids[i] as usize];
                    }
                }
                Node::Dec(edges) => {
                    for e in edges {
                        if !e.lits.iter().all(|&l| lit_ok(a, l)) {
                            continue;
                        }
                        let c = &up[e.child as usize];
                        if c.is_zero() {
                            continue;
                        }
                        let w = &o << open_free(a, &e.free);
                        let total = &w * c;
                        for &l in &e.lits {
                            if l > 0 {
                                with[l as usize] += &total;
                            }
                        }
                        let half = if e.free.iter().any(|&v| a[v as usize] == 0) { Some(&total >> 1usize) } else { None };
                        for &v in &e.free {
                            match a[v as usize] {
                                0 => with[v as usize] += half.as_ref().unwrap(),
                                1 => with[v as usize] += &total,
                                _ => {}
                            }
                        }
                        outer[e.child as usize] += w;
                    }
                }
                _ => {}
            }
            outer[id] = o;
        }
        Analysis { count, with }
    }

    /// Uniformly random models under the assumptions (one bool per
    /// variable, index 0 unused). Empty when there is no model.
    pub fn sample(&self, a: &Assume, n: usize, rng: &mut Rng) -> Vec<Vec<bool>> {
        let up = self.up(a);
        if up[self.root as usize].is_zero() {
            return vec![];
        }
        let mut out = Vec::with_capacity(n);
        let mut stack = Vec::new();
        for _ in 0..n {
            let mut m = vec![false; self.nvars + 1];
            for v in 1..=self.nvars {
                if a[v] > 0 {
                    m[v] = true;
                }
            }
            stack.clear();
            stack.push(self.root);
            while let Some(id) = stack.pop() {
                match &self.nodes[id as usize] {
                    Node::And(kids) => stack.extend(kids.iter().copied()),
                    Node::Dec(edges) => {
                        let ws: Vec<BigUint> = edges
                            .iter()
                            .map(|e| {
                                if e.lits.iter().all(|&l| lit_ok(a, l)) {
                                    &up[e.child as usize] << open_free(a, &e.free)
                                } else {
                                    BigUint::zero()
                                }
                            })
                            .collect();
                        let total: BigUint = ws.iter().sum();
                        let mut r = rng.below(&total);
                        let mut pick = 0;
                        for (i, w) in ws.iter().enumerate() {
                            if r < *w {
                                pick = i;
                                break;
                            }
                            r -= w;
                        }
                        let e = &edges[pick];
                        for &l in &e.lits {
                            m[l.unsigned_abs() as usize] = l > 0;
                        }
                        for &v in &e.free {
                            if a[v as usize] == 0 {
                                m[v as usize] = rng.next_u64() & 1 == 1;
                            }
                        }
                        stack.push(e.child);
                    }
                    _ => {}
                }
            }
            out.push(m);
        }
        out
    }
}

/// `a / b` as a float, for ratios of huge numbers.
pub fn ratio(a: &BigUint, b: &BigUint) -> f64 {
    if b.is_zero() {
        return 0.0;
    }
    let shift = b.bits().saturating_sub(60);
    let bb = (b >> shift).to_f64().unwrap_or(f64::MAX);
    let aa = (a >> shift).to_f64().unwrap_or(f64::MAX);
    aa / bb
}

/// log10 of a big number.
pub fn log10(x: &BigUint) -> f64 {
    if x.is_zero() {
        return f64::NEG_INFINITY;
    }
    let shift = x.bits().saturating_sub(60);
    let top = (x >> shift).to_f64().unwrap();
    top.log10() + shift as f64 * std::f64::consts::LOG10_2
}

/// "1.234 × 10^56" (or the plain number when it is short).
pub fn short(x: &BigUint) -> String {
    let s = x.to_str_radix(10);
    if s.len() <= 15 {
        return group(&s);
    }
    format!("{}.{} × 10^{}", &s[..1], &s[1..4], s.len() - 1)
}

/// Digits with thin separators every three.
pub fn group(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
