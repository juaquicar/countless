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
        let mut words = bytes.chunks_exact(8);
        for w in &mut words {
            self.write_u64(u64::from_le_bytes(w.try_into().unwrap()));
        }
        for &b in words.remainder() {
            self.write_u64(b as u64);
        }
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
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
    /// Give up when the compiler holds about this many bytes (circuit,
    /// component cache and search stack). Nodes vary from a few bytes to
    /// hundreds of kilobytes, so `max_nodes` alone does not bound memory, and
    /// a failed allocation aborts the process instead of returning an error.
    pub max_bytes: u64,
}

/// 6 GiB, or 3 GiB where the address space itself ends at 4 GiB (wasm32). Some
/// 1,200-feature eCos models need more than 4 GiB; 6 still fits in 8 GB together
/// with the 1 GiB stack of the compiler thread.
const DEFAULT_MAX_BYTES: u64 = if cfg!(target_pointer_width = "32") { 3 << 30 } else { 6 << 30 };

impl Default for Limits {
    fn default() -> Self {
        Limits { max_nodes: 16_000_000, max_bytes: DEFAULT_MAX_BYTES }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub decisions: u64,
    pub conflicts: u64,
    pub cache_hits: u64,
    pub components: u64,
    /// Estimated peak memory of the compiler, in bytes.
    pub peak_bytes: u64,
}

#[derive(Debug)]
pub struct TooHard {
    pub nodes: usize,
    /// Estimated memory in use when the compiler gave up.
    pub bytes: u64,
}

impl std::fmt::Display for TooHard {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "gave up after building {} circuit nodes ({} MiB)", self.nodes, self.bytes >> 20)
    }
}
impl std::error::Error for TooHard {}

/// An independent group of active clauses and the open variables they mention.
struct Component {
    vars: Vec<u32>,
    /// Long clauses only. A binary clause is active exactly while both of its
    /// variables are open (otherwise it is satisfied or propagated), so `vars`
    /// already tells which ones belong here.
    clauses: Vec<u32>,
    /// The clauses that have already lost a literal. Together with `vars` they
    /// identify the residual formula: any other active clause has all its
    /// variables open, hence is exactly a clause whose variables all lie in `vars`.
    cut: Vec<u32>,
}

/// Append an increasing sequence as variable-length differences.
fn put_deltas(key: &mut Vec<u8>, xs: &[u32]) {
    let mut prev = 0;
    for &x in xs {
        let mut d = x.wrapping_sub(prev);
        prev = x;
        while d >= 0x80 {
            key.push(d as u8 | 0x80);
            d >>= 7;
        }
        key.push(d as u8);
    }
}

/// Lossless cache key of a component. Lists are increasing, so only the first
/// difference can be zero, and the length up front separates the two.
fn cache_key(vars: &[u32], cut: &[u32]) -> Box<[u8]> {
    let mut key = Vec::with_capacity(vars.len() + 2 * cut.len() + 8);
    put_deltas(&mut key, &[vars.len() as u32]);
    put_deltas(&mut key, vars);
    put_deltas(&mut key, cut);
    key.into_boxed_slice()
}

/// A connected set of variables being discovered by `split`, with the queue
/// of those not expanded yet (0 = none).
#[derive(Clone, Copy)]
struct Group {
    parent: u32,
    head: u32,
    tail: u32,
}

