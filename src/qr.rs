//! Native Rust QR Code SVG renderer styled with Obsidian & Copper palette.

use qrcode::{Color, EcLevel, QrCode};

pub fn render_qr_svg(text: &str) -> Result<String, String> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::L)
        .map_err(|e| format!("QR encoding failed: {e}"))?;
    let width = code.width();
    let quiet = 3usize;
    let view = width + quiet * 2;
    let mut svg = String::with_capacity(width * width * 24);
    svg.push_str(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {view} {view}" shape-rendering="crispEdges" role="img" aria-label="QR Code"><rect width="{view}" height="{view}" rx="1.2" fill="#FAF8F5"/><g fill="#1C1917">"##
    ));

    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == Color::Dark {
                svg.push_str(&format!(
                    r#"<rect x="{}" y="{}" width="1" height="1"/>"#,
                    x + quiet,
                    y + quiet
                ));
            }
        }
    }
    svg.push_str("</g></svg>");
    Ok(svg)
}
