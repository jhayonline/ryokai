use sea_orm_migration::prelude::DbErr;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct PgIdent(String);

impl PgIdent {
    pub fn new(value: &'static str) -> Result<Self, DbErr> {
        Self::validated(value)
    }

    pub(crate) fn from_database_name(value: &str) -> Result<Self, DbErr> {
        Self::validated(value)
    }

    fn validated(value: &str) -> Result<Self, DbErr> {
        let mut characters = value.chars();
        let valid_start = characters
            .next()
            .is_some_and(|character| character.is_ascii_alphabetic() || character == '_');
        let valid_rest =
            characters.all(|character| character.is_ascii_alphanumeric() || character == '_');

        if valid_start && valid_rest {
            Ok(Self(value.to_owned()))
        } else {
            Err(DbErr::Custom(format!(
                "invalid PostgreSQL identifier {value:?}: expected an ASCII letter or underscore followed by ASCII letters, digits, or underscores"
            )))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn quoted(&self) -> String {
        format!("\"{}\"", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::PgIdent;

    #[test]
    fn identifier_accepts_lower_snake_case() {
        assert_eq!(
            PgIdent::new("deployment_log_lines").unwrap().quoted(),
            "\"deployment_log_lines\""
        );
        assert_eq!(
            PgIdent::new("_internal2").unwrap().quoted(),
            "\"_internal2\""
        );
    }

    #[test]
    fn identifier_rejects_quotes_whitespace_and_punctuation() {
        for invalid in ["bad\"name", "two words", "has-dash", "has.dot", "2fast"] {
            assert!(PgIdent::new(invalid).is_err(), "{invalid} must be rejected");
        }
    }

    #[test]
    fn identifier_quotes_reserved_words() {
        assert_eq!(PgIdent::new("user").unwrap().quoted(), "\"user\"");
    }
}
