milestone v1.0 "Auth" {
}

phase 01 "Login" {
  milestone        v1.0
  slug             "login"
  goal             "Users log in"
  requirements     [SESSION-01]
  success_criteria ["A user logs in", "A wrong password is refused"]
}

phase 02 "Logout" {
  milestone        v1.0
  slug             "logout"
  goal             "Users log out"
  requirements     [SESION-01]
  success_criteria ["A user logs out", "The session ends"]
}
