use countless_core::cnf::Cnf;
use countless_core::compile::compile;
use countless_core::rng::Rng;
use countless_core::Model;

fn brute(cnf: &Cnf, a: &[i8]) -> (u64, Vec<u64>) {
    let n = cnf.nvars;
    let mut count = 0;
    let mut with = vec![0u64; n + 1];
    for m in 0u64..(1 << n) {
        let val = |l: i32| ((m >> (l.unsigned_abs() - 1)) & 1 == 1) == (l > 0);
        if (1..=n).any(|v| a[v] != 0 && ((m >> (v - 1)) & 1 == 1) != (a[v] > 0)) {
            continue;
        }
        if cnf.clauses.iter().all(|c| c.iter().any(|&l| val(l))) {
            count += 1;
            for v in 1..=n {
                if (m >> (v - 1)) & 1 == 1 {
                    with[v] += 1;
                }
            }
        }
    }
    (count, with)
}

fn random_cnf(rng: &mut Rng, n: usize, m: usize) -> Cnf {
    let mut clauses = Vec::new();
    for _ in 0..m {
        let k = 1 + (rng.next_u64() % 3) as usize;
        let c: Vec<i32> = (0..k)
            .map(|_| {
                let v = 1 + (rng.next_u64() % n as u64) as i32;
                if rng.next_u64() & 1 == 0 { v } else { -v }
            })
            .collect();
        if let Some(c) = countless_core::cnf::normalise(c) {
            clauses.push(c);
        }
    }
    Cnf { nvars: n, n_features: n, clauses }
}

#[test]
fn random_cnfs_match_brute_force() {
    let mut rng = Rng::new(7);
    for round in 0..3000 {
        let n = 1 + (rng.next_u64() % 14) as usize;
        let m = (rng.next_u64() % (3 * n as u64 + 2)) as usize;
        let cnf = random_cnf(&mut rng, n, m);
        let (d, _) = compile(&cnf).unwrap();
        // random assumptions
        let mut a = vec![0i8; n + 1];
        if round % 2 == 1 {
            for v in 1..=n {
                a[v] = match rng.next_u64() % 5 { 0 => 1, 1 => -1, _ => 0 };
            }
        }
        let (bc, bw) = brute(&cnf, &a);
        let an = d.analyze(&a);
        assert_eq!(an.count.to_string(), bc.to_string(), "round {round}: {:?} assume {:?}", cnf.clauses, a);
        for v in 1..=n {
            assert_eq!(an.with[v].to_string(), bw[v].to_string(), "round {round} var {v}");
        }
    }
}

#[test]
fn sampling_is_uniform() {
    // x1 | x2 | x3 has 7 models; each should appear ~1/7 of the time.
    let cnf = Cnf { nvars: 3, n_features: 3, clauses: vec![vec![1, 2, 3], vec![-1, -2]] };
    let (d, _) = compile(&cnf).unwrap();
    let mut rng = Rng::new(1);
    let s = d.sample(&d.open(), 60000, &mut rng);
    let mut hist = std::collections::HashMap::new();
    for m in &s {
        *hist.entry((m[1], m[2], m[3])).or_insert(0) += 1;
    }
    assert_eq!(hist.len(), 5);
    for (_, &c) in &hist {
        assert!((c as f64 - 12000.0).abs() < 600.0, "{hist:?}");
    }
}

const CAR: &str = r#"
namespace Car
features
    Car {abstract}
        mandatory
            Engine
                alternative
                    Petrol
                    Diesel
                    Electric
        optional
            Radio
                or
                    FM
                    DAB
                    Bluetooth
            "Tow bar"
        [1..2]
            Red
            Blue
            Green
constraints
    Electric => !"Tow bar"
    // comment
    (DAB | Bluetooth) => Radio
"#;

#[test]
fn uvl_car() {
    let m = Model::from_text(CAR).unwrap();
    assert_eq!(m.n_features(), 13);
    // Engine 3 x radio (1 + 7) x towbar 2 x colours 6, minus electric+towbar: 1*8*1*6
    let total = 3 * 8 * 2 * 6 - 8 * 6;
    assert_eq!(m.count().to_string(), total.to_string());
    let e = m.find("Electric").unwrap();
    assert_eq!(m.count_with(&[(e, true)]).to_string(), (8 * 6).to_string());
    let r = m.report(&[]);
    assert!(r.core.contains(&m.find("Engine").unwrap()));
    assert!(r.dead.is_empty());
}

