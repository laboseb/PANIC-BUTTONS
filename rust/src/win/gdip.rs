//! Enveloppe minimale et sure de GDI+ (API « plate » de gdiplus.dll).
//!
//! Chaque objet GDI+ est detenu par une structure qui le libere a sa
//! destruction. Le dessin se fait toujours dans une [`Canvas`] : une section
//! DIB 32 bits a alpha premultiplie, directement utilisable par
//! `UpdateLayeredWindow` (overlay) ou par `BitBlt` (fenetre).

#![allow(clippy::too_many_arguments)]

use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDIBits, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows_sys::Win32::Graphics::GdiPlus as gp;

use super::util::utf16;

// Constantes GDI+ (gdiplusenums.h / gdipluspixelformats.h).
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
const SMOOTHING_ANTIALIAS_8X8: i32 = 5;
const TEXT_ANTIALIAS: i32 = 4;
const TEXT_ANTIALIAS_GRIDFIT: i32 = 3;
const PIXEL_OFFSET_HALF: i32 = 4;
const UNIT_PIXEL: i32 = 2;
const FILL_ALTERNATE: i32 = 0;
const MATRIX_APPEND: i32 = 1;
const COMBINE_REPLACE: i32 = 0;
const LINE_CAP_ROUND: i32 = 2;
const LINE_JOIN_ROUND: i32 = 2;
const STRING_ALIGN_CENTER: i32 = 1;
const STRING_ALIGN_NEAR: i32 = 0;
const STRING_FORMAT_NO_WRAP: i32 = 0x0000_1000;
const LINEAR_MODE_VERTICAL: i32 = 1;
const LINEAR_MODE_HORIZONTAL: i32 = 0;
const WRAP_TILE_FLIP_XY: i32 = 3;

pub const FONT_REGULAR: i32 = 0;
pub const FONT_BOLD: i32 = 1;
pub const FONT_BOLD_ITALIC: i32 = 3;

/// Couleur ARGB 32 bits.
pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// Meme couleur, opacite multipliee par `k` (0..1).
pub fn fade(c: u32, k: f32) -> u32 {
    let a = ((c >> 24) as f32 * k.clamp(0.0, 1.0)).round() as u32;
    (a << 24) | (c & 0x00FF_FFFF)
}

/// Melange lineaire de deux couleurs.
pub fn mix(c1: u32, c2: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| -> u32 {
        let a = ((c1 >> s) & 0xFF) as f32;
        let b = ((c2 >> s) & 0xFF) as f32;
        ((a + (b - a) * t).round() as u32) << s
    };
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// Eclaircit (k > 0) ou assombrit (k < 0) une couleur, alpha conserve.
pub fn shade(c: u32, k: f32) -> u32 {
    let target = if k >= 0.0 { 0xFFFF_FFFF } else { 0xFF00_0000 };
    let m = mix(c, target, k.abs());
    (c & 0xFF00_0000) | (m & 0x00FF_FFFF)
}

// ---------------------------------------------------------------------------
//  Demarrage de GDI+
// ---------------------------------------------------------------------------

pub struct Gdiplus(usize);

impl Gdiplus {
    pub fn start() -> Option<Gdiplus> {
        let input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let mut token = 0usize;
        let st = unsafe { gp::GdiplusStartup(&mut token, &input, null_mut()) };
        (st == 0).then_some(Gdiplus(token))
    }
}

impl Drop for Gdiplus {
    fn drop(&mut self) {
        unsafe { gp::GdiplusShutdown(self.0) };
    }
}

// ---------------------------------------------------------------------------
//  Objets
// ---------------------------------------------------------------------------

pub struct Brush(*mut gp::GpBrush);

impl Drop for Brush {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { gp::GdipDeleteBrush(self.0) };
        }
    }
}

impl Brush {
    pub fn solid(color: u32) -> Brush {
        let mut b: *mut gp::GpSolidFill = null_mut();
        unsafe { gp::GdipCreateSolidFill(color, &mut b) };
        Brush(b as *mut gp::GpBrush)
    }

    /// Degrade radial elliptique : `center` au point (fx, fy), `edge` au bord.
    pub fn radial(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fx: f32,
        fy: f32,
        center: u32,
        edge: u32,
    ) -> Brush {
        let path = Path::new();
        unsafe { gp::GdipAddPathEllipse(path.0, x, y, w, h) };
        let mut b: *mut gp::GpPathGradient = null_mut();
        unsafe {
            gp::GdipCreatePathGradientFromPath(path.0, &mut b);
            if !b.is_null() {
                gp::GdipSetPathGradientCenterColor(b, center);
                let mut n = 1i32;
                gp::GdipSetPathGradientSurroundColorsWithCount(b, &edge, &mut n);
                let p = gp::PointF { X: fx, Y: fy };
                gp::GdipSetPathGradientCenterPoint(b, &p);
            }
        }
        Brush(b as *mut gp::GpBrush)
    }

