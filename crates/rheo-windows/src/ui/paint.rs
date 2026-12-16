use std::cell::Cell;
use std::io;
use std::mem::size_of;
use std::ptr::null_mut;

use rheo_render::{Area, Color, Element, Image, Role, Scene};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{Result, w};
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

const FONT_SIZE: f32 = 13.0;
const ICON_SIZE: f32 = 15.0;
const IMAGE_SIZE: f32 = 20.0;
const PADDING: f32 = 8.0;

/// Draws scenes. It uses the processor and not the graphics card, whose driver
/// takes over ten times more memory for surfaces as small as these; see
/// `docs/adr/0012-renderizado-nativo.md`.
pub(super) struct Painter {
    text: IDWriteTextFormat,
    centered: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    fonts: IDWriteFactory,
    target: ID2D1DCRenderTarget,
}

impl Painter {
    pub(super) fn new() -> Result<Self> {
        // SAFETY: in this function, COM calls with live arguments. The
        // factories do not need COM to be initialized.
        unsafe {
            let fonts: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = |family, size, alignment| -> Result<IDWriteTextFormat> {
                let format = fonts.CreateTextFormat(
                    family,
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )?;
                format.SetTextAlignment(alignment)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok(format)
            };
            let family = w!("Segoe UI Variable Text");
            let text = format(family, FONT_SIZE, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            };
            let ellipsis = fonts.CreateEllipsisTrimmingSign(&text)?;
            text.SetTrimming(&trimming, &ellipsis)?;
            let centered = format(family, FONT_SIZE, DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let icon = format(
                w!("Segoe Fluent Icons"),
                ICON_SIZE,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            )?;
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                ..Default::default()
            })?;
            Ok(Self {
                text,
                centered,
                icon,
                fonts,
                target,
            })
        }
    }

    /// Width of a text, in logical units.
    pub(super) fn measure(&self, text: &str) -> f32 {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: COM calls with live arguments.
        let measured = unsafe {
            self.fonts
                .CreateTextLayout(&units, &self.text, f32::MAX, f32::MAX)
                .and_then(|layout| layout.GetMetrics(&mut metrics))
        };
        measured.map_or(0.0, |()| metrics.widthIncludingTrailingWhitespace)
    }

    /// Draws a scene. `scale` is the number of pixels per unit.
    pub(super) fn draw(&self, canvas: &Canvas, scene: &Scene, scale: f32) -> Result<()> {
        let bounds = RECT {
            right: canvas.width,
            bottom: canvas.height,
            ..Default::default()
        };
        let target = &self.target;
        // SAFETY: the canvas keeps its device context, and COM calls receive
        // live arguments.
        unsafe {
            target.BindDC(windows::Win32::Graphics::Gdi::HDC(canvas.dc), &bounds)?;
            target.SetDpi(96.0 * scale, 96.0 * scale);
            target.BeginDraw();
            target.Clear(Some(&color(scene.background)));
            let brush = target.CreateSolidColorBrush(&color(scene.background), None);
            if let Ok(brush) = &brush {
                for element in &scene.elements {
                    self.element(element, brush);
                }
            }
            target.EndDraw(None, None)?;
            brush.map(drop)
        }
    }

    fn element(&self, element: &Element, brush: &ID2D1SolidColorBrush) {
        if let Role::Slider(amount) = element.role {
            self.slider(element, amount, brush);
            return;
        }
        let area = element.area;
        let (right, bottom) = (area.right(), area.bottom());
        let shape = |inset: f32| D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: area.left + inset,
                top: area.top + inset,
                right: right - inset,
                bottom: bottom - inset,
            },
            radiusX: element.radius(),
            radiusY: element.radius(),
        };
        let write = |text: &str, format: &IDWriteTextFormat, left: f32, right: f32| {
            let place = D2D_RECT_F {
                left,
                top: area.top,
                right,
                bottom,
            };
            let units: Vec<u16> = text.encode_utf16().collect();
            // SAFETY: COM call with live arguments, while `draw` is drawing.
            unsafe {
                self.target.DrawText(
                    &units,
                    format,
                    &place,
                    brush,
                    // With the colors of emoji.
                    D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        };
        // SAFETY: COM calls with live arguments, while `draw` is drawing.
        unsafe {
            if let Some(fill) = element.fill {
                brush.SetColor(&color(fill));
                self.target.FillRoundedRectangle(&shape(0.0), brush);
            }
            if let Some(border) = element.border {
                brush.SetColor(&color(border));
                // Half of the line inside, or it would be cut.
                let line = 1.5;
                let outline = shape(line / 2.0);
                self.target
                    .DrawRoundedRectangle(&outline, brush, line, None);
            }
            brush.SetColor(&color(element.ink));
        }
        if let (Some(image), Some(place)) = (&element.image, element.picture()) {
            // Its name says the same.
            let _ = self.image(image, place);
            return;
        }
        let mut left = area.left + PADDING;
        let slot = element.icon_width();
        if let Some(image) = &element.image {
            // Without it the text is enough.
            let place = Area {
                left,
                top: (area.top + bottom - IMAGE_SIZE) / 2.0,
                width: IMAGE_SIZE,
                height: IMAGE_SIZE,
            };
            let _ = self.image(image, place);
        } else if let Some(icon) = element.icon {
            let icon = icon.to_string();
            write(&icon, &self.icon, left - 2.0, left + slot.min(24.0) - 4.0);
        }
        left += slot;
        let format = if element.centered {
            &self.centered
        } else {
            &self.text
        };
        // One unit more on each side, so that rounding does not cut letters.
        write(&element.text, format, left - 1.0, right - PADDING + 1.0);
    }
}

