use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*}};
use crate::common::*;
use image::{RgbaImage, Rgba, imageops::{self, FilterType}};

pub fn displays() -> Vec<(String, RECT)> {
    unsafe extern "system" fn add(h: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> BOOL {
        unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of_val(&info) as u32;
            if GetMonitorInfoW(h, &mut info.monitorInfo).as_bool() {
                let list = &mut*(p.0 as *mut Vec<(String, RECT)>);
                let end = info.szDevice.iter().position(|&c|c == 0).unwrap_or(32);
                list.push((String::from_utf16_lossy(&info.szDevice[..end]), info.monitorInfo.rcMonitor));
            }
            BOOL(1)
        }
    }
    let mut v = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

struct Surface {
    dc: HDC, bitmap: HBITMAP, old: HGDIOBJ, ptr: *mut u8, n: usize
}

impl Surface {
    fn new(w: usize, h: usize) -> Result<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return fail("Cannot create bitmap context")
            }
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: 40, biWidth: w as _, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(v) => v, Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e)
                }
            };
            let old = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc, bitmap, old, ptr: bits.cast(), n: w*h*4
            })
        }
    }
    fn bytes(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.ptr, self.n)
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub fn screen(rect: RECT, m: Mode) -> Result<Vec<u8>> {
    unsafe {
        let mut s = Surface::new(m.w, m.h)?;
        let desktop = GetDC(None);
        if desktop.is_invalid() {
            return fail("No interactive display")
        }
        let result = BitBlt(s.dc, 0, 0, m.w as _, m.h as _, Some(desktop), rect.left, rect.top, SRCCOPY|CAPTUREBLT);
        ReleaseDC(None, desktop);
        result?;
        for px in s.bytes().chunks_exact_mut(4) {
            px.swap(0, 2)
        }
        Ok(nv12(s.bytes(), m))
    }
}

fn rgb(color: u32) -> [u8;3] {
    [(color>>16) as u8, (color>>8) as u8, color as u8]
}

pub fn yuv([r, g, b]: [u8;3], m: Mode) -> [f64;3] {
    let (r, g, b) = (r as f64, g as f64, b as f64);
    let (kr, kb) = if m.matrix == 2 {
        (0.299, 0.114)
    } else {
        (0.2126, 0.0722)
    };
    let y = kr*r+(1.-kr-kb)*g+kb*b;
    let (base, ys, cs) = if m.full {
        (0., 1., 1.)
    } else {
        (16., 219./255., 224./255.)
    };
    [base+y*ys, 128.+(b-y)/(2.*(1.-kb))*cs, 128.+(r-y)/(2.*(1.-kr))*cs]
}

pub fn lut(key: u32, tol: u32, soft: u32, spill: u32, m: Mode) -> Vec<u8> {
    let [_, ku, kv] = yuv(rgb(key), m);
    let mut v = Vec::with_capacity(65536*3);
    for u in 0..256 {
        for w in 0..256 {
            let d = (u as f64-ku).hypot(w as f64-kv);
            let a = ((d-tol as f64*1.8)/(soft as f64*1.8).max(1.)).clamp(0., 1.);
            let a = a*a*(3.-2.*a);
            let s = (1.-a)*spill as f64/100.;
            v.extend([(a*255.).round() as u8, (u as f64+(128.-u as f64)*s).round() as u8, (w as f64+(128.-w as f64)*s).round() as u8]);
        }
    }
    v
}

fn nv12(rgba: &[u8], m: Mode) -> Vec<u8> {
    let mut out = vec![0;m.bytes()];
    for y in (0..m.h).step_by(2) {
        for x in (0..m.w).step_by(2) {
            let (mut u, mut v) = (0., 0.);
            let p = y*m.w+x;
            for i in [p, p+1, p+m.w, p+m.w+1] {
                let [l, a, b] = yuv(rgba[i*4..i*4+3].try_into().unwrap(), m);
                out[i] = l.round() as u8;
                u += a;
                v += b
            }
            let q = (m.h+y/2)*m.w+x;
            out[q] = (u/4.).round() as u8;
            out[q+1] = (v/4.).round() as u8;
        }
    }
    out
}

fn font(size: usize) -> HFONT {
    unsafe {
        CreateFontW(-(size as i32), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY,
        0, w!("Segoe UI"))
    }
}

