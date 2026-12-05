--!strict
local toml = require("toml")

local function useModule(reader: toml_Reader, writer: toml_Writer): boolean
    local doc, readError = toml.decode(reader)
    if readError and readError.kind == "invalid_utf8" then
        local _offset: number = readError.offset
    end
    if not doc then return false end
    local compact: string? = toml.encode(doc)
    local pretty: string? = toml.encode_pretty(doc)
    if not compact or not pretty then return false end
    local parsed, err = toml.decode_string(compact)
    if err then
        local _line: number = err.line
    end
    return parsed ~= nil and toml.encode_to(parsed, writer) == true
end

return useModule
