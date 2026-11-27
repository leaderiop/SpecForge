// Test fixture spec file

spec "test-project" {
  version "0.1.0"
}

requirement AUTH-01 "A user signs in with credentials" {
  text     "Given valid credentials, the system returns an auth token"
  category "Authentication"
  tier     v2
}
