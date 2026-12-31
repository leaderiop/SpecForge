// A project that checks with a warning by design: the phase has one
// success criterion (gsd/W103), which --strict turns into an error.
milestone v1.0 "Launch" {
}

requirement PAY-01 "Take a payment" {
  text     "The shop takes a payment in one currency"
  category "Payments"
  tier     v1
}

phase 01 "Payments" {
  milestone        v1.0
  slug             "payments"
  goal             "The shop takes payments"
  requirements     [PAY-01]
  success_criteria ["A customer pays in one step"]
}
