//! Duenne Schicht um Direct3D/Direct2D/DirectWrite/DirectComposition.
//! Gezeichnet wird nur, wenn sich etwas aendert. Animationen laufen im
//! Fenstermanager (DWM) und koennen das Tippen deshalb nicht ausbremsen.
use std::cell::Cell;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, IDXGIDevice},
        },
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

/// Kopien teilen sich dieselbe Verbindung zur Grafikkarte.
#[derive(Clone)]
pub struct Gfx {
    pub dcomp: IDCompositionDesktopDevice,
    pub dwrite: IDWriteFactory,
    /// Malt in die Zwischenbilder der Ebenen
    dc: ID2D1DeviceContext,
}

pub const fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: r, bottom: b }
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            // Ohne diese Schalter legt der Treiber mehrere Hintergrund-Threads
            // an, die ein so kleines Fenster nicht braucht.
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT
                | D3D11_CREATE_DEVICE_SINGLETHREADED
                | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
            let mut kinds = vec![D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP];
            // Nur zum Vergleichen beim Messen in Testversionen.
            if cfg!(feature = "warp") {
                kinds.remove(0);
            }
            let mut d3d: Option<ID3D11Device> = None;
            let mut last = Ok(());
            for kind in kinds {
                last = D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    flags,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                );
                if last.is_ok() {
                    break;
                }
            }
            last?;
            let dxgi: IDXGIDevice = d3d.ok_or_else(Error::empty)?.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&dxgi)?;
            Ok(Self {
                dcomp: DCompositionCreateDevice2(&d2d)?,
                dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                dc: d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?,
            })
        }
    }

    pub fn format(&self, family: PCWSTR, size: f32, weight: i32) -> Result<IDWriteTextFormat> {
        unsafe {
            let f = self.dwrite.CreateTextFormat(
                family,
                None,
                DWRITE_FONT_WEIGHT(weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("de-de"),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let sign = self.dwrite.CreateEllipsisTrimmingSign(&f)?;
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            f.SetTrimming(&trim, &sign)?;
            Ok(f)
        }
    }

    pub fn layout(&self, text: &[u16], f: &IDWriteTextFormat, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        unsafe { self.dwrite.CreateTextLayout(text, f, w, h) }
    }

    pub fn width(&self, text: &str, f: &IDWriteTextFormat) -> f32 {
        let t: Vec<u16> = text.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Ok(l) = self.layout(&t, f, 4000.0, 100.0) {
            unsafe {
                let _ = l.GetMetrics(&mut m);
            }
        }
        m.widthIncludingTrailingWhitespace
    }

    pub fn layer(&self) -> Result<Layer> {
        Ok(Layer { visual: unsafe { self.dcomp.CreateVisual()? }, surface: None, buffer: None, size: (0, 0) })
    }

    /// Bild aus BGRA-Punkten mit vormultipliziertem Alpha
    pub fn bitmap(&self, w: u32, h: u32, px: &[u8]) -> Option<ID2D1Bitmap> {
        if px.len() as u64 != w as u64 * h as u64 * 4 {
            return None;
        }
        let kind = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let dc: &ID2D1RenderTarget = &self.dc;
        unsafe { dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as _), w * 4, &kind).ok() }
    }

    /// Malt in ein eigenes Bild statt in ein Fenster. `w`/`h` in echten Pixeln, gemalt wird in DIPs.
    pub fn shot(&self, w: u32, h: u32, scale: f32, f: impl FnOnce(&Canvas)) -> Result<ID2D1Bitmap1> {
        let kind = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let dc = &self.dc;
        unsafe {
            let b = dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &kind)?;
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            dc.SetTarget(&b);
            dc.BeginDraw();
            dc.SetDpi(96.0 * scale, 96.0 * scale);
            dc.SetTransform(&Matrix3x2::identity());
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            f(&Canvas { dc, brush, alpha: Cell::new(1.0), page: Cell::new(1.0) });
            let done = dc.EndDraw(None, None);
            dc.SetTarget(None);
            done.map(|_| b)
        }
    }

    pub fn commit(&self) -> Result<()> {
        unsafe { self.dcomp.Commit() }
    }

    /// Sanft auslaufende Bewegung von `from` nach `to`.
    pub fn ease(&self, from: f32, to: f32, secs: f32) -> Result<IDCompositionAnimation> {
        let d = to - from;
        unsafe {
            let a = self.dcomp.CreateAnimation()?;
            a.AddCubic(0.0, from, 3.0 * d / secs, -3.0 * d / (secs * secs), d / (secs * secs * secs))?;
            a.End(secs as f64, to)?;
            Ok(a)
        }
    }
}

