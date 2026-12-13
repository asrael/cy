//! Bakes `assets/` into `$OUT_DIR/game.pak`, the pak the binary carries for
//! when no `game.pak` stands beside it.

use std::env;
use std::fs;
use std::path::Path;

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let assets_dir = Path::new(&manifest_dir).join("../../assets");
    let pak = pxl8_pakd::build(&assets_dir, pxl8_pakd::NO_STAGE)
        .unwrap_or_else(|e| panic!("failed to bake {}: {e}", assets_dir.display()));
    let out_dir = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let out_path = Path::new(&out_dir).join("game.pak");
    fs::write(&out_path, &pak).unwrap_or_else(|e| panic!("{}: {e}", out_path.display()));
    if env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo::rerun-if-changed={}", assets_dir.display());
    }
}
