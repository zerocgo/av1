#[scarf::bridge]
pub mod av1 {
    use ravif::{Encoder, Img};
    use rgb::FromSlice;
    use scarf::OwnedBytes;

    #[scarf(export)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ColorModel {
        YCbCr,
        Rgb,
    }

    #[scarf(export)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum AlphaColorMode {
        UnassociatedDirty,
        UnassociatedClean,
        Premultiplied,
    }

    #[scarf(record)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct EncodeOptions {
        pub quality: f32,
        pub alpha_quality: f32,
        pub speed: u8,
        pub color_model: ColorModel,
        pub alpha_color_mode: AlphaColorMode,
        pub threads: usize,
    }

    #[scarf(export)]
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Av1Error {
        Encode(String),
        InvalidDimensions { width: u32, height: u32 },
        BufferTooSmall { need: usize, got: usize },
    }

    fn validate_buffer(
        width: u32,
        height: u32,
        channels: usize,
        len: usize,
    ) -> Result<usize, Av1Error> {
        if width == 0 || height == 0 {
            return Err(Av1Error::InvalidDimensions { width, height });
        }
        let need = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(channels))
            .ok_or(Av1Error::InvalidDimensions { width, height })?;
        if len < need {
            return Err(Av1Error::BufferTooSmall { need, got: len });
        }
        Ok(need)
    }

    fn build_encoder(opts: EncodeOptions) -> Result<Encoder<'static>, Av1Error> {
        if !opts.quality.is_finite() {
            return Err(Av1Error::Encode("quality must be finite".to_string()));
        }
        if !opts.alpha_quality.is_finite() {
            return Err(Av1Error::Encode("alpha_quality must be finite".to_string()));
        }

        let quality = if opts.quality == 0.0 {
            75.0
        } else {
            opts.quality.clamp(1.0, 100.0)
        };
        let alpha_quality = if opts.alpha_quality == 0.0 {
            quality
        } else {
            opts.alpha_quality.clamp(1.0, 100.0)
        };
        let speed = if opts.speed == 0 {
            6
        } else {
            opts.speed.clamp(1, 10)
        };
        let color_model = match opts.color_model {
            ColorModel::YCbCr => ravif::ColorModel::YCbCr,
            ColorModel::Rgb => ravif::ColorModel::RGB,
        };
        let alpha_color_mode = match opts.alpha_color_mode {
            AlphaColorMode::UnassociatedDirty => ravif::AlphaColorMode::UnassociatedDirty,
            AlphaColorMode::UnassociatedClean => ravif::AlphaColorMode::UnassociatedClean,
            AlphaColorMode::Premultiplied => ravif::AlphaColorMode::Premultiplied,
        };
        let threads = (opts.threads > 0).then_some(opts.threads);

        Ok(Encoder::new()
            .with_quality(quality)
            .with_alpha_quality(alpha_quality)
            .with_speed(speed)
            .with_internal_color_model(color_model)
            .with_alpha_color_mode(alpha_color_mode)
            .with_num_threads(threads))
    }

    #[scarf(export)]
    pub fn encode_rgba(
        width: u32,
        height: u32,
        rgba: &[u8],
        opts: EncodeOptions,
    ) -> Result<OwnedBytes, Av1Error> {
        let need = validate_buffer(width, height, 4, rgba.len())?;
        let encoder = build_encoder(opts)?;
        let img = Img::new(rgba[..need].as_rgba(), width as usize, height as usize);
        let encoded = encoder
            .encode_rgba(img)
            .map_err(|e| Av1Error::Encode(e.to_string()))?;
        Ok(OwnedBytes::new(encoded.avif_file))
    }

    #[scarf(export)]
    pub fn encode_rgb(
        width: u32,
        height: u32,
        rgb: &[u8],
        opts: EncodeOptions,
    ) -> Result<OwnedBytes, Av1Error> {
        let need = validate_buffer(width, height, 3, rgb.len())?;
        let encoder = build_encoder(opts)?;
        let img = Img::new(rgb[..need].as_rgb(), width as usize, height as usize);
        let encoded = encoder
            .encode_rgb(img)
            .map_err(|e| Av1Error::Encode(e.to_string()))?;
        Ok(OwnedBytes::new(encoded.avif_file))
    }
}

#[cfg(test)]
mod tests {
    use super::av1::{
        AlphaColorMode, Av1Error, ColorModel, EncodeOptions, encode_rgb, encode_rgba,
    };

    fn default_opts() -> EncodeOptions {
        EncodeOptions {
            quality: 75.0,
            alpha_quality: 0.0,
            speed: 10,
            color_model: ColorModel::YCbCr,
            alpha_color_mode: AlphaColorMode::UnassociatedClean,
            threads: 1,
        }
    }

    fn assert_avif_header(data: &[u8]) {
        assert!(data.len() >= 12, "AVIF too short: {} bytes", data.len());
        assert_eq!(&data[4..8], b"ftyp", "missing ISOBMFF ftyp box");
        assert_eq!(&data[8..12], b"avif", "missing avif major brand");
    }

    #[test]
    fn encodes_rgba_32x32() {
        let (w, h) = (32u32, 32u32);
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                pixels.push((x * 8) as u8);
                pixels.push((y * 8) as u8);
                pixels.push(180);
                pixels.push(if x < 16 { 255 } else { 128 });
            }
        }
        let avif = encode_rgba(w, h, &pixels, default_opts()).unwrap();
        assert_avif_header(&avif);
    }

    #[test]
    fn encodes_rgb_32x32_and_rgb_color_model() {
        let (w, h) = (32u32, 32u32);
        let mut pixels = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                pixels.push((x * 8) as u8);
                pixels.push((y * 8) as u8);
                pixels.push(96);
            }
        }
        let mut opts = default_opts();
        opts.color_model = ColorModel::Rgb;
        let avif = encode_rgb(w, h, &pixels, opts).unwrap();
        assert_avif_header(&avif);
    }

    #[test]
    fn validates_dimensions_and_buffer_len() {
        let opts = default_opts();
        assert_eq!(
            encode_rgba(0, 16, &[], opts).unwrap_err(),
            Av1Error::InvalidDimensions {
                width: 0,
                height: 16,
            }
        );
        assert_eq!(
            encode_rgb(16, 0, &[], opts).unwrap_err(),
            Av1Error::InvalidDimensions {
                width: 16,
                height: 0,
            }
        );
        assert_eq!(
            encode_rgba(16, 16, &[0; 10], opts).unwrap_err(),
            Av1Error::BufferTooSmall {
                need: 16 * 16 * 4,
                got: 10,
            }
        );
        assert_eq!(
            encode_rgb(16, 16, &[0; 10], opts).unwrap_err(),
            Av1Error::BufferTooSmall {
                need: 16 * 16 * 3,
                got: 10,
            }
        );
    }

    #[test]
    fn rejects_non_finite_quality() {
        let mut opts = default_opts();
        opts.quality = f32::NAN;
        let err = encode_rgba(4, 4, &[255; 64], opts).unwrap_err();
        assert!(matches!(err, Av1Error::Encode(_)));
    }
}
