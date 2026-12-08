//! A top-down knowledge compiler from CNF to decision-DNNF.
//!
//! This is the exhaustive DPLL search used by exact model counters such as
//! sharpSAT and d4, with two ingredients that make it practical:
//!
//! * **component decomposition**: after every decision the remaining clauses
//!   are split into groups that share no variable, and each group is solved
//!   on its own (the counts multiply);
//! * **component caching**: a residual formula that has been solved before is
//!   reused, which turns the search tree into a DAG.
//!
//! Instead of a single number the search records its own trace, which is a
//! d-DNNF circuit. Counting, conditioning, per-feature counts and uniform
//! sampling are then linear passes over that circuit.

use crate::cnf::{Cnf, Lit};
use crate::ddnnf::{Dnnf, Edge, Node, NodeId, FALSE, TRUE};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
pub struct Fx(u64);
impl Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ b as u64).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
        }
    }
    fn write_u32(&mut self, i: u32) {
        self.0 = (self.0.rotate_left(5) ^ i as u64).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    fn write_usize(&mut self, i: usize) {
        self.0 = (self.0.rotate_left(5) ^ i as u64).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}
type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Give up when the circuit grows past this many nodes.
    pub max_nodes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { max_nodes: 4_000_000 }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub decisions: u64,
    pub conflicts: u64,
    pub cache_hits: u64,
    pub components: u64,
}

#[derive(Debug)]
pub struct TooHard {
    pub nodes: usize,
}

impl std::fmt::Display for TooHard {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "gave up after building {} circuit nodes", self.nodes)
    }
}
impl std::error::Error for TooHard {}

struct Compiler {
    clauses: Vec<Vec<Lit>>,
    assign: Vec<i8>,
    trail: Vec<Lit>,
    watches: Vec<Vec<u32>>,
    nodes: Vec<Node>,
    cache: FxMap<Vec<u32>, NodeId>,
    // scratch
    stamp: Vec<u32>,
    local: Vec<u32>,
    clock: u32,
    score: Vec<u32>,
    /// Static priority from a min-degree elimination order: variables that
    /// are eliminated last sit on the separators of the primal graph, and
    /// branching on them first splits the formula into components sooner.
    rank: Vec<u32>,
    mode: u8,
    limits: Limits,
    aborted: bool,
    stats: Stats,
}

#[inline]
fn lidx(l: Lit) -> usize {
    ((l.unsigned_abs() as usize) << 1) | (l < 0) as usize
}

impl Compiler {
    #[inline]
    fn val(&self, l: Lit) -> i8 {
        let a = self.assign[l.unsigned_abs() as usize];
        if l < 0 {
            -a
        } else {
            a
        }
    }

    fn enqueue(&mut self, l: Lit) {
        self.assign[l.unsigned_abs() as usize] = if l > 0 { 1 } else { -1 };
        self.trail.push(l);
    }

    /// Propagate everything on the trail from `q`. Returns false on conflict.
    fn propagate(&mut self, mut q: usize) -> bool {
        while q < self.trail.len() {
            let p = -self.trail[q]; // literal that just became false
            q += 1;
            let mut ws = std::mem::take(&mut self.watches[lidx(p)]);
            let mut i = 0;
            let mut ok = true;
            while i < ws.len() {
                let ci = ws[i] as usize;
                let c = &mut self.clauses[ci];
                if c[0] == p {
                    c.swap(0, 1);
                }
                let first = c[0];
                // value of first
                let a = self.assign[first.unsigned_abs() as usize];
                let fv = if first < 0 { -a } else { a };
                if fv == 1 {
                    i += 1;
                    continue;
                }
                let mut moved = false;
                for k in 2..c.len() {
                    let l = c[k];
                    let a = self.assign[l.unsigned_abs() as usize];
                    let v = if l < 0 { -a } else { a };
                    if v != -1 {
                        c.swap(1, k);
                        let nl = c[1];
                        self.watches[lidx(nl)].push(ci as u32);
                        ws.swap_remove(i);
                        moved = true;
                        break;
                    }
                }
                if moved {
                    continue;
                }
                if fv == -1 {
                    ok = false;
                    break;
                }
                self.enqueue(first);
                i += 1;
            }
            // put back (the list may have been extended meanwhile by other clauses)
            let extra = std::mem::replace(&mut self.watches[lidx(p)], ws);
            self.watches[lidx(p)].extend(extra);
            if !ok {
                return false;
            }
        }
        true
    }

    fn undo(&mut self, mark: usize) {
        while self.trail.len() > mark {
            let l = self.trail.pop().unwrap();
            self.assign[l.unsigned_abs() as usize] = 0;
        }
    }

    fn push(&mut self, n: Node) -> NodeId {
        self.nodes.push(n);
        if self.nodes.len() > self.limits.max_nodes {
            self.aborted = true;
        }
        (self.nodes.len() - 1) as NodeId
    }

