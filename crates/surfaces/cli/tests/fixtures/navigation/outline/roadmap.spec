milestone v1.0 "Store" {
}

requirement ITEM-01 "Item" {
  text     "An item is saved"
  category "Store"
  tier     v1
  method save(item: Item) -> Bool
}

phase 01 "Store" {
  milestone        v1.0
  slug             "store"
  goal             "Items are stored"
  requirements     [ITEM-01]
  success_criteria ["An item is saved", "A saved item is read back"]
}
