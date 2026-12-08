Feature: Library and Takeout stay apart
  Nothing may be copied into the Takeout, so the two roots must not overlap.

  Scenario Outline: Overlapping roots are refused
    When roots are chosen with library "<library>" and takeout "<takeout>"
    Then the roots are <outcome>

    Examples:
      | library        | takeout            | outcome  |
      | /photos        | /takeout           | accepted |
      | /photos        | /photos            | refused  |
      | /photos        | /photos/takeout    | refused  |
      | /photos/inbox  | /photos            | refused  |
      | /photos        | /photos-takeout    | accepted |