struct Compiler {
    /// Binary clauses: when literal `l` becomes false, the literals
    /// `implied[implied_start[lidx(l)]..implied_start[lidx(l) + 1]]` must hold.
    implied: Vec<Lit>,
    implied_start: Vec<u32>,
    /// Neighbours through binary clauses: those of variable `v` are
    /// `near[near_start[v]..near_start[v + 1]]`.
    near: Vec<u32>,
    near_start: Vec<u32>,
    /// The long clauses (three literals or more) back to back, with their own
    /// numbering: clause `i` is `flat[start[i]..start[i + 1]]`.
    flat: Vec<Lit>,
    /// A copy of `flat` whose clauses keep their two watched literals in front.
    watched: Vec<Lit>,
    start: Vec<u32>,
    /// Long clauses of each literal, back to back and indexed by `lidx`.
    occ: Vec<u32>,
    occ_start: Vec<u32>,
    /// Per long clause, how many of its literals are true and false.
    sat: Vec<u32>,
    lost: Vec<u32>,
    assign: Vec<i8>,
    trail: Vec<Lit>,
    watches: Vec<Vec<u32>>,
    nodes: Vec<Node>,
    cache: FxMap<Box<[u8]>, NodeId>,
    // scratch
    stamp: Vec<u32>,
    owner: Vec<u32>,
    next: Vec<u32>,
    seen: Vec<u32>,
    clause_owner: Vec<u32>,
    fresh: Vec<u32>,
    groups: Vec<Group>,
    turn: Vec<u32>,
    slot: Vec<u32>,
    clock: u32,
    /// Static priority from a min-fill elimination order: variables that
    /// are eliminated last sit on the separators of the primal graph, and
    /// branching on them first splits the formula into components sooner.
    rank: Vec<u32>,
    limits: Limits,
    /// Estimated bytes held by nodes, cache keys and the search stack.
    bytes: u64,
    aborted: bool,
    stats: Stats,
}

/// Heap bytes of a vector, with the allocator's overhead.
#[inline]
fn heap<T>(v: &Vec<T>) -> u64 {
    if v.capacity() == 0 {
        0
    } else {
        (v.capacity() * std::mem::size_of::<T>() + 16) as u64
    }
}

