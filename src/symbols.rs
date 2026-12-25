//! SF Symbols, the icons of macOS itself, drawn by AppKit into egui textures.

use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions};
use objc2::AnyThread;
use objc2_app_kit::{
    NSBitmapImageRep, NSDeviceRGBColorSpace, NSFontWeightMedium, NSGraphicsContext, NSImage, NSImageSymbolConfiguration,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

/// The symbol as a white texture, to be tinted; `None` if this macOS doesn't have it.
/// Its size in points is the natural one for text of `size` points.
fn texture(ctx: &egui::Context, name: &str, size: f32) -> Option<(TextureHandle, egui::Vec2)> {
    let scale = ctx.pixels_per_point();
    let id = egui::Id::unique(("symbol", name, size.to_bits(), scale.to_bits()));
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<(TextureHandle, egui::Vec2)>>(id)) {
        return cached;
    }
    let made = render(name, size, scale).map(|(image, points)| (ctx.load_texture(name, image, TextureOptions::LINEAR), points));
    ctx.data_mut(|d| d.insert_temp(id, made.clone()));
    made
}

fn render(name: &str, size: f32, scale: f32) -> Option<(ColorImage, egui::Vec2)> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)?;
    let weight = unsafe { NSFontWeightMedium };
    let config = NSImageSymbolConfiguration::configurationWithPointSize_weight(size.into(), weight);
    let image = image.imageWithSymbolConfiguration(&config)?;
    let points = image.size();
    let (width, height) = ((points.width * scale as f64).ceil() as usize, (points.height * scale as f64).ceil() as usize);
    // SAFETY: without planes the bitmap allocates its own memory for the given layout.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            width as isize,
            height as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            (width * 4) as isize,
            32,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    let before = NSGraphicsContext::currentContext();
    NSGraphicsContext::setCurrentContext(Some(&context));
    image.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width as f64, height as f64)));
    context.flushGraphics();
    NSGraphicsContext::setCurrentContext(before.as_deref());

    let data = bitmap.bitmapData();
    if data.is_null() {
        return None;
    }
    // SAFETY: the bitmap was made with `width * 4` bytes in each of its `height` rows.
    let bytes = unsafe { std::slice::from_raw_parts(data, width * height * 4) };
    let pixels = bytes.chunks_exact(4).map(|p| Color32::from_white_alpha(p[3])).collect();
    Some((ColorImage::new([width, height], pixels), egui::vec2(width as f32, height as f32) / scale))
}

/// Paints the symbol with its middle at `center`.
pub fn paint(painter: &egui::Painter, center: Pos2, name: &str, size: f32, color: Color32) {
    if let Some((texture, points)) = texture(painter.ctx(), name, size) {
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(texture.id(), Rect::from_center_size(center, points), uv, color);
    }
}

/// The symbol for a button.
pub fn image(ctx: &egui::Context, name: &str, size: f32, color: Color32) -> Option<egui::Image<'static>> {
    let (texture, points) = texture(ctx, name, size)?;
    Some(egui::Image::new((texture.id(), points)).fit_to_exact_size(points).tint(color))
}

#[cfg(test)]
pub fn exists(name: &str) -> bool {
    render(name, 13.0, 2.0).is_some_and(|(image, _)| image.pixels().iter().any(|p| p.a() > 128))
}
