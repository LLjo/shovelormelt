//! Black-box tests of the shovel planner through its public API (`engine::assess`), by the
//! Tester on #7: adversarial inputs, invariants, monotonicity, shift invariance, continuity,
//! the product scenarios under jitter and the CPU budget.

mod common;
mod monotone;
mod reasons;
mod robust;
mod scenarios;
