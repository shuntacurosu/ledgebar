//! GDI menus draw emoji in one color and ignore `color=`, so every item is owner-drawn with
//! DirectWrite. Sizes and dark colors copy the native Windows 11 menu at 100 %. An owner-drawn menu
//! loses the dark theme and gets the classic frame (items 3 px closer to the edge), so background
//! and separators are ours too, and offsets add those 3 px. The frame's 1 px border stays light:
//! win32k draws it, and neither a subclass nor DWMWA_BORDER_COLOR reaches it.

use crate::image::Image;
use crate::render;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::Vector2;

const ROW_PX_AT_96DPI: f32 = 22.0;
const TEXT_LEFT_PX_AT_96DPI: f32 = 36.0;
const ICON_LEFT_PX_AT_96DPI: f32 = 6.0;
const HOVER_INSET_X_PX_AT_96DPI: f32 = 3.0;
/// The native row is 22 px for a 16 px line, so taller text keeps 3 px above and below.
const ROW_PAD_Y_PX_AT_96DPI: f32 = 6.0;
const SEPARATOR_PX_AT_96DPI: f32 = 9.0;
const SEPARATOR_INSET_PX_AT_96DPI: f32 = 6.0;
const RIGHT_PAD_PX_AT_96DPI: f32 = 32.0;
const HOVER_RADIUS_PX_AT_96DPI: f32 = 4.0;
const DARK: Palette = Palette {
    bg: (44, 44, 44),
    separator: (62, 62, 62),
    text: (255, 255, 255),
    disabled: (109, 109, 109),
    hover: (255, 255, 255, 0.043),
};
const LIGHT: Palette = Palette {
    bg: (249, 249, 249),
    separator: (229, 229, 229),
    text: (0, 0, 0),
    disabled: (160, 160, 160),
    hover: (0, 0, 0, 0.04),
};

struct Palette {
    bg: (u8, u8, u8),
    separator: (u8, u8, u8),
    text: (u8, u8, u8),
    disabled: (u8, u8, u8),
    hover: (u8, u8, u8, f32),
}

#[derive(Clone, Copy)]
pub struct Style {
    pub scale: f32,
    pub dark: bool,
}

impl Style {
    fn palette(&self) -> &'static Palette {
        if self.dark { &DARK } else { &LIGHT }
    }

    pub fn background(&self) -> COLORREF {
        colorref(self.palette().bg)
    }
}

fn colorref((r, g, b): (u8, u8, u8)) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

#[derive(Default)]
pub struct Row {
    pub separator: bool,
    pub text: String,
    pub color: Option<(u8, u8, u8)>,
    pub image: Option<Image>,
    pub family: Option<String>,
    pub size_pt: Option<f32>,
    pub styles: Vec<crate::ansi::Style>,
    pub submenu: bool,
    pub disabled: bool,
    /// xbar's `alternate=true`: shown instead while Alt (the Mac's Option) is held.
    pub alternate: Option<Box<Row>>,
}

struct Painter {
    style: Style,
    rows: Vec<Row>,
    dw: IDWriteFactory,
    rt: ID2D1DCRenderTarget,
    menu_family: String,
    menu_px: f32,
    formats: RefCell<HashMap<(String, u32), IDWriteTextFormat>>,
}

thread_local! {
    static PAINTER: RefCell<Option<Painter>> = const { RefCell::new(None) };
    static ALT_HELD: Cell<bool> = const { Cell::new(false) };
}

pub fn alt_held() -> bool {
    ALT_HELD.with(Cell::get)
}

/// Returns whether the state changed, so the caller knows to repaint the open menus.
pub fn set_alt_held(held: bool) -> bool {
    ALT_HELD.with(|a| a.replace(held) != held)
}

fn color(c: (u8, u8, u8), a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0 as f32 / 255.0, g: c.1 as f32 / 255.0, b: c.2 as f32 / 255.0, a }
}

fn menu_font(scale: f32) -> (HSTRING, f32) {
    let mut ncm = NONCLIENTMETRICSW { cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    let dpi = (96.0 * scale).round() as u32;
    let ok = unsafe {
        SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, ncm.cbSize, Some(&mut ncm as *mut _ as *mut _), 0, dpi)
    };
    let face = &ncm.lfMenuFont.lfFaceName;
    let len = face.iter().position(|&c| c == 0).unwrap_or(face.len());
    match ok {
        Ok(()) if len > 0 && ncm.lfMenuFont.lfHeight != 0 => {
            (HSTRING::from_wide(&face[..len]), ncm.lfMenuFont.lfHeight.unsigned_abs() as f32)
        }
        _ => (HSTRING::from("Segoe UI"), 12.0 * scale),
    }
}

