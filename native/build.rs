// Native hosts compare this ABI marker before calling luaopen_toml. Read the
// versions in the standalone crate's lockfile, as the NeoC loader does.
fn main() {
    // On macOS the cdylib resolves Luau's C API from the embedding executable at load time. Apply
    // this to the cdylib alone, so test binaries and hosts still fail on a missing symbol.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-cdylib-link-arg=-undefined");
        println!("cargo:rustc-cdylib-link-arg=dynamic_lookup");
    }
    println!("cargo:rerun-if-changed=Cargo.lock");
    let lock: toml_parser::Table =
        toml_parser::from_str(include_str!("Cargo.lock")).expect("valid Cargo.lock");
    let packages = lock["package"].as_array().expect("lockfile packages");
    let version = |name: &str| {
        let mut matches = packages.iter().filter(|p| p["name"].as_str() == Some(name));
        let package = matches.next().expect("ABI dependency in lockfile");
        assert!(matches.next().is_none(), "ambiguous {name} ABI version");
        package["version"].as_str().expect("package version")
    };
    let (_, luau) = version("luau0-src")
        .split_once("+luau")
        .expect("Luau release number");
    println!(
        "cargo:rustc-env=TOML_MODULE_ABI=neoc-module/1 luau/{luau} mlua/{}",
        version("mlua")
    );
}
