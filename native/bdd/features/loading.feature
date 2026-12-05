Feature: Load the installed TOML module from cpath
  Scenario Outline: The module is available only when installed and granted
    Given the library is <installed> and access is <access>
    When a Luau script requires toml
    Then it reports <outcome>

    Examples:
      | installed | access  | outcome |
      | present   | granted | decoded |
      | present   | denied  | refused |
      | absent    | granted | missing |

  Scenario: Read, format and write a document across the native boundary
    Given the library is present and access is granted
    When a Luau script transfers a document through the installed module
    Then it reports transferred
