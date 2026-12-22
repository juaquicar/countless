//! countless — count every valid configuration of a feature model, exactly.

use countless_core::compile::Limits;
use countless_core::rng::Rng;
use countless_core::{log10, short, Model};
use std::time::Instant;

const HELP: &str = "countless — count every valid configuration of a feature model, exactly

USAGE
    countless count   MODEL [+Feature] [-Feature] ...   exact number of configurations
    countless analyze MODEL [+F] [-F] ...               core / dead features and the share of each
    countless sample  MODEL [-n N] [--seed S] [+F] ...  uniformly random valid configurations
    countless digits  MODEL                             print every digit of the count
    countless dimacs  MODEL                             the CNF encoding, in DIMACS

MODEL is a UVL file (Universal Variability Language) or a DIMACS CNF.
+F forces feature F on, -F forces it off (quote names with spaces).

OPTIONS
    --max-nodes N    give up when the circuit grows past N nodes (default 16000000)
    --max-memory M   give up when the compiler needs more than M MiB (default 6144)
    --json           machine-readable output (count, analyze)
";

struct Args {
    cmd: String,
    path: String,
    picks: Vec<(String, bool)>,
    n: usize,
    seed: u64,
    max_nodes: usize,
    /// In MiB.
    max_memory: u64,
    json: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let cmd = it.next().ok_or(HELP)?;
    if cmd == "-h" || cmd == "--help" || cmd == "help" {
        return Err(HELP.into());
    }
    let mut a = Args { cmd, path: String::new(), picks: vec![], n: 10, seed: 1, max_nodes: Limits::default().max_nodes, max_memory: Limits::default().max_bytes >> 20, json: false };
    while let Some(x) = it.next() {
        match x.as_str() {
            "-n" => a.n = it.next().and_then(|v| v.parse().ok()).ok_or("-n needs a number")?,
            "--seed" => a.seed = it.next().and_then(|v| v.parse().ok()).ok_or("--seed needs a number")?,
            "--max-nodes" => a.max_nodes = it.next().and_then(|v| v.parse().ok()).ok_or("--max-nodes needs a number")?,
            "--max-memory" => a.max_memory = it.next().and_then(|v| v.parse().ok()).ok_or("--max-memory needs a number of MiB")?,
            "--json" => a.json = true,
            s if s.starts_with('+') && !a.path.is_empty() => a.picks.push((s[1..].to_string(), true)),
            s if s.starts_with('-') && !a.path.is_empty() && s.len() > 1 => a.picks.push((s[1..].to_string(), false)),
            s if a.path.is_empty() => a.path = s.to_string(),
            s => return Err(format!("unexpected argument '{s}'")),
        }
    }
    if a.path.is_empty() {
        return Err(HELP.into());
    }
    Ok(a)
}