pub fn plate_size(m: Mode, title: &str) -> Result<(Mode, usize)> {
    unsafe {
        let s = Surface::new(2, 2)?;
        let mut size = (m.w.min(m.h)/18).max(1);
        let d = m.w.min(m.h)/40&!1;
        let available = m.w-2*d;
        let mut text = title.encode_utf16().collect::<Vec<_>>();
        loop {
            let font = font(size);
            if font.is_invalid() {
                return fail("Font unavailable")
            }
            let old = SelectObject(s.dc, font.into());
            let mut r = RECT::default();
            let n = DrawTextW(s.dc, &mut text, &mut r, DT_CALCRECT|DT_NOPREFIX|DT_SINGLELINE);
            SelectObject(s.dc, old);
            let _ = DeleteObject(font.into());
            check(n>0)?;
            let pad = 2*(size/3).max(1);
            let need = r.right as usize+pad;
            if need <= available || size == 1 {
                let w = ((need+1)&!1).min(available).max(2);
                let h = ((r.bottom as usize+pad+1)&!1).min(m.h-2*d).max(2);
                return Ok((Mode {
                    w, h, ..m
                },
                size))
            }
            size = (size*available/need).clamp(1, size-1);
        }
    }
}

pub fn plate(m: Mode, title: &str, bg: u32, fg: u32) -> Result<(Mode, Vec<u8>)> {
    let (lm, size) = plate_size(m, title)?;
    let [r, g, b] = rgb(bg);
    let mut im = RgbaImage::from_pixel(lm.w as _, lm.h as _, Rgba([r, g, b, 255]));
    caption(&mut im, title, fg, size, true)?;
    Ok((lm, nv12(im.as_raw(), lm)))
}

fn caption(image: &mut RgbaImage, title: &str, col: u32, mut size: usize, plate: bool) -> Result<()> {
    unsafe {
        let (w, h) = (image.width() as usize, image.height() as usize);
        let mut s = Surface::new(w, h)?;
        let mut text = title.encode_utf16().collect::<Vec<_>>();
        let rgb = rgb(col);
        for (p, q) in s.bytes().chunks_exact_mut(4).zip(image.pixels()) {
            p.copy_from_slice(&[q[2], q[1], q[0], 255]);
        }
        SetBkMode(s.dc, TRANSPARENT);
        SetTextColor(s.dc, COLORREF(u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 0])));
        loop {
            let font = font(size);
            if font.is_invalid() {
                return fail("Font unavailable")
            }
            let old = SelectObject(s.dc, font.into());
            let mut rc = RECT {
                right: w as _, bottom: h as _, ..Default::default()
            };
            let flags = DT_NOPREFIX|if plate {
                DT_SINGLELINE
            } else {
                DT_WORDBREAK
            };
            let mut bounds = rc;
            DrawTextW(s.dc, &mut text, &mut bounds, flags|DT_CALCRECT);
            let fits = (bounds.right as usize+size*2/3 <= w && bounds.bottom <= h as i32) || size == 1;
            if fits {
                rc.top = ((h as i32-bounds.bottom)/2).max(0);
                DrawTextW(s.dc, &mut text, &mut rc, flags|DT_CENTER);
            }
            SelectObject(s.dc, old);
            let _ = DeleteObject(font.into());
            if fits {
                break
            }
            size -= 1;
        }
        for (p, q) in image.pixels_mut().zip(s.bytes().chunks_exact(4)) {
            *p = Rgba([q[2], q[1], q[0], 255]);
        }
        Ok(())
    }
}

