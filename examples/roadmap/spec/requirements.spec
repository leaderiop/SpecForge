requirement LIGHT-01 "Light that follows the day" {
  text     "The lamp warms its colour from cool to warm between 2pm and 8pm, with no setup"
  category "Product"
  tier     v1
  defined  2026-07-02
}

requirement CTRL-01 "One dial, no app" {
  text     "Every control works with the dial alone: turning sets brightness, pressing switches off the daylight shift"
  category "Product"
  tier     v1
  defined  2026-07-02
}

requirement PACK-01 "A box that sells on the shelf" {
  text     "A shopper can say what the lamp does after five seconds with the box, and the box fits the partners' shelf depth"
  category "Packaging"
  tier     v1
  defined  2026-07-02
}

requirement SALES-01 "Pre-order with a ship week" {
  text     "The online store takes pre-orders and shows the ship week the logistics plan confirms"
  category "Sales"
  tier     v1
  defined  2026-07-02
}

requirement SALES-02 "Announce to the newsletter" {
  text     "The newsletter announces the pre-orders to existing customers on the day they open"
  category "Sales"
  tier     v1
  defined  2026-07-02
}

requirement RETAIL-01 "Retail sell-in" {
  text     "Two retail partners place a first order, with the pre-order numbers as the argument"
  category "Retail"
  tier     v2
  defined  2026-07-02
}

requirement APP-01 "A companion app" {
  text     "The lamp can be set from a phone app"
  category "Out of Scope"
  tier     out_of_scope
  reason   "The lamp's promise is one dial and no account"
  defined  2026-07-02
}
