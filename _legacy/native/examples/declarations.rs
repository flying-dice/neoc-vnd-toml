fn main() {
    print!("{}", mlua_ir_gen::luau::file(&toml::schema()));
}
