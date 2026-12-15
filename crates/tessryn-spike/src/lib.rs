//! B02 device spike.
//!
//! Draws through wgpu on a real window surface on macOS, iOS and Android, using one
//! narrow rectangle pipeline (PRD §8.2 option 3's starting point). It checks the GPU
//! drawing of a golden scene against the CPU reference renderer, and writes a JSON
//! report of the adapter, the surface, lifecycle events and frame timing. It is a
//! spike, not the B07 renderer: it never ships in apps.

pub mod app;
pub mod cpu_gpu;
pub mod extras;
pub mod features;
pub mod golden;
pub mod gpu;
pub mod report;
pub mod stress;
pub mod strips;
pub mod strips_gpu;
pub mod vello_gpu;
pub mod vello_scene;

#[cfg(test)]
mod report_tests;
