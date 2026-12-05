Feature: Transfer a build queue between a TOML stream and a deployment tool
  As a build operator I want to read a queue from a reader, publish it to a writer,
  and choose a compact or human-readable TOML representation.

  Background:
    * def native = karate.properties['native.url']
    * def openresty = karate.properties['openresty.url']
    * def queue = { jobs: [{ name: 'release', tags: ['build', 'ship'] }] }

  Scenario Outline: Read and reject invalid streams on <runtime>
    Given url <base> + '/rpc'
    And request { jsonrpc: '2.0', id: 1, method: 'toml.decode', params: { text: '[[jobs]]\nname="release"\ntags=["build","ship"]' } }
    When method post
    Then status 200
    And match response.result == queue
    Given url <base> + '/rpc'
    And request { jsonrpc: '2.0', id: 2, method: 'toml.decode', params: { text: 'jobs = [' } }
    When method post
    Then status 200
    And match response.error == { code: -32000, message: 'Invalid TOML' }

    Examples:
      | runtime  | base     |
      | native   | native   |
      | OpenResty| openresty|

  Scenario Outline: Publish the complete queue with <operation> on <runtime>
    Given url <base> + '/rpc'
    And request { jsonrpc: '2.0', id: 1, method: 'toml.<operation>', params: { value: '#(queue)' } }
    When method post
    Then status 200
    * string serialized = response.result
    * assert serialized.includes('[[jobs]]')
    * assert <operationIsPretty> == /tags\s*=\s*\[\s*\n/.test(serialized)
    Given url <base> + '/rpc'
    And request { jsonrpc: '2.0', id: 2, method: 'toml.decode_string', params: { text: '#(serialized)' } }
    When method post
    Then status 200
    And match response.result == queue

    Examples:
      | runtime  | base     | operation     | operationIsPretty |
      | native   | native   | encode        | false            |
      | OpenResty| openresty| encode        | false            |
      | native   | native   | encode_pretty | true             |
      | OpenResty| openresty| encode_pretty | true             |
      | native   | native   | encode_to     | false            |
      | OpenResty| openresty| encode_to     | false            |
