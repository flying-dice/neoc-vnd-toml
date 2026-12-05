// Export the Luau symbols that native modules resolve from the executable, and record the
// module ABI this host accepts: the same marker native/build.rs derives, but from this host's
// own lockfile. A module whose marker differs was built against another Luau or mlua.
fn main() {
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("linux") => println!("cargo:rustc-link-arg=-Wl,--export-dynamic"),
        Ok("macos") => println!("cargo:rustc-link-arg=-Wl,-export_dynamic"),
        _ => {}
    }
    println!("cargo:rerun-if-changed=Cargo.lock");
    let lock: toml::Table = toml::from_str(include_str!("Cargo.lock")).expect("valid Cargo.lock");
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
        "cargo:rustc-env=TOML_HOST_ABI=neoc-module/1 luau/{luau} mlua/{}",
        version("mlua")
    );
}
