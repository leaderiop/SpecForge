milestone v1.0 "Core" {
}

requirement CORE-01 "Core" {
  text     "The core"
  category "Core"
  tier     v1
}

phase 01 "Core" {
  milestone        v1.0
  slug             "core"
  goal             "The core works"
  depends_on       [02]
  requirements     [CORE-01]
  success_criteria ["The core starts", "The core stops"]
}

phase 02 "Edge" {
  milestone        v1.0
  slug             "edge"
  goal             "The edge works"
  depends_on       [01]
  requirements     [EDGE-01]
  success_criteria ["The edge starts", "The edge stops"]
}

requirement EDGE-01 "Edge" {
  text     "The edge"
  category "Core"
  tier     v1
}
