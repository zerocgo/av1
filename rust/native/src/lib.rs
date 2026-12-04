mod probe;

#[scarf::bridge]
pub mod av1 {
    use std::future::Future;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Waker};
    use std::thread;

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
        UnassociatedClean,
        UnassociatedDirty,
        Premultiplied,
    }

    #[scarf(export)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum BitDepth {
        Auto,
        Eight,
        Ten,
    }

    #[scarf(record)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct EncodeOptions {
        pub quality: f32,
        pub alpha_quality: f32,
        pub speed: u8,
        pub bit_depth: BitDepth,
        pub color_model: ColorModel,
        pub alpha_color_mode: AlphaColorMode,
        pub threads: usize,
    }

    #[scarf(pod)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct AvifInfo {
        pub width: u32,
        pub height: u32,
        pub has_alpha: bool,
        pub bit_depth: u8,
    }

    #[scarf(export)]
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Av1Error {
        Encode(String),
        InvalidDimensions { width: u32, height: u32 },
        BufferTooSmall { need: usize, got: usize },
        InvalidAvif(String),
    }

    struct BlockingState {
        result: Option<Result<OwnedBytes, Av1Error>>,
        waker: Option<Waker>,
    }

    struct SpawnEncode<F> {
        task: Option<F>,
        state: Arc<Mutex<BlockingState>>,
    }

    impl<F> Unpin for SpawnEncode<F> {}

    impl<F> Future for SpawnEncode<F>
    where
        F: FnOnce() -> Result<OwnedBytes, Av1Error> + Send + 'static,
    {
        type Output = Result<OwnedBytes, Av1Error>;

        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            {
                let mut st = match self.state.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                if let Some(res) = st.result.take() {
                    return Poll::Ready(res);
                }
                st.waker = Some(cx.waker().clone());
            }

            if let Some(task) = self.task.take() {
                let state = Arc::clone(&self.state);
                let spawn_res = thread::Builder::new()
                    .name("zerocgo-av1-enc".to_string())
                    .spawn(move || {
                        let outcome = match catch_unwind(AssertUnwindSafe(task)) {
                            Ok(res) => res,
                            Err(_) => Err(Av1Error::Encode("encoder thread panicked".to_string())),
                        };
                        let waker = {
                            let mut st = match state.lock() {
                                Ok(guard) => guard,
                                Err(poisoned) => poisoned.into_inner(),
                            };
                            st.result = Some(outcome);
                            st.waker.take()
                        };
                        if let Some(w) = waker {
                            w.wake();
                        }
                    });

                if let Err(err) = spawn_res {
                    return Poll::Ready(Err(Av1Error::Encode(format!(
                        "failed to spawn encoder thread: {err}"
                    ))));
                }
            }

            Poll::Pending
        }
    }

    fn spawn_encode<F>(task: F) -> SpawnEncode<F>
    where
        F: FnOnce() -> Result<OwnedBytes, Av1Error> + Send + 'static,
    {
        SpawnEncode {
            task: Some(task),
            state: Arc::new(Mutex::new(BlockingState {
                result: None,
                waker: None,
            })),
        }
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
        let bit_depth = match opts.bit_depth {
            BitDepth::Auto => ravif::BitDepth::Auto,
            BitDepth::Eight => ravif::BitDepth::Eight,
            BitDepth::Ten => ravif::BitDepth::Ten,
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
            .with_bit_depth(bit_depth)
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

    #[scarf(export)]
    pub async fn encode_rgba_async(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        opts: EncodeOptions,
    ) -> Result<OwnedBytes, Av1Error> {
        let need = validate_buffer(width, height, 4, rgba.len())?;
        let encoder = build_encoder(opts)?;
        spawn_encode(move || {
            let img = Img::new(rgba[..need].as_rgba(), width as usize, height as usize);
            let encoded = encoder
                .encode_rgba(img)
                .map_err(|e| Av1Error::Encode(e.to_string()))?;
            Ok(OwnedBytes::new(encoded.avif_file))
        })
        .await
    }

    #[scarf(export)]
    pub async fn encode_rgb_async(
        width: u32,
        height: u32,
        rgb: Vec<u8>,
        opts: EncodeOptions,
    ) -> Result<OwnedBytes, Av1Error> {
        let need = validate_buffer(width, height, 3, rgb.len())?;
        let encoder = build_encoder(opts)?;
        spawn_encode(move || {
            let img = Img::new(rgb[..need].as_rgb(), width as usize, height as usize);
            let encoded = encoder
                .encode_rgb(img)
                .map_err(|e| Av1Error::Encode(e.to_string()))?;
            Ok(OwnedBytes::new(encoded.avif_file))
        })
        .await
    }

    #[scarf(export)]
    pub fn probe(data: &[u8]) -> Result<AvifInfo, Av1Error> {
        crate::probe::probe_avif(data)
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};
    use std::thread;

    use super::av1::{
        AlphaColorMode, Av1Error, AvifInfo, BitDepth, ColorModel, EncodeOptions, encode_rgb,
        encode_rgb_async, encode_rgba, encode_rgba_async, probe,
    };

    fn default_opts() -> EncodeOptions {
        EncodeOptions {
            quality: 75.0,
            alpha_quality: 0.0,
            speed: 10,
            bit_depth: BitDepth::Auto,
            color_model: ColorModel::YCbCr,
            alpha_color_mode: AlphaColorMode::UnassociatedClean,
            threads: 1,
        }
    }

    fn make_rgba_pixels(w: u32, h: u32, transparent: bool) -> Vec<u8> {
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                pixels.push((x * 8) as u8);
                pixels.push((y * 8) as u8);
                pixels.push(180);
                let alpha = if transparent && x >= w / 2 { 128 } else { 255 };
                pixels.push(alpha);
            }
        }
        pixels
    }

    fn make_rgb_pixels(w: u32, h: u32) -> Vec<u8> {
        let mut pixels = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                pixels.push((x * 8) as u8);
                pixels.push((y * 8) as u8);
                pixels.push(96);
            }
        }
        pixels
    }

    struct ThreadWaker(thread::Thread);

    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    fn block_on<F: Future>(fut: F) -> F::Output {
        let mut fut = pin!(fut);
        let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
        let mut cx = Context::from_waker(&waker);
        loop {
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(out) => return out,
                Poll::Pending => thread::park(),
            }
        }
    }

    #[test]
    fn encodes_and_probes_8bit_and_10bit_rgba() {
        let (w, h) = (32u32, 24u32);
        let pixels = make_rgba_pixels(w, h, true);

        let mut opts8 = default_opts();
        opts8.bit_depth = BitDepth::Eight;
        let avif8 = encode_rgba(w, h, &pixels, opts8).unwrap();
        assert_eq!(
            probe(&avif8).unwrap(),
            AvifInfo {
                width: w,
                height: h,
                has_alpha: true,
                bit_depth: 8,
            }
        );

        let mut opts10 = default_opts();
        opts10.bit_depth = BitDepth::Ten;
        let avif10 = encode_rgba(w, h, &pixels, opts10).unwrap();
        assert_eq!(
            probe(&avif10).unwrap(),
            AvifInfo {
                width: w,
                height: h,
                has_alpha: true,
                bit_depth: 10,
            }
        );

        // Opaque RGBA omits the alpha channel automatically.
        let opaque = make_rgba_pixels(w, h, false);
        let avif_opaque = encode_rgba(w, h, &opaque, default_opts()).unwrap();
        assert_eq!(
            probe(&avif_opaque).unwrap(),
            AvifInfo {
                width: w,
                height: h,
                has_alpha: false,
                bit_depth: 10,
            }
        );
    }

    #[test]
    fn encodes_and_probes_rgb_and_async() {
        let (w, h) = (32u32, 32u32);
        let rgb = make_rgb_pixels(w, h);
        let mut opts = default_opts();
        opts.color_model = ColorModel::Rgb;
        opts.bit_depth = BitDepth::Eight;

        let avif = encode_rgb(w, h, &rgb, opts).unwrap();
        assert_eq!(
            probe(&avif).unwrap(),
            AvifInfo {
                width: w,
                height: h,
                has_alpha: false,
                bit_depth: 8,
            }
        );

        let async_rgb = block_on(encode_rgb_async(w, h, rgb, opts)).unwrap();
        assert_eq!(
            probe(&async_rgb).unwrap(),
            AvifInfo {
                width: w,
                height: h,
                has_alpha: false,
                bit_depth: 8,
            }
        );

        let rgba = make_rgba_pixels(w, h, true);
        let async_rgba = block_on(encode_rgba_async(w, h, rgba, default_opts())).unwrap();
        assert_eq!(
            probe(&async_rgba).unwrap(),
            AvifInfo {
                width: w,
                height: h,
                has_alpha: true,
                bit_depth: 10,
            }
        );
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

    #[test]
    fn probe_rejects_invalid_inputs() {
        assert!(matches!(probe(&[]), Err(Av1Error::InvalidAvif(_))));
        assert!(matches!(
            probe(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"),
            Err(Av1Error::InvalidAvif(_))
        ));
        // Valid ftyp header with non-AVIF brand (isom).
        let mp4_ftyp = b"\x00\x00\x00\x14ftypisom\x00\x00\x02\x00mp41";
        assert!(matches!(probe(mp4_ftyp), Err(Av1Error::InvalidAvif(_))));
    }
}
