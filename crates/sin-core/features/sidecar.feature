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
      | IMG_1-edited(1).jpg    | IMG_1.jpg(1).json                              | the sidecar   |
      | IMG_1-edited(1).jpg    | IMG_1.jpg.supplemental-metadata(1).json        | the sidecar   |
      | IMG_1-edited(1).jpg    | IMG_1.jpg.json                                 | not the sidecar |
      | IMG_1.jpg              | IMG_2.jpg.json                                 | not the sidecar |
      | IMG_1.jpg              | IMG_1.jpg.other.json                           | not the sidecar |
      | IMG_1.jpg              | IMG_1.jpg                                      | not the sidecar |
      | IMG_1.jpg              | IMG_10.jpg.json                                | not the sidecar |
      | IMG_1(a).jpg           | IMG_1.jpg(a).json                              | not the sidecar |
      | IMG_1().jpg            | IMG_1.jpg().json                               | not the sidecar |
      | IMG_1.jpg              | IMG_1.jpg..json                                | not the sidecar |
      | IMG_1.jpg              | IMG_1.json                                     | not the sidecar |

  Scenario Outline: Google cuts a sidecar's name at 46 characters
    Then "<json>" is <relation> for "<media>"

    Examples:
      | media                                                | json                                                        | relation        |
      | Screenshot_20190101-120000_Some Long App Name.jpg    | Screenshot_20190101-120000_Some Long App Name..json         | the sidecar     |
      | Screenshot_20190101-120000_Some Longer App Grid.jpg  | Screenshot_20190101-120000_Some Longer App Gri.json         | the sidecar     |
      | Screenshot_20190101-120000_Some Longer App Grid.jpg  | Screenshot_20190101-120000_Some Longer App Gr.json          | not the sidecar |
      | Screenshot_20190101-120000_Some Longer Map Grid.jpg  | Screenshot_20190101-120000_Some Longer App Gri.json         | not the sidecar |
      | Screenshot_20190101-120000_Longer App Grid(1).jpg    | Screenshot_20190101-120000_Longer App Grid.jpg(1).json      | the sidecar     |
      | Screenshot_20190101-120000_Some Longer App Grid(1).jpg | Screenshot_20190101-120000_Some Longer App Gri(1).json    | the sidecar     |
      | Screenshot_20190101-120000_Some Longer App Grid-edited.jpg | Screenshot_20190101-120000_Some Longer App Gri.json   | the sidecar     |
      | 05yqt21kruxwwlhhgrwrdyb6chhwszi9bqmzu16w0 2.jpg      | 05yqt21kruxwwlhhgrwrdyb6chhwszi9bqmzu16w0 2.jp.json         | the sidecar     |
