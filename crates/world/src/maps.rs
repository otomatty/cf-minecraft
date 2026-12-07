//! Display palette for the filled map pixel format.

pub const MAP_COLORS: [[u8; 3]; 32] = [
    [0, 0, 0],
    [109, 153, 48],
    [56, 112, 40],
    [54, 96, 200],
    [218, 206, 160],
    [120, 120, 120],
    [140, 100, 70],
    [150, 118, 72],
    [248, 252, 252],
    [150, 170, 250],
    [210, 90, 20],
    [160, 166, 180],
    [190, 100, 40],
    [30, 30, 34],
    [200, 200, 210],
    [150, 60, 50],
    [236, 236, 236],
    [226, 120, 30],
    [180, 70, 170],
    [90, 170, 220],
    [240, 200, 50],
    [120, 190, 30],
    [236, 140, 170],
    [76, 76, 80],
    [150, 150, 146],
    [30, 136, 146],
    [120, 46, 170],
    [50, 60, 160],
    [110, 74, 44],
    [80, 106, 30],
    [160, 40, 36],
    [30, 30, 34],
];

/// Unsurveyed pixels and unused color numbers are transparent.
pub fn map_pixel_rgba(value: u8) -> [u8; 4] {
    let color = usize::from(value >> 2);
    if color == 0 || color >= MAP_COLORS.len() {
        return [0; 4];
    }
    let shade = [135, 180, 220, 255][usize::from(value & 3)];
    let [r, g, b] = MAP_COLORS[color].map(|channel| (u16::from(channel) * shade / 255) as u8);
    [r, g, b, 255]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_colors_match_the_documented_palette() {
        // FNV-1a of the documented RGB bytes in color-number order (including 0).
        let hash = MAP_COLORS
            .iter()
            .flatten()
            .fold(0x811c9dc5u32, |hash, &channel| {
                (hash ^ u32::from(channel)).wrapping_mul(0x01000193)
            });
        assert_eq!(hash, 0x23512b4b);
    }

    #[test]
    fn pixel_values_apply_the_shade_and_preserve_transparency() {
        for value in (0..4).chain(128..=255) {
            assert_eq!(map_pixel_rgba(value), [0, 0, 0, 0]);
        }
        assert_eq!(map_pixel_rgba(4), [57, 81, 25, 255]);
        assert_eq!(map_pixel_rgba(5), [76, 108, 33, 255]);
        assert_eq!(map_pixel_rgba(6), [94, 132, 41, 255]);
        assert_eq!(map_pixel_rgba(7), [109, 153, 48, 255]);
        assert_eq!(map_pixel_rgba(127), [30, 30, 34, 255]);
    }
}
