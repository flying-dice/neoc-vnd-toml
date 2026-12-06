-- Both adapters expose the same small, request/response-only JSON-RPC surface.
-- One warmup populates the benchmark control with the real Luau/Lua result.
local cached_result
return function(api, request)
    local reply = { jsonrpc = "2.0" }
    if type(request) ~= "table" or request.jsonrpc ~= "2.0" or request.id == nil then
        reply.error = { code = -32600, message = "Invalid request" }
        return reply
    end
    reply.id = request.id
    if request.method == "bench.return_one" then
        reply.result = 1
    elseif request.method == "bench.cached" then
        reply.result = cached_result
    else
        local cached = type(request.method) == "string" and request.method:match("^bench%.prime%.([_%w]+)$")
        local name = cached
            or type(request.method) == "string" and request.method:match("^toml%.(%w[_%w]*)$")
        local fn = name and api[name]
        if not fn then
            reply.error = { code = -32601, message = "Method not found" }
        else
            local reading = name == "decode" or name == "decode_string"
            local params = request.params
            local value = type(params) == "table" and params[reading and "text" or "value"]
            if type(value) ~= (reading and "string" or "table") then
                reply.error = { code = -32602, message = "Invalid params" }
            else
                local ok, result = pcall(fn, value)
                if ok and result ~= nil then
                    reply.result = result
                    if cached then cached_result = result end
                else
                    reply.error = { code = -32000, message = reading and "Invalid TOML" or "Unsupported document" }
                end
            end
        end
    end
    return reply
end
