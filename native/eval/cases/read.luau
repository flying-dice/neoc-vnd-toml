return {
    nested = function(run)
        for _, port in { 4101, 9220 } do
            local name = "worker-" .. tostring(port)
            local found, actual = run(('[service]\nname="%s"\nport=%d'):format(name, port))
            assert(found == name and actual == port)
        end
    end,
    syntax_location = function(run)
        for _, prefix in { "", "# header\n\n" } do
            local _, lines = prefix:gsub("\n", "")
            local value, line = run(prefix .. "a = 1\na = 2")
            assert(value == nil and line == lines + 2)
        end
    end,
}