fn bold(s: &str) -> String {
    format!("\x1b[1m{s}\x1b[0m")
}
fn dim(s: &str) -> String {
    format!("\x1b[2m{s}\x1b[0m")
}
fn gold(s: &str) -> String {
    format!("\x1b[38;5;220m{s}\x1b[0m")
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn run() -> Result<(), String> {
    let a = parse_args()?;
    let src = std::fs::read_to_string(&a.path).map_err(|e| format!("{}: {e}", a.path))?;
    let t0 = Instant::now();
    let model = Model::from_text_with(&src, Limits { max_nodes: a.max_nodes, max_bytes: a.max_memory << 20 }).map_err(|e| format!("{}: {e}", a.path))?;
    let secs = t0.elapsed().as_secs_f64();
    let mut picks = Vec::new();
    for (name, on) in &a.picks {
        let f = model.find(name).ok_or(format!("no feature called '{name}'"))?;
        picks.push((f, *on));
    }
    match a.cmd.as_str() {
        "count" => {
            let c = model.count_with(&picks);
            if a.json {
                println!(
                    "{{\"count\":\"{}\",\"log10\":{:.4},\"features\":{},\"clauses\":{},\"nodes\":{},\"seconds\":{:.4},\"skipped_constraints\":{}}}",
                    c,
                    log10(&c),
                    model.n_features(),
                    model.cnf.clauses.len(),
                    model.dnnf.nodes.len(),
                    secs,
                    model.fm.skipped.len()
                );
                return Ok(());
            }
            let digits = c.to_string();
            println!();
            println!("  {}", gold(&bold(&short(&c))));
            println!("  {}", dim(&format!("valid configurations ({} digits)", digits.len())));
            println!();
            println!(
                "  {} features · {} clauses · circuit of {} nodes / {} edges · {:.0} ms",
                model.n_features(),
                model.cnf.clauses.len(),
                model.dnnf.nodes.len(),
                model.dnnf.n_edges(),
                secs * 1000.0
            );
            let l = log10(&c);
            if l > 80.0 {
                println!("  {}", dim(&format!("that is 10^{:.0} times the number of atoms in the observable universe", l - 80.0)));
            }
            if !model.fm.skipped.is_empty() {
                println!("  {}", dim(&format!("{} non-Boolean constraints ignored (arithmetic / attributes)", model.fm.skipped.len())));
            }
            println!();
        }
        "digits" => println!("{}", model.count_with(&picks)),
        "dimacs" => {
            let names: Vec<String> = model.fm.features.iter().map(|f| f.name.clone()).collect();
            print!("{}", model.cnf.to_dimacs(&names));
        }
        "analyze" => {
            let r = model.report(&picks);
            if a.json {
                let feats: Vec<String> = (0..model.n_features())
                    .map(|f| format!("{{\"name\":{},\"share\":{:.6},\"with\":\"{}\"}}", json_str(&model.fm.features[f].name), r.share[f], r.with[f]))
                    .collect();
                println!("{{\"count\":\"{}\",\"features\":[{}]}}", r.count, feats.join(","));
                return Ok(());
            }
            println!("{} configurations", bold(&short(&r.count)));
            println!("core features (in every configuration): {}", r.core.len());
            println!("dead features (in none):                {}", r.dead.len());
            for &f in r.dead.iter().take(20) {
                println!("  ✗ {}", model.fm.features[f].name);
            }
            let mut order: Vec<usize> = (0..model.n_features()).filter(|f| !r.core.contains(f) && !r.dead.contains(f)).collect();
            order.sort_by(|x, y| r.share[*y].partial_cmp(&r.share[*x]).unwrap());
            println!("\nvariable features, by share of configurations:");
            let show = |f: usize| {
                let w = (r.share[f] * 30.0).round() as usize;
                let pct = match r.share[f] {
                    x if x > 0.99995 => ">99.99%".to_string(),
                    x if x < 0.00005 => " <0.01%".to_string(),
                    x => format!("{:>6.2}%", x * 100.0),
                };
                println!("  {}  {}{}  {}", pct, gold(&"█".repeat(w)), " ".repeat(30 - w), model.fm.features[f].name);
            };
            if order.len() <= 40 {
                order.iter().for_each(|&f| show(f));
            } else {
                order[..20].iter().for_each(|&f| show(f));
                println!("  {}", dim(&format!("… {} more …", order.len() - 40)));
                order[order.len() - 20..].iter().for_each(|&f| show(f));
            }
        }
        "sample" => {
            let mut rng = Rng::new(a.seed);
            let asm = model.assume(&picks);
            let ss = model.dnnf.sample(&asm, a.n, &mut rng);
            if ss.is_empty() {
                return Err("no valid configuration under these choices".into());
            }
            for s in ss {
                let on: Vec<&str> = (0..model.n_features())
                    .filter(|&f| s[f + 1] && model.fm.features[f].groups.is_empty() && !model.fm.features[f].is_abstract)
                    .map(|f| model.fm.features[f].name.as_str())
                    .collect();
                println!("{}", on.join(" "));
            }
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn main() {
    // Deep models recurse deeply; give the compiler a large stack.
    let h = std::thread::Builder::new().stack_size(1 << 30).spawn(run).unwrap();
    if let Err(e) = h.join().unwrap() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
