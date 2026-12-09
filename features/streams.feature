Feature: Read from and write to the streams neoc gives a script
  As a build operator
  I want to read a document from a reader and write one to a writer
  So that I can move TOML between files, pipes and memory without holding the text myself

  Scenario: A reader is read to its end and parsed
    When I read a document from a reader holding "[server]\nhost = \"localhost\"\nport = 8080\n"
    Then the reader gives the value { server = { host = "localhost", port = 8080 } }
    And the reader is read to its end

  Scenario: An empty reader is an empty document
    When I read a document from a reader holding ""
    Then the reader gives the value {}

  Scenario: A reader holding broken TOML is reported with where
    When I read a document from a reader holding "a = 1\nb = [unclosed"
    Then the stream fails with kind "syntax"

  Scenario: A reader holding bytes that are not UTF-8 is reported
    When I read a document from a reader holding "a = 1\n\255"
    Then the stream fails with kind "invalid_utf8"

  Scenario: A document is written to a writer as encode writes it
    When I write { name = "bob", server = { port = 3000 } } to a writer
    Then the writer holds "name = \"bob\"\n\n[server]\nport = 3000\n"

  Scenario: A document TOML cannot hold writes nothing
    When I write { f = print } to a writer
    Then the stream fails with kind "unsupported"
    And the writer is empty

  Scenario Outline: A reader that fails is reported with its own words
    When I read a document from a reader that <behaviour>
    Then the stream fails with kind "io"
    And the failure says "<reason>"

    Examples:
      | behaviour                                 | reason                         |
      | returns the error "pipe closed"           | pipe closed                    |
      | raises "reader broke"                     | reader broke                   |
      | returns nothing                           | neither text nor an error      |
      | returns an error that cannot be described | no text                        |

  Scenario Outline: A writer that fails is reported with its own words
    When I write { a = 1 } to a writer that <behaviour>
    Then the stream fails with kind "io"
    And the failure says "<reason>"

    Examples:
      | behaviour                                 | reason                             |
      | returns the error "read-only"             | read-only                          |
      | raises "writer broke"                     | writer broke                       |
      | returns nothing                           | neither success nor an error       |
      | returns an error that cannot be described | no text                            |

  Scenario: Something that is not a stream is a wrong argument
    When I call toml.decode("a = 1")
    Then the call raises "argument #1"

  Scenario: A writer that is not a stream is a wrong argument
    When I call toml.encode_to({}, "sink")
    Then the call raises "argument #2"
