Feature: Queues of every size
  As a build operator
  I want build queues from a few kilobytes to several megabytes, holding every kind of TOML value, to decode and
  encode back the same
  So that I can trust it with a small config and a large export alike

  Scenario Outline: A <size> queue with every kind of value survives decoding and encoding
    When a build queue of at least <size> holding every kind of TOML value is decoded, encoded and decoded again
    Then the queue is the same after decoding it again

    Examples:
      | size   |
      | 4 KB   |
      | 8 KB   |
      | 16 KB  |
      | 32 KB  |
      | 64 KB  |
      | 128 KB |
      | 256 KB |
      | 512 KB |
      | 1 MB   |
      | 2 MB   |
      | 4 MB   |
      | 5 MB   |
