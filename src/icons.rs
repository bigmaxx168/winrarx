//! Programmatically drawn icons (WinRAR-style toolbar, list and app icons).

use crate::paint::{Canvas, Rgba};
use winapi::shared::minwindef::{DWORD, UINT};
use winapi::shared::windef::{HBITMAP, HICON};
use winapi::um::commctrl::{ImageList_AddIcon, ImageList_Create, HIMAGELIST, ILC_COLOR32, ILC_MASK};
use winapi::um::wingdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use winapi::um::winuser::{CreateIconIndirect, ICONINFO};

const PAGE: Rgba = [252, 252, 252, 255];
const PAGE_EDGE: Rgba = [148, 158, 168, 255];
const PAGE_FOLD: Rgba = [214, 222, 229, 255];
const PAGE_LINE: Rgba = [166, 176, 185, 255];
const GOLD_TOP: Rgba = [249, 207, 112, 255];
const GOLD_BOT: Rgba = [211, 144, 40, 255];
const GOLD_EDGE: Rgba = [116, 74, 16, 255];
const GOLD_LIGHT: Rgba = [253, 228, 158, 255];
const GOLD_MID: Rgba = [235, 187, 84, 255];
const GREEN_TOP: Rgba = [104, 194, 74, 255];
const GREEN_BOT: Rgba = [43, 126, 36, 255];
const BLUE_TOP: Rgba = [95, 158, 220, 255];
const BLUE_BOT: Rgba = [30, 84, 148, 255];
const BLUE_DARK: Rgba = [22, 60, 110, 255];
const BLUE_GLASS: Rgba = [206, 230, 250, 255];
const RED: Rgba = [196, 46, 40, 255];
const RED_DARK: Rgba = [140, 24, 20, 255];
const PURPLE_TOP: Rgba = [131, 101, 186, 255];
const PURPLE_BOT: Rgba = [74, 48, 122, 255];
const SILVER: Rgba = [138, 148, 158, 255];
const WHITE: Rgba = [255, 255, 255, 255];
const BAND: Rgba = [238, 214, 156, 255];
const BAND_EDGE: Rgba = [150, 112, 62, 255];
const RED_DOT: Rgba = [186, 72, 58, 255];

pub const TOOL_COUNT: usize = 10;

/// Toolbar image size. The bitmap set in `assets/toolbar` is 48x48 and is
/// embedded so the exe stays self-contained.
pub const TOOL_SIZE: usize = 48;

/// Size of the folder/file icons used by the tree and the details list. The
/// drawn set is rendered at 24 px so folder rows are easy to read.
pub const SMALL_SIZE: usize = 24;

const TOOL_BMPS: [&[u8]; 9] = [
    include_bytes!("../assets/toolbar/Add.bmp"),
    include_bytes!("../assets/toolbar/ExtractTo.bmp"),
    include_bytes!("../assets/toolbar/Test.bmp"),
    include_bytes!("../assets/toolbar/View.bmp"),
    include_bytes!("../assets/toolbar/Delete.bmp"),
    include_bytes!("../assets/toolbar/Find.bmp"),
    include_bytes!("../assets/toolbar/Wizard.bmp"),
    include_bytes!("../assets/toolbar/Info.bmp"),
    include_bytes!("../assets/toolbar/Repair.bmp"),
];

fn archive_box(c: &mut Canvas) {
    c.fill_round_rect(4.0, 7.0, 24.0, 23.0, 3.5, GOLD_EDGE);
    c.fill_round_rect_gradient(5.0, 8.0, 22.0, 21.0, 3.0, GOLD_TOP, GOLD_BOT);
    c.fill_round_rect_gradient(5.0, 8.0, 22.0, 6.5, 2.5, GOLD_LIGHT, GOLD_MID);
    c.fill_rect(5.0, 14.2, 22.0, 1.2, [138, 90, 24, 255]);
    c.fill_round_rect(10.5, 17.0, 11.0, 6.5, 1.4, [252, 246, 226, 255]);
    c.fill_rect(12.0, 19.0, 8.0, 1.0, [176, 132, 58, 255]);
    c.fill_rect(12.0, 21.0, 5.5, 1.0, [176, 132, 58, 255]);
}

