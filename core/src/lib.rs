//! Domain, ports and use cases. No IO and no framework dependencies in this crate.

pub mod app;
pub mod domain;
#[cfg(test)]
pub(crate) mod fakes;
pub mod ports;
