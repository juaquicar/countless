<div align="center">

# count<span>less</span>

**Every valid configuration of a piece of software, counted exactly, in your browser.**

A d-DNNF knowledge compiler for feature models, written in Rust and compiled to WebAssembly.

[**▶ Try it live**](https://juaquicar.github.io/countless/app/) · [Dossier](https://juaquicar.github.io/countless/) · [Video (ES)](https://youtu.be/n_Fnsk7WTSo) · [Video (EN)](https://youtu.be/do4BwoscxCo)

![countless: the configuration space of BusyBox as a galaxy](docs/img/hero.jpg)

</div>

Your car, your router, the Linux kernel on your phone: almost all software is
*configurable*. Its options come with rules — this requires that, that excludes
the other — written down as a **feature model**. The question that sounds
simple is: **how many valid configurations are there?**

For a real automotive product line with 18,616 options, the answer is a number
with **1,535 digits**. `countless` computes it exactly in **0.3 s** on a laptop,
and in about a second inside a browser tab:

```text
$ countless count examples/automotive02.uvl

  1.651 × 10^1534
  valid configurations (1535 digits)

  18616 features · 163355 clauses · circuit of 18573 nodes / 39041 edges · 320 ms
  that is 10^1454 times the number of atoms in the observable universe
```

## What you can do with it

| | |
|---|---|
| **Count** | Exact number of valid configurations (arbitrary precision; every digit). |
| **Condition** | Force features on or off and recount instantly: each query is one linear pass over the compiled circuit (milliseconds). |
| **Analyse** | For *every* feature at once, how many configurations contain it → core features (in all), dead features (in none), and the exact share of the rest. |
| **Sample** | Draw configurations **uniformly at random** — every valid configuration has exactly the same probability. The basis for unbiased testing of configurable systems. |
| **See** | The browser app draws the configuration space as a galaxy and collapses it as you decide. |

## The galaxy

Each star is one valid configuration, drawn uniformly at random. The **arms**
are the on/off combinations of the three features that split the space most
evenly; the **distance from the core** is the size of the product (how many
features it selects). Pick an option and the universe collapses: arms go dark,
the counter divides, features that just became mandatory light up in gold and
impossible ones are struck out.

![Every decision collapses the galaxy](docs/img/collapse.gif)

## How it works

Counting configurations one by one is hopeless (10^1534 of them). Instead
`countless` **compiles** the model:

```
model.uvl ──parse──▶ feature tree + constraints ──encode──▶ CNF ──compile──▶ d-DNNF ──▶ count · condition · analyse · sample
```

1. **Parse** UVL, the Universal Variability Language (the format used by
   [flamapy](https://flamapy.github.io/), [UVLHub](https://www.uvlhub.io/) and
   the feature-model community), or plain DIMACS CNF.
2. **Encode** the tree and the cross-tree constraints as CNF. Every auxiliary
   variable is defined by a full equivalence, so the CNF has *exactly* as many
   models as the feature model has configurations.
3. **Compile** with an exhaustive DPLL search in the style of sharpSAT and d4:
   unit propagation with watched literals, **dynamic decomposition** into
   independent components, **component caching**, and a branching order from a
   **min-degree elimination** of the primal graph (branch on the separators
   first, so the formula falls apart sooner). The search trace *is* a
   decision-DNNF circuit.
4. **Query** the circuit. Counting is a bottom-up pass of sums and products;
   per-feature counts come from one more top-down pass (the circuit's
   derivatives); uniform sampling walks down choosing each branch with
   probability proportional to its count.

All of it is ~1,500 lines of dependency-light Rust (`num-bigint` for the big
numbers). The WebAssembly build is 250 KB and runs in a Web Worker.

## Is it right?

* **Brute force**: 3,000 random CNFs with random assumptions; the count *and*
  the per-variable counts must equal exhaustive enumeration (`cargo test`).
* **The community benchmark**: [SoftVarE feature-model-benchmark](https://github.com/SoftVarE-Group/feature-model-benchmark)
  (2,400+ real models). Of the 1,998 models run so far (`tools/validate.py`,
  120 s limit each, results in `bench/validation.csv`): **1,446 match the
  published order of magnitude**; 446 disagree, all of them CVE models whose
  published statistics are inconsistent (e.g. 93 "dead" features where the
  tree makes them mandatory); 82 hit the time limit and 6 (Linux, Buildroot,
  Freetz, Embtoolkit) exceed the circuit budget.
* **flamapy**, the reference tool from the University of Seville: identical
  counts, digit for digit, on every model both could finish. Where the
  benchmark's published statistics disagree with `countless` (446 CVE models),
  flamapy agrees with `countless` on every one we checked.

| model | features | configurations | countless | flamapy |
|---|---:|---:|---:|---:|
| Neural-network architectures (Ghamizi 2019) | 6,867 | 2.8 × 10^630 | **0.08 s** | 166 s |
| E-agribusiness (Pereira 2016) | 2,238 | ~10^558 | **0.06 s** | 2.3 s |
| BusyBox 2010 (Pett 2021) | 631 | 3.6 × 10^141 | **0.02 s** | > 300 s |
| eCos aeb board (Knüppel 2017) | 1,226 | ~10^121 | **1.0 s** | > 300 s |
| ERP system (Pereira 2016) | 1,920 | ~10^397 | **3.1 s** | > 300 s |
| FreeBSD 8.0.0 (Al-Hajjaji 2019) | 1,397 | ~10^313 | **51 s** | > 300 s |
| Automotive #2 (Knüppel 2017) | 18,616 | 1.7 × 10^1534 | **0.3 s** | — |

(One core of a laptop; flamapy 2.9 with its default backend. Script: `tools/flamapy_compare.py`.)

## Use it

**In the browser** — <https://juaquicar.github.io/countless/app/>. Pick an example
or drop your own `.uvl` / DIMACS file. Nothing leaves your machine.

**From the terminal**

```bash
cargo install --git https://github.com/juaquicar/countless
countless count   model.uvl                      # exact count
countless count   model.uvl +Electric -"Tow bar"  # under choices
countless analyze model.uvl                      # core, dead, share of each feature
countless sample  model.uvl -n 100 --seed 7      # uniform random configurations
countless digits  model.uvl                      # every digit
countless dimacs  model.uvl > model.cnf          # the CNF encoding
```

**As a library**

```rust
let m = countless_core::Model::from_text(&std::fs::read_to_string("car.uvl")?)?;
println!("{}", m.count());                       // exact BigUint
let r = m.report(&[(m.find("Electric").unwrap(), true)]);
println!("{:?} core features", r.core.len());
```

**From flamapy** — the `flamapy-countless` plugin (`crates/python`) adds a `countless`
backend to [flamapy](https://flamapy.github.io): a plain wheel with the compiler inside, no
external binary.

```bash
pip install ./crates/python        # needs a Rust toolchain; builds with maturin
```

```python
from flamapy.interfaces.python.flamapy_feature_model import FLAMAFeatureModel
fm = FLAMAFeatureModel('model.uvl')
fm.configurations_number(backend='countless')
fm.core_features(backend='countless')    # also dead / false-optional features,
fm.sampling(100, backend='countless')    # commonality, uniform sampling...
```

It ships calibrated costs, so `backend='auto'` picks it where it is the fastest. Checked
on the SoftVarE benchmark: through flamapy's UVL reader and writer it gives the same count as
the CLI on all 2,201 models both read, and the same satisfiable, core, dead and
false-optional features as flamapy's `sat` backend (and the same count as `bdd`) on all 1,090
models of up to ~1,000 features where those finish.
See [`crates/python/README.md`](crates/python/README.md).

## Megatron-LM

The app can fetch [`jagalindo/megatron-lm-uvl`](https://github.com/jagalindo/megatron-lm-uvl),
the configuration space of NVIDIA's Megatron-LM training framework modelled in
UVL: its Boolean part has **1.8 × 10^224** configurations. (556 of its 901
constraints are arithmetic over typed parameters; `countless` counts the
Boolean abstraction and says so.)

## Limits

* Boolean feature models. Typed features count as present/absent; constraints
  with arithmetic, aggregates or string functions are skipped and reported.
* No clause learning yet: the hardest Linux-kernel models (60k+ features,
  hundreds of thousands of clauses) are out of reach, as they are for most
  exact counters. `--max-nodes` and `--max-memory` cap the effort.
* UVL `imports` are not supported: merge submodels into one file.

## Example models

`examples/` holds models from the [SoftVarE feature-model-benchmark](https://github.com/SoftVarE-Group/feature-model-benchmark)
(MIT, see `examples/LICENSE-feature-model-benchmark`), originally published by
Kowal et al. 2016, Knüppel et al. 2017, Ghamizi et al. 2019, Pereira et al.
2016, Pett et al. 2021 and Mendonça et al. 2009, plus a toy `car.uvl`.

## Building

```bash
cargo test --release -p countless-core     # correctness tests
cargo build --release                      # CLI in target/release/countless
./tools/build_web.sh                       # WebAssembly app into docs/app
```

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your
option. © Juanma Quijada. Versions up to 0.1.0 (including flamapy-countless 0.1.0 on PyPI) were
released under AGPL-3.0-or-later.
