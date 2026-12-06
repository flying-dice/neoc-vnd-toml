// In-memory, host-owned userdata exposing the Luau read_all / write protocol.
use mlua::{Lua, Result, UserData, UserDataMethods};

struct Reader(Vec<u8>);
impl UserData for Reader {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("read_all", |lua, reader, ()| {
            lua.create_string(std::mem::take(&mut reader.0))
        });
    }
}

struct Writer(Vec<u8>);
impl UserData for Writer {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("write", |_, writer, text: mlua::LuaString| {
            writer.0.extend_from_slice(&text.as_bytes());
            Ok(true)
        });
        methods.add_method("contents", |lua, writer, ()| lua.create_string(&writer.0));
    }
}

pub fn install(lua: &Lua) -> Result<()> {
    lua.globals().set(
        "reader",
        lua.create_function(|_, text: mlua::LuaString| Ok(Reader(text.as_bytes().to_vec())))?,
    )?;
    lua.globals().set(
        "writer",
        lua.create_function(|_, ()| Ok(Writer(Vec::new())))?,
    )?;
    Ok(())
}
