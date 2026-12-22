//! WebAssembly bindings over a bare C ABI: text goes in as (pointer, length)
//! and every result is JSON left in a buffer the module owns.

use countless_core::compile::Limits;
use countless_core::rng::Rng;
use countless_core::uvl::GroupKind;
use countless_core::{log10, short, Model};
use std::fmt::Write;
use std::sync::Mutex;

struct State {
    model: Model,
    /// Map direction of each feature: shallow features pull harder, so
    /// configurations cluster by their top-level decisions.
    dirs: Vec<(f64, f64)>,
    /// Galaxy stars: one uniformly random configuration each (feature bits).
    stars: Vec<Vec<u64>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static OUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn set_out(s: String) {
    *OUT.lock().unwrap() = s.into_bytes();
}

unsafe fn text<'a>(ptr: *const u8, len: usize) -> &'a str {
    if len == 0 {
        return "";
    }
    std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("")
}

#[no_mangle]
pub extern "C" fn cl_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` must come from `cl_alloc(len)`.
#[no_mangle]
pub unsafe extern "C" fn cl_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

#[no_mangle]
pub extern "C" fn cl_out_ptr() -> *const u8 {
    OUT.lock().unwrap().as_ptr()
}

#[no_mangle]
pub extern "C" fn cl_out_len() -> usize {
    OUT.lock().unwrap().len()
}

fn js(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn group_code(g: Option<GroupKind>) -> String {
    match g {
        None => "root".into(),
        Some(k) => k.label(),
    }
}

/// "3:1,7:-1" -> assumption vector over variables.
fn parse_assume(model: &Model, s: &str) -> Vec<i8> {
    let mut a = model.dnnf.open();
    for part in s.split(',') {
        if let Some((f, v)) = part.split_once(':') {
            if let (Ok(f), Ok(v)) = (f.trim().parse::<usize>(), v.trim().parse::<i8>()) {
                if f < model.n_features() {
                    a[f + 1] = v.signum();
                }
            }
        }
    }
    a
}

fn bits(m: &[bool], nf: usize) -> Vec<u64> {
    let mut b = vec![0u64; nf.div_ceil(64)];
    for f in 0..nf {
        if m[f + 1] {
            b[f / 64] |= 1 << (f % 64);
        }
    }
    b
}

/// Parse and compile a model. Returns 1 with a JSON summary, 0 with an error.
///
/// # Safety
/// (ptr, len) must be a valid UTF-8 buffer.
#[no_mangle]
pub unsafe extern "C" fn cl_load(ptr: *const u8, len: usize, max_nodes: u32) -> u32 {
    let src = text(ptr, len);
    let limits = Limits { max_nodes: if max_nodes == 0 { Limits::default().max_nodes } else { max_nodes as usize }, ..Limits::default() };
    let model = match Model::from_text_with(src, limits) {
        Ok(m) => m,
        Err(e) => {
            set_out(e.to_string());
            return 0;
        }
    };
    let nf = model.n_features();
    let mut rng = Rng::new(42);
    let dirs: Vec<(f64, f64)> = (0..nf)
        .map(|f| {
            let th = rng.unit() * std::f64::consts::TAU;
            let w = 0.45f64.powi(model.fm.depth(f) as i32) * (0.6 + 0.4 * rng.unit());
            (th.cos() * w, th.sin() * w)
        })
        .collect();

    let c = model.count();
    let mut o = String::new();
    let _ = write!(
        o,
        "{{\"count\":\"{}\",\"short\":{},\"log10\":{:.6},\"digits\":{},\"features\":{},\"clauses\":{},\"vars\":{},\"nodes\":{},\"edges\":{},\"skipped\":{},\"constraints\":{},\"dimacs\":{},\"tree\":[",
        if c.bits() < 3000 { c.to_string() } else { String::new() },
        js(&short(&c)),
        log10(&c),
        c.to_string().len(),
        nf,
        model.cnf.clauses.len(),
        model.cnf.nvars,
        model.dnnf.nodes.len(),
        model.dnnf.n_edges(),
        model.fm.skipped.len(),
        model.fm.constraints.len(),
        model.fm.is_dimacs()
    );
    for (i, f) in model.fm.features.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        let _ = write!(
            o,
            "[{},{},{},{}]",
            js(&f.name),
            f.parent.map(|p| p as i64).unwrap_or(-1),
            js(&group_code(f.group)),
            f.is_abstract as u8
        );
    }
    o.push_str("]}");
    set_out(o);
    *STATE.lock().unwrap() = Some(State { model, dirs, stars: vec![] });
    1
}

/// Count and per-feature shares under the given choices ("f:1,g:-1").
///
/// # Safety
/// (ptr, len) must be a valid UTF-8 buffer.
#[no_mangle]
pub unsafe extern "C" fn cl_query(ptr: *const u8, len: usize) -> u32 {
    let st = STATE.lock().unwrap();
    let Some(st) = st.as_ref() else { return 0 };
    let a = parse_assume(&st.model, text(ptr, len));
    let an = st.model.dnnf.analyze(&a);
    let nf = st.model.n_features();
    let mut o = String::new();
    let _ = write!(
        o,
        "{{\"count\":\"{}\",\"short\":{},\"log10\":{:.6},\"digits\":{},\"share\":[",
        if an.count.bits() < 3000 { an.count.to_string() } else { String::new() },
        js(&short(&an.count)),
        log10(&an.count),
        if an.count.bits() == 0 { 1 } else { an.count.to_string().len() }
    );
    for f in 0..nf {
        if f > 0 {
            o.push(',');
        }
        let w = &an.with[f + 1];
        // exact 0 / 1 are marked so the page can tell "dead" from "rare"
        if an.count.bits() == 0 {
            o.push('0');
        } else if w.bits() == 0 {
            o.push_str("-1");
        } else if *w == an.count {
            o.push('2');
        } else {
            let _ = write!(o, "{:.5}", countless_core::ratio(w, &an.count));
        }
    }
    o.push_str("]}");
    set_out(o);
    1
}

/// Draw `n` uniformly random configurations under the choices. The text is
/// "choices|f1,f2,f3": the listed "arm" features are encoded per star as a
/// bit code. Returns, per star: x, y (feature-direction embedding), number
/// of selected features, arm code.
///
/// # Safety
/// (ptr, len) must be a valid UTF-8 buffer.
#[no_mangle]
pub unsafe extern "C" fn cl_sample(ptr: *const u8, len: usize, n: u32, seed: u32) -> u32 {
    let mut guard = STATE.lock().unwrap();
    let Some(st) = guard.as_mut() else { return 0 };
    let (choices, arms) = text(ptr, len).split_once('|').unwrap_or((text(ptr, len), ""));
    let arms: Vec<usize> = arms.split(',').filter_map(|x| x.trim().parse().ok()).filter(|&f| f < st.model.n_features()).collect();
    let a = parse_assume(&st.model, choices);
    let nf = st.model.n_features();
    let mut rng = Rng::new(seed as u64);
    let ss = st.model.dnnf.sample(&a, n as usize, &mut rng);
    let mut o = String::from("{\"pts\":[");
    st.stars.clear();
    for (i, m) in ss.iter().enumerate() {
        let b = bits(m, nf);
        let (mut x, mut y) = (0.0, 0.0);
        for (f, d) in st.dirs.iter().enumerate() {
            if m[f + 1] {
                x += d.0;
                y += d.1;
            }
        }
        let size: u32 = b.iter().map(|w| w.count_ones()).sum();
        let arm: u32 = arms.iter().enumerate().map(|(k, &f)| (m[f + 1] as u32) << k).sum();
        if i > 0 {
            o.push(',');
        }
        let _ = write!(o, "{:.4},{:.4},{},{}", x, y, size, arm);
        st.stars.push(b);
    }
    o.push_str("]}");
    set_out(o);
    1
}

/// Which stored stars survive the choices: a string of '1'/'0'.
///
/// # Safety
/// (ptr, len) must be a valid UTF-8 buffer.
#[no_mangle]
pub unsafe extern "C" fn cl_filter(ptr: *const u8, len: usize) -> u32 {
    let guard = STATE.lock().unwrap();
    let Some(st) = guard.as_ref() else { return 0 };
    let a = parse_assume(&st.model, text(ptr, len));
    let picks: Vec<(usize, bool)> = (0..st.model.n_features()).filter(|f| a[f + 1] != 0).map(|f| (f, a[f + 1] > 0)).collect();
    let mut o = String::with_capacity(st.stars.len());
    for b in &st.stars {
        let ok = picks.iter().all(|&(f, on)| ((b[f / 64] >> (f % 64)) & 1 == 1) == on);
        o.push(if ok { '1' } else { '0' });
    }
    set_out(o);
    1
}

/// Every digit of the count under the choices.
///
/// # Safety
/// (ptr, len) must be a valid UTF-8 buffer.
#[no_mangle]
pub unsafe extern "C" fn cl_digits(ptr: *const u8, len: usize) -> u32 {
    let guard = STATE.lock().unwrap();
    let Some(st) = guard.as_ref() else { return 0 };
    let a = parse_assume(&st.model, text(ptr, len));
    set_out(st.model.dnnf.count(&a).to_string());
    1
}

/// One random configuration under the choices, as feature indices.
///
/// # Safety
/// (ptr, len) must be a valid UTF-8 buffer.
#[no_mangle]
pub unsafe extern "C" fn cl_one(ptr: *const u8, len: usize, seed: u32) -> u32 {
    let guard = STATE.lock().unwrap();
    let Some(st) = guard.as_ref() else { return 0 };
    let a = parse_assume(&st.model, text(ptr, len));
    let mut rng = Rng::new(seed as u64);
    let ss = st.model.dnnf.sample(&a, 1, &mut rng);
    let mut o = String::from("[");
    if let Some(m) = ss.first() {
        let on: Vec<String> = (0..st.model.n_features()).filter(|&f| m[f + 1]).map(|f| f.to_string()).collect();
        o.push_str(&on.join(","));
    }
    o.push(']');
    set_out(o);
    1
}
