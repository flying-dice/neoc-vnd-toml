Feature: Read a TOML document
  As a build operator
  I want to read a TOML file's text into plain Luau values
  So that I can use its settings without a parser of my own

  Scenario Outline: Scalars come back as the Luau values they are
    When I decode <toml>
    Then I get the value <value>

    Examples:
      | toml                       | value                       |
      | name = "ada"               | { name = "ada" }            |
      | port = 8080                | { port = 8080 }             |
      | negative = -42             | { negative = -42 }          |
      | hex = 0xff                 | { hex = 255 }               |
      | ratio = 0.5                | { ratio = 0.5 }             |
      | enabled = true             | { enabled = true }          |
      | empty text                 | {}                          |

  Scenario: A literal string is read as written
    When I decode literal = 'C:\path'
    Then I get the value { literal = "C:\\path" }

  Scenario: Tables and arrays of tables keep their shape and order
    When I decode this TOML:
      """
      title = "queue"
      [server]
      host = "localhost"
      port = 8080
      [server.tls]
      enabled = false
      [[jobs]]
      id = 1
      [[jobs]]
      id = 2
      """
    Then I get the value { title = "queue", server = { host = "localhost", port = 8080, tls = { enabled = false } }, jobs = { { id = 1 }, { id = 2 } } }

  Scenario: Arrays may mix kinds
    When I decode list = [1, "two", 3.5, [true], { a = 1 }]
    Then I get the value { list = { 1, "two", 3.5, { true }, { a = 1 } } }

  Scenario Outline: A date or time is kept as its text
    When I decode <toml>
    Then I get the value <value>

    Examples:
      | toml                          | value                                  |
      | at = 1979-05-27T07:32:00Z     | { at = "1979-05-27T07:32:00Z" }        |
      | at = 1979-05-27T07:32:00.5    | { at = "1979-05-27T07:32:00.5" }       |
      | day = 1979-05-27              | { day = "1979-05-27" }                 |
      | time = 07:32                  | { time = "07:32" }                     |
      | list = [ 1979-05-27 ]         | { list = { "1979-05-27" } }            |

  Scenario Outline: Not-a-number and the infinities are numbers
    When I decode <toml>
    Then I get the value <value>

    Examples:
      | toml        | value                    |
      | x = inf     | { x = math.huge }        |
      | x = -inf    | { x = -math.huge }       |
      | x = +inf    | { x = math.huge }        |

  Scenario: Not-a-number decodes to a number that is not equal to itself
    When I call (function() local doc = toml.decode_string("x = nan") return doc.x ~= doc.x end)()
    Then I get the value true

  Scenario: TOML 1.1 syntax is read
    When I decode this TOML:
      """
      point = {
        x = 1,
        y = 2,
      }
      escape = "\e"
      """
    Then I get the value { point = { x = 1, y = 2 }, escape = "\27" }
