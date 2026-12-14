//! B02 device spike.
//!
//! Draws through wgpu on a real window surface on macOS, iOS and Android, using one
//! narrow rectangle pipeline (PRD §8.2 option 3's starting point). It checks the GPU
//! drawing of a golden scene against the CPU reference renderer, and writes a JSON
//! report of the adapter, the surface, lifecycle events and frame timing. It is a
//! spike, not the B07 renderer: it never ships in apps.

pub mod app;
pub mod golden;
pub mod gpu;
pub mod report;

#[cfg(test)]
mod report_tests;
