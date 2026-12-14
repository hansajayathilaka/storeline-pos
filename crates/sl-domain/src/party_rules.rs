/// F10-FR-001: customer code = first letter of the name + 4-digit sequence,
/// e.g. `A0001`. The user may edit it afterwards.
pub fn customer_code(first_letter: char, sequence: u32) -> String {
    let letter = first_letter.to_ascii_uppercase();
    format!("{}{:04}", letter, sequence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f10_fr_001_customer_code_letter_plus_4_digits() {
        assert_eq!(customer_code('A', 1), "A0001");
        assert_eq!(customer_code('a', 1), "A0001");
        assert_eq!(customer_code('Z', 42), "Z0042");
        assert_eq!(customer_code('L', 9999), "L9999");
        assert_eq!(customer_code('M', 10000), "M10000");
    }
}
