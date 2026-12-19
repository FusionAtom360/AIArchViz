//! The solver timing test of `cargo xtask check` (T-106, T-198, T-521). It
//! has its own crate so that its release build compiles only core, and it is
//! outside core because core has no clock.

/// The T-106 bound on one solve of the 500-element workload, in microseconds.
pub const LIMIT_MICROS: u128 = 50_000;

/// The line the timing test prints starts with this.
pub const PREFIX: &str = "solver timing:";

/// T-508: the bound on exporting the workload to every format, in microseconds.
pub const EXPORT_LIMIT_MICROS: u128 = 1_100_000;

/// T-508: the bound on loading the workload from canonical JSON, in microseconds.
pub const LOAD_LIMIT_MICROS: u128 = 100_000;

/// The lines the export and load tests print start with this.
pub const PERF_PREFIX: &str = "perf timing:";

#[cfg(test)]
mod perf;
#[cfg(test)]
mod tests;
