Feature: Originals always win
  A Takeout photo is only imported when the library holds no original of it.

  Background:
    Given the library holds
      | path                    | content | taken               | size      | camera  | visual |
      | 2024/2024-03-15/A.jpg   | a       | 2024-03-15 10:20:30 | 4000x3000 | Pixel 7 | 0      |

  Scenario: Byte-identical copy is covered at the exact tier
    Given the Takeout holds
      | path                          | content | taken               | size      | camera  |
      | Photos from 2024/A.jpg        | a       | 2024-03-15 10:20:30 | 4000x3000 | Pixel 7 |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict       | detail                |
      | Photos from 2024/A.jpg | covered exact | 2024/2024-03-15/A.jpg |

  Scenario: Recompressed copy is covered at the moment tier
    Given the Takeout holds
      | path                   | content | taken               | size      | camera  | visual |
      | Photos from 2024/A.jpg | z       | 2024-03-15 10:20:30 | 2000x1500 | Pixel 7 | 3      |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict        | detail                |
      | Photos from 2024/A.jpg | covered moment | 2024/2024-03-15/A.jpg |

  Scenario Outline: A different picture of the same second is never skipped
    Given the Takeout holds
      | path                   | content | taken               | size      | camera  | visual | bytes   |
      | Photos from 2024/B.jpg | z       | 2024-03-15 10:20:30 | 4000x3000 | Pixel 7 | <look> | <bytes> |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict      | detail                |
      | Photos from 2024/B.jpg | review burst | 2024/2024-03-15/A.jpg |

    Examples: another picture, one nobody could look at, and a bigger one
      | look       | bytes |
      | 4294967295 | 1000  |
      |            | 1000  |
      | 4294967295 | 9000  |

  Scenario: Frames of a burst are told apart by the fraction of their second
    Given the library holds
      | path       | content | taken               | fraction |
      | 2024/F.jpg | f       | 2024-03-15 11:00:00 | 12       |
    And the Takeout holds
      | path                   | content | taken               | fraction |
      | Photos from 2024/G.jpg | g       | 2024-03-15 11:00:00 | 45       |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict | detail |
      | Photos from 2024/G.jpg | import  |        |

  Scenario Outline: A different shot is imported
    Given the Takeout holds
      | path                   | content | taken   | size   | camera   |
      | Photos from 2024/B.jpg | z       | <taken> | <size> | <camera> |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict | detail |
      | Photos from 2024/B.jpg | import  |        |

    Examples:
      | taken               | size      | camera  |
      | 2024-03-15 10:20:31 | 4000x3000 | Pixel 7 |
      | 2024-03-15 10:20:30 | 3000x3000 | Pixel 7 |
      | 2024-03-15 10:20:30 | 4000x3000 | X100V   |

  Scenario: Unknown camera is compatible with a known one
    Given the Takeout holds
      | path                   | content | taken               | size      | camera | visual |
      | Photos from 2024/A.jpg | z       | 2024-03-15 10:20:30 | 4000x3000 |        | 3      |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict        | detail                |
      | Photos from 2024/A.jpg | covered moment | 2024/2024-03-15/A.jpg |

  Scenario: Two Takeout photos competing for one original go to review
    Given the Takeout holds
      | path                   | content | taken               | size      | camera  |
      | Photos from 2024/A.jpg | y       | 2024-03-15 10:20:30 | 4000x3000 | Pixel 7 |
      | Photos from 2024/B.jpg | z       | 2024-03-15 10:20:30 | 4000x3000 | Pixel 7 |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict       | detail                |
      | Photos from 2024/A.jpg | review burst  | 2024/2024-03-15/A.jpg |
      | Photos from 2024/B.jpg | review burst  | 2024/2024-03-15/A.jpg |

  Scenario: An edited copy beside the exact copy of an original goes to review
    Given the Takeout holds
      | path                          | content | taken               | size      | camera  |
      | Photos from 2024/A.jpg        | a       | 2024-03-15 10:20:30 | 4000x3000 | Pixel 7 |
      | Photos from 2024/A-edited.jpg | z       | 2024-03-15 10:20:30 | 4000x3000 | Pixel 7 |
    When the Takeout is judged
    Then the verdicts are
      | takeout                       | verdict       | detail                |
      | Photos from 2024/A.jpg        | covered exact | 2024/2024-03-15/A.jpg |
      | Photos from 2024/A-edited.jpg | review burst  | 2024/2024-03-15/A.jpg |

  Scenario: A Takeout photo with no UTC-to-local ambiguity never matches by moment
    Given the Takeout holds
      | path                   | content | utc_taken           | size      | camera  |
      | Photos from 2024/A.jpg | z       | 2024-03-15 10:20:30 | 4000x3000 | Pixel 7 |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict | detail |
      | Photos from 2024/A.jpg | import  |        |

  Scenario: Videos are only ever matched byte for byte
    Given the library holds
      | path            | content | kind  | taken               |
      | 2024/V.mp4      | v       | video | 2024-03-15 11:00:00 |
    And the Takeout holds
      | path                   | content | kind  | taken               |
      | Photos from 2024/V.mp4 | w       | video | 2024-03-15 11:00:00 |
      | Photos from 2024/W.mp4 | v       | video |                     |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict       | detail     |
      | Photos from 2024/V.mp4 | import        |            |
      | Photos from 2024/W.mp4 | covered exact | 2024/V.mp4 |

  Scenario: Copies of one photo inside the Takeout collapse onto the timeline copy
    Given the Takeout holds
      | path                         | content | taken | size | camera |
      | Trip to Rome/N.jpg           | n       |       |      |        |
      | Photos from 2023/N.jpg       | n       |       |      |        |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict   | detail                 |
      | Trip to Rome/N.jpg     | redundant | Photos from 2023/N.jpg |
      | Photos from 2023/N.jpg | import    |                        |

  Scenario: Lookalikes with no capture time are sent to review
    Given the library holds
      | path        | content | visual |
      | 2023/S.png  | s       | 0      |
    And the Takeout holds
      | path                   | content | visual |
      | Photos from 2023/S.png | t       | 3      |
      | Photos from 2023/T.png | u       | 4294967295 |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict          | detail     |
      | Photos from 2023/S.png | review lookalike | 2023/S.png |
      | Photos from 2023/T.png | import           |            |

  Scenario: A richer Takeout copy of a moment match goes to review instead of being skipped
    Given the Takeout holds
      | path                   | content | taken               | size      | camera  | bytes | visual |
      | Photos from 2024/H.jpg | h       | 2024-03-15 10:20:30 | 8000x6000 | Pixel 7 | 9000  | 3      |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict       | detail                |
      | Photos from 2024/H.jpg | review richer | 2024/2024-03-15/A.jpg |

  Scenario: A slightly larger Takeout copy is still covered
    Given the Takeout holds
      | path                   | content | taken               | size      | camera  | bytes | visual |
      | Photos from 2024/H.jpg | h       | 2024-03-15 10:20:30 | 4200x3150 | Pixel 7 | 1100  | 3      |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict        | detail                |
      | Photos from 2024/H.jpg | covered moment | 2024/2024-03-15/A.jpg |

  Scenario: Same pixels but far less squeezed counts as richer
    Given the Takeout holds
      | path                   | content | taken               | size      | camera  | bytes | visual |
      | Photos from 2024/H.jpg | h       | 2024-03-15 10:20:30 | 4000x3000 | Pixel 7 | 2500  | 3      |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict       | detail                |
      | Photos from 2024/H.jpg | review richer | 2024/2024-03-15/A.jpg |

  Scenario: A file we imported earlier covers its Takeout source even though its bytes changed
    Given the library holds
      | path          | content | also |
      | 2024/R.jpg    | r2      | r1   |
    And the Takeout holds
      | path                   | content |
      | Photos from 2024/R.jpg | r1      |
    When the Takeout is judged
    Then the verdicts are
      | takeout                | verdict       | detail     |
      | Photos from 2024/R.jpg | covered exact | 2024/R.jpg |
