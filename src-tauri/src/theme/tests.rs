use super::{Color, DARK, LIGHT};

const STYLES: &str = include_str!("../../../frontend/src/styles.css");

fn hex(Color(r, g, b, _): Color) -> String {
    format!("--background: #{r:02x}{g:02x}{b:02x};")
}

#[test]
fn window_colours_match_the_page_background() {
    for color in [LIGHT, DARK] {
        let line = hex(color);
        assert!(STYLES.contains(&line), "styles.css lacks `{line}`");
    }
}
