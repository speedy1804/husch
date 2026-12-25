//! Eigene Fensterform fuer beliebig runde Ecken. Windows selbst kennt nur eckig, 4 und 8 Pixel.
//! Sonst malt Husch deshalb selbst, was Windows bei 8 Pixeln mitliefert: den unscharfen
//! Hintergrund (Windows.UI.Composition), die geglaetteten Ecken, den Rand und den Schatten.
use crate::{gfx::{Gfx, Layer, rect}, launcher::attr, theme::Theme};
use std::cell::RefCell;
use windows::{
    Foundation::{IPropertyValue, PropertyValue, TimeSpan},
    Graphics::Effects::{IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl},
    System::DispatcherQueueController,
    UI::Composition::{Compositor, CompositionEffectSourceParameter, Desktop::DesktopWindowTarget, RectangleClip, SpriteVisual},
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::*, DirectComposition::*, Dwm::*},
        System::{
            LibraryLoader::GetModuleHandleW,
            WinRT::{
                Composition::ICompositorDesktopInterop, CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
                DispatcherQueueOptions,
                Graphics::Direct2D::{GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl},
            },
        },
        UI::WindowsAndMessaging::*,
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

const CLASS: PCWSTR = w!("HuschShadow");
/// So weit reicht der Schatten ueber das Fenster hinaus.
const REACH: f32 = 70.0;

thread_local! {
    /// Windows.UI.Composition braucht eine Warteschlange, je Thread genau eine.
    static QUEUE: RefCell<Option<DispatcherQueueController>> = const { RefCell::new(None) };
}

/// Die Radien, die Windows von sich aus kann. Dann ist hier nichts zu tun.
pub fn native(radius: u32) -> bool {
    radius == 0 || radius == 8
}

/// Farben umrechnen wie das Acrylic von Windows: Helles und Dunkles rueckt zusammen, der Farbton
/// bleibt. Die Werte sind an Bildern des echten Acrylic ausgemessen.
fn matrix(dark: bool) -> [f32; 20] {
    // Anteil Farbton, Anteil Helligkeit, eigene Helligkeit
    let (hue, light, own) = if dark { (0.90, 0.32, 0.225) } else { (0.73, 0.32, 0.545) };
    let lum = [0.30, 0.59, 0.11];
    let mut m = [0.0; 20];
    for i in 0..3 {
        for o in 0..3 {
            m[i * 4 + o] = if i == o { hue } else { 0.0 } - (hue - light) * lum[i];
        }
        m[16 + i] = own;
    }
    m[15] = 1.0;
    m
}

/// Farbmatrix von Direct2D in der Form, in der Windows.UI.Composition sie annimmt
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Recolor {
    matrix: [f32; 20],
    source: CompositionEffectSourceParameter,
}

impl IGraphicsEffectSource_Impl for Recolor_Impl {}
impl IGraphicsEffect_Impl for Recolor_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectD2D1Interop_Impl for Recolor_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(CLSID_D2D1ColorMatrix)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(3)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingleArray(&self.matrix)?,
            // D2D1_ALPHA_MODE_PREMULTIPLIED
            1 => PropertyValue::CreateUInt32(1)?,
            2 => PropertyValue::CreateBoolean(true)?,
            _ => return Err(E_INVALIDARG.into()),
        }
        .cast()
    }
    fn GetSource(&self, _: u32) -> Result<IGraphicsEffectSource> {
        self.source.cast()
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}

/// Unscharfer Hintergrund hinter dem Inhalt des Fensters
struct Glass {
    make: Compositor,
    _target: DesktopWindowTarget,
    sprite: SpriteVisual,
    clip: RectangleClip,
}

