//! Seed crate for the Strandis direct-TLS trust design.
//!
//! The reusable pieces that move into `strandis-core` live in [`pinning`]
//! (certificate fingerprint, safety code and the custom rustls pin verifier)
//! and [`config`] (provider setup, TLS 1.2/1.3 builders, ALPN enforcement and
//! the pinned client connect helper).

pub mod config;
pub mod pinning;
