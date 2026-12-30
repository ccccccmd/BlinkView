fn main() {
    let arch = std::env::var("TARGET").unwrap();
    assert_eq!(
        arch, "x86_64-pc-windows-gnu",
        "Run cargo +stable-x86_64-pc-windows-gnu build --release"
    );
    let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    assert_eq!(
        std::fs::read_to_string(root.join(".local/resource-version"))
            .ok()
            .as_deref(),
        Some(env!("CARGO_PKG_VERSION")),
        "Prepare dependencies with scripts/prepare.ps1, or run rebuild-codec.ps1 after a version change"
    );
    for p in ["codec", "third_party/libjpeg-turbo"] {
        println!("cargo:rustc-link-search=native={}", root.join(p).display());
    }
    println!("cargo:rustc-link-lib=static=bvjpeg");
    println!("cargo:rustc-link-lib=static=jpeg");
    println!(
        "cargo:rustc-link-arg={}",
        root.join("assets/ui.o").display()
    );
    for p in [
        ".local/resource-version",
        "assets/ui.o",
        "codec/libbvjpeg.a",
        "third_party/libjpeg-turbo/libjpeg.a",
    ] {
        println!("cargo:rerun-if-changed={p}");
    }
}
