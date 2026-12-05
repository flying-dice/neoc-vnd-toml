local toml = require("toml")
assert(require("toml") == toml)
local config, err = toml.decode_string('[server]\nport = 8080\nenabled = true')
assert(err == nil and config.server.port == 8080 and config.server.enabled)
local bad, syntax = toml.decode_string("ports = [")
assert(bad == nil and syntax.kind == "syntax" and syntax.line == 1)
assert(syntax.column >= 1 and type(syntax.reason) == "string")
local special = assert(toml.decode_string("day = 2024-02-29\nvalues = [1, 2]\nx = nan"))
assert(special.day == "2024-02-29" and special.values[2] == 2 and special.x ~= special.x)
-- Only the host's published array marker makes an empty table an array; a dictionary whose
-- metatable is hidden with __metatable = false stays a table when emptied.
local settings = setmetatable({ workers = 2 }, { __metatable = false })
settings.workers = nil
assert(toml.encode({ settings = settings }) == "[settings]\n")
local ports = assert(toml.decode_string("ports = []")).ports
assert(toml.encode({ ports = ports }) == "ports = []\n")
print("native TOML smoke test passed")
