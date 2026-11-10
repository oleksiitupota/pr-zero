//! Paints the count onto the tray icon, for systems whose tray shows no text next to it.

/// Glyphs on a 3×5 grid, one row per item, the left pixel in the highest bit.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];
const PLUS: [u8; 5] = [0b000, 0b010, 0b111, 0b010, 0b000];
const GLYPH_WIDTH: usize = 3;
const GLYPH_HEIGHT: usize = 5;
const MAX_DIGIT: u32 = 9;
const BADGE: [u8; 4] = [0xd9, 0x2d, 0x20, 0xff];
const INK: [u8; 4] = [0xff, 0xff, 0xff, 0xff];

/// The icon's pixels with a count in the lower right corner; unchanged at zero.
pub fn with_count(rgba: &[u8], width: usize, height: usize, count: u32) -> Vec<u8> {
    let mut pixels = rgba.to_vec();
    if count == 0 || width == 0 || pixels.len() != width * height * 4 {
        return pixels;
    }
    let glyphs: Vec<[u8; 5]> = match usize::try_from(count) {
        Ok(digit) if count <= MAX_DIGIT => vec![DIGITS[digit]],
        _ => vec![DIGITS[9], PLUS],
    };
    // The badge covers the lower right part of the icon, whatever its size.
    let radius = width.min(height) * 9 / 32;
    let (center_x, center_y) = (width - radius - 1, height - radius - 1);
    let mut put = |x: usize, y: usize, color: [u8; 4]| {
        if x < width && y < height {
            let at = (y * width + x) * 4;
            pixels[at..at + 4].copy_from_slice(&color);
        }
    };
    for y in center_y - radius..=center_y + radius {
        for x in center_x - radius..=center_x + radius {
            let (dx, dy) = (x.abs_diff(center_x), y.abs_diff(center_y));
            if dx * dx + dy * dy <= radius * radius {
                put(x, y, BADGE);
            }
        }
    }
    let scale = (radius * 2 / (GLYPH_HEIGHT + 2)).max(1);
    let gap = scale.min(glyphs.len() - 1);
    let text_width = glyphs.len() * GLYPH_WIDTH * scale + gap;
    let left = center_x.saturating_sub(text_width / 2);
    let top = center_y.saturating_sub(GLYPH_HEIGHT * scale / 2);
    for (index, glyph) in glyphs.iter().enumerate() {
        let glyph_left = left + index * (GLYPH_WIDTH * scale + gap);
        for (row, bits) in glyph.iter().enumerate() {
            for column in 0..GLYPH_WIDTH {
                if bits & (1 << (GLYPH_WIDTH - 1 - column)) == 0 {
                    continue;
                }
                for offset in 0..scale * scale {
                    let x = glyph_left + column * scale + offset % scale;
                    let y = top + row * scale + offset / scale;
                    put(x, y, INK);
                }
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 32;

    fn blank() -> Vec<u8> {
        vec![0; SIZE * SIZE * 4]
    }

    fn count_of(pixels: &[u8], color: [u8; 4]) -> usize {
        pixels.chunks(4).filter(|pixel| *pixel == color).count()
    }

    #[test]
    fn zero_and_malformed_icons_stay_as_they_are() {
        assert_eq!(with_count(&blank(), SIZE, SIZE, 0), blank());
        assert_eq!(with_count(&[1, 2, 3], SIZE, SIZE, 4), vec![1, 2, 3]);
    }

    #[test]
    fn draws_a_badge_with_the_number_in_the_corner() {
        let one = with_count(&blank(), SIZE, SIZE, 1);
        let eight = with_count(&blank(), SIZE, SIZE, 8);
        let many = with_count(&blank(), SIZE, SIZE, 42);
        assert!(count_of(&one, BADGE) > 150, "a visible disc");
        assert!(
            count_of(&eight, INK) > count_of(&one, INK),
            "8 has more ink than 1"
        );
        assert_eq!(
            many,
            with_count(&blank(), SIZE, SIZE, 10),
            "everything above 9 reads 9+"
        );
        assert_ne!(many, with_count(&blank(), SIZE, SIZE, 9));
        // The upper left quarter, where the icon's own shape is, is never touched.
        for y in 0..SIZE / 3 {
            for x in 0..SIZE / 3 {
                let at = (y * SIZE + x) * 4;
                assert_eq!(&many[at..at + 4], &[0, 0, 0, 0]);
            }
        }
    }

    #[test]
    fn works_on_larger_icons_too() {
        let big = with_count(&vec![0; 64 * 64 * 4], 64, 64, 7);
        assert!(count_of(&big, BADGE) > 600);
        assert!(count_of(&big, INK) > 20);
    }
}
