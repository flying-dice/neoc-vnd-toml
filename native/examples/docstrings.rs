//! Materialize the runnable Luau examples reflected from public Rust doc comments.
use std::{collections::BTreeSet, env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = PathBuf::from(
        env::args_os()
            .nth(1)
            .ok_or("expected an output directory")?,
    );
    let schema = toml::schema();
    let examples = mlua_ir_gen::examples(&schema);
    let covered: BTreeSet<_> = examples
        .iter()
        .map(|example| example.source.as_str())
        .collect();
    for module in &schema.modules {
        for function in &module.functions {
            let name = format!("{}.{}", module.name, function.name);
            if !covered.contains(name.as_str()) {
                return Err(
                    format!("{name} needs a fenced Luau example in its doc comment").into(),
                );
            }
        }
    }
    fs::create_dir_all(&output)?;
    for (index, example) in examples.iter().enumerate() {
        fs::write(
            output.join(format!("{}-{index}.luau", example.source)),
            &example.code,
        )?;
    }
    Ok(())
}