fn page(c: &mut Canvas) {
    c.fill_round_rect(7.0, 3.5, 18.0, 25.0, 1.8, PAGE_EDGE);
    c.fill_round_rect(8.0, 4.5, 16.0, 23.0, 1.0, PAGE);
    c.poly(&[(20.8, 4.5), (24.0, 7.8), (20.8, 7.8)], PAGE_FOLD);
    for (y, w) in [(11.0, 10.0), (14.0, 8.0), (17.0, 10.0)] {
        c.fill_rect(10.5, y, w, 1.1, PAGE_LINE);
    }
}

fn badge_add(c: &mut Canvas) {
    c.fill_circle(23.5, 9.5, 8.0, [255, 255, 255, 190]);
    c.fill_circle(23.5, 9.5, 7.2, GREEN_BOT);
    c.fill_circle(23.5, 9.5, 6.4, GREEN_TOP);
    c.fill_rect(22.2, 5.6, 2.6, 7.8, WHITE);
    c.fill_rect(19.6, 8.2, 7.8, 2.6, WHITE);
}

fn icon_add(c: &mut Canvas) {
    archive_box(c);
    badge_add(c);
}

fn icon_extract(c: &mut Canvas) {
    archive_box(c);
    c.fill_circle(23.5, 9.5, 8.0, [255, 255, 255, 190]);
    c.fill_circle(23.5, 9.5, 7.2, BLUE_DARK);
    c.fill_circle(23.5, 9.5, 6.4, BLUE_TOP);
    c.poly(
        &[(23.5, 4.6), (27.6, 9.8), (25.2, 9.8), (25.2, 14.2), (21.8, 14.2), (21.8, 9.8), (19.4, 9.8)],
        WHITE,
    );
}

fn icon_test(c: &mut Canvas) {
    page(c);
    c.fill_circle(18.0, 17.0, 5.2, BLUE_GLASS);
    c.ring(18.0, 17.0, 5.2, 2.6, BLUE_BOT);
    c.ring(18.0, 17.0, 6.4, 1.0, BLUE_DARK);
    c.line(21.5, 20.8, 26.5, 26.0, 3.4, BLUE_DARK);
    c.line(21.5, 20.8, 26.0, 25.4, 2.0, BLUE_TOP);
}

fn icon_view(c: &mut Canvas) {
    page(c);
    c.poly(
        &[(7.6, 16.0), (11.6, 12.4), (16.0, 11.7), (20.4, 12.4), (24.4, 16.0), (20.4, 19.6), (16.0, 20.3), (11.6, 19.6)],
        BLUE_BOT,
    );
    c.poly(
        &[(9.8, 16.0), (12.6, 13.9), (16.0, 13.4), (19.4, 13.9), (22.2, 16.0), (19.4, 18.1), (16.0, 18.6), (12.6, 18.1)],
        [232, 244, 253, 255],
    );
    c.fill_circle(16.0, 16.0, 2.5, BLUE_BOT);
    c.fill_circle(15.2, 15.2, 0.9, WHITE);
}

fn icon_delete(c: &mut Canvas) {
    page(c);
    c.line(11.0, 10.5, 21.0, 21.5, 3.4, RED_DARK);
    c.line(21.0, 10.5, 11.0, 21.5, 3.4, RED_DARK);
    c.line(11.0, 10.5, 21.0, 21.5, 2.2, RED);
    c.line(21.0, 10.5, 11.0, 21.5, 2.2, RED);
}

fn icon_find(c: &mut Canvas) {
    c.fill_circle(13.8, 13.8, 8.0, [255, 255, 255, 0]);
    c.fill_circle(13.8, 13.8, 6.6, BLUE_GLASS);
    c.ring(13.8, 13.8, 7.2, 2.8, BLUE_BOT);
    c.ring(13.8, 13.8, 8.6, 1.0, BLUE_DARK);
    c.line(19.2, 19.6, 26.4, 27.0, 4.2, [122, 84, 38, 255]);
    c.line(19.2, 19.6, 26.0, 26.4, 2.6, [206, 162, 102, 255]);
}