#[test]
fn skipped_constraints_are_reported() {
    let src = "features\n  A\n    optional\n      B\nconstraints\n  sum(B) > 3\n  B => A\n";
    let m = Model::from_text(src).unwrap();
    assert_eq!(m.fm.skipped.len(), 1);
    assert_eq!(m.count().to_string(), "2");
}

#[test]
fn big_alternative_and_cardinality_groups() {
    let mut src = String::from("features\n  R\n    alternative\n");
    for i in 0..100 { src.push_str(&format!("      a{i}\n")); }
    src.push_str("    [2..3]\n");
    for i in 0..6 { src.push_str(&format!("      c{i}\n")); }
    let m = Model::from_text(&src).unwrap();
    // 100 * (C(6,2)+C(6,3)) = 100 * 35
    assert_eq!(m.count().to_string(), "3500");
}

#[test]
fn dimacs_edge_cases() {
    // (input, exact count): no variables, unsatisfiable, free variables only
    let cases = [
        ("p cnf 0 0\n", 1u32),
        ("p cnf 0 1\n0\n", 0),
        ("p cnf 2 2\n1 2 0\n0\n", 0),
        ("p cnf 3 0\n", 8),
        ("p cnf 1 2\n1 0\n-1 0\n", 0),
    ];
    for (src, want) in cases {
        let m = Model::from_text(src).unwrap();
        assert_eq!(m.count(), want.into(), "{src:?}");
    }
}

/// Past the memory budget the compiler returns an error (a failed allocation
/// would abort the process), and a budget it respects changes nothing.
#[test]
fn memory_budget() {
    use countless_core::compile::Limits;
    let mut src = String::from("features\n  R\n    optional\n");
    for i in 0..60 {
        src.push_str(&format!("      F{i}\n"));
    }
    src.push_str("constraints\n");
    for i in 0..60 {
        src.push_str(&format!("  F{i} | F{} | !F{}\n", (i * 7 + 3) % 60, (i * 11 + 5) % 60));
    }
    let free = Model::from_text(&src).unwrap();
    let peak = free.stats.peak_bytes;
    let with = |max_bytes| Model::from_text_with(&src, Limits { max_bytes, ..Limits::default() });
    assert_eq!(with(peak).unwrap().count(), free.count());
    assert!(with(peak / 2).is_err());
    let (one, two) = free.dnnf.query_bytes();
    assert!(0 < one && one < two);
}

/// Both branching orders (small limits skip the quick first attempt) agree
/// with brute force on random clauses of mixed length, split or not.
#[test]
fn both_orders_match_brute_force() {
    use countless_core::compile::{compile_with, Limits};
    let mut rng = Rng::new(7);
    for round in 0..600 {
        let n = 4 + (rng.next_u64() % 9) as usize;
        let m = (rng.next_u64() % (2 * n as u64)) as usize;
        let clauses = (0..m)
            .filter_map(|_| {
                let len = 1 + (rng.next_u64() % 40).min(38) as usize % 5;
                let c = (0..len)
                    .map(|_| (1 + (rng.next_u64() % n as u64) as i32) * if rng.next_u64() & 1 == 0 { 1 } else { -1 })
                    .collect();
                countless_core::cnf::normalise(c)
            })
            .collect();
        let cnf = Cnf { nvars: n, n_features: n, clauses };
        let open = vec![0i8; n + 1];
        let (count, with) = brute(&cnf, &open);
        for max_nodes in [1_000, Limits::default().max_nodes] {
            let (d, _) = compile_with(&cnf, Limits { max_nodes, ..Limits::default() }).unwrap();
            let a = d.analyze(&open);
            assert_eq!(a.count, count.into(), "round {round} {cnf:?}");
            for v in 1..=n {
                assert_eq!(a.with[v], with[v].into(), "round {round} variable {v} {cnf:?}");
            }
        }
    }
}
