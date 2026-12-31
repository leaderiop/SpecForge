// Outside spec_root: no surface may read this file.
requirement GREET-01 "Duplicate outside the spec root" {
  text     "The system must not be read"
  category "Greeting"
  tier     v2
}