impl Painter {
    fn new(style: Style, rows: Vec<Row>) -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = d2d.CreateDCRenderTarget(&props)?;
            let (menu_family, menu_px) = menu_font(style.scale);
            let menu_family = menu_family.to_string_lossy();
            Ok(Self { style, rows, dw, rt, menu_family, menu_px, formats: RefCell::default() })
        }
    }

    /// `font=` and `size=` follow the bar's rules (render::family_for, render::size_ratio) on top of
    /// the system menu font.
    fn format(&self, row: &Row) -> Result<IDWriteTextFormat> {
        let family = match row.family.as_deref() {
            None => self.menu_family.clone(),
            requested => render::family_for(requested, |f| render::system_has_family(&self.dw, f)).to_string(),
        };
        let px = (self.menu_px * render::size_ratio(row.size_pt)).round();
        let key = (family, px.to_bits());
        if let Some(f) = self.formats.borrow().get(&key) {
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
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f
        };
        self.formats.borrow_mut().insert(key, f.clone());
        Ok(f)
    }

    fn layout(&self, row: &Row, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        let wide: Vec<u16> = row.text.encode_utf16().collect();
        let layout = unsafe { self.dw.CreateTextLayout(&wide, &self.format(row)?, w, h)? };
        render::apply_shape(&layout, &row.styles);
        Ok(layout)
    }

    fn text_size(&self, row: &Row) -> (f32, f32) {
        self.layout(row, 10_000.0, 1_000.0)
            .and_then(|l| unsafe {
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m)?;
                Ok((m.widthIncludingTrailingWhitespace, m.height))
            })
            .unwrap_or((0.0, 0.0))
    }

    fn px(&self, at_96dpi: f32) -> f32 {
        (at_96dpi * self.style.scale).round()
    }

    fn measure(&self, row: &Row) -> (u32, u32) {
        if row.separator {
            return (1, self.px(SEPARATOR_PX_AT_96DPI) as u32);
        }
        let (w, h) = self.measure_one(row);
        let (aw, ah) = row.alternate.as_deref().map_or((0, 0), |a| self.measure_one(a));
        (w.max(aw), h.max(ah))
    }

    fn measure_one(&self, row: &Row) -> (u32, u32) {
        let (text_w, text_h) = self.text_size(row);
        let image_h = row.image.as_ref().map_or(0.0, |i| i.h as f32);
        let h = self.px(ROW_PX_AT_96DPI).max(text_h.max(image_h).ceil() + self.px(ROW_PAD_Y_PX_AT_96DPI));
        let w = self.px(TEXT_LEFT_PX_AT_96DPI) + text_w.ceil() + self.px(RIGHT_PAD_PX_AT_96DPI);
        (w as u32, h as u32)
    }

    fn draw(&self, dis: &DRAWITEMSTRUCT, item: &Row) -> Result<()> {
        let row = item.alternate.as_deref().filter(|_| alt_held()).unwrap_or(item);
        let rc = dis.rcItem;
        let (w, h) = ((rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32);
        let palette = self.style.palette();
        let selected = dis.itemState.0 & ODS_SELECTED.0 != 0;
        let disabled = row.disabled;
        let checked = dis.itemState.0 & ODS_CHECKED.0 != 0;
        unsafe {
            self.rt.BindDC(dis.hDC, &rc)?;
            self.rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            self.rt.BeginDraw();
            self.rt.Clear(Some(&color(palette.bg, 1.0)));
            if row.separator {
                let line = self.rt.CreateSolidColorBrush(&color(palette.separator, 1.0), None)?;
                let (inset, y) = (self.px(SEPARATOR_INSET_PX_AT_96DPI), (h / 2.0).floor());
                let r = D2D_RECT_F { left: inset, top: y, right: w - inset, bottom: y + self.style.scale.round() };
                self.rt.FillRectangle(&r, &line);
                return self.rt.EndDraw(None, None);
            }
            if selected && !disabled {
                let (r, g, b, a) = palette.hover;
                let brush = self.rt.CreateSolidColorBrush(&color((r, g, b), a), None)?;
                let (radius, inset) = (self.px(HOVER_RADIUS_PX_AT_96DPI), self.px(HOVER_INSET_X_PX_AT_96DPI));
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: inset, top: 0.0, right: w - inset, bottom: h },
                    radiusX: radius,
                    radiusY: radius,
                };
                self.rt.FillRoundedRectangle(&rr, &brush);
            }
            let fg = if disabled { palette.disabled } else { row.color.unwrap_or(palette.text) };
            let brush = self.rt.CreateSolidColorBrush(&color(fg, 1.0), None)?;
            if let Some(img) = &row.image {
                let props = D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                };
                let bmp = self.rt.CreateBitmap(
                    D2D_SIZE_U { width: img.w, height: img.h },
                    Some(img.premultiplied_bgra.as_ptr() as *const _),
                    img.w * 4,
                    &props,
                )?;
                let left = self.px(ICON_LEFT_PX_AT_96DPI);
                let top = ((h - img.h as f32) / 2.0).round();
                let dest = D2D_RECT_F { left, top, right: left + img.w as f32, bottom: top + img.h as f32 };
                self.rt.DrawBitmap(&bmp, Some(&dest), if disabled { 0.4 } else { 1.0 }, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            } else if checked {
                let (x, y, s) = (self.px(12.0), h / 2.0, self.style.scale);
                self.rt.DrawLine(Vector2 { x, y }, Vector2 { x: x + 3.5 * s, y: y + 3.5 * s }, &brush, s, None);
                self.rt.DrawLine(Vector2 { x: x + 3.5 * s, y: y + 3.5 * s }, Vector2 { x: x + 10.0 * s, y: y - 4.0 * s }, &brush, s, None);
            }
            if row.submenu {
                let (x, y, s) = (w - self.px(17.0), h / 2.0, self.style.scale);
                self.rt.DrawLine(Vector2 { x, y: y - 4.0 * s }, Vector2 { x: x + 4.0 * s, y }, &brush, s, None);
                self.rt.DrawLine(Vector2 { x: x + 4.0 * s, y }, Vector2 { x, y: y + 4.0 * s }, &brush, s, None);
            }
            let text_left = self.px(TEXT_LEFT_PX_AT_96DPI);
            let layout = self.layout(row, (w - text_left).max(1.0), h)?;
            if !disabled {
                render::apply_colors(&layout, &self.rt, &row.styles);
                render::fill_backgrounds(&layout, &self.rt, Vector2 { x: text_left, y: 0.0 }, &row.styles);
            }
            self.rt.DrawTextLayout(Vector2 { x: text_left, y: 0.0 }, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            self.rt.EndDraw(None, None)?;
            if row.submenu {
                // Windows draws the submenu arrow after WM_DRAWITEM unless the rest of the item is clipped away
                let _ = ExcludeClipRect(dis.hDC, rc.left, rc.top, rc.right, rc.bottom);
            }
        }
        Ok(())
    }
}

