//! The bundled pictures, scaled on the CPU to the screen's pixel size and kept in egui's memory.

use eframe::egui;

/// A bundled picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Illustration {
    /// The app's icon next to its name.
    Logo,
    /// A bear dozing in an armchair, while there are no plans yet.
    RestingBear,
    /// A sleeping pillow, while nothing needs the user.
    SleepingPillow,
    /// A pillow busy on a laptop, while backing up.
    BusyPillow,
    /// A worried pillow, when some backups need attention.
    WorriedPillow,
    /// An alarmed pillow, when backups failed.
    AlarmedPillow,
}

impl Illustration {
    fn png_bytes(self) -> &'static [u8] {
        match self {
            Self::Logo => include_bytes!("../assets/icon.png"),
            Self::RestingBear => include_bytes!("../assets/illustrations/resting_bear.png"),
            Self::SleepingPillow => include_bytes!("../assets/illustrations/sleeping_pillow.png"),
            Self::BusyPillow => include_bytes!("../assets/illustrations/busy_pillow.png"),
            Self::WorriedPillow => include_bytes!("../assets/illustrations/worried_pillow.png"),
            Self::AlarmedPillow => include_bytes!("../assets/illustrations/alarmed_pillow.png"),
        }
    }
}

/// Draws `illustration` as a square of `size` points.
pub(crate) fn show(ui: &mut egui::Ui, illustration: Illustration, size: f32) -> egui::Response {
    // Pixels per point is part of the id, so moving to a screen with another scale scales again.
    let pixel_size = (size * ui.ctx().pixels_per_point()).round() as u32;
    let id = egui::Id::new(("illustration", illustration, pixel_size));
    // Loading the texture inside `data` would lock the context twice.
    let stored: Option<egui::TextureHandle> = ui.ctx().data(|data| data.get_temp(id));
    let texture = stored.unwrap_or_else(|| {
        let texture = ui.ctx().load_texture(
            format!("{illustration:?}"),
            scaled(illustration, pixel_size),
            egui::TextureOptions::LINEAR,
        );
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(size, size)))
}

/// The picture decoded and resized to `pixel_size`, since the GPU's plain linear shrinking looks jagged.
fn scaled(illustration: Illustration, pixel_size: u32) -> egui::ColorImage {
    let mut full_size = decoded(illustration);
    // Transparent pixels keep their colour, so without premultiplying they tint the edge.
    for pixel in full_size.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        let premultiply = |channel: u8| (u16::from(channel) * u16::from(alpha) / 255) as u8;
        pixel.0 = [
            premultiply(red),
            premultiply(green),
            premultiply(blue),
            alpha,
        ];
    }
    // Triangle has no negative lobes, so unlike Lanczos it draws no dark halo.
    let scaled = image::imageops::resize(
        &full_size,
        pixel_size,
        pixel_size,
        image::imageops::FilterType::Triangle,
    );
    egui::ColorImage::from_rgba_premultiplied(
        [pixel_size as usize, pixel_size as usize],
        scaled.as_raw(),
    )
}

fn decoded(illustration: Illustration) -> image::RgbaImage {
    let icon = eframe::icon_data::from_png_bytes(illustration.png_bytes())
        .expect("the bundled pictures are valid pngs");
    image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba)
        .expect("the picture's pixels match its size")
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;

    #[test_case(Illustration::Logo ; "logo")]
    #[test_case(Illustration::RestingBear ; "resting bear")]
    #[test_case(Illustration::SleepingPillow ; "sleeping pillow")]
    #[test_case(Illustration::BusyPillow ; "busy pillow")]
    #[test_case(Illustration::WorriedPillow ; "worried pillow")]
    #[test_case(Illustration::AlarmedPillow ; "alarmed pillow")]
    fn should_decode_every_bundled_illustration_as_a_square(illustration: Illustration) {
        let picture = decoded(illustration);

        assert_eq!(picture.width(), picture.height());
    }
}
