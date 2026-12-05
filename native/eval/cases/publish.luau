local toml = require("toml")
return {
    compact = function(run)
        local doc = { labels = { "one", "two" }, service = { port = 1200 } }
        assert(run(doc, false) == toml.encode(doc))
        assert(doc.labels[2] == "two" and doc.service.port == 1200)
    end,
    pretty = function(run)
        local doc = { retries = { 5, 9, 13 } }
        local actual = run(doc, true)
        assert(actual == toml.encode_pretty(doc) and actual ~= toml.encode(doc))
    end,
    unsupported = function(run)
        for _, pretty in { false, true } do
            local value, kind = run({ limit = math.huge }, pretty)
            assert(value == nil and kind == "unsupported")
        end
    end,
}
