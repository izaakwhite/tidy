//! Records the compile-time target triple, so `--update` downloads the
//! release asset built for the same target (gnu vs musl, ...).

fn main() {
    let target = std::env::var("TARGET").expect("cargo sets TARGET for build scripts");
    println!("cargo:rustc-env=TIDY_TARGET={target}");
    println!("cargo:rerun-if-changed=build.rs");
}
