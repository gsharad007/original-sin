Feature: Adding counts

  Scenario: Small counts add
    Given a count of 2
    When 3 more arrive
    Then the total is 5

  Scenario: A total past the largest count does not fit
    Given a count of 4294967295
    When 1 more arrives
    Then the total does not fit
