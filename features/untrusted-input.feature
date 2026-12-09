Feature: Survive documents built to hurt
  As an operator of a service that parses and writes TOML it did not author
  I want hostile documents refused quickly and without exhausting memory
  So that one bad request cannot take the process down

  Scenario Outline: A table built to share itself exponentially is refused
    When I encode <document>
    Then I get nil and a message mentioning "1000000 values"

    Examples:
      | document                                      |
      | a document that shares a table 40 levels deep |

  Scenario: Deep arrays and inline tables are refused by the parser, not run into the stack
    When I decode a document nested 200 levels deep
    Then I get nil and a message mentioning "recursion"

  Scenario: A very long unterminated value is a syntax error
    When I call toml.decode_string("key = \"" .. string.rep("x", 1000000))
    Then I get nil and a message mentioning "line 1"

  Scenario: A document whose strings are shared into many megabytes is refused
    When I encode a document that shares a megabyte string 7 levels deep
    Then I get nil and a message mentioning "bytes"