/// Zwischenwert derselben Kurve, damit eine unterbrochene Bewegung ohne Sprung weitergeht.
pub fn ease_at(from: f32, to: f32, secs: f32, t: f32) -> f32 {
    let u = (t / secs).clamp(0.0, 1.0);
    from + (to - from) * (1.0 - (1.0 - u).powi(3))
}

/// Eine Zeichenflaeche, die DWM verschieben und ein-/ausblenden kann.
pub struct Layer {
    pub visual: IDCompositionVisual2,
    surface: Option<IDCompositionSurface>,
    buffer: Option<ID2D1Bitmap1>,
    size: (u32, u32),
}

impl Layer {
    /// Nur zum Ein- und Ausblenden einer Ebene, die es schon gibt
    pub fn over(visual: &IDCompositionVisual2) -> Self {
        Self { visual: visual.clone(), surface: None, buffer: None, size: (0, 0) }
    }
    pub fn opacity(&self, v: f32) -> Result<()> {
        unsafe { self.visual.cast::<IDCompositionVisual3>()?.SetOpacity2(v) }
    }
    pub fn animate_opacity(&self, a: &IDCompositionAnimation) -> Result<()> {
        unsafe { self.visual.cast::<IDCompositionVisual3>()?.SetOpacity(a) }
    }

    /// Zeichnet die Flaeche neu. `w`/`h` in echten Pixeln, gemalt wird in DIPs.
    ///
    /// Windows gibt fuer die Flaeche bei jedem Mal eine andere Stelle im Speicher heraus. Direkt dort
    /// gemalt, wuerde Text je nach Stelle mal auf-, mal abgerundet und um einen Pixel zittern. Deshalb
    /// entsteht das Bild immer am selben Ort und wird dann Pixel fuer Pixel kopiert.
    pub fn draw(&mut self, gfx: &Gfx, w: u32, h: u32, scale: f32, f: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
        unsafe {
            if self.surface.is_none() || self.buffer.is_none() || self.size != (w, h) {
                let s = gfx.dcomp.CreateSurface(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
                let kind = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                    ..Default::default()
                };
                self.buffer = Some(gfx.dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &kind)?);
                self.visual.SetContent(&s)?;
                self.surface = Some(s);
                self.size = (w, h);
            }
            let (Some(surface), Some(buffer)) = (&self.surface, &self.buffer) else { return Ok(()) };
            let dc = &gfx.dc;
            dc.SetTarget(buffer);
            dc.BeginDraw();
            dc.SetDpi(96.0 * scale, 96.0 * scale);
            dc.SetTransform(&Matrix3x2::identity());
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None);
            let r = brush.and_then(|brush| f(&Canvas { dc, brush, alpha: Cell::new(1.0), page: Cell::new(1.0) }));
            let done = dc.EndDraw(None, None);
            dc.SetTarget(None);
            done?;

            let mut off = POINT::default();
            let to: ID2D1DeviceContext = surface.BeginDraw(None, &mut off)?;
            to.SetDpi(96.0, 96.0);
            to.SetTransform(&Matrix3x2::identity());
            // Den Bereich eingrenzen, im selben Speicher liegen auch andere Flaechen.
            let area = rect(off.x as f32, off.y as f32, (off.x + w as i32) as f32, (off.y + h as i32) as f32);
            to.PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_ALIASED);
            let at = Vector2 { x: area.left, y: area.top };
            to.DrawImage(buffer, Some(&at), None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
            to.PopAxisAlignedClip();
            surface.EndDraw()?;
            r
        }
    }
}

