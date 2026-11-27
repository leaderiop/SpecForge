requirement rs_mark_tests "Mark Test Functions" {
  text     "A test function MUST carry the id its runner gives it."
  category "Testing"
  tier     v1
}

milestone v1 "First release" {
  goal "The crate's tests carry their ids"
}

phase 01 "Marking" {
  milestone        v1
  slug             "marking"
  goal             "Every test function carries its id"
  requirements     [rs_mark_tests]
  success_criteria ["A marked test names its requirement", "A plain test names nothing"]
}
