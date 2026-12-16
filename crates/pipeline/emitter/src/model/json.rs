use specforge_common::remedy::Reader;

use super::ModelIntermediate;

/// `model` as `reader`'s indented JSON.
pub(super) fn render_json(model: &ModelIntermediate, reader: Reader) -> String {
    reader
        .json_pretty(model)
        .expect("model serialization cannot fail")
}
