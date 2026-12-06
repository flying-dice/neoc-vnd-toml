local ok, message = pcall(require, "toml")
assert(not ok and string.find(tostring(message), "not found", 1, true), tostring(message))
print("missing native library check passed")
