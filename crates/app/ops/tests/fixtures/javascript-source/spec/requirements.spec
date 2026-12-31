requirement js_mint_item_facts "Mint Item Facts" {
  text     "An exported function MUST be an item."
  category "Source"
  tier     v1
}

milestone v1 "First release" {
  goal "The workspace's exports are items"
}

phase 01 "Items" {
  milestone        v1
  slug             "items"
  goal             "Every exported function is an item"
  requirements     [js_mint_item_facts]
  success_criteria ["An exported function is an item", "A private function is no item"]
}
