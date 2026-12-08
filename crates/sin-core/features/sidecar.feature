Feature: Finding the JSON sidecar of a Takeout file

  Scenario Outline: Sidecar naming quirks
    Then "<json>" is <relation> for "<media>"

    Examples:
      | media                  | json                                           | relation      |
      | IMG_1.jpg              | IMG_1.jpg.json                                 | the sidecar   |
      | IMG_1.jpg              | IMG_1.jpg.supplemental-metadata.json           | the sidecar   |
      | IMG_1.jpg              | IMG_1.jpg.supplemental-metad.json              | the sidecar   |
      | IMG_1.jpg              | IMG_1.jpg.s.json                               | the sidecar   |
      | IMG_1-edited.jpg       | IMG_1.jpg.json                                 | the sidecar   |
      | IMG_1(1).jpg           | IMG_1.jpg(1).json                              | the sidecar   |
      | IMG_1(1).jpg           | IMG_1.jpg.supplemental-metadata(1).json        | the sidecar   |
      | IMG_1(1).jpg           | IMG_1.jpg.supplemental-metad(1).json           | the sidecar   |
      | IMG_1(1).jpg           | IMG_1.jpg.supplemental-metadata(2).json        | not the sidecar |
      | IMG_1(1).jpg           | IMG_1.jpg.supplemental-metadata.json           | not the sidecar |
      | IMG_1.jpg              | IMG_1.jpg.supplemental-metadata(1).json        | not the sidecar |
      | IMG_1.jpg              | IMG_2.jpg.json                                 | not the sidecar |
      | IMG_1.jpg              | IMG_1.jpg.other.json                           | not the sidecar |
      | IMG_1.jpg              | IMG_1.jpg                                      | not the sidecar |
      | IMG_1.jpg              | IMG_10.jpg.json                                | not the sidecar |
      | IMG_1(a).jpg           | IMG_1.jpg(a).json                              | not the sidecar |
      | IMG_1().jpg            | IMG_1.jpg().json                               | not the sidecar |
