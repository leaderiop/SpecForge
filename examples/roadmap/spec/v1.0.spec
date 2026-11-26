milestone v1.0 "Halo launch" {
}

phase 01 "Product" {
  milestone        v1.0
  slug             "product"
  goal             "The lamp's light and dial behave as promised"
  requirements     [LIGHT-01, CTRL-01]
  success_criteria [
    "A reviewer can describe the daylight shift without reading the manual",
    "Every control works with the dial alone",
  ]
}

phase 02 "Packaging" {
  milestone        v1.0
  slug             "packaging"
  goal             "The box explains the lamp on a shelf"
  depends_on       [01]
  requirements     [PACK-01]
  success_criteria [
    "The box shows the morning-to-evening colour change in one picture",
    "The box fits the partners' standard shelf depth",
  ]
}

phase 03 "Pre-orders open" {
  milestone        v1.0
  slug             "preorders-open"
  goal             "Pre-orders open on the web store and the newsletter announces them"
  depends_on       [01]
  requirements     [SALES-01, SALES-02]
  success_criteria [
    "The store page is live and takes pre-orders",
    "The ship week on the page matches the logistics plan",
    "The newsletter goes out the day pre-orders open",
  ]
}
