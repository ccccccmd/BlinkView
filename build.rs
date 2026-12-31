fn main() {
    let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    match std::env::var("TARGET").unwrap().as_str() {
        "aarch64-pc-windows-msvc" => return arm64(&root.join(".local/arm64")),
        "x86_64-pc-windows-gnu" => {}
        _ => panic!("Unsupported Windows target. See BUILD.md for supported toolchains."),
    }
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
    println!("cargo:rustc-link-arg=-Wl,--wrap=jinit_huff_decoder");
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

fn arm64(dir: &std::path::Path) {
    assert_eq!(
        std::fs::read_to_string(dir.join("resource-version"))
            .ok()
            .as_deref(),
        Some(env!("CARGO_PKG_VERSION")),
        "Prepare ARM64 dependencies with scripts/arm64.ps1"
    );
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=static=bvjpeg");
    println!("cargo:rustc-link-lib=static=jpeg-static");
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
    println!(
        "cargo:rustc-link-arg={}",
        dir.join("BlinkView.res").display()
    );
    for name in [
        "resource-version",
        "BlinkView.res",
        "bvjpeg.lib",
        "jpeg-static.lib",
    ] {
        println!("cargo:rerun-if-changed={}", dir.join(name).display());
    }
}
