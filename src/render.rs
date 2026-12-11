//! 色キー透過のウィンドウは透明部分がマウスも素通りさせてしまい、文字の上でしか反応しない。
//! 画素ごとのアルファを持つ layered ウィンドウ (UpdateLayeredWindow) に Direct2D で描き、
//! 背景はアルファ 1/255 で塗る。見た目は透明のまま、全面でマウスを受け取れる。

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use crate::ansi::Style;
use crate::image::Image;
use std::collections::HashMap;

const DEFAULT_FAMILY: &str = "Segoe UI";
const MONOSPACE_FAMILY: &str = "Consolas";
const FONT_PX_AT_96DPI: f32 = 13.0;
/// `size=` is in macOS points, relative to the 14 pt macOS menu bar font.
const MAC_MENU_BAR_PT: f32 = 14.0;
const SIZE_RATIO_RANGE: (f32, f32) = (0.5, 1.5);
pub const PAD_PX_AT_96DPI: f32 = 10.0;
const HOVER_INSET_Y_PX_AT_96DPI: f32 = 4.0;
const HOVER_RADIUS_PX_AT_96DPI: f32 = 4.0;
const IMAGE_GAP_PX_AT_96DPI: f32 = 4.0;
const MEASURE_CACHE_LIMIT: usize = 512;

/// Everything that shapes text: `font=`, `size=` and ANSI styles.
#[derive(Clone, Copy, Default)]
pub struct Font<'a> {
    pub family: Option<&'a str>,
    pub size_pt: Option<f32>,
    pub styles: &'a [Style],
}

fn range(s: &Style) -> DWRITE_TEXT_RANGE {
    DWRITE_TEXT_RANGE { startPosition: s.start, length: s.len }
}

/// Weight, slant and lines change the width, so they go on every layout, measured or drawn.
pub fn apply_shape(layout: &IDWriteTextLayout, styles: &[Style]) {
    for s in styles {
        unsafe {
            if s.bold {
                let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range(s));
            }
            if s.italic {
                let _ = layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range(s));
            }
            if s.underline {
                let _ = layout.SetUnderline(true, range(s));
            }
            if s.strike {
                let _ = layout.SetStrikethrough(true, range(s));
            }
        }
    }
}

/// DirectWrite draws no backgrounds, so ANSI backgrounds are filled under the text's ranges first.
pub fn fill_backgrounds(layout: &IDWriteTextLayout, rt: &ID2D1RenderTarget, origin: windows_numerics::Vector2, styles: &[Style]) {
    for s in styles {
        let Some((r, g, b)) = s.bg else { continue };
        unsafe {
            let mut count = 0u32;
            let _ = layout.HitTestTextRange(s.start, s.len, origin.x, origin.y, None, &mut count);
            let mut boxes = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
            if count == 0 || layout.HitTestTextRange(s.start, s.len, origin.x, origin.y, Some(&mut boxes), &mut count).is_err() {
                continue;
            }
            let Ok(brush) = rt.CreateSolidColorBrush(&rgba(r, g, b, 1.0), None) else { continue };
            for m in &boxes[..count as usize] {
                let rect = D2D_RECT_F { left: m.left, top: m.top, right: m.left + m.width, bottom: m.top + m.height };
                rt.FillRectangle(&rect, &brush);
            }
        }
    }
}

pub fn apply_colors(layout: &IDWriteTextLayout, rt: &ID2D1RenderTarget, styles: &[Style]) {
    for s in styles {
        let Some((r, g, b)) = s.fg else { continue };
        unsafe {
            if let Ok(brush) = rt.CreateSolidColorBrush(&rgba(r, g, b, 1.0), None) {
                let _ = layout.SetDrawingEffect(&brush, range(s));
            }
        }
    }
}

pub fn size_ratio(size_pt: Option<f32>) -> f32 {
    size_pt.map_or(1.0, |s| (s / MAC_MENU_BAR_PT).clamp(SIZE_RATIO_RANGE.0, SIZE_RATIO_RANGE.1))
}

pub fn font_px(size_pt: Option<f32>, scale: f32) -> f32 {
    FONT_PX_AT_96DPI * size_ratio(size_pt) * scale
}

