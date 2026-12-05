use cucumber::{World, given, then, when};
use std::{path::PathBuf, process::Command};

#[derive(Debug, Default, World)]
struct Module {
    installed: bool,
    granted: bool,
    output: String,
}

#[given(expr = "the library is {word} and access is {word}")]
fn setup(world: &mut Module, installed: String, access: String) {
    world.installed = installed == "present";
    world.granted = access == "granted";
}

#[when("a Luau script requires toml")]
fn require(world: &mut Module) {
    run_script(world, "probe.luau");
}

#[when("a Luau script transfers a document through the installed module")]
fn transfer(world: &mut Module) {
    run_script(world, "transfer.luau");
}

fn run_script(world: &mut Module, script: &str) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let mut host = Command::new(root.join("host/target/release/toml-test-host"));
    if world.granted {
        host.arg("--allow-toml");
    }
    if !world.installed {
        host.env("LUA_CPATH", "");
    }
    let result = host
        .arg(root.join("bdd/tests").join(script))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    world.output = String::from_utf8(result.stdout).unwrap().trim().to_owned();
}

#[then(expr = "it reports {word}")]
fn check(world: &mut Module, outcome: String) {
    assert_eq!(world.output, outcome);
}

fn main() {
    futures::executor::block_on(
        Module::cucumber()
            .fail_on_skipped()
            .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/features")),
    );
}