    fn mk_and(&mut self, kids: Vec<NodeId>) -> NodeId {
        match kids.len() {
            0 => TRUE,
            1 => kids[0],
            _ => self.push(Node::And(kids)),
        }
    }

    /// Split the active clauses of a component into independent components.
    /// Returns (components as (vars, clauses), free variables).
    fn split(&mut self, vars: &[u32], cls: &[u32]) -> (Vec<(Vec<u32>, Vec<u32>)>, Vec<u32>) {
        self.clock += 1;
        let t = self.clock;
        for (i, &v) in vars.iter().enumerate() {
            self.local[v as usize] = i as u32;
        }
        let mut parent: Vec<u32> = (0..vars.len() as u32).collect();
        fn find(p: &mut [u32], mut x: u32) -> u32 {
            while p[x as usize] != x {
                p[x as usize] = p[p[x as usize] as usize];
                x = p[x as usize];
            }
            x
        }
        let mut active: Vec<(u32, u32)> = Vec::new(); // (clause, a var)
        for &ci in cls {
            let c = &self.clauses[ci as usize];
            let mut sat = false;
            let mut first: Option<u32> = None;
            for &l in c {
                let a = self.assign[l.unsigned_abs() as usize];
                if a == 0 {
                    let v = l.unsigned_abs();
                    self.stamp[v as usize] = t;
                    let lv = self.local[v as usize];
                    match first {
                        None => first = Some(lv),
                        Some(f) => {
                            let (ra, rb) = (find(&mut parent, f), find(&mut parent, lv));
                            if ra != rb {
                                parent[ra as usize] = rb;
                            }
                        }
                    }
                } else if (l < 0) == (a < 0) {
                    sat = true;
                    break;
                }
            }
            if sat {
                continue;
            }
            if let Some(f) = first {
                active.push((ci, f));
            }
        }
        // Clauses that got satisfied midway may have stamped vars; recompute
        // stamps from active clauses only.
        self.clock += 1;
        let t2 = self.clock;
        for &(ci, _) in &active {
            for &l in &self.clauses[ci as usize] {
                if self.assign[l.unsigned_abs() as usize] == 0 {
                    self.stamp[l.unsigned_abs() as usize] = t2;
                }
            }
        }
        let mut free = Vec::new();
        let mut comp_of_root: FxMap<u32, usize> = FxMap::default();
        let mut comps: Vec<(Vec<u32>, Vec<u32>)> = Vec::new();
        for (i, &v) in vars.iter().enumerate() {
            if self.assign[v as usize] != 0 {
                continue;
            }
            if self.stamp[v as usize] != t2 {
                free.push(v);
                continue;
            }
            let r = find(&mut parent, i as u32);
            let k = *comp_of_root.entry(r).or_insert_with(|| {
                comps.push((vec![], vec![]));
                comps.len() - 1
            });
            comps[k].0.push(v);
        }
        for (ci, f) in active {
            let r = find(&mut parent, f);
            let k = comp_of_root[&r];
            comps[k].1.push(ci);
        }
        // Small components first: a contradiction there saves the big one.
        comps.sort_by_key(|c| c.1.len());
        (comps, free)
    }

    fn pick(&mut self, vars: &[u32], cls: &[u32]) -> u32 {
        for &v in vars {
            self.score[v as usize] = 0;
        }
        for &ci in cls {
            let c = &self.clauses[ci as usize];
            let w = if c.len() == 2 { 2 } else { 1 };
            for &l in c {
                let v = l.unsigned_abs() as usize;
                if self.assign[v] == 0 {
                    self.score[v] += w;
                }
            }
        }
        let mut best = vars[0];
        let key = |c: &Compiler, v: u32| -> (u64, u32) {
            let (s, r) = (c.score[v as usize] as u64, c.rank[v as usize]);
            match c.mode {
                0 => (r as u64, s as u32),
                1 => (s, r),
                _ => (s * (r as u64 + 1), r),
            }
        };
        let mut bk = key(self, best);
        for &v in vars {
            if self.score[v as usize] == 0 {
                continue;
            }
            let k = key(self, v);
            if k > bk || self.score[best as usize] == 0 {
                best = v;
                bk = k;
            }
        }
        best
    }

    fn component(&mut self, vars: &[u32], cls: &[u32]) -> NodeId {
        if self.aborted {
            return FALSE;
        }
        self.stats.components += 1;
        let mut key = Vec::with_capacity(vars.len() + cls.len() + 1);
        key.extend_from_slice(vars);
        key.push(u32::MAX);
        key.extend_from_slice(cls);
        if let Some(&n) = self.cache.get(&key) {
            self.stats.cache_hits += 1;
            return n;
        }
        let v = self.pick(vars, cls) as Lit;
        let mut edges = Vec::with_capacity(2);
        for lit in [v, -v] {
            self.stats.decisions += 1;
            let mark = self.trail.len();
            self.enqueue(lit);
            if self.propagate(mark) {
                let lits = self.trail[mark..].to_vec();
                let (comps, free) = self.split(vars, cls);
                let mut kids = Vec::with_capacity(comps.len());
                let mut dead = false;
                for (cv, cc) in comps {
                    let n = self.component(&cv, &cc);
                    if n == FALSE {
                        dead = true;
                        break;
                    }
                    kids.push(n);
                }
                if !dead {
                    let child = self.mk_and(kids);
                    edges.push(Edge { lits, free, child });
                }
            } else {
                self.stats.conflicts += 1;
            }
            self.undo(mark);
        }
        let n = if edges.is_empty() { FALSE } else { self.push(Node::Dec(edges)) };
        if !self.aborted {
            self.cache.insert(key, n);
        }
        n
    }
}

