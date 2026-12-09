-- The documents toml is measured and specified with, defined once. Plain Lua that runs unchanged under neoc (Luau) and
-- OpenResty's LuaJIT: bench.lua times decoding and encoding them against the reference, benches/units.rs counts the
-- instructions of the same calls, and sizes.feature round-trips documents from 4 KB to 5 MB.
local workloads = {}

-- One build job, a [[jobs]] entry holding every kind of value a queue file has: strings with escapes and non-ASCII
-- text, a negative number, a fraction, true, an array of strings, an array of mixed values, an empty array, a date and
-- time kept as text, and an inline table.
local job = '[[jobs]]\nid = %d\nname = "job-%d"\nenabled = true\nnegative = -%d\nratio = %d.25\n'
    .. 'text = "Zo\\u00eb \\"quoted\\" \\\\ ✓\\nline two"\n'
    .. 'tags = ["build", "release"]\nmixed = [1, "two", 3.5, false]\nnothing = []\n'
    .. 'queued = 1979-05-27T07:32:00Z\nlimits = { cpu = 2, memory = 2048 }\n'

-- A queue of at least `bytes` bytes: a title, then the job repeated.
function workloads.document(bytes)
    local jobs, size = {}, 0
    while size < bytes do
        local i = #jobs + 1
        jobs[i] = string.format(job, i, i, i, i)
        size = size + #jobs[i] + 1
    end
    return 'title = "build queue"\n\n' .. table.concat(jobs, "\n")
end

-- The documents the benches time: small enough that the cost of a call shows, large enough that the cost per value
-- does.
workloads.sizes = { small = 4 * 1024, large = 512 * 1024 }

return workloads
