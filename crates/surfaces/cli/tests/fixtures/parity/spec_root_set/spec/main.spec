milestone v1.0 "Greeting" {
}

requirement GREET-01 "Greet the user" {
  text     "The system greets the user"
  category "Greeting"
  tier     v1
}

phase 01 "Greet" {
  milestone        v1.0
  slug             "greet"
  goal             "The user is greeted"
  requirements     [GREET-01, GHOST-01]
  success_criteria ["The user sees a greeting", "The greeting names the user"]
}