fn icon_wizard(c: &mut Canvas) {
    c.poly(&[(16.5, 3.6), (24.6, 25.4), (8.2, 25.4)], PURPLE_BOT);
    c.poly(&[(16.5, 5.2), (22.8, 24.2), (10.0, 24.2)], PURPLE_TOP);
    c.fill_round_rect(6.4, 24.0, 19.2, 4.2, 2.0, [58, 38, 96, 255]);
    c.fill_round_rect_gradient(6.8, 24.3, 18.4, 3.2, 1.5, [109, 82, 158, 255], [70, 46, 112, 255]);
    c.fill_rect(11.5, 19.0, 9.5, 2.4, [242, 202, 88, 255]);
    star(c, 21.8, 8.6, 3.2, [250, 220, 110, 255]);
    c.fill_circle(12.2, 13.0, 0.9, [250, 235, 160, 255]);
    c.fill_circle(19.0, 16.5, 0.7, [250, 235, 160, 255]);
}

fn star(c: &mut Canvas, cx: f32, cy: f32, r: f32, col: Rgba) {
    let mut pts = Vec::new();
    for i in 0..8 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::FRAC_PI_4;
        let rr = if i % 2 == 0 { r } else { r * 0.38 };
        pts.push((cx + ang.cos() * rr, cy + ang.sin() * rr));
    }
    c.poly(&pts, col);
}

fn icon_info(c: &mut Canvas) {
    c.fill_circle(16.0, 16.0, 12.2, [214, 228, 244, 255]);
    c.fill_circle(16.0, 16.0, 11.2, BLUE_DARK);
    c.fill_circle(16.0, 16.0, 10.2, BLUE_TOP);
    c.fill_circle(16.0, 9.8, 2.4, WHITE);
    c.fill_round_rect(13.8, 13.4, 4.4, 10.4, 1.6, WHITE);
}

fn icon_repair(c: &mut Canvas) {
    c.line(9.6, 22.4, 22.4, 9.6, 11.0, BAND_EDGE);
    c.line(9.6, 22.4, 22.4, 9.6, 8.4, BAND);
    c.line(12.6, 19.4, 19.4, 12.6, 3.0, [252, 238, 204, 255]);
    c.fill_circle(13.6, 16.4, 0.9, RED_DOT);
    c.fill_circle(16.0, 14.0, 0.9, RED_DOT);
    c.fill_circle(18.4, 11.6, 0.9, RED_DOT);
    c.fill_circle(16.0, 16.0, 1.4, [200, 120, 100, 255]);
}

fn icon_folders(c: &mut Canvas) {
    // A sidebar: framed panel with an accent column on the left.
    c.fill_round_rect(3.6, 4.2, 24.8, 23.6, 2.8, [92, 102, 114, 255]);
    c.fill_round_rect(4.8, 5.4, 22.4, 21.2, 2.2, [247, 249, 251, 255]);
    c.fill_round_rect(4.8, 5.4, 8.6, 21.2, 2.2, [70, 148, 220, 255]);
    c.fill_rect(10.0, 5.4, 3.4, 21.2, [70, 148, 220, 255]);
    c.fill_round_rect(7.0, 11.0, 4.8, 2.6, 0.8, [214, 238, 255, 255]);
    c.fill_round_rect(6.4, 12.8, 6.0, 4.6, 1.0, [232, 246, 255, 255]);
    for y in [10.0, 14.0, 18.0] {
        c.fill_rect(17.0, y, 8.0, 1.6, [152, 163, 175, 255]);
    }
}

#[allow(dead_code)]
fn icon_sfx(c: &mut Canvas) {
    archive_box(c);
    gear(c, 23.6, 9.6, 6.6);
}

#[allow(dead_code)]
fn gear(c: &mut Canvas, cx: f32, cy: f32, r: f32) {
    for i in 0..8 {
        let ang = i as f32 * std::f32::consts::FRAC_PI_4;
        let x1 = cx + ang.cos() * r * 0.55;
        let y1 = cy + ang.sin() * r * 0.55;
        let x2 = cx + ang.cos() * r * 1.08;
        let y2 = cy + ang.sin() * r * 1.08;
        c.line(x1, y1, x2, y2, 2.6, [150, 96, 24, 255]);
    }
    c.fill_circle(cx, cy, r * 0.86, [160, 104, 30, 255]);
    c.fill_circle(cx, cy, r * 0.74, [246, 182, 68, 255]);
    c.fill_circle(cx, cy, r * 0.34, [96, 62, 22, 255]);
}