pub(crate) fn node_heap(n: &Node) -> u64 {
    match n {
        Node::And(kids) => heap(kids),
        Node::Dec(edges) => heap(edges) + edges.iter().map(|e| heap(&e.lits) + heap(&e.free)).sum::<u64>(),
        _ => 0,
    }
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
            for k in self.implied_start[lidx(p)]..self.implied_start[lidx(p) + 1] {
                let l = self.implied[k as usize];
                match self.val(l) {
                    1 => {}
                    -1 => return false,
                    _ => self.enqueue(l),
                }
            }
            let mut ws = std::mem::take(&mut self.watches[lidx(p)]);
            let mut i = 0;
            let mut ok = true;
            'watched: while i < ws.len() {
                let ci = ws[i] as usize;
                let (from, to) = (self.start[ci] as usize, self.start[ci + 1] as usize);
                if self.watched[from] == p {
                    self.watched.swap(from, from + 1);
                }
                let first = self.watched[from];
                let fv = self.val(first);
                if fv == 1 {
                    i += 1;
                    continue;
                }
                for k in from + 2..to {
                    let l = self.watched[k];
                    if self.val(l) != -1 {
                        // Never `p` itself, whose list is checked out.
                        self.watched.swap(from + 1, k);
                        self.watches[lidx(l)].push(ci as u32);
                        ws.swap_remove(i);
                        continue 'watched;
                    }
                }
                if fv == -1 {
                    ok = false;
                    break;
                }
                self.enqueue(first);
                i += 1;
            }
            self.watches[lidx(p)] = ws;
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

    /// Account for `b` more bytes; past the budget the search winds down.
    /// The node vector and the cache table are counted three times over,
    /// because growing either holds the old and the doubled buffer at once.
    fn charge(&mut self, b: u64) {
        self.bytes += b;
        let slot = std::mem::size_of::<(Box<[u8]>, NodeId)>() + 1;
        let tables = 3 * (self.nodes.capacity() * std::mem::size_of::<Node>() + self.cache.capacity() * slot) as u64;
        let total = self.bytes + tables;
        self.stats.peak_bytes = self.stats.peak_bytes.max(total);
        if total > self.limits.max_bytes {
            self.aborted = true;
        }
    }

    fn push(&mut self, n: Node) -> NodeId {
        self.charge(node_heap(&n));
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

    /// Record the effect of newly assigned literals on the long clauses, and
    /// in `fresh` which ones they satisfied.
    fn apply(&mut self, lits: &[Lit]) {
        self.fresh.clear();
        for &l in lits {
            for &ci in &self.occ[self.occ_start[lidx(l)] as usize..self.occ_start[lidx(l) + 1] as usize] {
                if self.sat[ci as usize] == 0 {
                    self.fresh.push(ci);
                }
                self.sat[ci as usize] += 1;
            }
            for &ci in &self.occ[self.occ_start[lidx(-l)] as usize..self.occ_start[lidx(-l) + 1] as usize] {
                self.lost[ci as usize] += 1;
            }
        }
    }

    fn unapply(&mut self, lits: &[Lit]) {
        for &l in lits {
            for &ci in &self.occ[self.occ_start[lidx(l)] as usize..self.occ_start[lidx(l) + 1] as usize] {
                self.sat[ci as usize] -= 1;
            }
            for &ci in &self.occ[self.occ_start[lidx(-l)] as usize..self.occ_start[lidx(-l) + 1] as usize] {
                self.lost[ci as usize] -= 1;
            }
        }
    }

    /// Start a search group at `v`, unless a group already holds it.
    fn seed(&mut self, v: u32) {
        if self.stamp[v as usize] != self.clock {
            self.stamp[v as usize] = self.clock;
            let g = self.groups.len() as u32;
            self.owner[v as usize] = g;
            self.next[v as usize] = 0;
            self.groups.push(Group { parent: g, head: v, tail: v });
        }
    }

    fn find(&mut self, mut g: u32) -> u32 {
        while self.groups[g as usize].parent != g {
            let up = self.groups[g as usize].parent;
            self.groups[g as usize].parent = self.groups[up as usize].parent;
            g = up;
        }
        g
    }

    /// Reach every open variable that shares an active clause with `v`, a
    /// variable of group `g`.
    fn expand(&mut self, v: u32, g: u32, alive: &mut usize) {
        for k in self.near_start[v as usize]..self.near_start[v as usize + 1] {
            let w = self.near[k as usize];
            if self.assign[w as usize] == 0 {
                self.reach(w, g, alive);
            }
        }
        for o in self.occ_start[2 * v as usize]..self.occ_start[2 * v as usize + 2] {
            let ci = self.occ[o as usize] as usize;
            if self.sat[ci] != 0 || self.seen[ci] == self.clock {
                continue;
            }
            self.seen[ci] = self.clock;
            self.clause_owner[ci] = g;
            for k in self.start[ci]..self.start[ci + 1] {
                let w = self.flat[k as usize].unsigned_abs();
                if self.assign[w as usize] == 0 {
                    self.reach(w, g, alive);
                    if *alive == 1 {
                        return; // the rest belongs to this group anyway
                    }
                }
            }
        }
    }

    #[inline]
    fn reach(&mut self, w: u32, g: u32, alive: &mut usize) {
        let wi = w as usize;
        if self.stamp[wi] != self.clock {
            self.stamp[wi] = self.clock;
            self.owner[wi] = g;
            self.next[wi] = 0;
            self.enlist(g, w, w);
        } else if self.owner[wi] != g {
            let h = self.find(self.owner[wi]);
            if h != g {
                let Group { head, tail, .. } = self.groups[h as usize];
                self.groups[h as usize].parent = g;
                if head != 0 {
                    self.enlist(g, head, tail);
                }
                *alive -= 1;
            }
        }
    }

    /// Append the linked list `head..=tail` to the queue of group `g`.
    fn enlist(&mut self, g: u32, head: u32, tail: u32) {
        let q = &mut self.groups[g as usize];
        if q.head == 0 {
            q.head = head;
        } else {
            self.next[q.tail as usize] = head;
        }
        q.tail = tail;
    }

    /// Split what is left of a component after assigning `lits` (already
    /// applied) into independent components.
    /// Returns (components, free variables).
    ///
    /// `vars` was connected, so every piece touches a clause that `lits`
    /// changed. The search starts at those places, advances all the groups in
    /// turns and stops when a single one is open: that one is everything not
    /// reached. The cost follows the small pieces instead of the component.
    /// With `all`, nothing is assumed connected.
    fn split(&mut self, vars: &[u32], cls: &[u32], lits: &[Lit], all: bool) -> (Vec<Component>, Vec<u32>) {
        self.clock += 1;
        let t = self.clock;
        self.groups.clear();
        if all {
            for &v in vars {
                if self.assign[v as usize] == 0 {
                    self.seed(v);
                }
            }
        }
        for &l in lits {
            // Binary clauses with an open variable: satisfied by `l`.
            let v = l.unsigned_abs() as usize;
            for k in self.near_start[v]..self.near_start[v + 1] {
                let w = self.near[k as usize];
                if self.assign[w as usize] == 0 {
                    self.seed(w);
                }
            }
            // Shortened clauses: what is left stays together, one seed is enough.
            for o in self.occ_start[lidx(-l)]..self.occ_start[lidx(-l) + 1] {
                let ci = self.occ[o as usize] as usize;
                if self.sat[ci] == 0 {
                    let open = (self.start[ci]..self.start[ci + 1])
                        .map(|k| self.flat[k as usize].unsigned_abs())
                        .find(|&v| self.assign[v as usize] == 0);
                    self.seed(open.expect("an active clause has open variables"));
                }
            }
        }
        // The variables of a satisfied clause may drift apart.
        for i in 0..self.fresh.len() {
            let ci = self.fresh[i] as usize;
            for k in self.start[ci]..self.start[ci + 1] {
                let v = self.flat[k as usize].unsigned_abs();
                if self.assign[v as usize] == 0 {
                    self.seed(v);
                }
            }
        }
        let mut turn = std::mem::take(&mut self.turn);
        turn.clear();
        turn.extend(0..self.groups.len() as u32);
        let mut alive = turn.len();
        while alive > 1 {
            let mut i = 0;
            while i < turn.len() && alive > 1 {
                let g = turn[i];
                let Group { parent, head, .. } = self.groups[g as usize];
                if parent != g {
                    turn.swap_remove(i);
                } else if head == 0 {
                    alive -= 1;
                    turn.swap_remove(i);
                } else {
                    self.groups[g as usize].head = self.next[head as usize];
                    self.expand(head, g, &mut alive);
                    i += 1;
                }
            }
        }
        // The group still open, if any, takes everything that was not reached.
        let rest = turn.iter().copied().find(|&g| self.groups[g as usize].parent == g);
        self.turn = turn;
        const NONE: u32 = u32::MAX;
        let mut slot = std::mem::take(&mut self.slot);
        slot.clear();
        slot.resize(self.groups.len(), NONE);
        let mut comps: Vec<Component> = Vec::new();
        for &v in vars {
            if self.assign[v as usize] != 0 {
                continue;
            }
            let g = if self.stamp[v as usize] == t { self.find(self.owner[v as usize]) } else { rest.unwrap() };
            let k = &mut slot[g as usize];
            if *k == NONE {
                *k = comps.len() as u32;
                let n = if Some(g) == rest { vars.len() } else { 0 };
                comps.push(Component { vars: Vec::with_capacity(n), clauses: vec![], cut: vec![] });
            }
            comps[*k as usize].vars.push(v);
        }
        for &ci in cls {
            if self.sat[ci as usize] != 0 {
                continue;
            }
            let g = if self.seen[ci as usize] == t { self.find(self.clause_owner[ci as usize]) } else { rest.unwrap() };
            let c = &mut comps[slot[g as usize] as usize];
            c.clauses.push(ci);
            if self.lost[ci as usize] != 0 {
                c.cut.push(ci);
            }
        }
        self.slot = slot;
        let mut free = Vec::new();
        // Components are connected: a lone variable without long clauses has no
        // open neighbour either, so nothing mentions it.
        comps.retain(|c| {
            let lone = c.vars.len() == 1 && c.clauses.is_empty();
            if lone {
                free.push(c.vars[0]);
            }
            !lone
        });
        // Small components first: a contradiction there saves the big one.
        comps.sort_by_key(|c| c.vars.len());
        (comps, free)
    }

    /// Branch on the most central variable: the one eliminated last.
    fn pick(&self, vars: &[u32]) -> u32 {
        vars.iter().copied().max_by_key(|&v| self.rank[v as usize]).unwrap()
    }

    fn component(&mut self, comp: &Component) -> NodeId {
        if self.aborted {
            return FALSE;
        }
        self.stats.components += 1;
        let (vars, cls) = (&comp.vars[..], &comp.clauses[..]);
        let key = cache_key(vars, &comp.cut);
        if let Some(&n) = self.cache.get(&key) {
            self.stats.cache_hits += 1;
            return n;
        }
        let key_bytes = key.len() as u64 + 16;
        self.charge(key_bytes);
        let v = self.pick(vars) as Lit;
        let mut edges = Vec::with_capacity(2);
        for lit in [v, -v] {
            self.stats.decisions += 1;
            let mark = self.trail.len();
            self.enqueue(lit);
            if self.propagate(mark) {
                let lits = self.trail[mark..].to_vec();
                if lits.len() == vars.len() {
                    // Propagation never leaves the component: all is fixed.
                    self.undo(mark);
                    edges.push(Edge { lits, free: Vec::new(), child: TRUE });
                    continue;
                }
                self.apply(&lits);
                let (comps, mut free) = self.split(vars, cls, &lits, false);
                free.shrink_to_fit();
                let mut kids = Vec::with_capacity(comps.len());
                let mut dead = false;
                // Held by this frame until its components are solved.
                let frame = heap(&lits) + heap(&free) + heap(&comps) + comps.iter().map(|c| heap(&c.vars) + heap(&c.clauses) + heap(&c.cut)).sum::<u64>();
                self.charge(frame);
                for c in comps {
                    let n = self.component(&c);
                    if n == FALSE {
                        dead = true;
                        break;
                    }
                    kids.push(n);
                }
                self.unapply(&lits);
                self.bytes -= frame;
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
        } else {
            self.bytes -= key_bytes;
        }
        n
    }
}

pub fn compile(cnf: &Cnf) -> Result<(Dnnf, Stats), TooHard> {
    compile_with(cnf, Limits::default())
}

pub fn compile_with(cnf: &Cnf, limits: Limits) -> Result<(Dnnf, Stats), TooHard> {
    let n = cnf.nvars;
    let Some((units, clauses)) = simplify(n, &cnf.clauses) else {
        return Ok((Dnnf { nvars: n, nodes: vec![Node::False, Node::True], root: FALSE }, Stats::default()));
    };
    // Most models are easy and finish before a good order would even be
    // computed: try the cheap one on a small allowance first.
    if limits.max_nodes > EASY_NODES {
        let easy = Limits { max_nodes: EASY_NODES, ..limits };
        if let Ok(done) = search(n, units.clone(), clauses.clone(), elimination_rank(n, &clauses, Order::MinDegree), easy) {
            return Ok(done);
        }
    }
    let rank = elimination_rank(n, &clauses, Order::MinFill);
    search(n, units, clauses, rank, limits)
}

/// Circuit size up to which the min-degree order is good enough.
const EASY_NODES: usize = 20_000;

/// Compile simplified clauses, branching by decreasing `rank`.
fn search(n: usize, units: Vec<Lit>, clauses: Vec<Vec<Lit>>, rank: Vec<u32>, limits: Limits) -> Result<(Dnnf, Stats), TooHard> {
    let n_long = clauses.iter().filter(|c| c.len() > 2).count();
    let mut c = Compiler {
        implied: Vec::new(),
        implied_start: vec![0; 2 * n + 3],
        near: Vec::new(),
        near_start: vec![0],
        flat: Vec::new(),
        watched: Vec::new(),
        start: vec![0],
        occ: Vec::new(),
        occ_start: vec![0; 2 * n + 3],
        sat: vec![0; n_long],
        lost: vec![0; n_long],
        assign: vec![0; n + 1],
        trail: Vec::new(),
        watches: vec![Vec::new(); 2 * n + 2],
        nodes: vec![Node::False, Node::True],
        cache: FxMap::default(),
        stamp: vec![0; n + 1],
        owner: vec![0; n + 1],
        next: vec![0; n + 1],
        seen: vec![0; n_long],
        clause_owner: vec![0; n_long],
        fresh: Vec::new(),
        groups: Vec::new(),
        turn: Vec::new(),
        slot: Vec::new(),
        clock: 0,
        rank,
        limits,
        bytes: 0,
        aborted: false,
        stats: Stats::default(),
    };
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    let mut implications: Vec<(usize, Lit)> = Vec::new();
    for cl in &clauses {
        if let [a, b] = cl[..] {
            implications.push((lidx(a), b));
            implications.push((lidx(b), a));
            pairs.push((a.unsigned_abs(), b.unsigned_abs()));
            pairs.push((b.unsigned_abs(), a.unsigned_abs()));
        } else {
            let ci = c.start.len() as u32 - 1;
            c.watches[lidx(cl[0])].push(ci);
            c.watches[lidx(cl[1])].push(ci);
            c.flat.extend_from_slice(cl);
            c.start.push(c.flat.len() as u32);
        }
    }
    drop(clauses);
    c.watched = c.flat.clone();
    implications.sort_unstable();
    for &(l, implied) in &implications {
        c.implied_start[l + 1] += 1;
        c.implied.push(implied);
    }
    for i in 1..c.implied_start.len() {
        c.implied_start[i] += c.implied_start[i - 1];
    }
    pairs.sort_unstable();
    pairs.dedup();
    c.near_start.resize(n + 2, 0);
    for &(a, b) in &pairs {
        c.near_start[a as usize + 1] += 1;
        c.near.push(b);
    }
    for i in 1..c.near_start.len() {
        c.near_start[i] += c.near_start[i - 1];
    }
    for &l in &c.flat {
        c.occ_start[lidx(l) + 1] += 1;
    }
    for i in 1..c.occ_start.len() {
        c.occ_start[i] += c.occ_start[i - 1];
    }
    c.occ = vec![0; c.flat.len()];
    let mut at = c.occ_start.clone();
    for ci in 0..n_long {
        for k in c.start[ci]..c.start[ci + 1] {
            let l = c.flat[k as usize];
            c.occ[at[lidx(l)] as usize] = ci as u32;
            at[lidx(l)] += 1;
        }
    }
    for u in units {
        c.enqueue(u); // `clauses` no longer mentions it
    }
    let vars: Vec<u32> = (1..=n as u32).collect();
    let cls: Vec<u32> = (0..n_long as u32).collect();
    let lits = c.trail.clone();
    let (comps, free) = c.split(&vars, &cls, &lits, true);
    let mut kids = Vec::new();
    let mut dead = false;
    for comp in comps {
        let k = c.component(&comp);
        if k == FALSE {
            dead = true;
            break;
        }
        kids.push(k);
    }
    if c.aborted {
        return Err(TooHard { nodes: c.nodes.len(), bytes: c.stats.peak_bytes });
    }
    if dead {
        return Ok((Dnnf { nvars: n, nodes: vec![Node::False, Node::True], root: FALSE }, Stats::default()));
    }
    let child = c.mk_and(kids);
    let root = c.push(Node::Dec(vec![Edge { lits, free, child }]));
    let stats = c.stats.clone();
    Ok((Dnnf { nvars: n, nodes: c.nodes, root }, stats))
}

/// Above this degree a variable is a hub: its fill-in is neither counted nor
/// added, which keeps the ordering close to linear.
const HUB: usize = 128;

#[derive(Clone, Copy, PartialEq)]
enum Order {
    /// Eliminate the variable with the fewest neighbours: fast.
    MinDegree,
    /// Eliminate the one that adds the fewest edges: slower to compute, but
    /// circuits of hard models come out up to 40% smaller.
    MinFill,
}

/// Greedy elimination order on the primal graph; returns, per variable, its
/// elimination step (later = more central).
fn elimination_rank(n: usize, clauses: &[Vec<Lit>], order: Order) -> Vec<u32> {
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
    // Min-fill counts the edges that eliminating `v` would add; hubs go last,
    // by degree.
    let eval = |adj: &[Set], v: u32| -> usize {
        let a = &adj[v as usize];
        if order == Order::MinDegree {
            return a.len();
        }
        if a.len() > HUB {
            return usize::MAX / 2 + a.len();
        }
        let nb: Vec<u32> = a.iter().copied().collect();
        nb.iter()
            .enumerate()
            .map(|(i, &x)| nb[i + 1..].iter().filter(|y| !adj[x as usize].contains(y)).count())
            .sum()
    };
    let mut score: Vec<usize> = (0..=n as u32).map(|v| eval(&adj, v)).collect();
    let mut rank = vec![0u32; n + 1];
    // Ties go to the highest number: auxiliary variables and late features first,
    // so that the top of the tree is branched on earlier.
    let mut heap: BinaryHeap<Reverse<(usize, Reverse<u32>)>> = (1..=n as u32).map(|v| Reverse((score[v as usize], Reverse(v)))).collect();
    let mut step = 0u32;
    while let Some(Reverse((d, Reverse(v)))) = heap.pop() {
        let vi = v as usize;
        if rank[vi] != 0 || d != score[vi] {
            continue;
        }
        step += 1;
        rank[vi] = step;
        let nb: Vec<u32> = adj[vi].drain().collect();
        for &u in &nb {
            adj[u as usize].remove(&v);
        }
        let mut touched = nb.clone();
        if nb.len() <= HUB {
            for (i, &a) in nb.iter().enumerate() {
                for &b in &nb[i + 1..] {
                    if adj[a as usize].insert(b) {
                        adj[b as usize].insert(a);
                    }
                }
            }
            if order == Order::MinFill {
                for &u in &nb {
                    if adj[u as usize].len() <= HUB {
                        touched.extend(adj[u as usize].iter().copied());
                    }
                }
                touched.sort_unstable();
                touched.dedup();
            }
        }
        for &u in &touched {
            let k = eval(&adj, u);
            if k != score[u as usize] {
                score[u as usize] = k;
                heap.push(Reverse((k, Reverse(u))));
            }
        }
    }
    rank
}

/// Propagate the unit clauses, then drop satisfied clauses, false literals and
/// repeated clauses. Returns the fixed literals and the remaining clauses,
/// which do not mention them, or `None` on a contradiction.
fn simplify(n: usize, clauses: &[Vec<Lit>]) -> Option<(Vec<Lit>, Vec<Vec<Lit>>)> {
    let mut occ: Vec<Vec<u32>> = vec![Vec::new(); 2 * n + 2];
    let mut open: Vec<usize> = clauses.iter().map(Vec::len).collect();
    let mut val = vec![0i8; n + 1];
    let value = |val: &[i8], l: Lit| if l > 0 { val[l as usize] } else { -val[-l as usize] };
    let mut fixed: Vec<Lit> = Vec::new();
    let mut queue: Vec<Lit> = Vec::new();
    for (ci, c) in clauses.iter().enumerate() {
        match c[..] {
            [] => return None,
            [l] => queue.push(l),
            _ => c.iter().for_each(|&l| occ[lidx(l)].push(ci as u32)),
        }
    }
    while let Some(l) = queue.pop() {
        match value(&val, l) {
            1 => continue,
            -1 => return None,
            _ => {}
        }
        val[l.unsigned_abs() as usize] = l.signum() as i8;
        fixed.push(l);
        for &ci in &occ[lidx(-l)] {
            open[ci as usize] -= 1;
            // One literal not known false: true already, or implied now.
            if open[ci as usize] == 1 {
                queue.extend(clauses[ci as usize].iter().copied().find(|&l| value(&val, l) != -1));
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(clauses.len());
    for c in clauses {
        if c.iter().any(|&l| value(&val, l) == 1) {
            continue;
        }
        let c: Vec<Lit> = c.iter().copied().filter(|&l| value(&val, l) == 0).collect();
        if seen.insert(c.clone()) {
            out.push(c);
        }
    }
    Some((fixed, out))
}
