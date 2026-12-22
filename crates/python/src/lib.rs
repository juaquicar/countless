//! Python bindings of countless, used by the flamapy plugin `flamapy-countless`.
//!
//! The extension is deliberately small: it compiles a model once and answers
//! queries over the circuit. Everything flamapy-specific (operations, partial
//! configurations, feature names) lives in the Python package.

use countless_core::compile::Limits;
use countless_core::rng::Rng;
use countless_core::{BigUint, Model};
use pyo3::exceptions::{PyIndexError, PyMemoryError, PyRuntimeError, PyValueError};
use pyo3::prelude::*;

/// The compiler recurses once per decision level; deep models need a big stack.
const STACK: usize = 1 << 30;

/// Run `f` on a thread with a large stack, without holding the GIL.
fn big_stack<T: Send + 'static>(py: Python<'_>, f: impl FnOnce() -> T + Send + 'static) -> PyResult<T> {
    py.allow_threads(|| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn(f)
            .map_err(|e| PyRuntimeError::new_err(format!("cannot start the compiler thread: {e}")))?
            .join()
            .map_err(|_| PyRuntimeError::new_err("the countless compiler panicked"))
    })
}

/// A feature model compiled to a d-DNNF circuit.
///
/// `assume` arguments are lists of `(feature_index, selected)` pairs; features
/// not listed are free.
#[pyclass(module = "flamapy.metamodels.countless_metamodel._native", frozen)]
struct Circuit {
    model: Model,
    max_bytes: u64,
    /// Estimated memory of a query with one pass and with two.
    query_bytes: (u64, u64),
}

impl Circuit {
    /// Refuse a query that would not fit: a failed allocation in Rust aborts
    /// the interpreter, while this is an exception.
    fn fits(&self, bytes: u64) -> PyResult<()> {
        if bytes > self.max_bytes {
            return Err(PyMemoryError::new_err(format!(
                "the query needs about {} MiB, over the limit of {} MiB (max_memory)",
                bytes >> 20,
                self.max_bytes >> 20
            )));
        }
        Ok(())
    }

    fn picks(&self, assume: Option<Vec<(usize, bool)>>) -> PyResult<Vec<(usize, bool)>> {
        let picks = assume.unwrap_or_default();
        let n = self.model.n_features();
        if let Some(&(f, _)) = picks.iter().find(|(f, _)| *f >= n) {
            return Err(PyIndexError::new_err(format!("feature index {f} out of range (model has {n} features)")));
        }
        Ok(picks)
    }
}

#[pymethods]
impl Circuit {
    /// Parse a UVL (or DIMACS) text and compile it. `max_nodes` bounds the
    /// size of the circuit (default 16,000,000) and `max_memory` the memory of
    /// the compiler and of each query, in MiB (default 6144); past either,
    /// compilation fails with a ValueError.
    #[new]
    #[pyo3(signature = (text, max_nodes = None, max_memory = None))]
    fn new(py: Python<'_>, text: String, max_nodes: Option<usize>, max_memory: Option<u64>) -> PyResult<Self> {
        let mut limits = Limits::default();
        if let Some(m) = max_nodes {
            limits.max_nodes = m;
        }
        if let Some(m) = max_memory {
            limits.max_bytes = m.saturating_mul(1 << 20);
        }
        let model = big_stack(py, move || Model::from_text_with(&text, limits))?
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        let query_bytes = model.dnnf.query_bytes();
        Ok(Circuit { model, max_bytes: limits.max_bytes, query_bytes })
    }

    /// Feature names, in the order used by feature indices.
    #[getter]
    fn features(&self) -> Vec<String> {
        self.model.fm.features.iter().map(|f| f.name.clone()).collect()
    }

    /// Constraints that were not Boolean and were therefore ignored.
    #[getter]
    fn skipped(&self) -> Vec<String> {
        self.model.fm.skipped.clone()
    }

    /// Size and effort of the compilation.
    #[getter]
    fn stats(&self) -> (usize, usize, usize, u64, u64, u64) {
        let s = &self.model.stats;
        (
            self.model.cnf.clauses.len(),
            self.model.dnnf.nodes.len(),
            self.model.dnnf.n_edges(),
            s.decisions,
            s.cache_hits,
            s.components,
        )
    }

    /// Exact number of valid configurations under the assumptions.
    #[pyo3(signature = (assume = None))]
    fn count(&self, py: Python<'_>, assume: Option<Vec<(usize, bool)>>) -> PyResult<BigUint> {
        self.fits(self.query_bytes.0)?;
        let picks = self.picks(assume)?;
        Ok(py.allow_threads(|| self.model.count_with(&picks)))
    }

    /// `(count, with)`: the number of configurations and, for every feature,
    /// how many of them contain it. One pass up and one down the circuit.
    #[pyo3(signature = (assume = None))]
    fn analyze(&self, py: Python<'_>, assume: Option<Vec<(usize, bool)>>) -> PyResult<(BigUint, Vec<BigUint>)> {
        self.fits(self.query_bytes.1)?;
        let picks = self.picks(assume)?;
        let r = py.allow_threads(|| self.model.report(&picks));
        Ok((r.count, r.with))
    }

    /// `n` configurations drawn uniformly at random (with replacement), each a
    /// list with one bool per feature. Empty when no configuration exists.
    #[pyo3(signature = (n, seed, assume = None))]
    fn sample(&self, py: Python<'_>, n: usize, seed: u64, assume: Option<Vec<(usize, bool)>>) -> PyResult<Vec<Vec<bool>>> {
        self.fits(self.query_bytes.0)?;
        let picks = self.picks(assume)?;
        let nf = self.model.n_features();
        Ok(py.allow_threads(|| {
            let mut rng = Rng::new(seed);
            let a = self.model.assume(&picks);
            self.model
                .dnnf
                .sample(&a, n, &mut rng)
                .into_iter()
                .map(|s| s[1..=nf].to_vec())
                .collect()
        }))
    }
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Circuit>()?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
