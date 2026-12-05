// Build the request's Luau tables straight on the Lua stack while the JSON is parsed, as cjson does
// for OpenResty. Going through mlua's serde Serializer (or a serde_json::Value first) allocates and
// creates a registry reference for every string and table, and that cost, not the TOML module,
// dominated the host side of a large encode request.
use std::fmt;

use mlua::{Lua, Value, ffi};
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

/// Pushes the next JSON value onto `0`'s stack. serde_json refuses nesting past 128.
///
/// Every use runs inside `Lua::exec_raw`, which locks the state and runs in protected mode, so a
/// Lua error (out of memory) unwinds to it rather than past Rust frames.
#[derive(Clone, Copy)]
struct Push(*mut ffi::lua_State);

impl<'de> DeserializeSeed<'de> for Push {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        // Safety: see `Push`; each value needs at most three slots (table, key, value).
        unsafe { ffi::lua_checkstack(self.0, 3) };
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Push {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_unit<E: serde::de::Error>(self) -> Result<(), E> {
        unsafe { ffi::lua_pushnil(self.0) };
        Ok(())
    }
    fn visit_bool<E: serde::de::Error>(self, flag: bool) -> Result<(), E> {
        unsafe { ffi::lua_pushboolean(self.0, i32::from(flag)) };
        Ok(())
    }
    fn visit_i64<E: serde::de::Error>(self, integer: i64) -> Result<(), E> {
        unsafe { ffi::lua_pushinteger(self.0, integer) };
        Ok(())
    }
    fn visit_u64<E: serde::de::Error>(self, integer: u64) -> Result<(), E> {
        match i64::try_from(integer) {
            Ok(integer) => self.visit_i64(integer),
            Err(_) => self.visit_f64(integer as f64),
        }
    }
    fn visit_f64<E: serde::de::Error>(self, number: f64) -> Result<(), E> {
        unsafe { ffi::lua_pushnumber(self.0, number) };
        Ok(())
    }
    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<(), E> {
        unsafe { ffi::lua_pushlstring(self.0, text.as_ptr().cast(), text.len()) };
        Ok(())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        unsafe { ffi::lua_createtable(self.0, 0, 0) };
        let mut index = 0;
        while items.next_element_seed(self)?.is_some() {
            index += 1;
            unsafe { ffi::lua_rawseti(self.0, -2, index) };
        }
        Ok(())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<(), A::Error> {
        unsafe { ffi::lua_createtable(self.0, 0, 0) };
        while entries.next_key_seed(self)?.is_some() {
            entries.next_value_seed(self)?;
            unsafe { ffi::lua_rawset(self.0, -3) };
        }
        Ok(())
    }
}

/// Parse a JSON body into a Luau value, or `None` when it is not exactly one JSON value.
pub fn to_lua(lua: &Lua, bytes: &[u8]) -> Option<Value> {
    let mut parsed = false;
    // Safety: exec_raw locks the Lua state, runs the closure in protected mode, restores the stack
    // afterwards and returns the value left on top. On a parse error the result is discarded.
    let value = unsafe {
        lua.exec_raw::<Value>((), |state| {
            let mut json = serde_json::Deserializer::from_slice(bytes);
            parsed = Push(state).deserialize(&mut json).is_ok() && json.end().is_ok();
        })
    };
    value.ok().filter(|_| parsed)
}

#[cfg(test)]
mod tests {
    #[test]
    fn json_becomes_the_same_luau_values() {
        let lua = mlua::Lua::new();
        let body =
            br#"{"id":1,"big":18446744073709551615,"ok":true,"none":null,"ratio":0.5,"tags":["a","b"],"nested":{"x":"y"}}"#;
        let value = super::to_lua(&lua, body).unwrap();
        lua.globals().set("v", value).unwrap();
        lua.load(
            r#"assert(v.id == 1 and v.big > 1e19 and v.ok == true and v.none == nil and v.ratio == 0.5)
            assert(#v.tags == 2 and v.tags[2] == "b" and v.nested.x == "y")"#,
        )
        .exec()
        .unwrap();
        assert!(super::to_lua(&lua, b"{} trailing").is_none());
        assert!(super::to_lua(&lua, b"[1, 2").is_none());
    }
}
