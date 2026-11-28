milestone v1.0 "Accounts" {
}

phase 01 "Sign in" {
  milestone        v1.0
  slug             "sign-in"
  goal             "A known user can sign in and out"
  requirements     [login, logout]
  success_criteria ["A known user logs in", "A session ends on logout"]
}

phase 02 "Recovery" {
  milestone        v1.0
  slug             "recovery"
  goal             "A user can reset a lost password"
  depends_on       [01]
  requirements     [reset_password]
  success_criteria ["A reset link is mailed", "A reset link expires"]
}

requirement login "Log in" {
  text     "The system MUST let a known user log in"
  category "Auth"
  tier     v1
}

requirement logout "Log out" {
  text     "The system MUST end the session on logout"
  category "Auth"
  tier     v1
}

requirement reset_password "Reset password" {
  text     "The system MUST expire reset links"
  category "Auth"
  tier     v1
}
