//! `image=` / `templateImage=` carry a base64 PNG, JPEG or GIF. Plugins are written for macOS, which
//! sizes an image in points from the file's DPI (a 144-DPI 32 px image is 16 pt), so retina images
//! are sized the same way here.

use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::*;

pub const MAX_PX_AT_96DPI: f32 = 16.0;
const POINTS_PER_INCH: f64 = 72.0;
/// WIC reports 96 DPI for a file without DPI, where macOS would use 72 (one pixel per point).
const WIC_DPI_WHEN_UNSET: f64 = 96.0;
const CACHE_LIMIT: usize = 64;

#[derive(Clone)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub premultiplied_bgra: Vec<u8>,
}

impl Image {
    pub fn tinted(&self, (r, g, b): (u8, u8, u8)) -> Image {
        let mut px = self.premultiplied_bgra.clone();
        for p in px.chunks_exact_mut(4) {
            let a = p[3] as u32;
            p[0] = (b as u32 * a / 255) as u8;
            p[1] = (g as u32 * a / 255) as u8;
            p[2] = (r as u32 * a / 255) as u8;
        }
        Image { premultiplied_bgra: px, ..*self }
    }
}

pub enum Kind {
    Color,
    Template,
}

pub fn of(params: &[(String, String)]) -> Option<(&str, Kind)> {
    let get = |k: &str| params.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
    get("image").map(|v| (v, Kind::Color)).or_else(|| get("templateimage").map(|v| (v, Kind::Template)))
}

pub fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

pub fn fit(pixels: (u32, u32), dpi: (f64, f64), scale: f32) -> (u32, u32) {
    let points = |px: u32, dpi: f64| px as f64 * POINTS_PER_INCH / if dpi > WIC_DPI_WHEN_UNSET { dpi } else { POINTS_PER_INCH };
    let (w, h) = (points(pixels.0, dpi.0), points(pixels.1, dpi.1));
    let shrink = (MAX_PX_AT_96DPI as f64 / h.max(w)).min(1.0);
    let px = |v: f64| ((v * shrink * scale as f64).round() as u32).max(1);
    (px(w), px(h))
}

#[derive(Default)]
pub struct Cache {
    factory: Option<IWICImagingFactory>,
    decoded: HashMap<(u64, u32), Option<Rc<Image>>>,
}

impl Cache {
    pub fn get(&mut self, b64: &str, scale: f32) -> Option<Rc<Image>> {
        // Hashed rather than copied: images are kilobytes of base64, looked up on every tick
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            b64.hash(&mut h);
            (h.finish(), scale.to_bits())
        };
        if let Some(hit) = self.decoded.get(&key) {
            return hit.clone();
        }
        if self.decoded.len() >= CACHE_LIMIT {
            self.decoded.clear();
        }
        let img = base64(b64).and_then(|bytes| self.decode(&bytes, scale).ok()).map(Rc::new);
        self.decoded.insert(key, img.clone());
        img
    }

    fn decode(&mut self, bytes: &[u8], scale: f32) -> Result<Image> {
        unsafe {
            let factory = match &self.factory {
                Some(f) => f.clone(),
                None => {
                    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                    self.factory = Some(f.clone());
                    f
                }
            };
            let stream = factory.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let frame = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut pw, mut ph, mut dx, mut dy) = (0, 0, 0.0, 0.0);
            frame.GetSize(&mut pw, &mut ph)?;
            let _ = frame.GetResolution(&mut dx, &mut dy);
            let (w, h) = fit((pw, ph), (dx, dy), scale);
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
            let conv = factory.CreateFormatConverter()?;
            conv.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut px = vec![0u8; (w * h * 4) as usize];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
            Ok(Image { w, h, premultiplied_bgra: px })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLUE_3X2_JPEG: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAACAAMDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwDxyiiiv3E8w//Z";
    const BLUE_3X2_GIF: &str = "R0lGODdhAwACAIEAAAAA/wAAAAAAAAAAACwAAAAAAwACAAAIBgABCBwYEAA7";
    const RED_DOT_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGP4z8DwH4QZYAwAR8oH+WdZbrcAAAAASUVORK5CYII=";

    #[test]
    fn decodes_base64_with_and_without_padding() {
        assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64("aGVsbG8").unwrap(), b"hello");
        assert_eq!(base64("aGVs\nbG8=").unwrap(), b"hello");
        assert!(base64("a*b").is_none());
    }

    #[test]
    fn sizes_follow_the_file_dpi_and_cap_at_the_line_height() {
        assert_eq!(fit((32, 32), (144.0, 144.0), 1.0), (16, 16));
        assert_eq!(fit((32, 32), (144.0, 144.0), 1.5), (24, 24));
        assert_eq!(fit((12, 12), (72.0, 72.0), 1.0), (12, 12));
        assert_eq!(fit((64, 32), (72.0, 72.0), 1.0), (16, 8));
        assert_eq!(fit((16, 16), (0.0, 0.0), 2.0), (32, 32));
        assert_eq!(fit((12, 12), (96.0, 96.0), 1.0), (12, 12));
    }

    #[test]
    fn decodes_a_png_and_tints_a_template() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let img = Cache::default().get(RED_DOT_PNG, 1.0).expect("decoded");
        assert_eq!((img.w, img.h), (2, 2));
        assert_eq!(&img.premultiplied_bgra[..4], &[0, 0, 255, 255]);
        assert_eq!(&img.tinted((255, 255, 255)).premultiplied_bgra[..4], &[255, 255, 255, 255]);
        assert!(Cache::default().get("bm90IGFuIGltYWdl", 1.0).is_none());
    }

    #[test]
    fn decodes_jpeg_and_gif_without_dpi_at_their_pixel_size() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut cache = Cache::default();
        for b64 in [BLUE_3X2_JPEG, BLUE_3X2_GIF] {
            let img = cache.get(b64, 1.0).expect("decoded");
            assert_eq!((img.w, img.h), (3, 2));
        }
    }
}
