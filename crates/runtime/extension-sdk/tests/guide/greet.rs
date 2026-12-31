use specforge_extension_sdk::prelude::*;

#[specforge_extension_sdk::extension(
    name = "@you/greet",
    version = "0.1.0",
    short = "greet",
    description = "Friendly greetings"
)]
struct Greet;

/// The greeting styles.
const STYLES: Vocabulary = Vocabulary::new(&["warm", "formal"]);

impl Contributions for Greet {
    fn contribute(c: &mut ContributionsBuilder) {
        c.kind("greeting", |k| {
            k.description("A friendly greeting").testable(false);
            k.field("style", |f| {
                f.vocabulary(&STYLES).required();
            });
        });
    }
}
