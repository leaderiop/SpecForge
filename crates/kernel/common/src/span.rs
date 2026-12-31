use crate::Sym;

/// Where a text stands in a file. Data by its type: a model reads a span exact, as a program does, whatever member holds
/// it ([`crate::remedy::for_model`], D-28(1)).
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Deserialize, crate::shape::Shape)]
#[shape(define)]
pub struct SourceSpan {
    pub file: Sym,
    pub start_line: usize,
    pub start_col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

impl serde::Serialize for SourceSpan {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        /// The members as written, in their order.
        #[derive(serde::Serialize)]
        struct Written<'a> {
            file: &'a Sym,
            start_line: usize,
            start_col: usize,
            end_line: usize,
            end_col: usize,
        }
        let written = Written {
            file: &self.file,
            start_line: self.start_line,
            start_col: self.start_col,
            end_line: self.end_line,
            end_col: self.end_col,
        };
        serializer.serialize_newtype_struct(crate::remedy::DATA, &written)
    }
}
