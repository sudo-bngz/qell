//! Qell's icon in the Dock or taskbar: Graphite, Ember or Paper
//! (`app_icon` in the config). The bundled app's own icon, the one the
//! Finder shows, is always Graphite; this one replaces it in the Dock
//! while Qell runs, and changes as soon as the setting does.

use std::sync::Arc;

use crate::config::AppIcon;

fn png(icon: AppIcon) -> &'static [u8] {
    match icon {
        AppIcon::Graphite => include_bytes!("../assets/icon/graphite.png"),
        AppIcon::Ember => include_bytes!("../assets/icon/ember.png"),
        AppIcon::Paper => include_bytes!("../assets/icon/paper.png"),
    }
}

/// The icon's pixels, for the window at start.
pub fn data(icon: AppIcon) -> egui::IconData {
    match image::load_from_memory(png(icon)) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();
            egui::IconData { rgba: rgba.into_raw(), width, height }
        }
        Err(_) => egui::IconData::default(),
    }
}

/// Switch to `icon` now: the window's icon (Linux, Windows) and the Dock's
/// (macOS, where windows have none).
pub fn set(ctx: &egui::Context, icon: AppIcon) {
    let data = data(icon);
    #[cfg(target_os = "macos")]
    dock::set(&data);
    ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(data))));
}

#[cfg(target_os = "macos")]
mod dock {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage};
    use objc2_foundation::NSSize;

    /// The same as eframe does at start, from raw pixels (an `NSImage`
    /// made from a PNG can load a wrong libpng on some macOS versions),
    /// but into a buffer AppKit owns.
    pub fn set(icon: &egui::IconData) {
        let Some(mtm) = MainThreadMarker::new() else {
            log::warn!("app icon: not on the main thread");
            return;
        };
        let (w, h) = (icon.width as usize, icon.height as usize);
        if w == 0 || icon.rgba.len() != w * h * 4 {
            return;
        }
        // SAFETY: null planes: AppKit allocates the pixel buffer itself,
        // sized from the other arguments (8-bit RGBA, not planar).
        let rep = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                w as isize,
                h as isize,
                8,
                4,
                true,
                false,
                NSDeviceRGBColorSpace,
                (w * 4) as isize,
                32,
            )
        };
        let Some(rep) = rep else {
            log::warn!("app icon: no image rep");
            return;
        };
        let data = rep.bitmapData();
        if data.is_null() || rep.bytesPerRow() as usize != w * 4 {
            log::warn!("app icon: unexpected image rep");
            return;
        }
        // SAFETY: the rep's buffer holds bytesPerRow × height bytes, which
        // was just checked to be w × 4 × h, the length of `icon.rgba`.
        unsafe { std::ptr::copy_nonoverlapping(icon.rgba.as_ptr(), data, w * h * 4) };
        let image = NSImage::initWithSize(NSImage::alloc(), NSSize::new(w as f64, h as f64));
        image.addRepresentation(&rep);
        let app = NSApplication::sharedApplication(mtm);
        // SAFETY: a valid image, set on the main thread.
        unsafe { app.setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_decodes() {
        for icon in AppIcon::ALL {
            let d = data(icon);
            assert_eq!((d.width, d.height), (512, 512), "{icon:?}");
            assert_eq!(d.rgba.len(), 512 * 512 * 4);
        }
    }
}
