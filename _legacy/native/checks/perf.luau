local start = elapsed()
local toml = require("toml")
local loadTime = elapsed() - start
local input = '[server]\nport = 8080\nenabled = true'
local iterations = 10000
start = elapsed()
for i = 1, iterations do
    assert(toml.decode_string(input).server.port == 8080)
end
print(string.format("first require %.3f ms; %d decodes %.3f ms", loadTime * 1000, iterations, (elapsed() - start) * 1000))