pub fn render(m: Mode, file: &str, contain: bool, color: u32, title: &str, text: u32, logo: bool, plate: bool) -> Result<(Vec<u8>,
Vec<u8>)> {
    let [r, g, b] = rgb(color);
    let mut im = RgbaImage::from_pixel(m.w as _, m.h as _, Rgba([r, g, b, if logo {
        0
    } else {
        255
    }]));
    if !file.is_empty() {
        check(std::fs::metadata(file).map_err(|_|E_FAIL)?.len() <= 20*1024*1024)?;
        let data = std::fs::read(file).map_err(|_|Error::new(E_FAIL, "Cannot read scene image"))?;
        check(data.len() <= 20*1024*1024)?;
        let format = image::guess_format(&data).map_err(|_|E_INVALIDARG)?;
        check(matches!(format, image::ImageFormat::Png|image::ImageFormat::Jpeg|image::ImageFormat::Bmp))?;
        let reader = image::ImageReader::with_format(std::io::Cursor::new(&data), format);
        let (w, h) = reader.into_dimensions().map_err(|_|E_INVALIDARG)?;
        check(w>0 && h>0 && w as u64*h as u64 <= 40_000_000)?;
        let src = image::load_from_memory_with_format(&data, format).map_err(|_|E_INVALIDARG)?;
        // Crop extreme aspect ratios before resizing to avoid huge intermediates.
        let dst = if contain {
            src.resize(m.w as _, m.h as _, FilterType::Triangle)
        } else {
            let cw = (h as u64*m.w as u64/m.h as u64).clamp(1, w as u64) as u32;
            let ch = (w as u64*m.h as u64/m.w as u64).clamp(1, h as u64) as u32;
            src.crop_imm((w-cw)/2, (h-ch)/2, cw, ch).resize_exact(m.w as _, m.h as _, FilterType::Triangle)
        }.into_rgba8();
        imageops::overlay(&mut im, &dst, (m.w as i64-dst.width() as i64)/2, (m.h as i64-dst.height() as i64)/2);
    }
    if !title.is_empty() {
        caption(&mut im, title, text, if plate {
            (m.h*3/5).max(1)
        } else {
            (m.h/12).max(1)
        },
        plate)?;
    }
    let alpha = if logo {
        im.pixels().map(|p|p[3]).collect()
    } else {
        vec![]
    };
    Ok((nv12(im.as_raw(), m), alpha))
}

pub fn preview(frame: &[u8], m: Mode) -> String {
    let scale = 1f64.min(960./m.w as f64).min(540./m.h as f64);
    let (w, h) = (((m.w as f64*scale) as usize).max(1), ((m.h as f64*scale) as usize).max(1));
    let stride = (w*3+3)&!3;
    let len = 54+stride*h;
    let mut bmp = vec![0;len];
    bmp[..2].copy_from_slice(b"BM");
    for (pos, val) in [(2, len as u32), (10, 54), (14, 40), (18, w as u32), (22, (-(h as i32)) as u32), (26, 1|(24<<16)),
    (34, (stride*h) as u32)] {
        bmp[pos..pos+4].copy_from_slice(&val.to_le_bytes())
    }
    let (kr, kb) = if m.matrix == 2 {
        (0.299, 0.114)
    } else {
        (0.2126, 0.0722)
    };
    for y in 0..h {
        for x in 0..w {
            let sx = (x as f64+0.5)*m.w as f64/w as f64-0.5;
            let sy = (y as f64+0.5)*m.h as f64/h as f64-0.5;
            let sample = |s: usize, c: usize| {
                let tx = ((sx-0.5*(s-1) as f64)/s as f64).clamp(0., (m.w/s-1) as f64);
                let ty = ((sy-0.5*(s-1) as f64)/s as f64).clamp(0., (m.h/s-1) as f64);
                let (i, j) = (tx as usize, ty as usize);
                let (a, b) = (tx.fract(), ty.fract());
                let at = |i: usize, j: usize|frame[((s-1)*m.h+j.min(m.h/s-1))*m.w+i.min(m.w/s-1)*s+c] as f64;
                ((at(i, j)*(1.-a)+at(i+1, j)*a)*(1.-b)+(at(i, j+1)*(1.-a)+at(i+1, j+1)*a)*b).round()
            };
            let l = (sample(1, 0)-if m.full {
                0.
            } else {
                16.
            })*if m.full {
                1.
            } else {
                255./219.
            };
            let cs = if m.full {
                1.
            } else {
                255./224.
            };
            let b = l+2.*(1.-kb)*(sample(2, 0)-128.)*cs;
            let r = l+2.*(1.-kr)*(sample(2, 1)-128.)*cs;
            let p = 54+y*stride+3*x;
            bmp[p..p+3].copy_from_slice(&[b.round() as _, ((l-kr*r-kb*b)/(1.-kr-kb)).round() as _, r.round() as _]);
        }
    }
    let mut encoded = String::from("data:image/bmp;base64,");
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for part in bmp.chunks(3) {
        let mut v = [0;4];
        v[1..1+part.len()].copy_from_slice(part);
        let n = u32::from_be_bytes(v);
        for j in 0..4 {
            encoded.push(if j>part.len() {
                '='
            } else {
                alphabet[((n>>(18-6*j))&63) as usize] as char
            })
        }
    }
    encoded
}
