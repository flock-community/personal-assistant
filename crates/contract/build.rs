//! Generates the Rust of `contract/session.ws` with Wirespec before the crate is compiled, on the first build and after
//! each change to the contract. It needs Node, whose `npx` fetches the compiler once.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

/// The version of `wirespec-serde` in the workspace's Cargo.toml, which holds the shared types the generated code
/// refers to.
const WIRESPEC: &str = "@flock/wirespec@0.26.0";
const NPX: &str = if cfg!(windows) { "npx.cmd" } else { "npx" };

fn main() {
    let contract = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contract");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", contract.display());

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let generated = out.join("generated");
    if generated.exists() {
        fs::remove_dir_all(&generated).expect("the previous output can be removed");
    }
    let output = Command::new(NPX)
        .args([
            "-y",
            WIRESPEC,
            "compile",
            "-l",
            "Rust",
            "--shared",
            "-e",
            "RustSerde",
            "-p",
            "generated",
            "-i",
        ])
        .arg(&contract)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap_or_else(|error| panic!("cannot run {NPX}, which comes with Node: {error}"));
    assert!(
        output.status.success() && generated.join("mod.rs").exists(),
        "{WIRESPEC} did not generate the contract:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    take_shared_types_from_the_crate(&generated);
}

/// The generated `mod.rs` declares a `wirespec.rs` of its own; the shared types come from `wirespec-serde` instead.
/// `include!` does not take the inner attribute it starts with, so `lib.rs` has that one.
fn take_shared_types_from_the_crate(generated: &Path) {
    let root = generated.join("mod.rs");
    let modules = fs::read_to_string(&root).expect("the generated mod.rs can be read");
    let shared = "pub mod wirespec;";
    assert!(modules.contains(shared), "the generated mod.rs declares the shared types");
    let modules =
        modules.replace(shared, "pub use wirespec_serde::wirespec;").replace("#![allow(warnings)]", "");
    fs::write(root, modules).expect("the generated mod.rs can be written");
    fs::remove_file(generated.join("wirespec.rs")).expect("the generated wirespec.rs can be removed");
}