impl Glass {
    fn new(hwnd: HWND) -> Result<Self> {
        QUEUE.with(|q| -> Result<()> {
            let mut q = q.borrow_mut();
            if q.is_none() {
                let o = DispatcherQueueOptions {
                    dwSize: size_of::<DispatcherQueueOptions>() as u32,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_NONE,
                };
                *q = Some(unsafe { CreateDispatcherQueueController(o)? });
            }
            Ok(())
        })?;
        let make = Compositor::new()?;
        let target = unsafe { make.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)? };
        let sprite = make.CreateSpriteVisual()?;
        let z = Vector2::default();
        let clip = make.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, 0.0, 0.0, z, z, z, z)?;
        sprite.SetClip(&clip)?;
        target.SetRoot(&sprite)?;
        attr(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, BOOL(1));
        Ok(Self { make, _target: target, sprite, clip })
    }

    fn set_theme(&self, dark: bool) -> Result<()> {
        let source = CompositionEffectSourceParameter::Create(h!("back"))?;
        let effect: IGraphicsEffect = Recolor { matrix: matrix(dark), source }.into();
        let brush = self.make.CreateEffectFactory(&effect)?.CreateBrush()?;
        brush.SetSourceParameter(h!("back"), &self.make.CreateHostBackdropBrush()?)?;
        self.sprite.SetBrush(&brush)
    }

    fn fit(&self, w: f32, h: f32, r: f32) -> Result<()> {
        self.sprite.SetSize(Vector2 { x: w, y: h })?;
        self.clip.SetRight(w)?;
        self.clip.SetBottom(h)?;
        let v = Vector2 { x: r, y: r };
        self.clip.SetTopLeftRadius(v)?;
        self.clip.SetTopRightRadius(v)?;
        self.clip.SetBottomLeftRadius(v)?;
        self.clip.SetBottomRightRadius(v)
    }

    fn fade(&self, from: f32, to: f32, secs: f32) -> Result<()> {
        self.sprite.StopAnimation(h!("Opacity"))?;
        if secs <= 0.0 {
            return self.sprite.SetOpacity(to);
        }
        let a = self.make.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, from)?;
        a.InsertKeyFrame(1.0, to)?;
        a.SetDuration(TimeSpan { duration: (secs * 1e7) as i64 })?;
        self.sprite.StartAnimation(h!("Opacity"), &a)
    }
}

/// Schatten und Rand in einem eigenen Fenster dahinter, durch das man hindurchklickt
struct Shadow {
    hwnd: HWND,
    _target: IDCompositionTarget,
    root: Layer,
    /// Reihum ab links oben: Ecke, Kante, Ecke, …
    parts: Vec<Layer>,
    /// Fuer diesen Radius, Rand und diese Farben gemalt
    drawn: Option<(i32, i32, bool)>,
}

impl Drop for Shadow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Deckkraft von Schatten und Rand an einer Stelle, gemessen vom Mittelpunkt der naechsten Ecke
/// nach aussen. Nur vom Abstand und der Richtung abhaengig, deshalb passen Ecken und Kanten
/// bei jeder Fenstergroesse aneinander.
fn shade(x: f32, y: f32, r: f32, scale: f32, line: f32, dark: bool) -> (f32, f32) {
    let len = x.hypot(y);
    let d = len - r;
    // Nach unten staerker und weiter, als kaeme das Licht von oben. Ausgemessen am Schatten von Windows.
    let down = if len > 0.0 { y / len } else { 0.0 };
    let far = 36.0 + if down > 0.0 { REACH - 36.0 } else { 8.0 } * down;
    let k = (1.0 - d.max(0.0) / (far * scale)).clamp(0.0, 1.0);
    let shadow = if dark { 1.0 } else { 0.5 } * (0.37 + 0.15 * down) * k.powf(1.8);
    let out = (d + 0.5).clamp(0.0, 1.0);
    (shadow * out, out.min((line + 0.5 - d).clamp(0.0, 1.0)))
}

/// Bild eines Teils mit vormultipliziertem Alpha. `at` gibt fuer einen Punkt die Lage zur Ecke an.
fn pixels(w: usize, h: usize, dark: bool, at: impl Fn(f32, f32) -> (f32, f32)) -> Vec<u8> {
    let mut px = Vec::with_capacity(w * h * 4);
    let (ink, a) = if dark { (1.0, 0.20) } else { (0.0, 0.10) };
    for y in 0..h {
        for x in 0..w {
            let (shadow, line) = at(x as f32 + 0.5, y as f32 + 0.5);
            let line = line * a;
            let c = (line * ink * 255.0).round() as u8;
            px.extend([c, c, c, ((line + shadow * (1.0 - line)) * 255.0).round() as u8]);
        }
    }
    px
}