#[allow(dead_code)]
fn icon_comment(c: &mut Canvas) {
    c.fill_round_rect(4.0, 5.4, 24.0, 17.0, 4.0, [156, 112, 30, 255]);
    c.fill_round_rect_gradient(5.0, 6.4, 22.0, 15.0, 3.2, [252, 227, 150, 255], [240, 196, 94, 255]);
    c.poly(&[(9.0, 21.0), (9.6, 27.0), (15.0, 21.0)], [240, 196, 94, 255]);
    for (y, w) in [(10.0, 15.0), (13.0, 12.0), (16.0, 9.0)] {
        c.fill_rect(8.4, y, w, 1.3, [150, 112, 48, 255]);
    }
}

#[allow(dead_code)]
fn icon_protect(c: &mut Canvas) {
    c.ring(16.0, 13.2, 5.6, 3.2, SILVER);
    c.fill_round_rect_gradient(7.2, 13.6, 17.6, 13.6, 3.2, [238, 190, 86, 255], [196, 142, 38, 255]);
    c.fill_round_rect(7.2, 13.6, 17.6, 13.6, 3.2, [255, 255, 255, 0]);
    c.fill_round_rect_gradient(8.0, 14.4, 16.0, 12.0, 2.6, [248, 210, 124, 255], [206, 154, 52, 255]);
    c.fill_circle(16.0, 19.4, 2.1, [112, 76, 26, 255]);
    c.fill_rect(15.1, 19.4, 1.8, 4.4, [112, 76, 26, 255]);
}

fn draw_app_icon(c: &mut Canvas) {
    book(c, 5.0, 8.0, 22.0, GOLD_TOP, GOLD_BOT);
    book(c, 3.4, 14.3, 25.2, [236, 108, 74, 255], [178, 52, 30, 255]);
    book(c, 5.0, 20.6, 22.0, GOLD_TOP, GOLD_BOT);
    c.fill_rect(14.2, 7.0, 3.4, 21.6, [74, 38, 16, 255]);
    c.fill_rect(13.6, 12.8, 4.6, 3.2, [236, 206, 130, 255]);
    c.fill_rect(15.0, 12.2, 1.8, 4.4, [120, 70, 24, 255]);
    c.fill_rect(5.0, 7.6, 22.0, 1.2, [255, 245, 210, 180]);
    c.fill_rect(5.0, 20.2, 22.0, 1.2, [255, 245, 210, 180]);
}

fn book(c: &mut Canvas, x: f32, y: f32, w: f32, top: Rgba, bot: Rgba) {
    c.fill_round_rect(x - 0.8, y - 0.8, w + 1.6, 6.6, 1.8, [92, 54, 18, 255]);
    c.fill_round_rect_gradient(x, y, w, 5.2, 1.4, top, bot);
    c.fill_rect(x + 1.0, y + 0.8, w - 2.0, 0.9, [255, 250, 228, 170]);
    c.fill_rect(x + w - 2.2, y + 0.6, 1.2, 4.0, [120, 74, 22, 255]);
}

// ---- list / tree icons -------------------------------------------------

fn small_folder(c: &mut Canvas) {
    c.fill_round_rect(2.4, 5.2, 7.0, 3.2, 1.2, [190, 140, 36, 255]);
    c.fill_round_rect_gradient(2.0, 7.0, 13.0, 7.4, 1.6, [250, 210, 106, 255], [219, 166, 48, 255]);
    c.fill_rect(2.4, 7.2, 12.2, 1.0, [255, 234, 168, 255]);
}

