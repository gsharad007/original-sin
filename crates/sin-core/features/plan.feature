Feature: Absolution plans never destroy anything
  The plan copies Takeout files into the library and touches nothing else.

  Scenario: Only uncovered photos are copied into the dated layout
    Given the library holds
      | path                  | content | taken               |
      | 2024/2024-03-15/A.jpg | a       | 2024-03-15 10:20:30 |
    And the Takeout holds
      | path                   | content | taken               |
      | Photos from 2024/A.jpg | a       | 2024-03-15 10:20:30 |
      | Photos from 2024/B.jpg | b       | 2024-04-01 08:00:00 |
    When the plan is made with the year-day layout
    Then the plan is
      | takeout                | action | destination           |
      | Photos from 2024/A.jpg | skip   |                       |
      | Photos from 2024/B.jpg | copy   | 2024/2024-04-01/B.jpg |

  Scenario Outline: Layouts place photos by capture time
    Given the Takeout holds
      | path                   | content | taken               |
      | Photos from 2024/B.jpg | b       | 2024-04-01 08:00:00 |
    When the plan is made with the <layout> layout
    Then the plan is
      | takeout                | action | destination   |
      | Photos from 2024/B.jpg | copy   | <destination> |

    Examples:
      | layout     | destination           |
      | year-day   | 2024/2024-04-01/B.jpg |
      | year-month | 2024/2024-04/B.jpg    |
      | year       | 2024/B.jpg            |
      | day        | 2024-04-01/B.jpg      |

  Scenario: Undated photos land in a holding folder
    Given the Takeout holds
      | path                   | content |
      | Photos from 2024/B.jpg | b       |
    When the plan is made with the year-day layout
    Then the plan is
      | takeout                | action | destination      |
      | Photos from 2024/B.jpg | copy   | Undated/B.jpg    |

  Scenario: Name clashes get a numeric suffix, ignoring letter case
    Given the library holds
      | path                  | content | taken               |
      | 2024/2024-04-01/b.JPG | q       | 2024-04-01 07:00:00 |
    And the Takeout holds
      | path                   | content | taken               |
      | Photos from 2024/B.jpg | b       | 2024-04-01 08:00:00 |
      | Trip/B.jpg             | c       | 2024-04-01 09:00:00 |
    When the plan is made with the year-day layout
    Then the plan is
      | takeout                | action | destination             |
      | Photos from 2024/B.jpg | copy   | 2024/2024-04-01/B_1.jpg |
      | Trip/B.jpg             | copy   | 2024/2024-04-01/B_2.jpg |

  Scenario: Reviewed photos wait for a decision
    Given the library holds
      | path                  | content | taken               | size      |
      | 2024/2024-03-15/A.jpg | a       | 2024-03-15 10:20:30 | 4000x3000 |
    And the Takeout holds
      | path                   | content | taken               | size      |
      | Photos from 2024/X.jpg | x       | 2024-03-15 10:20:30 | 4000x3000 |
      | Photos from 2024/Y.jpg | y       | 2024-03-15 10:20:30 | 4000x3000 |
    When the plan is made with the year-day layout
    Then the plan is
      | takeout                | action | destination |
      | Photos from 2024/X.jpg | decide |             |
      | Photos from 2024/Y.jpg | decide |             |
    When the reviewer imports "Photos from 2024/X.jpg" and keeps the original for "Photos from 2024/Y.jpg"
    Then the plan is
      | takeout                | action | destination             |
      | Photos from 2024/X.jpg | copy   | 2024/2024-03-15/X.jpg   |
      | Photos from 2024/Y.jpg | skip   |                         |
