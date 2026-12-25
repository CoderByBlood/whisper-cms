//! Random valid modules that fit the host interface
//! (specs/021-extension-sandbox-host/research.md R12).

use std::sync::LazyLock;

use arbitrary::Unstructured;
use wasm_smith::{Config, Module};

use crate::packages::modules;

/// How many random bytes a module is made of.
const BYTES: usize = 4_096;

/// The random module of `seed`, always the same for the same seed. It may import `write`, and has
/// the entry point and a memory.
#[must_use]
pub fn module(seed: u64) -> Vec<u8> {
    let mut state = seed;
    let bytes: Vec<u8> = (0..BYTES / size_of::<u64>())
        .flat_map(|_| next(&mut state).to_le_bytes())
        .collect();
    Module::new(CONFIG.clone(), &mut Unstructured::new(&bytes))
        .map_or_default(|module| with_memory(&module.to_bytes()))
}

/// `module`, which exports its entry point only, with its memory exported too: the generator cannot
/// do that.
fn with_memory(module: &[u8]) -> Vec<u8> {
    const EXPORTS: &[u8] = b"\x01\x10whispercms_start";
    const MEMORY: &[u8] = b"\x02\x06memory\x02\x00";
    let exports = module
        .windows(EXPORTS.len())
        .position(|bytes| bytes == EXPORTS);
    exports.map_or_default(|count| {
        // The number of exports is one byte, and so is the size of their section before it.
        let (before, after) = module.split_at(count);
        let grown = (1..)
            .zip(before)
            .map(|(at, byte)| byte + 9 * u8::from(at == count));
        let memory = MEMORY.iter().copied();
        grown
            .chain(memory)
            .chain(after.iter().skip(1).copied())
            .collect()
    })
}

/// The next number of the generator `SplitMix64`.
pub(crate) const fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mixed = (*state ^ (*state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

/// The configuration of every module, made once.
static CONFIG: LazyLock<Config> = LazyLock::new(config);

/// What the check of packages accepts, and no more.
fn config() -> Config {
    Config {
        available_imports: Some(modules::text(
            "(module (import \"whispercms:log\" \"write\" \
             (func (param i32 i32 i32) (result i32))))",
        )),
        exports: Some(modules::text(
            "(module (func (export \"whispercms_start\")))",
        )),
        allow_start_export: false,
        max_imports: 3,
        min_memories: 1,
        max_tables: 4,
        max_table_elements: 60_000,
        max_memory32_bytes: 20 << 20,
        max_instructions: 100,
        custom_page_sizes_enabled: false,
        exceptions_enabled: false,
        extended_const_enabled: false,
        gc_enabled: false,
        memory64_enabled: false,
        relaxed_simd_enabled: false,
        simd_enabled: false,
        tail_call_enabled: false,
        threads_enabled: false,
        wide_arithmetic_enabled: false,
        ..Config::default()
    }
}