pub fn system_has_family(dw: &IDWriteFactory, family: &str) -> bool {
    let mut fonts = None;
    unsafe {
        let _ = dw.GetSystemFontCollection(&mut fonts, false);
    }
    let Some(fonts) = fonts else { return false };
    let (mut index, mut exists) = (0, BOOL(0));
    unsafe { fonts.FindFamilyName(&HSTRING::from(family), &mut index, &mut exists).is_ok() && exists.as_bool() }
}

/// Plugins name macOS fonts (Menlo, Monaco, SF Mono, Helvetica) that Windows doesn't have.
pub fn family_for<'a>(requested: Option<&'a str>, mut installed: impl FnMut(&str) -> bool) -> &'a str {
    match requested {
        None => DEFAULT_FAMILY,
        Some(f) if installed(f) => f,
        Some(f) if ["mono", "menlo", "monaco", "courier", "consol"].iter().any(|m| f.to_ascii_lowercase().contains(m)) => {
            MONOSPACE_FAMILY
        }
        Some(_) => DEFAULT_FAMILY,
    }
}

pub fn content_width(text_px: f32, image: Option<&Image>, scale: f32) -> f32 {
    match image {
        None => text_px,
        Some(i) if text_px == 0.0 => i.w as f32,
        Some(i) => i.w as f32 + IMAGE_GAP_PX_AT_96DPI * scale + text_px,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Bg {
    None,
    Hover,
    Pressed,
}

pub struct Cell<'a> {
    pub text: &'a str,
    pub font: Font<'a>,
    pub image: Option<&'a Image>,
    pub color: (u8, u8, u8),
    pub x0: f32,
    pub x1: f32,
    pub bg: Bg,
}

pub struct Renderer {
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    formats: HashMap<(String, u32), IDWriteTextFormat>,
    measured: HashMap<u64, f32>,
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a }
}

