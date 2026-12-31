milestone v1.0 "Cycle" {
}

phase 01 "Alpha" {
  milestone        v1.0
  slug             "alpha"
  goal             "Alpha works"
  depends_on       [02]
  requirements     [CYC-01]
  success_criteria ["Alpha starts", "Alpha stops"]
}

phase 02 "Beta" {
  milestone        v1.0
  slug             "beta"
  goal             "Beta works"
  depends_on       [01]
  success_criteria ["Beta starts", "Beta stops"]
}

requirement CYC-01 "Cycle" {
  text     "Alpha and Beta ship together"
  category "Core"
  tier     v1
}