pub fn compile(cnf: &Cnf) -> Result<(Dnnf, Stats), TooHard> {
    compile_with(cnf, Limits::default())
}

pub fn compile_with(cnf: &Cnf, limits: Limits) -> Result<(Dnnf, Stats), TooHard> {
    let n = cnf.nvars;
    let mut c = Compiler {
        clauses: Vec::new(),
        assign: vec![0; n + 1],
        trail: Vec::new(),
        watches: vec![Vec::new(); 2 * n + 2],
        nodes: vec![Node::False, Node::True],
        cache: FxMap::default(),
        stamp: vec![0; n + 1],
        local: vec![0; n + 1],
        clock: 0,
        score: vec![0; n + 1],
        rank: elimination_rank(n, &cnf.clauses),
        mode: std::env::var("COUNTLESS_MODE").ok().and_then(|m| m.parse().ok()).unwrap_or(0),
        limits,
        aborted: false,
        stats: Stats::default(),
    };
    let unsat = |nvars| Ok((Dnnf { nvars, nodes: vec![Node::False, Node::True], root: FALSE }, Stats::default()));
    let mut units = Vec::new();
    for cl in &cnf.clauses {
        match cl.len() {
            0 => return unsat(n),
            1 => units.push(cl[0]),
            _ => {
                let ci = c.clauses.len() as u32;
                c.watches[lidx(cl[0])].push(ci);
                c.watches[lidx(cl[1])].push(ci);
                c.clauses.push(cl.clone());
            }
        }
    }
    for u in units {
        match c.val(u) {
            1 => {}
            -1 => return unsat(n),
            _ => c.enqueue(u),
        }
    }
    if !c.propagate(0) {
        return unsat(n);
    }
    let vars: Vec<u32> = (1..=n as u32).collect();
    let cls: Vec<u32> = (0..c.clauses.len() as u32).collect();
    let lits = c.trail.clone();
    let (comps, free) = c.split(&vars, &cls);
    let mut kids = Vec::new();
    let mut dead = false;
    for (cv, cc) in comps {
        let k = c.component(&cv, &cc);
        if k == FALSE {
            dead = true;
            break;
        }
        kids.push(k);
    }
    if c.aborted {
        return Err(TooHard { nodes: c.nodes.len() });
    }
    if dead {
        return unsat(n);
    }
    let child = c.mk_and(kids);
    let root = c.push(Node::Dec(vec![Edge { lits, free, child }]));
    let stats = c.stats.clone();
    Ok((Dnnf { nvars: n, nodes: c.nodes, root }, stats))
}

/// Min-degree elimination order on the primal graph; returns, per variable,
/// its elimination step (later = more central).
fn elimination_rank(n: usize, clauses: &[Vec<Lit>]) -> Vec<u32> {
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashSet};
    type Set = HashSet<u32, BuildHasherDefault<Fx>>;
    let mut adj: Vec<Set> = vec![Set::default(); n + 1];
    for c in clauses {
        if c.len() > 64 {
            continue;
        }
        for (i, &a) in c.iter().enumerate() {
            for &b in &c[i + 1..] {
                let (a, b) = (a.unsigned_abs(), b.unsigned_abs());
                adj[a as usize].insert(b);
                adj[b as usize].insert(a);
            }
        }
    }
    let mut rank = vec![0u32; n + 1];
    let mut done = vec![false; n + 1];
    let mut heap: BinaryHeap<Reverse<(usize, u32)>> = (1..=n as u32).map(|v| Reverse((adj[v as usize].len(), v))).collect();
    let mut step = 0u32;
    while let Some(Reverse((d, v))) = heap.pop() {
        let vi = v as usize;
        if done[vi] || d != adj[vi].len() {
            continue;
        }
        done[vi] = true;
        step += 1;
        rank[vi] = step;
        let nb: Vec<u32> = adj[vi].drain().collect();
        for &u in &nb {
            adj[u as usize].remove(&v);
        }
        if nb.len() <= 128 {
            for (i, &a) in nb.iter().enumerate() {
                for &b in &nb[i + 1..] {
                    if adj[a as usize].insert(b) {
                        adj[b as usize].insert(a);
                    }
                }
            }
        }
        for &u in &nb {
            heap.push(Reverse((adj[u as usize].len(), u)));
        }
    }
    rank
}