fn small_folder_open(c: &mut Canvas) {
    c.fill_round_rect(1.8, 5.0, 8.0, 3.0, 1.0, [190, 140, 36, 255]);
    c.fill_round_rect_gradient(2.0, 7.0, 12.4, 6.6, 1.4, [250, 210, 106, 255], [219, 166, 48, 255]);
    c.poly(&[(2.0, 9.6), (14.6, 9.6), (12.4, 14.6), (1.0, 14.6)], [255, 222, 130, 255]);
}

fn small_file(c: &mut Canvas, accent: Rgba) {
    c.fill_round_rect(3.6, 1.8, 9.0, 12.6, 1.0, PAGE_EDGE);
    c.fill_round_rect(4.3, 2.5, 7.6, 11.2, 0.6, PAGE);
    c.poly(&[(9.0, 2.5), (11.4, 4.9), (9.0, 4.9)], PAGE_FOLD);
    c.fill_rect(9.2, 2.4, 2.0, 2.0, accent);
    for (y, w) in [(6.0, 5.2), (8.0, 4.2), (10.0, 5.2)] {
        c.fill_rect(5.4, y, w, 0.8, PAGE_LINE);
    }
}

fn small_archive(c: &mut Canvas) {
    c.fill_round_rect_gradient(2.4, 3.2, 11.2, 11.2, 2.0, GOLD_TOP, GOLD_BOT);
    c.fill_rect(2.4, 5.6, 11.2, 1.0, [138, 90, 24, 255]);
    c.fill_round_rect(6.0, 7.6, 4.2, 4.0, 1.0, [252, 246, 226, 255]);
}

fn small_drive(c: &mut Canvas) {
    c.fill_round_rect_gradient(1.6, 4.0, 12.8, 9.2, 1.6, [204, 210, 216, 255], [138, 148, 158, 255]);
    c.fill_rect(2.4, 9.4, 11.2, 2.6, [96, 106, 116, 255]);
    c.fill_rect(3.2, 10.1, 3.4, 1.2, [116, 222, 128, 255]);
}

// ---- Win32 bitmap helpers ---------------------------------------------

fn dib(width: i32, height: i32, rgba: &[u8]) -> HBITMAP {
    dib_impl(width, height, rgba, false)
}

/// Image lists expect premultiplied alpha; premultiply while converting to BGRA.
fn dib_premul(width: i32, height: i32, rgba: &[u8]) -> HBITMAP {
    dib_impl(width, height, rgba, true)
}

