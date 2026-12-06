-- Constructors provided by the standalone test host for the stream examples.
declare function reader(bytes: string): toml_Reader
declare function writer(): toml_Writer & { contents: (self: toml_Writer) -> string }
