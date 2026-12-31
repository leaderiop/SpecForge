milestone v1.0 "Repro" {
}

phase 01 "Gamma" {
  milestone        v1.0
  slug             "gamma"
  goal             "Gamma is done"
  requirements     [gamma]
  success_criteria ["Gamma works", "Gamma is shipped"]
}

requirement alpha "Alpha" {
  text     "The system MUST do alpha"
  category "Core"
  tier     v2
}

requirement beta "Beta" {
  text     "The system MUST do beta"
  category "Core"
  tier     v2
}
