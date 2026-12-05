local toml = require("toml")
return {
    copy = function(run)
        local src, sink = reader("# comment\n[service]\nport=3000"), writer()
        assert(run(src, sink) == true)
        assert(src:read_all() == "" and sink:contents() == toml.encode({ service = { port = 3000 } }))
    end,
    bad_encoding = function(run)
        for _, prefix in { "", "a = 9\n" } do
            local sink = writer()
            local result, kind, offset = run(reader(prefix .. "\255"), sink)
            assert(result == nil and kind == "invalid_utf8" and offset == #prefix)
            assert(sink:contents() == "")
        end
    end,
    bad_toml = function(run)
        local sink = writer()
        local result, kind = run(reader("x = ["), sink)
        assert(result == nil and kind == "syntax" and sink:contents() == "")
    end,
    failed_write = function(run)
        local broken = newproxy(true)
        getmetatable(broken).__index = { write = function() return nil, "closed" end }
        local result, kind = run(reader("name = 'x'"), broken)
        assert(result == nil and kind == "io")
    end,
}
