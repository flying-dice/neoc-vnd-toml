local toml = require("toml")
return {
    decode_string = toml.load,
    decode = function(text)
        local function read_all() return text end
        return toml.load(read_all())
    end,
    encode = toml.dump,
    encode_pretty = toml.dump_pretty,
    encode_to = function(doc)
        local chunks = {}
        table.insert(chunks, toml.dump(doc))
        return table.concat(chunks)
    end,
}
