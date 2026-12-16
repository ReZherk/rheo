use std::io;
use std::mem::size_of;
use std::ptr::null_mut;
use std::thread;
use std::time::{Duration, Instant};

use rheo_render::Image;
use windows::Win32::Foundation::SIZE;
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
};
use windows::core::{HRESULT, HSTRING};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, HBITMAP,
};

use crate::apps::Com;

/// What Windows answers when something is not ready yet.
const E_PENDING: HRESULT = HRESULT(0x8000_000A_u32.cast_signed());

/// How long to wait for an icon that Windows is still preparing, as it does when
/// many are asked for at the same time.
const PENDING_WAIT: Duration = Duration::from_secs(2);

/// Icon of an application or of a file, `size` pixels wide. It may take a
/// while: do not call it from a thread that has windows to attend to.
pub fn icon(target: &str, size: u32) -> io::Result<Image> {
    let _com = Com::start();
    // SAFETY: COM is ready in this thread, and the arguments are live.
    let bitmap = unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(target), None)?;
        let side = size as i32;
        let deadline = Instant::now() + PENDING_WAIT;
        loop {
            match item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY) {
                Err(error) if error.code() == E_PENDING && Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(20));
                }
                outcome => break outcome?,
            }
        }
    };
    let pixels = read(bitmap.0, size);
    // SAFETY: the bitmap was given to us to release.
    unsafe { DeleteObject(bitmap.0) };
    Ok(Image {
        size,
        pixels: pixels?,
    })
}

fn read(bitmap: HBITMAP, size: u32) -> io::Result<Vec<u8>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            // Negative: the first row is the top one.
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    // SAFETY: the buffer has the size that `info` describes, and the device
    // context is released once.
    let rows = unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let data = pixels.as_mut_ptr().cast();
        let rows = GetDIBits(dc, bitmap, 0, size, data, &mut info, DIB_RGB_COLORS);
        DeleteDC(dc);
        rows
    };
    if rows == 0 {
        return Err(io::Error::other("the icon cannot be read"));
    }
    let all = pixels.as_chunks_mut::<4>().0;
    if all.iter().all(|pixel| pixel[3] == 0) {
        // Old icons have no transparency, and say so with nothing but zeros.
        all.iter_mut().for_each(|pixel| pixel[3] = 255);
    } else if all.iter().any(|[b, g, r, a]| b.max(g).max(r) > a) {
        // Windows does not say whether the colors are multiplied by the
        // opacity, but if they were none would be above it.
        for [b, g, r, a] in all {
            for color in [b, g, r] {
                *color = (u16::from(*color) * u16::from(*a) / 255) as u8;
            }
        }
    }
    Ok(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_has_an_icon_and_what_does_not_exist_has_none() {
        let windows = std::env::var("SystemRoot").unwrap();
        let image = icon(&format!(r"{windows}\explorer.exe"), 32).unwrap();
        assert_eq!((image.size, image.pixels.len()), (32, 32 * 32 * 4));
        let pixels = image.pixels.as_chunks::<4>().0;
        assert!(pixels.iter().any(|pixel| pixel[3] == 255));
        // The painter needs the colors multiplied by the opacity.
        let multiplied = |pixel: &[u8; 4]| pixel[..3].iter().all(|color| *color <= pixel[3]);
        assert!(pixels.iter().all(multiplied));
        assert!(icon(r"c:\nothing\at all.exe", 32).is_err());
    }
}