pub struct Canvas<'a> {
    pub dc: &'a ID2D1DeviceContext,
    pub brush: ID2D1SolidColorBrush,
    /// Deckkraft fuer alles Folgende, zum Ein- und Ausblenden einzelner Teile
    pub alpha: Cell<f32>,
    /// Deckkraft einer ganzen Seite, wirkt zusaetzlich zu `alpha`
    page: Cell<f32>,
}

impl Canvas<'_> {
    fn color(&self, mut c: D2D1_COLOR_F) {
        c.a *= self.alpha.get() * self.page.get();
        unsafe { self.brush.SetColor(&c) }
    }
    /// Alles Folgende um `dx` verschoben und mit eigener Deckkraft, fuer Seitenwechsel
    pub fn page(&self, dy: f32, alpha: f32) {
        self.page.set(alpha);
        unsafe { self.dc.SetTransform(&Matrix3x2::translation(0.0, dy)) }
    }
    pub fn fill(&self, r: D2D_RECT_F, radius: f32, c: D2D1_COLOR_F) {
        unsafe {
            self.color(c);
            let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
            self.dc.FillRoundedRectangle(&rr, &self.brush);
        }
    }
    /// Verlauf von links oben nach rechts unten
    pub fn gradient(&self, r: D2D_RECT_F, radius: f32, stops: &[(f32, D2D1_COLOR_F)]) {
        let fade = |c: D2D1_COLOR_F| D2D1_COLOR_F { a: c.a * self.page.get(), ..c };
        let stops: Vec<_> = stops.iter().map(|&(position, color)| D2D1_GRADIENT_STOP { position, color: fade(color) }).collect();
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { x: r.left, y: r.top },
            endPoint: Vector2 { x: r.right, y: r.bottom },
        };
        let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
        unsafe {
            let dc: &ID2D1RenderTarget = self.dc;
            let made = dc
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|s| dc.CreateLinearGradientBrush(&line, None, &s));
            if let Ok(b) = made {
                dc.FillRoundedRectangle(&rr, &b);
            }
        }
    }
    /// Bild mit runden Ecken
    pub fn image(&self, b: &ID2D1Bitmap, r: D2D_RECT_F, radius: f32) {
        unsafe {
            let size = b.GetSize();
            let to = Matrix3x2 {
                m11: (r.right - r.left) / size.width,
                m12: 0.0,
                m21: 0.0,
                m22: (r.bottom - r.top) / size.height,
                m31: r.left,
                m32: r.top,
            };
            let how = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            let look = D2D1_BRUSH_PROPERTIES { opacity: self.alpha.get() * self.page.get(), transform: to };
            let dc: &ID2D1RenderTarget = self.dc;
            if let Ok(brush) = dc.CreateBitmapBrush(b, Some(&how), Some(&look)) {
                self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius }, &brush);
            }
        }
    }
    pub fn stroke(&self, r: D2D_RECT_F, radius: f32, width: f32, c: D2D1_COLOR_F) {
        unsafe {
            self.color(c);
            let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
            self.dc.DrawRoundedRectangle(&rr, &self.brush, width, None);
        }
    }
    pub fn text(&self, s: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, c: D2D1_COLOR_F) {
        let t: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            self.color(c);
            self.dc.DrawText(&t, f, &r, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
    pub fn layout(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: D2D1_COLOR_F) {
        unsafe {
            self.color(c);
            self.dc.DrawTextLayout(Vector2 { x, y }, l, &self.brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }
    pub fn push_clip(&self, r: D2D_RECT_F) {
        unsafe { self.dc.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }
    pub fn pop_clip(&self) {
        unsafe { self.dc.PopAxisAlignedClip() }
    }
    pub fn clip(&self, r: D2D_RECT_F, f: impl FnOnce()) {
        self.push_clip(r);
        f();
        self.pop_clip();
    }
}
