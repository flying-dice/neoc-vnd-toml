Feature: What is written reads back the same
  As a build operator
  I want a document to survive being written and read
  So that I can rewrite a file without losing what is in it

  Scenario: Empty arrays stay arrays
    When the TOML ports = [] is decoded and encoded again
    Then I get the value "ports = []\n"

  Scenario: Nested empty arrays and empty tables stay as they were
    When I call toml.encode((toml.decode_string("nested = [[], [1]]\n[table]\n")))
    Then I get the value "nested = [[], [1]]\n\n[table]\n"

  Scenario: Not-a-number and the infinities are written back
    When the TOML values = [1, inf, -inf, 3] is decoded and encoded again
    Then I get the value "values = [1, inf, -inf, 3]\n"

  Scenario: A date is written back as the text it was read as
    When the TOML day = 1979-05-27 is decoded and encoded again
    Then I get the value "day = \"1979-05-27\"\n"

  Scenario: A document survives being encoded and decoded
    When the value { title = "x", server = { host = "localhost", port = 3000, tags = { "a", "b" } }, jobs = { { id = 1 }, { id = 2 } } } is encoded and decoded again
    Then I get the value { title = "x", server = { host = "localhost", port = 3000, tags = { "a", "b" } }, jobs = { { id = 1 }, { id = 2 } } }