pub fn begin(style: Style, rows: Vec<Row>) {
    set_alt_held(unsafe { GetAsyncKeyState(VK_MENU.0 as i32) } < 0);
    let painter = Painter::new(style, rows).ok();
    PAINTER.with(|p| *p.borrow_mut() = painter);
}

pub fn end() {
    PAINTER.with(|p| p.borrow_mut().take());
}

pub fn on_measure(lparam: LPARAM) -> bool {
    let mis = unsafe { &mut *(lparam.0 as *mut MEASUREITEMSTRUCT) };
    if mis.CtlType != ODT_MENU {
        return false;
    }
    PAINTER.with(|p| {
        let p = p.borrow();
        let Some(p) = p.as_ref() else { return false };
        let Some(row) = p.rows.get(mis.itemData) else { return false };
        (mis.itemWidth, mis.itemHeight) = p.measure(row);
        true
    })
}

pub fn on_draw(lparam: LPARAM) -> bool {
    let dis = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
    if dis.CtlType != ODT_MENU {
        return false;
    }
    PAINTER.with(|p| {
        let p = p.borrow();
        let Some(p) = p.as_ref() else { return false };
        let Some(row) = p.rows.get(dis.itemData) else { return false };
        let _ = p.draw(dis, row);
        true
    })
}
