Feature: Know why something cannot be converted
  As a build operator
  I want to be told why text or data cannot be converted, without my script crashing,
  and a mistake in how I call the library to fail loudly
  So that I can handle bad input and fix bad code

  Scenario Outline: Text that is not TOML is reported with where it went wrong
    When I decode <toml>
    Then I get nil and a message mentioning "<where>"

    Examples:
      | toml                | where  |
      | key = [unclosed     | line 1 |
      | = 1                 | line 1 |

  Scenario: A repeated key is reported on the line that repeats it
    When I decode this TOML:
      """
      name = "first"
      name = "second"
      """
    Then I get nil and a message mentioning "line 2, column 1"

  Scenario: Nesting beyond the parser's limit is an error, not a crash
    When I decode a document nested 200 levels deep
    Then I get nil and a message mentioning "recursion"

  Scenario Outline: Data TOML cannot hold is reported
    When I encode <value>
    Then I get nil and a message mentioning "<reason>"

    Examples:
      | value                                          | reason                |
      | { f = function() end }                         | function              |
      | { c = coroutine.create(function() end) }       | thread                |
      | a buffer                                       | buffer                |
      | a sparse array                                 | dense array           |
      | a table with a number key                      | string keys           |
      | a list                                         | string keys or an array |
      | a table that contains itself                   | 128 levels            |
      | a document with a key that is not UTF-8        | key is not UTF-8      |
      | a document with a value that is not UTF-8      | string is not UTF-8   |

  Scenario Outline: Passing something other than a document or text is a programming error
    When I pass the number 42 to <function>
    Then the call raises "argument #1"

    Examples:
      | function      |
      | decode_string |
      | encode        |

  Scenario: Text that is not UTF-8 is a wrong argument to decode_string
    When I decode a string that is not UTF-8
    Then the call raises "argument #1"
