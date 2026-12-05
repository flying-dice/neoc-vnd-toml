mod streams;
use std::{env, fs, io::Read, path::Path, time::Instant};

use libloading::Library;
use mlua::{Function, Lua, Table, Value};
use tiny_http::{Header, Method, Response, Server};

type Error = Box<dyn std::error::Error + Send + Sync>;

fn engine(granted: bool) -> mlua::Result<Lua> {
    let lua = Lua::new();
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
        // The test runner supplies the trusted library, built with the same pinned Luau and mlua.
        let lib = unsafe { Library::new(file) }.map_err(mlua::Error::runtime)?;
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
        let mut json = serde_json::Deserializer::from_slice(&bytes);
        let arg = serde_transcode::transcode(&mut json, mlua::serde::Serializer::new(lua));
        let response = match arg {
            Ok(arg) if json.end().is_ok() => {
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
    let lua = engine(grant).map_err(|e| e.to_string())?;
    match args {
        [mode, port] if mode == "--serve" => serve(&lua, port.parse()?),
        [script] => Ok(lua
            .load(fs::read(script)?)
            .set_name(script.as_str())
            .exec()
            .map_err(|e| e.to_string())?),
        _ => Err("usage: toml-test-host [--allow-toml] SCRIPT | --serve PORT".into()),
    }
}
