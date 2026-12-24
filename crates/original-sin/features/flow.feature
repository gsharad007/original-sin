Feature: From scan to absolution
  Nothing is copied until the reviewer has settled the doubts and confirmed.

  Scenario: Scanning needs two separate folders
    When I pick "/photos" as the library
    Then scanning is impossible
    When I pick "/takeout" as the Takeout
    Then scanning is possible
    When I pick "/photos/takeout" as the Takeout
    Then scanning is impossible

  Scenario: Starting a scan issues exactly one scan command
    Given folders "/photos" and "/takeout" are chosen
    When I start the scan
    Then a scan command is issued

  Scenario: A finished scan summarises what it found
    Given folders "/photos" and "/takeout" are chosen
    And the scan has started
    When the scan finds 3 photos to import, 2 already covered and 2 doubtful photos
    Then the findings show 3 to import, 2 to review and 2 already covered
    And 2 photos are still undecided

  Scenario: Reviewing walks through the doubtful photos
    Given a finished scan with 3 photos to import, 2 already covered and 2 doubtful photos
    When I show the photos needing review
    Then the first doubtful photo is selected
    When I keep the original
    Then 1 photos are still undecided
    When I import this one
    Then 0 photos are still undecided
    And 4 photos will be copied

  Scenario: Keeping every remaining original settles all doubts safely
    Given a finished scan with 3 photos to import, 2 already covered and 4 doubtful photos
    When I keep every remaining original
    Then 0 photos are still undecided
    And 3 photos will be copied

  Scenario: Absolution needs a confirmation first
    Given a finished scan with 3 photos to import, 0 already covered and 0 doubtful photos
    When I confirm without asking
    Then absolution has not started
    When I ask to absolve
    And I confirm
    Then absolution starts with 3 copies

  Scenario: Albums and favourites come even when every photo is already there
    Given a finished scan of 2 photos already covered that are favourites in an album
    Then 0 photos will be copied
    When I confirm without asking
    Then absolution has not started
    When I ask to absolve
    And I confirm
    Then absolution starts with 0 copies
    When the copy finishes with 0 successes and 0 failure
    Then the summary says 1 album and 2 favourites were added

  Scenario: Cancelling a scan keeps the chosen folders
    Given folders "/photos" and "/takeout" are chosen
    And the scan has started
    When I cancel the scan
    And the scan reports that it was cancelled
    Then the setup remembers "/photos" and "/takeout"

  Scenario: The summary reports successes and failures
    Given a finished scan with 3 photos to import, 0 already covered and 0 doubtful photos
    When I ask to absolve
    And I confirm
    And the copy finishes with 2 successes and 1 failure
    Then the summary shows 2 copied and 1 failed

  Scenario: A Takeout zip can be chosen as the Takeout
    Given folders "/photos" and "/takeout" are chosen
    When I browse for a Takeout zip
    Then a zip picker is opened
    When I pick "/exports/takeout-001.zip" as the Takeout
    Then scanning is possible

  Scenario: Selecting a doubtful photo asks for its preview and keeps it for display
    Given a finished scan with 0 photos to import, 0 already covered and 2 doubtful photos
    When I show the photos needing review
    Then a preview of the selected Takeout photo is requested
    When the preview of the selected photo arrives with 8 bytes
    Then the selected photo has its preview ready

  Scenario: Higher-quality Takeout copies can be imported in one step
    Given a finished scan with 3 higher-quality Takeout copies
    Then 3 higher-quality copies are waiting for a decision
    And 3 photos are still undecided
    When I import all the higher-quality copies
    Then 0 higher-quality copies are waiting for a decision
    And 3 photos will be copied

  Scenario: The summary mentions photos whose details were kept beside them
    Given a finished scan with 3 photos to import, 0 already covered and 0 doubtful photos
    When I ask to absolve
    And I confirm
    And the copy finishes with 2 successes and 1 failure
    Then the summary says 1 photos had their details kept beside them
