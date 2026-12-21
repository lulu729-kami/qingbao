# Environment for building Mudu with the portable MinGW-w64 toolchain on E:.
# Usage: source scripts/gnu-env.sh
# Rationale: this machine has no MSVC and C: is nearly full, so the Rust GNU
# toolchain, cargo cache and build artifacts all live on E:.
export RUSTUP_HOME="E:/rustup-home"
export CARGO_HOME="E:/cargo-home"
export PATH="/e/mingw64/bin:/e/rustup-home/toolchains/stable-x86_64-pc-windows-gnu/bin:/e/cargo-home/bin:$PATH"
