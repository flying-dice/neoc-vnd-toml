local toml = require("toml")
for name, member in pairs(toml) do
    if type(member) == "function" then print(name) end
end
