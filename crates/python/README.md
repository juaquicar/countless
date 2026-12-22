# flamapy-countless

A [flamapy](https://flamapy.github.io) plugin for **exact** analysis of feature models with
[countless](https://github.com/juaquicar/countless), a d-DNNF knowledge compiler written in Rust.

It installs as a normal wheel: the compiler is a native Python extension, so there is **no
external binary** to install (unlike `flamapy-dnnf`, which needs `d4` on the `PATH`).

```bash
pip install flamapy-countless          # from a wheel, or from source:
pip install ./crates/python            # needs a Rust toolchain (maturin builds it)
```

## Use it from the flamapy facade

The plugin registers the backend `countless`:

```python
from flamapy.interfaces.python.flamapy_feature_model import FLAMAFeatureModel

fm = FLAMAFeatureModel('model.uvl')
fm.configurations_number(backend='countless')          # exact Python int, every digit
fm.core_features(backend='countless')
fm.dead_features(backend='countless')
fm.false_optional_features(backend='countless')
fm.commonality({'GPS': True}, backend='countless')     # share of the products with GPS
fm.satisfiable_configuration({'GPS': True, 'Basic': True}, backend='countless')
fm.sampling(100, backend='countless')                  # uniform, distinct configurations
```

With flamapy 3.0 every operation returns a result envelope: add `.value` to get the answer
(`fm.configurations_number(backend='countless').value`). The plugin works with 2.9 and 3.0.

The model is compiled once per `FLAMAFeatureModel`; every later call is one or two linear passes
over the circuit. `random.seed(...)` makes `sampling` reproducible.

## Or directly

```python
from flamapy.metamodels.fm_metamodel.transformations import UVLReader
from flamapy.metamodels.configuration_metamodel.models import Configuration
from flamapy.metamodels.countless_metamodel.transformations import FmToCountless
from flamapy.metamodels.countless_metamodel.operations import (
    CountlessConfigurationsNumber, CountlessFeatureCounts, CountlessFeatureInclusionProbability)

fm = UVLReader('model.uvl').transform()
model = FmToCountless(fm).transform()

op = CountlessConfigurationsNumber()
op.set_partial_configuration(Configuration({'GPS': True}))
op.execute(model).get_result()

CountlessFeatureCounts().execute(model).get_result()                # {feature: exact count}
CountlessFeatureInclusionProbability().execute(model).get_result()  # {feature: probability}
```

## Operations

| facade name | class | how |
|---|---|---|
| `configurations_number` | `CountlessConfigurationsNumber` | one bottom-up pass (also under a partial configuration) |
| `satisfiable` | `CountlessSatisfiable` | count > 0 |
| `satisfiable_configuration` | `CountlessSatisfiableConfiguration` | count under the configuration > 0 |
| `commonality` | `CountlessCommonality` | two exact counts |
| `core_features`, `dead_features` | `CountlessCoreFeatures`, `CountlessDeadFeatures` | per-feature counts (one pass up, one down) |
| `false_optional_features` | `CountlessFalseOptionalFeatures` | a child its parent implies has the same count as the parent |
| `sampling` | `CountlessSampling` | uniform: walk down the circuit with branch probabilities proportional to exact counts |
| — | `CountlessFeatureCounts` | `{feature: number of configurations with it}` |
| — | `CountlessFeatureInclusionProbability` | `{feature: share of configurations with it}` |

## Limits

* Boolean feature models (with group cardinalities). Typed features count as present/absent;
  arithmetic, aggregate and string constraints are left out, with flamapy's usual warning.
* `max_nodes` (`FmToCountless(fm, max_nodes=...)`, or the environment variable
  `FLAMAPY_COUNTLESS_MAX_NODES` when going through the facade) bounds the circuit, 16 million
  nodes by default. `max_memory` (or `FLAMAPY_COUNTLESS_MAX_MEMORY`), in MiB, bounds the
  estimated memory of the compiler and of each query, 6144 by default; lower it on machines or
  containers with less than 8 GB. Past either limit the transformation raises a `FlamaException`
  (a query, a `MemoryError`) instead of running out of memory, which would abort Python.
* No clause learning yet: the hardest Linux-kernel models do not compile.

## Development

```bash
pip install maturin pytest flamapy flamapy-bdd
maturin develop -m crates/python/Cargo.toml   # or: cd crates/python && maturin develop
pytest crates/python/tests
```

## Releasing

`.github/workflows/python.yml` tests the plugin on Linux, macOS and Windows and builds abi3
wheels (manylinux and musllinux x86_64/aarch64, macOS x86_64/arm64, Windows x64/arm64) plus the
sdist on every push. Pushing a tag `py-vX.Y.Z`, where `X.Y.Z` is the version in the root
`Cargo.toml`, also publishes them to PyPI through trusted publishing. Before the first release,
add a pending publisher on pypi.org: project `flamapy-countless`, this repository, workflow
`python.yml`, environment `pypi`.

License: MIT OR Apache-2.0, like countless.
