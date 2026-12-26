//! Foto do que está atrás do menu, para a página desenhar o vidro. Fica só na memória.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;

/// Largura e altura (u32) seguidas dos pixels em BGRA, de cima para baixo.
pub fn capture(area: RECT) -> Option<Vec<u8>> {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let image = bitmap.ok().and_then(|bitmap| {
            let old = SelectObject(memory, bitmap.into());
            let copied = BitBlt(memory, 0, 0, width, height, Some(screen), area.left, area.top, SRCCOPY);
            let _ = GdiFlush();
            let image = copied.ok().map(|_| {
                let pixels = std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize);
                [&(width as u32).to_le_bytes(), &(height as u32).to_le_bytes(), pixels].concat()
            });
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
            image
        });
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_foto_traz_o_tamanho_e_todos_os_pixels() {
        // Parte fora da tela, como no menu aberto no canto.
        let photo = capture(RECT { left: -20, top: -10, right: 40, bottom: 20 }).unwrap();
        assert_eq!(photo[..8], [60, 0, 0, 0, 30, 0, 0, 0]);
        assert_eq!(photo.len(), 8 + 60 * 30 * 4);
    }
}
