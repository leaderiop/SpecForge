requirement LIMIT-01 "LIMIT-01 cap" {
  text     "LIMIT-01 is never exceeded"
  category "Sessions"
  tier     v1
}

milestone v1.0 "Sessions" {
}

phase 01 "Login" {
  milestone        v1.0
  slug             "login"
  goal             "Login respects LIMIT-01"
  // keeps LIMIT-01
  requirements     [LIMIT-01]
  success_criteria ["A login past LIMIT-01 is refused", "A logout frees a session"]
}
