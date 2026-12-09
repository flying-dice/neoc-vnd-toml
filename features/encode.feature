Feature: Write a TOML document
  As a build operator
  I want to write a Luau table as TOML text
  So that I can publish settings a person or a tool can read

  Scenario: A document is written with its keys in order
    When I encode { zebra = 1, apple = 2, name = "demo", ratio = 1.5, on = true }
    Then I get the value "apple = 2\nname = \"demo\"\non = true\nratio = 1.5\nzebra = 1\n"

  Scenario: An array is written on one line
    When I encode { tags = { "a", "b" }, ports = { 80, 443 } }
    Then I get the value "ports = [80, 443]\ntags = [\"a\", \"b\"]\n"

  Scenario: A table is written under its name
    When I encode { server = { host = "localhost", port = 3000 } }
    Then I get the value "[server]\nhost = \"localhost\"\nport = 3000\n"

  Scenario: A list of tables is written as an array of tables
    When I encode { jobs = { { id = 1 }, { id = 2 } } }
    Then I get the value "[[jobs]]\nid = 1\n\n[[jobs]]\nid = 2\n"

  Scenario: Infinity is written as inf
    When I encode { limit = math.huge, floor = -math.huge }
    Then I get the value "floor = -inf\nlimit = inf\n"

  Scenario: An empty document is empty text
    When I encode {}
    Then I get the value ""

  Scenario: The pretty form puts each array item on its own line
    When I pretty-encode { ports = { 80, 443 } }
    Then I get the value "ports = [\n    80,\n    443,\n]\n"

  Scenario: Text with quotes, escapes and non-ASCII survives
    When the value { text = "Zoë \"quoted\" \ line\nbreak" } is encoded and decoded again
    Then I get the value { text = "Zoë \"quoted\" \ line\nbreak" }

  Scenario: An empty Luau table is a TOML table, not an array
    When I encode { ports = {} }
    Then I get the value "[ports]\n"