    /// Degrade lineaire vertical (haut -> bas) ou horizontal.
    pub fn linear(x: f32, y: f32, w: f32, h: f32, c1: u32, c2: u32, vertical: bool) -> Brush {
        let r = gp::RectF {
            X: x,
            Y: y,
            Width: w.max(1.0),
            Height: h.max(1.0),
        };
        let mode = if vertical {
            LINEAR_MODE_VERTICAL
        } else {
            LINEAR_MODE_HORIZONTAL
        };
        let mut b: *mut gp::GpLineGradient = null_mut();
        unsafe { gp::GdipCreateLineBrushFromRect(&r, c1, c2, mode, WRAP_TILE_FLIP_XY, &mut b) };
        Brush(b as *mut gp::GpBrush)
    }
}

pub struct Pen(*mut gp::GpPen);

impl Drop for Pen {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { gp::GdipDeletePen(self.0) };
        }
    }
}

impl Pen {
    pub fn new(color: u32, width: f32) -> Pen {
        let mut p: *mut gp::GpPen = null_mut();
        unsafe { gp::GdipCreatePen1(color, width.max(0.1), UNIT_PIXEL, &mut p) };
        Pen(p)
    }

    /// Plume a extremites et jointures arrondies.
    pub fn round(color: u32, width: f32) -> Pen {
        let p = Pen::new(color, width);
        unsafe {
            gp::GdipSetPenStartCap(p.0, LINE_CAP_ROUND);
            gp::GdipSetPenEndCap(p.0, LINE_CAP_ROUND);
            gp::GdipSetPenLineJoin(p.0, LINE_JOIN_ROUND);
        }
        p
    }
}

pub struct Path(*mut gp::GpPath);

impl Drop for Path {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { gp::GdipDeletePath(self.0) };
        }
    }
}

impl Default for Path {
    fn default() -> Self {
        Self::new()
    }
}

impl Path {
    pub fn new() -> Path {
        let mut p: *mut gp::GpPath = null_mut();
        unsafe { gp::GdipCreatePath(FILL_ALTERNATE, &mut p) };
        Path(p)
    }

    pub fn polygon(&self, pts: &[(f32, f32)]) -> &Self {
        let v: Vec<gp::PointF> = pts
            .iter()
            .map(|&(x, y)| gp::PointF { X: x, Y: y })
            .collect();
        unsafe { gp::GdipAddPathPolygon(self.0, v.as_ptr(), v.len() as i32) };
        self
    }

    /// Rectangle aux coins arrondis.
    pub fn round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32) -> &Self {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.5);
        let d = 2.0 * r;
        unsafe {
            gp::GdipStartPathFigure(self.0);
            gp::GdipAddPathArc(self.0, x, y, d, d, 180.0, 90.0);
            gp::GdipAddPathArc(self.0, x + w - d, y, d, d, 270.0, 90.0);
            gp::GdipAddPathArc(self.0, x + w - d, y + h - d, d, d, 0.0, 90.0);
            gp::GdipAddPathArc(self.0, x, y + h - d, d, d, 90.0, 90.0);
            gp::GdipClosePathFigure(self.0);
        }
        self
    }
}

pub struct Font {
    family: *mut gp::GpFontFamily,
    font: *mut gp::GpFont,
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            if !self.font.is_null() {
                gp::GdipDeleteFont(self.font);
            }
            if !self.family.is_null() {
                gp::GdipDeleteFontFamily(self.family);
            }
        }
    }
}

impl Font {
    /// Police en pixels. Essaie Segoe UI, puis des polices de repli presentes
    /// sur toute installation de Windows.
    pub fn new(px: f32, style: i32) -> Font {
        Self::from_list(
            &["Segoe UI", "Tahoma", "Arial", "Microsoft Sans Serif"],
            px,
            style,
        )
    }

    /// Police a chasse fixe (encadres de commandes).
    pub fn mono(px: f32) -> Font {
        Self::from_list(
            &[
                "Consolas",
                "Lucida Console",
                "Courier New",
                "Segoe UI",
                "Tahoma",
                "Arial",
            ],
            px,
            FONT_REGULAR,
        )
    }

