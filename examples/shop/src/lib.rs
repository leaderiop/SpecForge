//! The demo cart. Its tests name the requirement they prove with
//! `#[specforge_test(requirement = ...)]`; `specforge collect --runner rust-test`
//! records their runs.

/// Add `name` to the cart.
pub fn add(cart: &mut Vec<String>, name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("empty name");
    }
    if cart.iter().any(|item| item == name) {
        return Err("already in the cart");
    }
    cart.push(name.to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use specforge_test::prelude::*;

    #[test]
    fn starts_empty() {
        assert!(Vec::<String>::new().is_empty());
    }

    #[specforge_test(requirement = "CART-01")]
    fn adds_the_item() {
        let mut cart = Vec::new();
        add(&mut cart, "apple").unwrap();
        assert_eq!(cart, ["apple"]);
    }

    #[specforge_test(requirement = "CART-01")]
    fn rejects_an_empty_name() {
        assert!(add(&mut Vec::new(), "").is_err());
    }

    #[specforge_test(requirement = "INVARIANT-01")]
    fn a_second_add_fails() {
        let mut cart = Vec::new();
        add(&mut cart, "apple").unwrap();
        assert!(add(&mut cart, "apple").is_err());
    }
}
