local ok, message = pcall(require, "toml")
assert(not ok and string.find(tostring(message), "no grant for toml", 1, true), tostring(message))
print("native module grant check passed")
