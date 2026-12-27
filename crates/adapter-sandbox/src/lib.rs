//! The extension host: implements the `Sandbox` port with `wasmi`, an interpreter of WebAssembly
//! (specs/021-extension-sandbox-host/research.md R1 to R6), and the `ExtensionStates` port in
//! memory. What a server shares between its threads is here too: values that change, and places for what costs
//! much.
//!
//! Each invocation has an instance of its own, with an own memory, and nothing that an extension
//! does reaches beyond it but what the functions in [`host`] do. No machine code is made when a
//! server runs, so it works alike on every platform. It is pure Rust and builds for every server and
//! admin client platform.

mod clock;
mod content;
mod endpoint;
mod engine;
mod events;
mod fair;
mod host;
mod offer;
mod places;
mod proposals;
mod services;
mod settings;
mod shared;
mod sitemap;
mod states;
mod theme;

pub use engine::{PreparedModule, WasmSandbox};
pub use fair::FairPlaces;
pub use shared::Locked;
pub use states::MemoryStates;
