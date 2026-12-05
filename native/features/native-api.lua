local toml = require("toml")
return {
    decode_string = toml.decode_string,
    decode = function(text) return toml.decode(reader(text)) end,
    encode = toml.encode,
    encode_pretty = toml.encode_pretty,
    encode_to = function(doc)
        local sink = writer()
        local ok, err = toml.encode_to(doc, sink)
        if not ok then return nil, err end
        return sink:contents()
    end,
}
