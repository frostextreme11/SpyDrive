use crate::{stamp, valid, App, Index};
use base64::prelude::*;
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY},
    },
};

const EDGE: i32 = 320;
fn media(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|v| v.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg"
            | "jpeg"
            | "jfif"
            | "png"
            | "gif"
            | "webp"
            | "bmp"
            | "tif"
            | "tiff"
            | "heic"
            | "heif"
            | "avif"
            | "dng"
            | "cr2"
            | "nef"
            | "arw"
            | "mp4"
            | "mov"
            | "m4v"
            | "avi"
            | "mkv"
            | "webm"
            | "wmv"
            | "mpeg"
            | "mpg"
            | "3gp"
            | "mts"
            | "m2ts"
    )
}

// Bind requests to a current row. Drop the index lock before any disk or shell I/O.
fn lookup(db: &Index, id: u32, expected: &str) -> Option<(PathBuf, u64, u64)> {
    let n = db.nodes.get(id as usize)?;
    if n.dir || n.removed || n.ignored || !media(Path::new(n.name.as_ref())) {
        return None;
    }
    let path = db.path(id);
    (path.to_str()? == expected).then_some((path, n.size, n.modified))
}

#[tauri::command]
pub(crate) async fn thumbnail(
    app: tauri::State<'_, App>,
    generation: u64,
    id: u32,
    expected: String,
) -> Result<Option<String>, String> {
    Ok(load(&app, generation, id, expected).await)
}
async fn load(app: &App, generation: u64, id: u32, expected: String) -> Option<String> {
    let (path, size, modified) = if generation == 0 {
        let guard = app.control.preview.lock().ok()?;
        lookup(&guard.as_ref()?.index, id, &expected)?
    } else {
        let guard = app.data.lock().ok()?;
        lookup(
            &guard.as_ref().filter(|s| s.generation == generation)?.index,
            id,
            &expected,
        )?
    };
    tauri::async_runtime::spawn_blocking(move || {
        valid(&path).ok()?;
        let m = fs::symlink_metadata(&path).ok()?;
        // Do not hydrate offline/cloud placeholder files to render a preview.
        if !m.is_file()
            || m.len() != size
            || stamp(&m) != modified
            || m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0
        {
            return None;
        }
        let png = render(&path)?;
        Some(format!(
            "data:image/png;base64,{}",
            BASE64_STANDARD.encode(png)
        ))
    })
    .await
    .ok()
    .flatten()
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}
struct Dc(HDC);
impl Drop for Dc {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}

pub(super) fn render(path: &Path) -> Option<Vec<u8>> {
    // The Shell runs on a blocking worker and supplies a scaled bitmap using
    // the installed Windows thumbnail providers. Never return source file bytes.
    let (width, height, mut pixels) = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        let _apt = Apartment;
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).ok()?;
        let bitmap = Bitmap(
            item.GetImage(SIZE { cx: EDGE, cy: EDGE }, SIIGBF_THUMBNAILONLY)
                .ok()?,
        );
        let mut data = BITMAP::default();
        if GetObjectW(
            bitmap.0.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut data).cast()),
        ) == 0
        {
            return None;
        }
        let (w, h) = (data.bmWidth, data.bmHeight);
        if !(1..=EDGE).contains(&w) || !(1..=EDGE).contains(&h) {
            return None;
        }
        let dc = Dc(CreateCompatibleDC(None));
        if dc.0.is_invalid() {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut raw = vec![0u8; (w * h * 4) as usize];
        if GetDIBits(
            dc.0,
            bitmap.0,
            0,
            h as u32,
            Some(raw.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        ) != h
        {
            return None;
        }
        (w as u32, h as u32, raw)
    };
    // BI_RGB provides BGRX. Its high byte is not a reliable alpha channel.
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255
    }
    let mut buf = vec![];
    {
        let mut enc = png::Encoder::new(&mut buf, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&pixels).ok()?;
        writer.finish().ok()?;
    }
    Some(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_extensions() {
        assert!(media(Path::new("frame.JPEG")));
        assert!(media(Path::new("movie.Mp4")));
        assert!(!media(Path::new("img.jpg.exe")));
    }
}
