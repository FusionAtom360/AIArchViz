//! The solver timing test of `cargo xtask check` (T-106, T-198, T-521). It
//! has its own crate so that its release build compiles only core, and it is
//! outside core because core has no clock.

/// The T-106 bound on one solve of the 500-element workload, in microseconds.
pub const LIMIT_MICROS: u128 = 50_000;

/// The line the timing test prints starts with this.
pub const PREFIX: &str = "solver timing:";

#[cfg(test)]
mod tests;