impl Shadow {
    fn new(gfx: &Gfx) -> Result<Self> {
        unsafe {
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            // Beim zweiten Mal gibt es die Klasse schon.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: CLASS, ..Default::default() });
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                CLASS,
                None,
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(inst),
                None,
            )?;
            let build = || -> Result<_> {
                SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
                attr(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, BOOL(1));
                let target = gfx.dcomp.CreateTargetForHwnd(hwnd, true)?;
                let root = gfx.layer()?;
                let parts = (0..8).map(|_| gfx.layer()).collect::<Result<Vec<_>>>()?;
                for p in &parts {
                    p.visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
                    p.visual.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
                    root.visual.AddVisual(&p.visual, true, None)?;
                }
                target.SetRoot(&root.visual)?;
                Ok((target, root, parts))
            };
            match build() {
                Ok((target, root, parts)) => Ok(Self { hwnd, _target: target, root, parts, drawn: None }),
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    Err(e)
                }
            }
        }
    }

    /// Legt die acht Teile um ein Fenster dieser Groesse, alles in echten Pixeln.
    fn fit(&mut self, gfx: &Gfx, (w, h): (i32, i32), r: i32, reach: i32, dark: bool) -> Result<()> {
        let corner = r + reach;
        if self.drawn != Some((r, reach, dark)) {
            let line = (reach as f32 / REACH).round().max(1.0);
            let (rf, c) = (r as f32, corner as f32);
            let tone = |x: f32, y: f32| shade(x, y, rf, reach as f32 / REACH, line, dark);
            for (i, p) in self.parts.iter_mut().enumerate() {
                let (w, h) = match i {
                    1 | 5 => (8, reach),
                    3 | 7 => (reach, 8),
                    _ => (corner, corner),
                };
                let px = pixels(w as usize, h as usize, dark, |x, y| match i {
                    0 => tone(c - x, y - c),
                    1 => tone(0.0, y - c),
                    2 => tone(x, y - c),
                    3 => tone(x + rf, 0.0),
                    4 => tone(x, y),
                    5 => tone(0.0, y + rf),
                    6 => tone(c - x, y),
                    _ => tone(c - x, 0.0),
                });
                p.draw(gfx, w as u32, h as u32, 1.0, |c| {
                    if let Some(b) = gfx.bitmap(w as u32, h as u32, &px) {
                        let to = rect(0.0, 0.0, w as f32, h as f32);
                        unsafe { c.dc.DrawBitmap(&b, Some(&to), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) };
                    }
                    Ok(())
                })?;
            }
            self.drawn = Some((r, reach, dark));
        }
        let (long, high) = ((w - 2 * r).max(0) as f32 / 8.0, (h - 2 * r).max(0) as f32 / 8.0);
        let (right, low) = (reach + w - r, reach + h - r);
        let at = [
            (0, 0, 1.0, 1.0),
            (corner, 0, long, 1.0),
            (right, 0, 1.0, 1.0),
            (reach + w, corner, 1.0, high),
            (right, low, 1.0, 1.0),
            (corner, reach + h, long, 1.0),
            (0, low, 1.0, 1.0),
            (0, corner, 1.0, high),
        ];
        for (p, (x, y, sx, sy)) in self.parts.iter().zip(at) {
            let m = Matrix3x2 { m11: sx, m12: 0.0, m21: 0.0, m22: sy, m31: x as f32, m32: y as f32 };
            unsafe { p.visual.SetTransform2(&m)? };
        }
        Ok(())
    }
}

/// Alles zusammen; gibt es nur, solange ein anderer Radius als der von Windows eingestellt ist.
pub struct Shape {
    hwnd: HWND,
    gfx: Gfx,
    /// Ebene ueber dem ganzen Inhalt, an ihr haengt der Zuschnitt
    root: Layer,
    clip: IDCompositionRectangleClip,
    glass: Glass,
    shadow: Shadow,
    dark: bool,
}

impl Drop for Shape {
    /// Ab hier malt wieder Windows.
    fn drop(&mut self) {
        unsafe {
            let _ = self.root.visual.SetClip(None);
        }
        let _ = self.root.opacity(1.0);
        attr(self.hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, BOOL(0));
    }
}

