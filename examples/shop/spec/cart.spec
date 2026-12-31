// A shopping cart: two requirements and the tests in src/lib.rs that name them.

spec "shop" {
  version "0.1.0"
}

requirement INVARIANT-01 "An item is in the cart at most once" {
  text     "Adding a name already in the cart is refused: every item name is in the cart at most once"
  category "Invariant"
  tier     v1
}

requirement CART-01 "An item enters the cart once" {
  text     "Adding a named item puts it in the cart once; an empty name is refused"
  category "Cart"
  tier     v1
}
