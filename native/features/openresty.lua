local json = require("cjson.safe")
local api = require("openresty-api")
local rpc = require("rpc")

if ngx.req.get_method() ~= "POST" then return ngx.exit(404) end
ngx.req.read_body()
local req = json.decode(ngx.req.get_body_data() or "")
local reply
if req == nil then
    reply = { jsonrpc = "2.0", id = json.null, error = { code = -32700, message = "Parse error" } }
else
    reply = rpc(api, req)
end
ngx.header.content_type = "application/json"
ngx.say(assert(json.encode(reply)))
