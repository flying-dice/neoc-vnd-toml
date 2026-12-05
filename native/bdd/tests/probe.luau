local ok, module = pcall(require, "toml")
if ok then
    assert(module.decode_string("port = 8080").port == 8080)
    print("decoded")
elseif string.find(tostring(module), "no grant", 1, true) then
    print("refused")
elseif string.find(tostring(module), "not found", 1, true) then
    print("missing")
else
    error(module)
end
