//! countless: count every valid configuration of a feature model, exactly.
//!
//! ```
//! let src = "features\n  Car\n    mandatory\n      Engine\n    optional\n      Radio\n";
//! let m = countless_core::Model::from_text(src).unwrap();
//! assert_eq!(m.count().to_string(), "2");
//! ```

pub mod cnf;
pub mod compile;
pub mod ddnnf;
pub mod model;
pub mod rng;
pub mod uvl;

pub use ddnnf::{log10, ratio, short, Dnnf};
pub use model::{Model, Report};
pub use num_bigint::BigUint;
pub use uvl::FeatureModel;
