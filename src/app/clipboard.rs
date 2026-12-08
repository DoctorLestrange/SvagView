use arboard::{Clipboard, ImageData};
use resvg::tiny_skia::Pixmap;
use std::borrow::Cow;

pub fn copy_image_to_clipboard(pixmap: &Pixmap) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Failed to access clipboard: {}", e))?;
    let width = pixmap.width() as usize;
    let height = pixmap.height() as usize;

    // Convert tiny-skia's premultiplied RGBA into standard straight RGBA
    // to prevent dark halos and fringing when pasted into external editors/browsers
    let straight_rgba = crate::svg::pixmap_to_straight_rgba(pixmap);

    let img_data = ImageData {
        width,
        height,
        bytes: Cow::Owned(straight_rgba),
    };
    clipboard
        .set_image(img_data)
        .map_err(|e| format!("Failed to copy image to clipboard: {}", e))?;
    Ok(())
}

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Failed to access clipboard: {}", e))?;
    clipboard
        .set_text(text)
        .map_err(|e| format!("Failed to copy text to clipboard: {}", e))?;
    Ok(())
}