    fn from_list(names: &[&str], px: f32, style: i32) -> Font {
        for &name in names {
            let n = super::util::wide(name);
            let mut fam: *mut gp::GpFontFamily = null_mut();
            let st = unsafe { gp::GdipCreateFontFamilyFromName(n.as_ptr(), null_mut(), &mut fam) };
            if st == 0 && !fam.is_null() {
                let mut f: *mut gp::GpFont = null_mut();
                unsafe { gp::GdipCreateFont(fam, px.max(1.0), style, UNIT_PIXEL, &mut f) };
                if !f.is_null() {
                    return Font {
                        family: fam,
                        font: f,
                    };
                }
                unsafe { gp::GdipDeleteFontFamily(fam) };
            }
        }
        Font {
            family: null_mut(),
            font: null_mut(),
        }
    }
}

struct Format(*mut gp::GpStringFormat);

impl Drop for Format {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { gp::GdipDeleteStringFormat(self.0) };
        }
    }
}

impl Format {
    /// Bloc de texte : aligne en haut, replie aux mots.
    fn block(center: bool) -> Format {
        let mut f: *mut gp::GpStringFormat = null_mut();
        unsafe {
            gp::GdipCreateStringFormat(0, 0, &mut f);
            gp::GdipSetStringFormatAlign(
                f,
                if center {
                    STRING_ALIGN_CENTER
                } else {
                    STRING_ALIGN_NEAR
                },
            );
            gp::GdipSetStringFormatLineAlign(f, STRING_ALIGN_NEAR);
        }
        Format(f)
    }

    fn new(center: bool, nowrap: bool) -> Format {
        let mut f: *mut gp::GpStringFormat = null_mut();
        let flags = if nowrap { STRING_FORMAT_NO_WRAP } else { 0 };
        unsafe {
            gp::GdipCreateStringFormat(flags, 0, &mut f);
            let h = if center {
                STRING_ALIGN_CENTER
            } else {
                STRING_ALIGN_NEAR
            };
            gp::GdipSetStringFormatAlign(f, h);
            gp::GdipSetStringFormatLineAlign(f, STRING_ALIGN_CENTER);
        }
        Format(f)
    }
}

// ---------------------------------------------------------------------------
//  Surface de dessin
// ---------------------------------------------------------------------------

/// Section DIB 32 bits premultipliee + contexte GDI+ qui dessine dedans.
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    image: *mut gp::GpBitmap,
    g: *mut gp::GpGraphics,
    /// Repere de base (decalage x, y et echelle) : permet de dessiner une
    /// scene complete en miniature, par exemple dans l'aide.
    origin: std::cell::Cell<(f32, f32, f32)>,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            if !self.g.is_null() {
                gp::GdipDeleteGraphics(self.g);
            }
            if !self.image.is_null() {
                gp::GdipDisposeImage(self.image as *mut gp::GpImage);
            }
            if !self.dc.is_null() {
                SelectObject(self.dc, self.old);
                DeleteDC(self.dc);
            }
            if !self.bmp.is_null() {
                DeleteObject(self.bmp);
            }
        }
    }
}