fn dib_impl(width: i32, height: i32, rgba: &[u8], premul: bool) -> HBITMAP {
    unsafe {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = width;
        bi.bmiHeader.biHeight = -height;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut winapi::ctypes::c_void = std::ptr::null_mut();
        let hbm = CreateDIBSection(
            std::ptr::null_mut(),
            &bi,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if hbm.is_null() || bits.is_null() {
            return hbm;
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
        for i in (0..rgba.len()).step_by(4) {
            let a = rgba[i + 3] as u32;
            if premul && a < 255 {
                dst[i] = (rgba[i + 2] as u32 * a / 255) as u8;
                dst[i + 1] = (rgba[i + 1] as u32 * a / 255) as u8;
                dst[i + 2] = (rgba[i] as u32 * a / 255) as u8;
            } else {
                dst[i] = rgba[i + 2];
                dst[i + 1] = rgba[i + 1];
                dst[i + 2] = rgba[i];
            }
            dst[i + 3] = rgba[i + 3];
        }
        hbm
    }
}

fn strip(draw: &[fn(&mut Canvas)], size: usize, design: f32) -> Vec<u8> {
    let n = draw.len();
    let mut out = vec![0u8; size * size * 4 * n];
    for (i, f) in draw.iter().enumerate() {
        let mut c = Canvas::with_design(size, design);
        f(&mut c);
        let px = c.finish(size);
        for y in 0..size {
            let src = y * size * 4;
            let dst = (y * size * n + i * size) * 4;
            out[dst..dst + size * 4].copy_from_slice(&px[src..src + size * 4]);
        }
    }
    out
}

/// Builds a 1bpp AND mask for an RGBA bitmap: a set bit marks a transparent
/// pixel. Rows are written top-down to match the top-down colour DIB that goes
/// into the same icon; `CreateBitmap` copies them in the order given.
fn and_mask(rgba: &[u8], size: usize) -> Vec<u8> {
    let stride = (size + 15) / 16 * 2;
    let mut mask = vec![0u8; stride * size];
    for y in 0..size {
        for x in 0..size {
            if rgba[(y * size + x) * 4 + 3] < 128 {
                mask[y * stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    mask
}

/// Turns one RGBA square into an `HICON` with a proper transparency mask.
unsafe fn make_icon(rgba: &[u8], size: usize) -> HICON {
    let color = dib_impl(size as i32, size as i32, rgba, false);
    let mask_bits = and_mask(rgba, size);
    let mask = CreateBitmap(size as i32, size as i32, 1, 1, mask_bits.as_ptr() as *const _);
    let mut ii: ICONINFO = std::mem::zeroed();
    ii.fIcon = 1;
    ii.hbmMask = mask;
    ii.hbmColor = color;
    let icon = CreateIconIndirect(&mut ii);
    if !color.is_null() {
        DeleteObject(color as _);
    }
    if !mask.is_null() {
        DeleteObject(mask as _);
    }
    icon
}

/// Builds an image list from a horizontal strip of 32bpp icons.
///
/// Each cell is turned into an `HICON` and added with `ImageList_AddIcon`.
/// Feeding a raw 32bpp DIB to `ImageList_Add` makes comctl32 misread the row
/// stride when a mask is attached, which shears the images; the icon path has
/// no such problem and keeps the alpha channel.
fn make_imagelist(px: &[u8], size: i32, count: usize) -> HIMAGELIST {
    unsafe {
        // ILC_MASK is required: the list and tree views draw with ILD_TRANSPARENT,
        // which is a no-op without a mask, so transparent pixels would paint black.
        let il = ImageList_Create(size, size, ILC_COLOR32 | ILC_MASK, count as i32, 0);
        if il.is_null() {
            return il;
        }
        let s = size as usize;
        let mut cell = vec![0u8; s * s * 4];
        for i in 0..count {
            for y in 0..s {
                let src = (y * s * count + i * s) * 4;
                cell[y * s * 4..(y + 1) * s * 4].copy_from_slice(&px[src..src + s * 4]);
            }
            let icon = make_icon(&cell, s);
            if !icon.is_null() {
                ImageList_AddIcon(il, icon);
                winapi::um::winuser::DestroyIcon(icon);
            }
        }
        il
    }
}

fn u16_at(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}

fn u32_at(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

/// Decodes a 32bpp BI_RGB BMP into a top-down RGBA buffer of `want` x `want`.
fn bmp_rgba(data: &[u8], want: usize) -> Option<Vec<u8>> {
    if data.len() < 54 || &data[0..2] != b"BM" {
        return None;
    }
    let offset = u32_at(data, 10) as usize;
    let header = u32_at(data, 14) as usize;
    if header < 40 {
        return None;
    }
    let w = u32_at(data, 18) as i32;
    let h = u32_at(data, 22) as i32;
    let bpp = u16_at(data, 28);
    let comp = u32_at(data, 30);
    if w <= 0 || h == 0 || bpp != 32 || comp != 0 {
        return None;
    }
    let w = w as usize;
    let ah = h.unsigned_abs() as usize;
    if w != want || ah != want {
        return None;
    }
    let stride = w * 4;
    if offset + stride * ah > data.len() {
        return None;
    }
    let mut out = vec![0u8; want * want * 4];
    for y in 0..ah {
        let row = if h > 0 { ah - 1 - y } else { y };
        let src = offset + row * stride;
        for x in 0..w {
            let s = src + x * 4;
            let d = (y * w + x) * 4;
            out[d] = data[s + 2];
            out[d + 1] = data[s + 1];
            out[d + 2] = data[s];
            out[d + 3] = data[s + 3];
        }
    }
    Some(out)
}

pub fn toolbar_imagelist() -> HIMAGELIST {
    let size = TOOL_SIZE;
    let mut px = vec![0u8; size * size * 4 * TOOL_COUNT];
    let mut themed = true;
    for (i, data) in TOOL_BMPS.iter().enumerate() {
        match bmp_rgba(data, size) {
            Some(buf) => {
                for y in 0..size {
                    let src = y * size * 4;
                    let dst = (y * size * TOOL_COUNT + i * size) * 4;
                    px[dst..dst + size * 4].copy_from_slice(&buf[src..src + size * 4]);
                }
            }
            None => {
                themed = false;
                break;
            }
        }
    }
    if themed {
        // The last image is the folder pane toggle, drawn because the theme
        // pack has no such button.
        let mut c = Canvas::new(size);
        icon_folders(&mut c);
        let buf = c.finish(size);
        for y in 0..size {
            let src = y * size * 4;
            let dst = (y * size * TOOL_COUNT + 9 * size) * 4;
            px[dst..dst + size * 4].copy_from_slice(&buf[src..src + size * 4]);
        }
    } else {
        let draw: [fn(&mut Canvas); TOOL_COUNT] = [
            icon_add,
            icon_extract,
            icon_test,
            icon_view,
            icon_delete,
            icon_find,
            icon_wizard,
            icon_info,
            icon_repair,
            icon_folders,
        ];
        px = strip(&draw, size, 32.0);
    }
    make_imagelist(&px, size as i32, TOOL_COUNT)
}

pub fn small_imagelist() -> HIMAGELIST {
    let draw: [fn(&mut Canvas); 6] = [
        small_folder,
        |c| small_file(c, [96, 140, 196, 255]),
        small_archive,
        small_drive,
        small_folder_open,
        |c| small_file(c, [220, 140, 40, 255]),
    ];
    let px = strip(&draw, SMALL_SIZE, 16.0);
    make_imagelist(&px, SMALL_SIZE as i32, 6)
}

/// The green "up one level" arrow shown left of the address bar in WinRAR.
pub fn up_icon() -> HICON {
    let size = 24;
    let mut c = Canvas::with_design(size, 24.0);
    let dark = [26, 88, 24, 255];
    let light = [122, 200, 86, 255];
    let mid = [58, 140, 44, 255];
    c.poly(&[(12.0, 2.7), (21.5, 12.9), (2.5, 12.9)], dark);
    c.poly(&[(12.0, 5.1), (19.1, 12.2), (4.9, 12.2)], light);
    c.fill_rect(8.1, 11.4, 7.8, 10.5, dark);
    c.fill_rect(9.3, 11.4, 5.4, 9.6, mid);
    c.fill_rect(10.4, 11.4, 1.8, 9.6, light);
    let px = c.finish(size);
    unsafe {
        let color = dib(size as i32, size as i32, &px);
        let mask_bits = and_mask(&px, size);
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, mask_bits.as_ptr() as *const _);
        let mut ii: ICONINFO = std::mem::zeroed();
        ii.fIcon = 1;
        ii.hbmMask = mask;
        ii.hbmColor = color;
        let icon = CreateIconIndirect(&mut ii);
        if !color.is_null() {
            DeleteObject(color as _);
        }
        if !mask.is_null() {
            DeleteObject(mask as _);
        }
        icon
    }
}

pub fn app_icon() -> HICON {
    let mut c = Canvas::new(32);
    draw_app_icon(&mut c);
    let px = c.finish(32);
    unsafe {
        let color = dib(32, 32, &px);
        let mask_bits = and_mask(&px, 32);
        let mask = CreateBitmap(32, 32, 1, 1, mask_bits.as_ptr() as *const _);
        let mut ii: ICONINFO = std::mem::zeroed();
        ii.fIcon = 1;
        ii.hbmMask = mask;
        ii.hbmColor = color;
        let icon = CreateIconIndirect(&mut ii);
        if !color.is_null() {
            DeleteObject(color as _);
        }
        if !mask.is_null() {
            DeleteObject(mask as _);
        }
        icon
    }
}

#[allow(dead_code)]
pub fn menu_bitmap() -> HBITMAP {
    let mut c = Canvas::new(32);
    draw_app_icon(&mut c);
    dib(32, 32, &c.finish(32))
}

// Keep the raw types referenced so unused-import warnings stay away on older winapi.
#[allow(dead_code)]
fn _types(_: DWORD, _: UINT) {}
