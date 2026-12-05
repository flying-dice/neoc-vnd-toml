Feature: Read a build queue from TOML
  As a build operator I want to read the jobs in declaration order
  so I can select a release job and inspect its settings.
  Each operation's cost against OpenResty is measured and reported, not enforced.

  Background:
    * def native = karate.properties['native.url']
    * def openresty = karate.properties['openresty.url']

    * def jobs = karate.repeat(96, i => ({ id: i + 1, name: 'job-' + (i + 1), enabled: true, tags: ['build', 'release'] }))
    * def entry = j => '[[jobs]]\nid = ' + j.id + '\nname = "' + j.name + '"\nenabled = true\ntags = ["build", "release"]\n'
    * def text = jobs.map(entry).join('\n')

  Scenario Outline: <runtime> reads the same 96-job build queue
    Given url <base>
    And path 'rpc'
    And request { jsonrpc: '2.0', id: 1, method: 'toml.decode_string', params: { text: '#(text)' } }
    When method post
    Then status 200
    And match response == { jsonrpc: '2.0', id: 1, result: { jobs: '#(jobs)' } }

    Examples:
      | runtime  | base     |
      | native   | native   |
      | OpenResty | openresty |

  Scenario Outline: <runtime> reports a malformed queue
    Given url <base>
    And path 'rpc'
    And request { jsonrpc: '2.0', id: 2, method: 'toml.decode_string', params: { text: 'jobs = [' } }
    When method post
    Then status 200
    And match response == { jsonrpc: '2.0', id: 2, error: { code: -32000, message: 'Invalid TOML' } }

    Examples:
      | runtime  | base     |
      | native   | native   |
      | OpenResty | openresty |

  # Report-only: shared runners are too noisy to gate on a ratio. The report subtracts each side's
  # cached-result control, so the codec ratio leaves out the HTTP server and JSON handling.
  Scenario Outline: Processing the queue with <operation> reports its cost against OpenResty
    * def command = karate.fork({ args: ['python3', 'features/paired.py', native, openresty, text, JSON.stringify(jobs), '<operation>'], useShell: false })
    * command.waitSync()
    * match command.exitCode == 0
    * def timings = karate.fromString(command.sysOut)
    * print 'Paired RPC timings:', timings.operation, timings.verdict, timings.medianCodecNativeOverOpenResty
    Then match timings contains { operation: '<operation>', verdict: '#string', medianNativeOverOpenResty: '#number' }

    Examples:
      | operation     |
      | decode_string |
      | decode        |
      | encode        |
      | encode_pretty |
      | encode_to     |