impl Painter {
    /// Draws a line, the part up to `amount` in another color, and a knob.
    fn slider(&self, element: &Element, amount: u8, brush: &ID2D1SolidColorBrush) {
        const LINE: f32 = 4.0;
        const KNOB: f32 = 8.0;
        let area = element.area;
        let (start, end) = element.slider_line();
        let middle = (area.top + area.bottom()) / 2.0;
        let place = start + (end - start) * f32::from(amount.min(100)) / 100.0;
        let rounded = |left, top, right, bottom, radius| D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left,
                top,
                right,
                bottom,
            },
            radiusX: radius,
            radiusY: radius,
        };
        let line = |left, right| {
            let half = LINE / 2.0;
            rounded(left, middle - half, right, middle + half, half)
        };
        let knob = rounded(
            place - KNOB,
            middle - KNOB,
            place + KNOB,
            middle + KNOB,
            KNOB,
        );
        // SAFETY: COM calls with live arguments, while `draw` is drawing.
        unsafe {
            brush.SetColor(&color(element.fill.unwrap_or(element.ink)));
            self.target.FillRoundedRectangle(&line(start, end), brush);
            brush.SetColor(&color(element.ink));
            self.target.FillRoundedRectangle(&line(start, place), brush);
            self.target.FillRoundedRectangle(&knob, brush);
            if let Some(border) = element.border {
                brush.SetColor(&color(border));
                let outline = rounded(
                    area.left + 0.75,
                    area.top + 0.75,
                    area.right() - 0.75,
                    area.bottom() - 0.75,
                    element.radius(),
                );
                self.target.DrawRoundedRectangle(&outline, brush, 1.5, None);
            }
        }
    }

    fn image(&self, image: &Image, place: Area) -> Result<()> {
        let bytes = image.size as usize * 4;
        if image.size == 0 || image.pixels.len() != bytes * image.size as usize {
            return Ok(());
        }
        let place = D2D_RECT_F {
            left: place.left,
            top: place.top,
            right: place.right(),
            bottom: place.bottom(),
        };
        let size = D2D_SIZE_U {
            width: image.size,
            height: image.size,
        };
        let format = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        // SAFETY: the pixels are as many as announced, as checked above; COM
        // calls with live arguments, while `draw` is drawing.
        unsafe {
            let pixels = Some(image.pixels.as_ptr().cast());
            let bitmap = self
                .target
                .CreateBitmap(size, pixels, bytes as u32, &format)?;
            let mode = D2D1_BITMAP_INTERPOLATION_MODE_LINEAR;
            self.target
                .DrawBitmap(&bitmap, Some(&place), 1.0, mode, None);
        }
        Ok(())
    }
}

fn color(color: Color) -> D2D1_COLOR_F {
    let [r, g, b, a] = color.channels();
    D2D1_COLOR_F { r, g, b, a }
}

/// The image of a window, with transparency.
pub(super) struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    previous: Cell<HGDIOBJ>,
    width: i32,
    height: i32,
}

impl Canvas {
    pub(super) fn new(width: i32, height: i32) -> io::Result<Self> {
        let (width, height) = (width.max(1), height.max(1));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative: the first row is the top one.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        // SAFETY: `info` describes a valid bitmap and `bits` is a live local.
        let (dc, bitmap) = unsafe {
            (
                CreateCompatibleDC(null_mut()),
                CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0),
            )
        };
        let canvas = Self {
            dc,
            bitmap,
            previous: Cell::new(null_mut()),
            width,
            height,
        };
        if dc.is_null() || bitmap.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both were just created.
        canvas.previous.set(unsafe { SelectObject(dc, bitmap) });
        Ok(canvas)
    }

    pub(super) fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    /// Device context with the image, valid while this canvas lives.
    pub(super) fn dc(&self) -> HDC {
        self.dc
    }

    /// Puts the image on a layered window.
    pub(super) fn show(&self, window: HWND) -> io::Result<()> {
        let size = SIZE {
            cx: self.width,
            cy: self.height,
        };
        let blend = BLENDFUNCTION {
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        // SAFETY: the structures are live locals, and null keeps the position
        // of the window and the palette of the screen.
        let updated = unsafe {
            UpdateLayeredWindow(
                window,
                null_mut(),
                null_mut(),
                &size,
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            )
        };
        if updated == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: created by `new` and released once. A bitmap must leave its
        // device context first. Null handles are refused without harm.
        unsafe {
            if !self.previous.get().is_null() {
                SelectObject(self.dc, self.previous.get());
            }
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
