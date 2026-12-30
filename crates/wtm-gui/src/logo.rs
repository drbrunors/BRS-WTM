//! Identidade visual do BRS WTM: monitor, gráfico de barras e o monograma BRS.
//!
//! O desenho alimenta a janela e a bandeja. Os testes gravam
//! `assets/brswtm.ico`, `assets/logo.svg` e os PNGs usados no repositório.

const BG_TOP: [f32; 3] = [0.055, 0.310, 0.424];
const BG_BOTTOM: [f32; 3] = [0.031, 0.196, 0.275];
const CREAM: [f32; 3] = [0.957, 0.937, 0.894];
const TEAL: [f32; 3] = [0.169, 0.702, 0.659];
const GOLD: [f32; 3] = [0.878, 0.631, 0.024];
const CORAL: [f32; 3] = [0.886, 0.357, 0.271];
const SCREEN: [f32; 3] = [0.024, 0.145, 0.196];

/// Tamanhos gravados no `.ico` do produto.
#[cfg(test)]
pub const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn cover(d: f32, px: f32) -> f32 {
    (0.5 - d / px).clamp(0.0, 1.0)
}

fn rounded_rect(x: f32, y: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - (hw - r);
    let qy = (y - cy).abs() - (hh - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

fn rounded_square(x: f32, y: f32, r: f32) -> f32 {
    rounded_rect(x, y, 0.5, 0.5, 0.5, 0.5, r)
}

fn paint(color: &mut [f32; 3], sample: [f32; 3], distance: f32, px: f32) {
    let amount = cover(distance, px);
    if amount > 0.0 {
        *color = mix(*color, sample, amount);
    }
}

/// Distância aproximada de um traço de letra, em coordenadas 0..1.
fn stem(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, w: f32) -> f32 {
    let (px, py) = (x - x0, y - y0);
    let (bx, by) = (x1 - x0, y1 - y0);
    let h = ((px * bx + py * by) / (bx * bx + by * by).max(1e-6)).clamp(0.0, 1.0);
    ((px - bx * h).powi(2) + (py - by * h).powi(2)).sqrt() - w / 2.0
}

fn letter_b(x: f32, y: f32, left: f32, top: f32, w: f32, h: f32) -> f32 {
    let t = w * 0.22;
    let stem_d = rounded_rect(
        x,
        y,
        left + t * 0.55,
        top + h * 0.5,
        t * 0.55,
        h * 0.5,
        t * 0.25,
    );
    let bowl = |cy: f32, hh: f32| {
        let outer = rounded_rect(x, y, left + w * 0.52, cy, w * 0.46, hh, hh * 0.85);
        let inner = rounded_rect(x, y, left + w * 0.50, cy, w * 0.22, hh * 0.42, hh * 0.35);
        outer.max(-inner)
    };
    stem_d
        .min(bowl(top + h * 0.28, h * 0.26))
        .min(bowl(top + h * 0.72, h * 0.26))
}

fn letter_r(x: f32, y: f32, left: f32, top: f32, w: f32, h: f32) -> f32 {
    let t = w * 0.22;
    let stem_d = rounded_rect(
        x,
        y,
        left + t * 0.55,
        top + h * 0.5,
        t * 0.55,
        h * 0.5,
        t * 0.25,
    );
    let bowl_outer = rounded_rect(
        x,
        y,
        left + w * 0.50,
        top + h * 0.30,
        w * 0.46,
        h * 0.28,
        h * 0.22,
    );
    let bowl_inner = rounded_rect(
        x,
        y,
        left + w * 0.48,
        top + h * 0.30,
        w * 0.20,
        h * 0.12,
        h * 0.10,
    );
    let leg = stem(
        x,
        y,
        left + w * 0.42,
        top + h * 0.52,
        left + w * 0.92,
        top + h * 0.98,
        t * 0.95,
    );
    stem_d.min(bowl_outer.max(-bowl_inner)).min(leg)
}

fn letter_s(x: f32, y: f32, left: f32, top: f32, w: f32, h: f32) -> f32 {
    let t = h * 0.16;
    let top_bar = rounded_rect(
        x,
        y,
        left + w * 0.50,
        top + t * 0.7,
        w * 0.46,
        t * 0.55,
        t * 0.4,
    );
    let mid_bar = rounded_rect(
        x,
        y,
        left + w * 0.50,
        top + h * 0.50,
        w * 0.40,
        t * 0.50,
        t * 0.4,
    );
    let bot_bar = rounded_rect(
        x,
        y,
        left + w * 0.50,
        top + h - t * 0.7,
        w * 0.46,
        t * 0.55,
        t * 0.4,
    );
    let upper = rounded_rect(
        x,
        y,
        left + w * 0.28,
        top + h * 0.28,
        t * 0.55,
        h * 0.22,
        t * 0.35,
    );
    let lower = rounded_rect(
        x,
        y,
        left + w * 0.72,
        top + h * 0.72,
        t * 0.55,
        h * 0.22,
        t * 0.35,
    );
    top_bar.min(mid_bar).min(bot_bar).min(upper).min(lower)
}

fn bars(x: f32, y: f32, left: f32, bottom: f32, width: f32, height: f32) -> [(f32, [f32; 3]); 3] {
    let gap = width * 0.12;
    let bar_w = (width - gap * 2.0) / 3.0;
    let heights = [0.42, 0.68, 1.0];
    let colors = [TEAL, GOLD, CORAL];
    let mut out = [(0.0, TEAL); 3];
    for i in 0..3 {
        let cx = left + bar_w * 0.5 + i as f32 * (bar_w + gap);
        let bh = height * heights[i];
        out[i] = (
            rounded_rect(
                x,
                y,
                cx,
                bottom - bh * 0.5,
                bar_w * 0.5,
                bh * 0.5,
                bar_w * 0.28,
            ),
            colors[i],
        );
    }
    out
}

/// RGBA do ícone em `size` x `size`. Abaixo de 48 px o desenho vira o
/// monograma B com o gráfico, para continuar legível em 16x16.
pub fn rgba(size: u32) -> Vec<u8> {
    let px = 1.0 / size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let compact = size < 48;
    for row in 0..size {
        for col in 0..size {
            let x = (col as f32 + 0.5) * px;
            let y = (row as f32 + 0.5) * px;
            let tile = cover(rounded_square(x, y, 0.22), px);
            let mut color = mix(BG_TOP, BG_BOTTOM, y);

            if compact {
                paint(
                    &mut color,
                    CREAM,
                    letter_b(x, y, 0.10, 0.16, 0.46, 0.68),
                    px,
                );
                for (distance, sample) in bars(x, y, 0.58, 0.82, 0.32, 0.52) {
                    paint(&mut color, sample, distance, px);
                }
            } else {
                let frame = rounded_rect(x, y, 0.50, 0.40, 0.36, 0.26, 0.06);
                let screen = rounded_rect(x, y, 0.50, 0.39, 0.30, 0.20, 0.04);
                paint(&mut color, CREAM, frame, px);
                paint(&mut color, SCREEN, screen, px);
                let stand = rounded_rect(x, y, 0.50, 0.70, 0.07, 0.035, 0.015);
                let base = rounded_rect(x, y, 0.50, 0.745, 0.16, 0.018, 0.012);
                paint(&mut color, CREAM, stand.min(base), px);
                for (distance, sample) in bars(x, y, 0.28, 0.55, 0.44, 0.28) {
                    paint(&mut color, sample, distance, px);
                }
                paint(
                    &mut color,
                    CREAM,
                    letter_b(x, y, 0.16, 0.80, 0.18, 0.14),
                    px,
                );
                paint(
                    &mut color,
                    CREAM,
                    letter_r(x, y, 0.40, 0.80, 0.18, 0.14),
                    px,
                );
                paint(
                    &mut color,
                    CREAM,
                    letter_s(x, y, 0.64, 0.80, 0.18, 0.14),
                    px,
                );
            }

            out.extend(color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
            out.push((tile * 255.0).round() as u8);
        }
    }
    out
}

#[cfg(test)]
fn bmp(size: u32) -> Vec<u8> {
    let rgba = rgba(size);
    let mask_row = size.div_ceil(32) * 4;
    let mut out = Vec::new();
    out.extend(40u32.to_le_bytes());
    out.extend((size as i32).to_le_bytes());
    out.extend((size as i32 * 2).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend([0u8; 24]);
    for row in (0..size).rev() {
        for col in 0..size {
            let i = ((row * size + col) * 4) as usize;
            out.extend([rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    out.extend(std::iter::repeat_n(0u8, (mask_row * size) as usize));
    out
}

/// `.ico` com os tamanhos 16, 24, 32, 48, 64, 128 e 256.
#[cfg(test)]
pub fn ico() -> Vec<u8> {
    let images: Vec<Vec<u8>> = ICO_SIZES.iter().map(|&s| bmp(s)).collect();
    let mut out = Vec::new();
    out.extend(0u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend((ICO_SIZES.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * ICO_SIZES.len() as u32;
    for (s, img) in ICO_SIZES.iter().zip(&images) {
        let dim = if *s >= 256 { 0 } else { *s as u8 };
        out.extend([dim, dim, 0, 0]);
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend((img.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        out.extend(img);
    }
    out
}

#[cfg(test)]
fn hex(c: [f32; 3]) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (c[0] * 255.0).round() as u8,
        (c[1] * 255.0).round() as u8,
        (c[2] * 255.0).round() as u8
    )
}

/// SVG fonte do ícone, no desenho completo usado a partir de 48 px.
#[cfg(test)]
pub fn svg() -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256" role="img" aria-label="BRS WTM">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="{bg_top}"/>
      <stop offset="1" stop-color="{bg_bottom}"/>
    </linearGradient>
  </defs>
  <rect width="256" height="256" rx="56" fill="url(#bg)"/>
  <rect x="36" y="36" width="184" height="132" rx="16" fill="{cream}"/>
  <rect x="50" y="48" width="156" height="104" rx="10" fill="{screen}"/>
  <rect x="118" y="168" width="20" height="16" rx="3" fill="{cream}"/>
  <rect x="86" y="184" width="84" height="10" rx="4" fill="{cream}"/>
  <rect x="72" y="96" width="28" height="40" rx="6" fill="{teal}"/>
  <rect x="114" y="72" width="28" height="64" rx="6" fill="{gold}"/>
  <rect x="156" y="52" width="28" height="84" rx="6" fill="{coral}"/>
  <text x="128" y="232" text-anchor="middle" font-family="Segoe UI, Arial, sans-serif" font-size="36" font-weight="700" fill="{cream}">BRS</text>
</svg>
"##,
        bg_top = hex(BG_TOP),
        bg_bottom = hex(BG_BOTTOM),
        cream = hex(CREAM),
        screen = hex(SCREEN),
        teal = hex(TEAL),
        gold = hex(GOLD),
        coral = hex(CORAL),
    )
}

#[cfg(test)]
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(kind);
    out.extend(data);
    let mut crc_src = Vec::with_capacity(4 + data.len());
    crc_src.extend(kind);
    crc_src.extend(data);
    out.extend(crc32(&crc_src).to_be_bytes());
    out
}

/// PNG RGBA sem compressão, suficiente para os ícones do repositório.
#[cfg(test)]
pub fn png(size: u32) -> Vec<u8> {
    let rgba = rgba(size);
    let mut raw = Vec::with_capacity(((size * 4 + 1) * size) as usize);
    for row in 0..size {
        raw.push(0);
        let start = (row * size * 4) as usize;
        raw.extend_from_slice(&rgba[start..start + (size * 4) as usize]);
    }
    let mut zlib = vec![0x78, 0x01];
    let mut offset = 0;
    while offset < raw.len() {
        let end = (offset + 65535).min(raw.len());
        let block = &raw[offset..end];
        let last = end == raw.len();
        zlib.push(u8::from(last));
        let len = block.len() as u16;
        zlib.extend(len.to_le_bytes());
        zlib.extend((!len).to_le_bytes());
        zlib.extend(block);
        offset = end;
    }
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    zlib.extend(((b << 16) | a).to_be_bytes());

    let mut ihdr = Vec::new();
    ihdr.extend(size.to_be_bytes());
    ihdr.extend(size.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);

    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &zlib));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// Nome do PNG versionado para um tamanho.
#[cfg(test)]
pub fn png_name(size: u32) -> String {
    format!("brswtm-{size}.png")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(img: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2], img[i + 3]]
    }

    #[test]
    fn draws_a_monitor_chart_and_monogram() {
        let s = 64;
        let img = rgba(s);
        assert_eq!(img.len(), (s * s * 4) as usize);
        assert_eq!(pixel(&img, s, 0, 0)[3], 0);
        assert_eq!(pixel(&img, s, 32, 20)[3], 255);
        let cream = img
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 200 && p[0] > 220 && p[1] > 210 && p[2] > 190);
        let gold = img
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 200 && p[0] > 180 && p[1] > 120 && p[1] < 190 && p[2] < 80);
        assert!(cream, "cream monitor missing");
        assert!(gold, "gold chart bar missing");

        let small = rgba(16);
        assert_eq!(pixel(&small, 16, 0, 0)[3], 0);
        assert!(
            small
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 200 && p[0] > 220 && p[1] > 210),
            "16 px monogram missing"
        );
    }

    #[test]
    fn ico_has_every_requested_size() {
        let ico = ico();
        assert_eq!(&ico[0..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 7);
        assert_eq!(ico[6], 16);
        assert_eq!(ico[6 + 16 * 6], 0);
    }

    #[test]
    fn executable_embeds_the_product_icon() {
        let path = std::env::current_exe().unwrap();
        let icon = wtm_core::small_icon(&path.to_string_lossy()).expect("executable icon resource");
        assert!(
            icon.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 128 && p[0] > 200 && p[1] > 190 && p[2] > 170),
            "product cream missing"
        );
        assert!(
            icon.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 128 && p[2] > p[0] && p[1] > 40 && p[0] < 80),
            "product teal missing"
        );
    }

    #[test]
    fn committed_assets_are_up_to_date() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
        assert!(
            std::fs::read(format!("{root}/brswtm.ico")).unwrap() == ico(),
            "Regenerate the multi-size icon with the write_assets test"
        );
        assert_eq!(
            std::fs::read_to_string(format!("{root}/logo.svg")).unwrap(),
            svg()
        );
        for size in ICO_SIZES {
            assert_eq!(
                std::fs::read(format!("{root}/{}", png_name(size))).unwrap(),
                png(size),
                "PNG {size} is stale"
            );
        }
    }

    #[test]
    #[ignore = "regenerates the committed assets"]
    fn write_assets() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(format!("{root}/brswtm.ico"), ico()).unwrap();
        std::fs::write(format!("{root}/logo.svg"), svg()).unwrap();
        for size in ICO_SIZES {
            std::fs::write(format!("{root}/{}", png_name(size)), png(size)).unwrap();
        }
    }
}
