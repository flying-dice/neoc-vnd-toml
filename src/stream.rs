//! The reader and writer a script hands in: `@neoc/io`'s, or anything with the one method this module calls.
//!
//! `@neoc/io` readers and writers are userdata with methods, so the module takes them as they are: `decode` calls
//! `read_all()` and `encode_to` calls `write(text)`, and anything with those methods (a file from `@neoc/fs`, a
//! script's own object) works. Each handle declares only the method the module calls.

use neoc_module::mlua::{AnyUserData, Lua, Value};
use neoc_module::mlua_ir::ir::{Function, Param, Returns, Ty, TypeBody};
use neoc_module::mlua_ir::{Definition, FromLuaArg, Registry, Shape};

/// A short description of a value a reader or writer gave as its error.
pub fn describe(value: &Value) -> String {
    value.to_string().unwrap_or_else(|err| err.to_string())
}

/// A handle that belongs to the script's `@neoc/io` (or its own object): the userdata is used where it lies.
macro_rules! stream_handle {
    ($name:ident, $method:literal, [$($param:literal),*], $ok:expr, $doc:literal) => {
        #[doc = $doc]
        pub struct $name(pub AnyUserData);

        impl FromLuaArg for $name {
            fn from_lua_arg(value: Value, _: &Lua) -> Result<Self, String> {
                match value {
                    Value::UserData(handle) => Ok(Self(handle)),
                    _ => Err(concat!("expected a ", stringify!($name), " (userdata with ", $method, ")").into()),
                }
            }
        }

        impl Shape for $name {
            fn shape(reg: &mut Registry) -> Ty {
                reg.named(stringify!($name), Some("toml"), stringify!($name), |_| {
                    let method = Function {
                        name: $method.into(),
                        doc: None,
                        params: vec![$(Param { name: $param.into(), ty: Ty::String, optional: false, variadic: false }),*],
                        returns: Returns::Fallible {
                            ok: $ok,
                            err: Ty::Unknown { reason: "whatever error the stream reports".into() },
                        },
                        raises: None,
                        is_async: false,
                    };
                    Definition {
                        doc: Some($doc.into()),
                        body: TypeBody::Object { fields: vec![], methods: vec![method], statics: vec![] },
                    }
                })
            }
        }
    };
}

stream_handle!(
    Reader,
    "read_all",
    [],
    Ty::String,
    "Where a document is read from: a `@neoc/io` reader, or any value with `read_all()`."
);
stream_handle!(
    Writer,
    "write",
    ["data"],
    Ty::Boolean,
    "Where a document is written to: a `@neoc/io` writer, or any value with `write(data)`."
);
