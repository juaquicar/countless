//! A feature model together with its compiled circuit.

use crate::cnf::{encode, Cnf};
use crate::compile::{compile_with, Limits, Stats};
use crate::ddnnf::{ratio, Dnnf};
use crate::uvl::FeatureModel;
use num_bigint::BigUint;
use num_traits::Zero;

pub struct Model {
    pub fm: FeatureModel,
    pub cnf: Cnf,
    pub dnnf: Dnnf,
    pub stats: Stats,
}

/// Feature-level view of a (possibly constrained) configuration space.
pub struct Report {
    pub count: BigUint,
    /// Share of the valid configurations that contain each feature.
    pub share: Vec<f64>,
    /// Features present in every configuration.
    pub core: Vec<usize>,
    /// Features present in none.
    pub dead: Vec<usize>,
    /// Exact number of configurations with each feature.
    pub with: Vec<BigUint>,
}

#[derive(Debug)]
pub enum Error {
    Parse(crate::uvl::ParseError),
    TooHard(crate::compile::TooHard),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::Parse(e) => write!(f, "{e}"),
            Error::TooHard(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for Error {}

impl Model {
    pub fn from_text(src: &str) -> Result<Model, Error> {
        Self::from_text_with(src, Limits::default())
    }

    pub fn from_text_with(src: &str, limits: Limits) -> Result<Model, Error> {
        let fm = FeatureModel::parse(src).map_err(Error::Parse)?;
        Self::from_fm(fm, limits)
    }

    pub fn from_fm(fm: FeatureModel, limits: Limits) -> Result<Model, Error> {
        let cnf = encode(&fm);
        let (dnnf, stats) = compile_with(&cnf, limits).map_err(Error::TooHard)?;
        Ok(Model { fm, cnf, dnnf, stats })
    }

    pub fn n_features(&self) -> usize {
        self.fm.features.len()
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.fm.features.iter().position(|f| f.name == name)
    }

    /// Assumption vector from (feature, selected) pairs.
    pub fn assume(&self, picks: &[(usize, bool)]) -> Vec<i8> {
        let mut a = self.dnnf.open();
        for &(f, on) in picks {
            a[f + 1] = if on { 1 } else { -1 };
        }
        a
    }

    pub fn count(&self) -> BigUint {
        self.dnnf.count(&self.dnnf.open())
    }

    pub fn count_with(&self, picks: &[(usize, bool)]) -> BigUint {
        self.dnnf.count(&self.assume(picks))
    }

    pub fn report(&self, picks: &[(usize, bool)]) -> Report {
        let a = self.assume(picks);
        let an = self.dnnf.analyze(&a);
        let nf = self.n_features();
        let mut share = vec![0.0; nf];
        let (mut core, mut dead) = (vec![], vec![]);
        let mut with = Vec::with_capacity(nf);
        for f in 0..nf {
            let w = &an.with[f + 1];
            share[f] = ratio(w, &an.count);
            if !an.count.is_zero() {
                if w.is_zero() {
                    dead.push(f);
                } else if *w == an.count {
                    core.push(f);
                }
            }
            with.push(w.clone());
        }
        Report { count: an.count, share, core, dead, with }
    }
}