impl Shape {
    /// `root`: oberste Ebene des Fensters
    pub fn new(gfx: &Gfx, hwnd: HWND, root: &IDCompositionVisual2, theme: Theme) -> Result<Self> {
        let clip = unsafe { gfx.dcomp.CreateRectangleClip()? };
        let glass = Glass::new(hwnd)?;
        let shadow = Shadow::new(gfx)?;
        let mut s = Self { hwnd, gfx: gfx.clone(), root: Layer::over(root), clip, glass, shadow, dark: theme.dark };
        s.set_theme(theme)?;
        unsafe { s.root.visual.SetClip(&s.clip)? };
        Ok(s)
    }

    pub fn set_theme(&mut self, t: Theme) -> Result<()> {
        self.dark = t.dark;
        self.glass.set_theme(t.dark)?;
        // Ohne Transparenzeffekte ist der Grund deckend, der Hintergrund waere umsonst berechnet.
        self.glass.sprite.SetIsVisible(t.transparency)
    }

    /// Passt alles an ein Fenster an, das in echten Pixeln an dieser Stelle liegt.
    /// `show`: der Schatten soll zu sehen sein.
    pub fn fit(&mut self, at: RECT, radius: f32, scale: f32, show: bool) -> Result<()> {
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        let r = ((radius * scale).round() as i32).min(w.min(h) / 2);
        let reach = (REACH * scale).round() as i32;
        let rf = r as f32;
        unsafe {
            let c = &self.clip;
            c.SetLeft2(0.0)?;
            c.SetTop2(0.0)?;
            c.SetRight2(w as f32)?;
            c.SetBottom2(h as f32)?;
            for f in [
                IDCompositionRectangleClip::SetTopLeftRadiusX2,
                IDCompositionRectangleClip::SetTopLeftRadiusY2,
                IDCompositionRectangleClip::SetTopRightRadiusX2,
                IDCompositionRectangleClip::SetTopRightRadiusY2,
                IDCompositionRectangleClip::SetBottomLeftRadiusX2,
                IDCompositionRectangleClip::SetBottomLeftRadiusY2,
                IDCompositionRectangleClip::SetBottomRightRadiusX2,
                IDCompositionRectangleClip::SetBottomRightRadiusY2,
            ] {
                f(c, rf)?;
            }
            self.glass.fit(w as f32, h as f32, rf)?;
            self.shadow.fit(&self.gfx, (w, h), r, reach, self.dark)?;
            self.gfx.commit()?;
            let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            SetWindowPos(self.shadow.hwnd, Some(self.hwnd), at.left - reach, at.top - reach, w + 2 * reach, h + 2 * reach, flags)
        }
    }

    /// Blendet das ganze Fenster ein oder aus. `secs` = 0 springt sofort. Der Aufrufer schliesst mit `commit` ab.
    pub fn fade(&mut self, to: f32, secs: f32) -> Result<()> {
        let from = 1.0 - to;
        self.glass.fade(from, to, secs)?;
        for l in [&self.root, &self.shadow.root] {
            if secs > 0.0 { l.animate_opacity(&self.gfx.ease(from, to, secs)?)? } else { l.opacity(to)? }
        }
        Ok(())
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.shadow.hwnd, SW_HIDE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shadow_fits_together() {
        let s = |x: f32, y: f32| shade(x, y, 20.0, 1.0, 1.0, true);
        // Unter dem Fenster liegt nichts, sonst wuerde das Glas dunkler; aussen laeuft es auf null aus.
        assert_eq!(s(10.0, 10.0), (0.0, 0.0));
        assert_eq!(s(0.0, 20.0 + REACH).0, 0.0);
        assert!(s(0.0, 25.0).0 > s(25.0, 0.0).0 && s(25.0, 0.0).0 > s(0.0, -25.0).0);
        assert_eq!((s(20.5, 0.0).1, s(22.0, 0.0).1), (1.0, 0.0));
        // Grau bleibt grau, und nichts laeuft ueber.
        for dark in [true, false] {
            let m = matrix(dark);
            for g in [0.0, 1.0] {
                let c: Vec<f32> = (0..3).map(|o| (0..3).map(|i| g * m[i * 4 + o]).sum::<f32>() + m[16 + o]).collect();
                assert!(c.iter().all(|v| (v - c[0]).abs() < 1e-5 && (0.0..=1.0).contains(v)), "{c:?}");
            }
        }
        assert!(native(0) && native(8) && !native(20));
    }
}
