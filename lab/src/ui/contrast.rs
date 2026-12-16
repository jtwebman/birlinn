use super::*;

fn luminance(hex: &str) -> f64 {
    let linear = |offset| {
        let channel = f64::from(u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap()) / 255.;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(1) + 0.7152 * linear(3) + 0.0722 * linear(5)
}

#[test]
fn text_and_control_contrast() {
    for (foreground, background, minimum) in [
        (INK, PAPER, 4.5),
        (DIM, WHITE, 4.5),
        (DIM, PAPER, 4.5),
        (WHITE, TEAL, 4.5),
        (NAVY, MINT, 4.5),
        (TEAL, LIGHT, 4.5),
        (RED, WHITE, 4.5),
        (MINT, TEAL, 4.5),
        (FOCUS, WHITE, 3.),
        (FOCUS, PAPER, 3.),
        (WHITE, NAVY, 3.),
        (FIELD_EDGE, PAPER, 3.),
        (FIELD_EDGE, WHITE, 3.),
    ] {
        let a = luminance(foreground);
        let b = luminance(background);
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(
            ratio >= minimum,
            "{foreground} against {background}: {ratio}"
        );
    }
}
