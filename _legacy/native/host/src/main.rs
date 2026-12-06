mod json;
mod streams;
use std::{env, ffi::CStr, fs, io::Read, path::Path, time::Instant};

use libloading::Library;
use mlua::{Function, Lua, LuaSerdeExt, Table, Value};
use tiny_http::{Header, Method, Response, Server};

type Error = Box<dyn std::error::Error + Send + Sync>;

/// The module ABI this host was built for, read from its own lockfile by build.rs.
const HOST_ABI: &str = env!("TOML_HOST_ABI");

/// Refuse a module built for another ABI before any of its Luau code runs.
fn check_abi(module: Option<&str>) -> Result<(), String> {
    match module {
        Some(abi) if abi == HOST_ABI => Ok(()),
        Some(abi) => Err(format!(
            "module ABI {abi} does not match host ABI {HOST_ABI}"
        )),
        None => Err("the library exports no neoc_module_abi marker".into()),
    }
}

/// Open a native module and read its ABI marker, if it exports one.
fn open(file: &str) -> Result<(Library, Option<String>), String> {
    // The test runner supplies the trusted library; the marker is checked before entry.
    let lib = unsafe { Library::new(file) }.map_err(|e| e.to_string())?;
    let abi = match unsafe {
        lib.get::<unsafe extern "C" fn() -> *const std::ffi::c_char>(b"neoc_module_abi")
    } {
        // The marker is a static NUL-terminated string that lives as long as the library.
        Ok(marker) => Some(
            unsafe { CStr::from_ptr(marker()) }
                .to_string_lossy()
                .into_owned(),
        ),
        Err(_) => None,
    };
    Ok((lib, abi))
}

fn engine(granted: bool) -> mlua::Result<Lua> {
    let lua = Lua::new();
    // This host's mlua has its own array metatable; publish it where native modules look for it.
    lua.set_named_registry_value("neoc.array_metatable", lua.array_metatable())?;
    streams::install(&lua)?;
    let paths = env::var("LUA_CPATH").unwrap_or_default();
    let cached = lua.create_table()?;
    // Keep the library alive while Lua owns any callback from it, including during VM teardown.
    let require = lua.create_function(move |lua, name: String| {
        if name != "toml" || !granted {
            return Err(mlua::Error::runtime(format!("no grant for {name}")));
        }
        if let Some(exports) = cached.get::<Option<Table>>(&name[..])? {
            return Ok(exports);
        }
        let file = paths
            .split(';')
            .map(|p| p.replace('?', &name))
            .find(|p| Path::new(p).is_file())
            .ok_or_else(|| mlua::Error::runtime("module toml not found on LUA_CPATH"))?;
        let (lib, abi) = open(&file).map_err(mlua::Error::runtime)?;
        check_abi(abi.as_deref()).map_err(mlua::Error::runtime)?;
        let entry = *unsafe { lib.get::<mlua::ffi::lua_CFunction>(b"luaopen_toml") }
            .map_err(mlua::Error::runtime)?;
        Box::leak(Box::new(lib));
        let exports: Table = unsafe { lua.create_c_function(entry) }?.call(&name[..])?;
        cached.set(&name[..], exports.clone())?;
        Ok(exports)
    })?;
    lua.globals().set("require", require)?;
    let start = Instant::now();
    lua.globals().set(
        "elapsed",
        lua.create_function(move |_, ()| Ok(start.elapsed().as_secs_f64()))?,
    )?;
    Ok(lua)
}

fn serve(lua: &Lua, port: u16) -> Result<(), Error> {
    let rpc: Function = lua
        .load(include_str!("../../features/rpc.lua"))
        .eval()
        .map_err(|e| e.to_string())?;
    let api: Table = lua
        .load(include_str!("../../features/native-api.lua"))
        .eval()
        .map_err(|e| e.to_string())?;
    let listener = std::net::TcpListener::bind(("127.0.0.1", port))?;
    socket2::SockRef::from(&listener).set_tcp_nodelay(true)?;
    let server = Server::from_listener(listener, None)?;
    println!("Listening on {}", server.server_addr());
    for mut request in server.incoming_requests() {
        if request.url() != "/rpc" || request.method() != &Method::Post {
            request.respond(Response::empty(404))?;
            continue;
        }
        let mut bytes = Vec::new();
        request.as_reader().take(65537).read_to_end(&mut bytes)?;
        if bytes.len() > 65536 {
            request.respond(Response::empty(413))?;
            continue;
        }
        let response = match json::to_lua(lua, &bytes) {
            Some(arg) => {
                let reply: Value = rpc.call((api.clone(), arg)).map_err(|e| e.to_string())?;
                serde_json::to_vec(&reply)?
            }
            _ => br#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}"#
                .to_vec(),
        };
        let header = Header::from_bytes("Content-Type", "application/json").unwrap();
        request.respond(Response::from_data(response).with_header(header))?;
    }
    Ok(())
}

fn main() -> Result<(), Error> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (grant, args) = match args.first().map(String::as_str) {
        Some("--allow-toml") => (true, &args[1..]),
        _ => (false, &args[..]),
    };
    if let [mode, file] = args
        && mode == "--module-abi"
    {
        let (_, abi) = open(file)?;
        check_abi(abi.as_deref())?;
        println!("{HOST_ABI}");
        return Ok(());
    }
    let lua = engine(grant).map_err(|e| e.to_string())?;
    match args {
        [mode, port] if mode == "--serve" => serve(&lua, port.parse()?),
        [script] => Ok(lua
            .load(fs::read(script)?)
            .set_name(script.as_str())
            .exec()
            .map_err(|e| e.to_string())?),
        _ => Err(
            "usage: toml-test-host [--allow-toml] SCRIPT | --serve PORT | --module-abi LIBRARY"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_must_match_the_host_abi() {
        assert_eq!(check_abi(Some(HOST_ABI)), Ok(()));
        let other = check_abi(Some("neoc-module/1 luau/0 mlua/0.0.0")).unwrap_err();
        assert!(other.contains("does not match host ABI"), "{other}");
        let missing = check_abi(None).unwrap_err();
        assert!(missing.contains("no neoc_module_abi"), "{missing}");
    }
}
