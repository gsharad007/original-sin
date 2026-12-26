//! An address as a square a phone's camera reads.

use qrcodegen::{QrCode, QrCodeEcc};

/// The square for this text, row by row, dark where true. Empty if the text
/// is too long for one.
#[must_use]
pub fn square(text: &str) -> Vec<Vec<bool>> {
    let Ok(code) = QrCode::encode_text(text, QrCodeEcc::Medium) else { return Vec::new() };
    (0..code.size()).map(|y| (0..code.size()).map(|x| code.get_module(x, y)).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_becomes_a_square_with_its_three_corners() {
        let square = square("http://192.168.1.7:8420/?code=abcdefgh");
        let side = square.len();
        assert!(side >= 21 && square.iter().all(|row| row.len() == side));
        let corner = |x: usize, y: usize| square[y][x] && !square[y + 1][x + 1];
        assert!(corner(0, 0) && square[0][side - 1] && square[side - 1][0]);
        assert!(!corner(side - 7, side - 7) || side > 21, "no fourth corner");
    }

    #[test]
    fn text_too_long_for_a_square_gives_none() {
        assert_eq!(square(&"x".repeat(9000)), Vec::<Vec<bool>>::new());
    }
}
