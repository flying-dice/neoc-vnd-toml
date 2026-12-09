-- toml's operations for the kit's bench: this module under neoc, the pure-Lua tinytoml (TOML 1.1, pinned in kit.toml)
-- under LuaJIT. Both decode text to a table and encode a table to text, so the same calls run on both sides, over the
-- documents in workloads.lua. The reader and writer calls have no counterpart in tinytoml, so they are not benched.
local harness = require("harness")
local workloads = require("workloads")

local decode, encode
if jit then
    local tinytoml = require("tinytoml")
    local options = { load_from_string = true }
    decode = function(text)
        return tinytoml.parse(text, options)
    end
    encode = tinytoml.encode
else
    local toml = require("toml")
    decode = toml.decode_string
    encode = toml.encode
end

local operations = {}
for _, size in ipairs({ "small", "large" }) do
    local text = workloads.document(workloads.sizes[size])
    local document = assert(decode(text))
    table.insert(operations, { name = "decode_" .. size, fn = decode, input = text })
    table.insert(operations, { name = "encode_" .. size, fn = encode, input = document, check = decode })
end
harness.run(operations)