impl Renderer {
    pub fn new() -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self { d2d, dw, formats: HashMap::new(), measured: HashMap::new() })
        }
    }

    fn format(&mut self, font: Font, scale: f32) -> Result<IDWriteTextFormat> {
        let px = font_px(font.size_pt, scale);
        let family = family_for(font.family, |f| system_has_family(&self.dw, f)).to_string();
        let key = (family, px.to_bits());
        if let Some(f) = self.formats.get(&key) {
            return Ok(f.clone());
        }
        let f = unsafe {
            let f = self.dw.CreateTextFormat(
                &HSTRING::from(key.0.as_str()),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                px,
                w!(""),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f
        };
        self.formats.insert(key, f.clone());
        Ok(f)
    }

    fn layout(&mut self, text: &str, font: Font, w: f32, h: f32, scale: f32) -> Result<IDWriteTextLayout> {
        let f = self.format(font, scale)?;
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe { self.dw.CreateTextLayout(&wide, &f, w, h)? };
        apply_shape(&layout, font.styles);
        Ok(layout)
    }

    /// Cached: the bar re-measures every item on every tick, and laying text out is the costly part.
    pub fn measure_px(&mut self, text: &str, font: Font, scale: f32) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (text, font.family, font.size_pt.map(f32::to_bits), font.styles, scale.to_bits()).hash(&mut h);
        let key = h.finish();
        if let Some(&w) = self.measured.get(&key) {
            return w;
        }
        let w = self
            .layout(text, font, 10_000.0, 100.0, scale)
            .and_then(|l| unsafe {
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m)?;
                Ok(m.widthIncludingTrailingWhitespace)
            })
            .unwrap_or(text.chars().count() as f32 * 7.0 * scale);
        if self.measured.len() >= MEASURE_CACHE_LIMIT {
            self.measured.clear();
        }
        self.measured.insert(key, w);
        w
    }

    pub fn draw_and_place(
        &mut self,
        hwnd: HWND,
        pos: (i32, i32),
        size: (i32, i32),
        cells: &[Cell],
        dark: bool,
        scale: f32,
    ) -> Result<()> {
        let (w, h) = (size.0.max(1), size.1.max(1));
        unsafe {
            let mem = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // トップダウン
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old = SelectObject(mem, bmp.into());

            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = self.d2d.CreateDCRenderTarget(&props)?;
            rt.BindDC(mem, &RECT { left: 0, top: 0, right: w, bottom: h })?;
            // 透明背景に ClearType は使えない (色付きの縁が出る) のでグレースケールにする
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 / 255.0 }));

            let (fg_hover, fg_pressed) = if dark {
                (rgba(255, 255, 255, 0.09), rgba(255, 255, 255, 0.055))
            } else {
                (rgba(0, 0, 0, 0.07), rgba(0, 0, 0, 0.045))
            };
            for c in cells {
                let fill = match c.bg {
                    Bg::None => None,
                    Bg::Hover => Some(fg_hover),
                    Bg::Pressed => Some(fg_pressed),
                };
                if let Some(color) = fill {
                    let brush = rt.CreateSolidColorBrush(&color, None)?;
                    let inset = HOVER_INSET_Y_PX_AT_96DPI * scale;
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: c.x0 + 1.0, top: inset, right: c.x1 - 1.0, bottom: h as f32 - inset },
                        radiusX: HOVER_RADIUS_PX_AT_96DPI * scale,
                        radiusY: HOVER_RADIUS_PX_AT_96DPI * scale,
                    };
                    rt.FillRoundedRectangle(&rr, &brush);
                }
                let (mut text_x0, mut text_x1) = (c.x0, c.x1);
                if let Some(img) = c.image {
                    let text_px = self.measure_px(c.text, c.font, scale);
                    let left = ((c.x0 + c.x1 - content_width(text_px, Some(img), scale)) / 2.0).round();
                    let top = ((h as f32 - img.h as f32) / 2.0).round();
                    let props = D2D1_BITMAP_PROPERTIES {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                    };
                    let bmp = rt.CreateBitmap(
                        D2D_SIZE_U { width: img.w, height: img.h },
                        Some(img.premultiplied_bgra.as_ptr() as *const _),
                        img.w * 4,
                        &props,
                    )?;
                    let dest = D2D_RECT_F { left, top, right: left + img.w as f32, bottom: top + img.h as f32 };
                    rt.DrawBitmap(&bmp, Some(&dest), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                    if text_px == 0.0 {
                        continue;
                    }
                    text_x0 = left + img.w as f32 + IMAGE_GAP_PX_AT_96DPI * scale;
                    text_x1 = text_x0 + text_px;
                }
                let layout = self.layout(c.text, c.font, text_x1 - text_x0, h as f32, scale)?;
                apply_colors(&layout, &rt, c.font.styles);
                fill_backgrounds(&layout, &rt, windows_numerics::Vector2 { x: text_x0, y: 0.0 }, c.font.styles);
                let brush = rt.CreateSolidColorBrush(&rgba(c.color.0, c.color.1, c.color.2, 1.0), None)?;
                rt.DrawTextLayout(
                    windows_numerics::Vector2 { x: text_x0, y: 0.0 },
                    &layout,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
            }
            rt.EndDraw(None, None)?;

            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let res = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&POINT { x: pos.0, y: pos.1 }),
                Some(&SIZE { cx: w, cy: h }),
                Some(mem),
                Some(&POINT { x: 0, y: 0 }),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            res
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_is_relative_to_the_mac_menu_bar_and_bounded() {
        assert_eq!(font_px(None, 1.0), FONT_PX_AT_96DPI);
        assert_eq!(font_px(Some(14.0), 1.5), FONT_PX_AT_96DPI * 1.5);
        assert_eq!(font_px(Some(7.0), 1.0), FONT_PX_AT_96DPI * 0.5);
        assert_eq!(font_px(Some(80.0), 1.0), FONT_PX_AT_96DPI * 1.5);
    }

    #[test]
    fn mac_only_fonts_fall_back_by_kind() {
        let installed = |f: &str| f == "Courier New";
        assert_eq!(family_for(None, installed), DEFAULT_FAMILY);
        assert_eq!(family_for(Some("Courier New"), installed), "Courier New");
        assert_eq!(family_for(Some("Menlo"), installed), MONOSPACE_FAMILY);
        assert_eq!(family_for(Some("SF Mono"), installed), MONOSPACE_FAMILY);
        assert_eq!(family_for(Some("HelveticaNeue-Light"), installed), DEFAULT_FAMILY);
    }
}
