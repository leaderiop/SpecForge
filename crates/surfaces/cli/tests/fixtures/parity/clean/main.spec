use "types"

milestone v1.0 "Greeting" {
}

phase 01 "Greet" {
  milestone        v1.0
  slug             "greet"
  goal             "The user is greeted"
  requirements     [GREET-01]
  success_criteria ["The user sees a greeting", "The greeting names the user"]
}