impl Canvas {
    /// `layered` : rendu destine a une fenetre a transparence par pixel (le
    /// lissage ClearType y est impossible, on prend le lissage en niveaux de
    /// gris).
    pub fn new(w: i32, h: i32, layered: bool) -> Option<Canvas> {
        let w = w.max(1);
        let h = h.max(1);
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h; // de haut en bas
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(null_mut());
            let old = SelectObject(dc, bmp);
            let mut image: *mut gp::GpBitmap = null_mut();
            gp::GdipCreateBitmapFromScan0(
                w,
                h,
                w * 4,
                PIXEL_FORMAT_32BPP_PARGB,
                bits as *const u8,
                &mut image,
            );
            let mut g: *mut gp::GpGraphics = null_mut();
            if !image.is_null() {
                gp::GdipGetImageGraphicsContext(image as *mut gp::GpImage, &mut g);
            }
            let c = Canvas {
                w,
                h,
                dc,
                bmp,
                old,
                image,
                g,
                origin: std::cell::Cell::new((0.0, 0.0, 1.0)),
            };
            if g.is_null() {
                return None;
            }
            gp::GdipSetSmoothingMode(g, SMOOTHING_ANTIALIAS_8X8);
            gp::GdipSetPixelOffsetMode(g, PIXEL_OFFSET_HALF);
            gp::GdipSetTextRenderingHint(
                g,
                if layered {
                    TEXT_ANTIALIAS
                } else {
                    TEXT_ANTIALIAS_GRIDFIT
                },
            );
            gp::GdipGraphicsClear(g, 0);
            Some(c)
        }
    }

    /// Enregistre l'image (apres `flush`) en BMP 32 bits, pour la
    /// documentation (`--export-figures`).
    pub fn save_bmp(&self, path: &std::path::Path) -> bool {
        let (w, h) = (self.w, self.h);
        let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;
        let mut px = vec![0u8; (w * h * 4) as usize];
        let n = unsafe {
            GetDIBits(
                self.dc,
                self.bmp,
                0,
                h as u32,
                px.as_mut_ptr() as *mut c_void,
                &mut bi,
                DIB_RGB_COLORS,
            )
        };
        if n == 0 {
            return false;
        }
        let mut out = Vec::with_capacity(54 + px.len());
        let size = 54 + px.len() as u32;
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&(-h).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(px.len() as u32).to_le_bytes());
        out.extend_from_slice(&[0u8; 16]);
        out.extend_from_slice(&px);
        std::fs::write(path, out).is_ok()
    }

    /// Termine le dessin : GDI+ ecrit dans la section DIB de facon
    /// differee, il faut detruire son contexte avant de lire les pixels.
    pub fn flush(&mut self) {
        unsafe {
            if !self.g.is_null() {
                gp::GdipDeleteGraphics(self.g);
                self.g = null_mut();
            }
            if !self.image.is_null() {
                gp::GdipDisposeImage(self.image as *mut gp::GpImage);
                self.image = null_mut();
            }
        }
    }

    fn ok(&self) -> bool {
        !self.g.is_null()
    }

    pub fn clear(&self, color: u32) {
        if self.ok() {
            unsafe { gp::GdipGraphicsClear(self.g, color) };
        }
    }

    pub fn fill_ellipse(&self, b: &Brush, x: f32, y: f32, w: f32, h: f32) {
        if self.ok() && !b.0.is_null() {
            unsafe { gp::GdipFillEllipse(self.g, b.0, x, y, w, h) };
        }
    }

    pub fn fill_circle(&self, b: &Brush, cx: f32, cy: f32, r: f32) {
        self.fill_ellipse(b, cx - r, cy - r, 2.0 * r, 2.0 * r);
    }

    pub fn draw_ellipse(&self, p: &Pen, x: f32, y: f32, w: f32, h: f32) {
        if self.ok() && !p.0.is_null() {
            unsafe { gp::GdipDrawEllipse(self.g, p.0, x, y, w, h) };
        }
    }

    pub fn draw_circle(&self, p: &Pen, cx: f32, cy: f32, r: f32) {
        self.draw_ellipse(p, cx - r, cy - r, 2.0 * r, 2.0 * r);
    }

    pub fn draw_arc(&self, p: &Pen, cx: f32, cy: f32, r: f32, start: f32, sweep: f32) {
        if self.ok() && !p.0.is_null() && sweep.abs() > 0.01 {
            unsafe { gp::GdipDrawArc(self.g, p.0, cx - r, cy - r, 2.0 * r, 2.0 * r, start, sweep) };
        }
    }

    pub fn line(&self, p: &Pen, x1: f32, y1: f32, x2: f32, y2: f32) {
        if self.ok() && !p.0.is_null() {
            unsafe { gp::GdipDrawLine(self.g, p.0, x1, y1, x2, y2) };
        }
    }

    pub fn fill_rect(&self, b: &Brush, x: f32, y: f32, w: f32, h: f32) {
        if self.ok() && !b.0.is_null() {
            unsafe { gp::GdipFillRectangle(self.g, b.0, x, y, w, h) };
        }
    }

    pub fn fill_polygon(&self, b: &Brush, pts: &[(f32, f32)]) {
        if self.ok() && !b.0.is_null() && pts.len() >= 3 {
            let v: Vec<gp::PointF> = pts
                .iter()
                .map(|&(x, y)| gp::PointF { X: x, Y: y })
                .collect();
            unsafe { gp::GdipFillPolygon(self.g, b.0, v.as_ptr(), v.len() as i32, FILL_ALTERNATE) };
        }
    }

    pub fn fill_path(&self, b: &Brush, p: &Path) {
        if self.ok() && !b.0.is_null() && !p.0.is_null() {
            unsafe { gp::GdipFillPath(self.g, b.0, p.0) };
        }
    }

    pub fn draw_path(&self, pen: &Pen, p: &Path) {
        if self.ok() && !pen.0.is_null() && !p.0.is_null() {
            unsafe { gp::GdipDrawPath(self.g, pen.0, p.0) };
        }
    }

    pub fn clip_rect(&self, x: f32, y: f32, w: f32, h: f32) {
        if self.ok() {
            unsafe { gp::GdipSetClipRect(self.g, x, y, w, h, COMBINE_REPLACE) };
        }
    }

    pub fn reset_clip(&self) {
        if self.ok() {
            unsafe { gp::GdipResetClip(self.g) };
        }
    }

    /// Fixe le repere de base : tout ce qui suit est dessine a l'echelle
    /// `scale`, l'origine (0, 0) tombant au point (x, y) de la surface.
    pub fn set_origin(&self, x: f32, y: f32, scale: f32) {
        self.origin.set((x, y, scale));
        self.reset_transform();
    }

    fn apply_origin(&self) {
        let (x, y, s) = self.origin.get();
        unsafe {
            if (s - 1.0).abs() > f32::EPSILON {
                gp::GdipScaleWorldTransform(self.g, s, s, MATRIX_APPEND);
            }
            gp::GdipTranslateWorldTransform(self.g, x, y, MATRIX_APPEND);
        }
    }

    /// Place l'origine en (x, y) et tourne de `deg` degres autour d'elle
    /// (dans le repere de base).
    pub fn transform(&self, x: f32, y: f32, deg: f32) {
        if self.ok() {
            unsafe {
                gp::GdipResetWorldTransform(self.g);
                gp::GdipRotateWorldTransform(self.g, deg, MATRIX_APPEND);
                gp::GdipTranslateWorldTransform(self.g, x, y, MATRIX_APPEND);
            }
            self.apply_origin();
        }
    }

    pub fn reset_transform(&self) {
        if self.ok() {
            unsafe { gp::GdipResetWorldTransform(self.g) };
            self.apply_origin();
        }
    }

    /// Paragraphe : texte replie a la largeur `w`, aligne en haut a gauche
    /// (ou centre). Renvoie la hauteur occupee.
    pub fn paragraph(
        &self,
        s: &str,
        font: &Font,
        color: u32,
        x: f32,
        y: f32,
        w: f32,
        center: bool,
    ) -> f32 {
        let h = self.measure_block(s, font, w);
        if !self.ok() || font.font.is_null() || s.is_empty() {
            return h;
        }
        let t = utf16(s);
        let r = gp::RectF {
            X: x,
            Y: y,
            Width: w,
            Height: h + 4.0,
        };
        let f = Format::block(center);
        let b = Brush::solid(color);
        unsafe {
            gp::GdipDrawString(
                self.g,
                t.as_ptr(),
                t.len() as i32,
                font.font,
                &r,
                f.0,
                b.0 as *const gp::GpBrush,
            )
        };
        h
    }

    /// Hauteur d'un texte replie a la largeur `w`.
    pub fn measure_block(&self, s: &str, font: &Font, w: f32) -> f32 {
        if !self.ok() || font.font.is_null() || s.is_empty() {
            return 0.0;
        }
        let t = utf16(s);
        let r = gp::RectF {
            X: 0.0,
            Y: 0.0,
            Width: w.max(10.0),
            Height: 100_000.0,
        };
        let f = Format::block(false);
        let mut out = gp::RectF::default();
        unsafe {
            gp::GdipMeasureString(
                self.g,
                t.as_ptr(),
                t.len() as i32,
                font.font,
                &r,
                f.0,
                &mut out,
                null_mut(),
                null_mut(),
            )
        };
        out.Height
    }

    /// Ecrit un texte dans un rectangle, centre ou aligne a gauche,
    /// toujours centre verticalement.
    pub fn text(
        &self,
        s: &str,
        font: &Font,
        color: u32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        center: bool,
    ) {
        if !self.ok() || font.font.is_null() || s.is_empty() {
            return;
        }
        let t = utf16(s);
        let r = gp::RectF {
            X: x,
            Y: y,
            Width: w,
            Height: h,
        };
        let f = Format::new(center, false);
        let b = Brush::solid(color);
        unsafe {
            gp::GdipDrawString(
                self.g,
                t.as_ptr(),
                t.len() as i32,
                font.font,
                &r,
                f.0,
                b.0 as *const gp::GpBrush,
            )
        };
    }

    /// Largeur d'un texte sur une ligne.
    pub fn measure(&self, s: &str, font: &Font) -> f32 {
        if !self.ok() || font.font.is_null() || s.is_empty() {
            return 0.0;
        }
        let t = utf16(s);
        let r = gp::RectF {
            X: 0.0,
            Y: 0.0,
            Width: 100_000.0,
            Height: 10_000.0,
        };
        let f = Format::new(false, true);
        let mut out = gp::RectF::default();
        unsafe {
            gp::GdipMeasureString(
                self.g,
                t.as_ptr(),
                t.len() as i32,
                font.font,
                &r,
                f.0,
                &mut out,
                null_mut(),
                null_mut(),
            )
        };
        out.Width
    }
}
