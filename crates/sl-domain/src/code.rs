use thiserror::Error;

/// Which kind of business code we are validating. Each kind has its own length
/// and character set (F01-BR-001, F04-BR-001; data-conventions §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeKind {
    User,
    Item,
    Customer,
    Supplier,
    Mechanic,
    General,
}

/// A validated, normalised business code (trimmed, upper-case, within length).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BusinessCode(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CodeError {
    #[error("code must be {min}..={max} characters (got {len})")]
    InvalidLength { min: usize, max: usize, len: usize },
    #[error("code contains characters not allowed for this kind")]
    InvalidCharacter,
}

impl CodeKind {
    fn limits(self) -> (usize, usize) {
        match self {
            CodeKind::User => (2, 20),
            CodeKind::Item | CodeKind::Customer | CodeKind::Supplier | CodeKind::Mechanic => {
                (1, 20)
            }
            CodeKind::General => (1, 20),
        }
    }

    fn is_allowed(self, c: char) -> bool {
        match self {
            // F01-BR-001: A–Z, 0–9, `-`.
            CodeKind::User => c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-',
            // F04-BR-001: upper-case with spaces allowed.
            CodeKind::Item => {
                c.is_ascii_uppercase() || c.is_ascii_digit() || c == ' ' || c == '-' || c == '.'
            }
            // Party codes share the item rules but never carry spaces in practice.
            CodeKind::Customer | CodeKind::Supplier | CodeKind::Mechanic => {
                c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-' || c == '.'
            }
            CodeKind::General => {
                c.is_ascii_uppercase() || c.is_ascii_digit() || c == ' ' || c == '-' || c == '.'
            }
        }
    }
}

impl BusinessCode {
    /// Trim, upper-case, then validate length and character set.
    pub fn parse(kind: CodeKind, input: &str) -> Result<Self, CodeError> {
        let trimmed = input.trim().to_uppercase();
        let (min, max) = kind.limits();
        let len = trimmed.chars().count();
        if !(min..=max).contains(&len) {
            return Err(CodeError::InvalidLength { min, max, len });
        }
        if !trimmed.chars().all(|c| kind.is_allowed(c)) {
            return Err(CodeError::InvalidCharacter);
        }
        Ok(Self(trimmed))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Lower-cases and strips spaces and punctuation, for case/punctuation-insensitive
/// duplicate detection (F03-FR-005, F03-BR-001).
pub fn name_key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f01_br_001_user_code_charset_and_length() {
        assert_eq!(
            BusinessCode::parse(CodeKind::User, "AB").unwrap().as_str(),
            "AB"
        );
        // Lower-case input is normalised to upper-case.
        assert_eq!(
            BusinessCode::parse(CodeKind::User, "cashier1")
                .unwrap()
                .as_str(),
            "CASHIER1"
        );
        // Hyphen allowed, digits allowed.
        assert!(BusinessCode::parse(CodeKind::User, "A-1").is_ok());
        // Too short.
        assert!(BusinessCode::parse(CodeKind::User, "A").is_err());
        // Spaces are not allowed for user codes.
        assert_eq!(
            BusinessCode::parse(CodeKind::User, "A B"),
            Err(CodeError::InvalidCharacter)
        );
        // Too long (21 characters).
        assert!(BusinessCode::parse(CodeKind::User, &"A".repeat(21)).is_err());
    }

    #[test]
    fn f04_br_001_item_code_upper_case_with_spaces() {
        assert_eq!(
            BusinessCode::parse(CodeKind::Item, "mbrk ct100")
                .unwrap()
                .as_str(),
            "MBRK CT100"
        );
        assert_eq!(
            BusinessCode::parse(CodeKind::Item, "MCCO DI135 04")
                .unwrap()
                .as_str(),
            "MCCO DI135 04"
        );
        assert!(BusinessCode::parse(CodeKind::Item, "M").is_ok());
        assert!(BusinessCode::parse(CodeKind::Item, "").is_err());
    }

    #[test]
    fn f03_fr_005_duplicate_key_ignores_case_space_punct() {
        assert_eq!(name_key("Bajaj Genuine!"), name_key("BAJAJ genuine"));
        assert_eq!(name_key("A.B.C"), name_key("abc"));
        assert_eq!(name_key("Moto-Cross"), name_key("moto cross"));
        assert_ne!(name_key("Bajaj"), name_key("TVS"));
    }
}
