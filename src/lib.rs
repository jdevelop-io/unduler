//! Unduler: an unopinionated release engine.
//!
//! Modules are added by later tasks. The pipeline is ports and adapters:
//! `domain` holds the model and the port traits, `core` holds the pure
//! computation, and `adapters` holds the infrastructure implementations.

pub mod domain;
pub mod core;
pub mod adapters;
pub mod config;
pub mod cli;
