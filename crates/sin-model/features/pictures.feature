Feature: Pictures laid out as a model reads them

  Scenario: Each colour goes to its own plane
    Given a picture 4 wide and 4 tall, red on its right half
    When it is laid out as planes 4 wide
    Then there are 48 numbers, red first

  Scenario: The middle square keeps what is either side of the middle
    Given a picture 300 wide and 100 tall, red on its right half
    When its middle square 50 wide is cut out
    Then the square is red on its right half only
