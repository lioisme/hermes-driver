//! Single wiring point for the public Hermes Driver bundle.
//!
//! The host links this crate only; `extern crate` forces the inventory
//! registrations into the binary. Adding or removing a driver means changing
//! this file, the bundle manifest, and the root workspace members/dependencies.
#![allow(unused_extern_crates)]

extern crate hermes_driver_agentrouter;
extern crate hermes_driver_agnes;
extern crate hermes_driver_amd;
extern crate hermes_driver_bai;
extern crate hermes_driver_bilibili;
extern crate hermes_driver_cloudflare;
extern crate hermes_driver_flovia;
extern crate hermes_driver_minimaxi;
extern crate hermes_driver_modelscope;
extern crate hermes_driver_moonshot;
extern crate hermes_driver_moss;
extern crate hermes_driver_nvidia;
extern crate hermes_driver_ollama;
extern crate hermes_driver_opencode;
extern crate hermes_driver_openrouter;
extern crate hermes_driver_sensenova;
extern crate hermes_driver_xiaomi;
extern crate hermes_driver_zai;

/// Forced-link hook (idempotent; call before reading the registry).
pub fn link() {}
