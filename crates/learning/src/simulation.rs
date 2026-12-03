//! Deterministic engines for lesson simulations (ADR 0014). They return
//! structured results; the web crate turns them into localized text.

pub mod network_policy;
mod rolling_update;

pub use rolling_update::{RollingError, RollingStep, RollingUpdate, StepKind};
