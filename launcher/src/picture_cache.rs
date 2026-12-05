//! The pictures Home draws from the player's disk (screenshots, their blurred copies, the
//! background), made in the background at the size they are drawn and kept under a byte budget
//! (`horizon_launcher::pictures`).
//!
//! GPUI's `img(path)` keeps every picture it ever drew, at full size, until the launcher quits,
//! in RAM and in its sprite atlas: one 32768 × 16384 screenshot is 2 GiB, and Overview draws the
//! three newest as soon as Home opens (24 GiB reported on Linux, 2026-11-05). And a picture
//! wider than the GPU's texture limit made GPUI's atlas add a max-size texture on every frame.
//! Pictures are therefore made at the size the screen shows them, never above that limit
//! (`pictures::drawn_side`, `pictures::gpu_limit`).
use super::*;
use gpui::RenderImage;
use horizon_launcher::pictures::{self, Lru};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A screenshot tile's widest (Overview's first), in points; made at this times the screen's scale.
const THUMB_POINTS: f32 = 360.;
/// What the made pictures may take together, unless more than that is on screen at once.
const BUDGET: u64 = 384 << 20;
/// A picture drawn this recently is on screen: it stays even over the budget.
const GRACE: Duration = Duration::from_secs(2);
/// Pictures made at the same time; the others wait for the next frame.
const AT_ONCE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Look {
    /// Fitted inside this many pixels square.
    Fit(u32),
    /// Small and blurred (`glass_shot_blur`).
    Blurred,
}

type Key = (PathBuf, Look);

pub(super) struct Pictures {
    /// None: the file couldn't be read as a picture.
    made: Lru<Key, Option<Arc<RenderImage>>>,
    making: HashSet<Key>,
    /// Gone from `made`; freed from the window's sprite atlas on the next frame.
    retired: Vec<Arc<RenderImage>>,
}

impl Default for Pictures {
    fn default() -> Self {
        Pictures {
            made: Lru::new(BUDGET, GRACE),
            making: HashSet::new(),
            retired: Vec::new(),
        }
    }
}

impl Pictures {
    fn retire(&mut self, gone: Vec<Option<Arc<RenderImage>>>) {
        self.retired.extend(gone.into_iter().flatten());
    }

    /// The picture if it is already made, without making it.
    pub(super) fn made(&self, path: &Path, look: Look) -> Option<Arc<RenderImage>> {
        self.made
            .peek(&(path.to_path_buf(), look))
            .cloned()
            .flatten()
    }

    /// Frees the pictures dropped since the last frame where GPUI keeps them too.
    pub(super) fn free_retired(&mut self, window: &mut Window) {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
    }
}

impl Launcher {
    /// The side to make a screenshot tile at, for this screen.
    pub(super) fn thumb_side(&self) -> u32 {
        pictures::drawn_side(THUMB_POINTS, self.scale_factor, pictures::gpu_limit())
    }

    /// The side to make a picture filling the window at (the viewer, the background): every
    /// pixel the screen can show, even on an 8K one, within the GPU's limit.
    pub(super) fn window_side(&self) -> u32 {
        pictures::drawn_side(
            self.window_long_side,
            self.scale_factor,
            pictures::gpu_limit(),
        )
    }

    /// The picture at `path` as `look`; None while it is being made, or when it can't be read
    /// (draw a plain fill then).
    pub(super) fn picture(
        &mut self,
        path: &Path,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let now = Instant::now();
        let key = (path.to_path_buf(), look);
        if let Some(made) = self.pictures.made.get(&key, now).cloned() {
            if self.pictures.made.over_budget() {
                let gone = self.pictures.made.trim(now);
                self.pictures.retire(gone);
            }
            return made;
        }
        if self.pictures.making.len() < AT_ONCE && self.pictures.making.insert(key.clone()) {
            let task = cx.background_executor().spawn(async move {
                let image = make(&key.0, look);
                (key, image)
            });
            cx.spawn(async move |this, cx| {
                let (key, image) = task.await;
                let _ = this.update(cx, |this, cx| {
                    this.pictures.making.remove(&key);
                    let bytes = image.as_ref().map_or(0, |image| {
                        (0..image.frame_count())
                            .filter_map(|frame| image.as_bytes(frame))
                            .map(|bytes| bytes.len() as u64)
                            .sum()
                    });
                    let gone = this.pictures.made.insert(key, image, bytes, Instant::now());
                    this.pictures.retire(gone);
                    cx.notify();
                });
            })
            .detach();
        }
        None
    }
}

/// Makes the picture as GPUI draws it (BGRA, as its own loader does). Runs off the UI thread.
fn make(path: &Path, look: Look) -> Option<Arc<RenderImage>> {
    match look {
        Look::Blurred => glass_shot_blur::blurred(path),
        Look::Fit(max) => {
            if path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
            {
                return gif(path, max.min(pictures::gpu_limit()));
            }
            // Never above the GPU's limit, whatever the caller asked: GPUI's atlas can't hold it.
            let mut image = pictures::load_fitted(path, max.min(pictures::gpu_limit())).ok()?;
            for p in image.pixels_mut() {
                p.0.swap(0, 2);
            }
            Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
        }
    }
}

fn gif(path: &Path, max: u32) -> Option<Arc<RenderImage>> {
    use image::{AnimationDecoder, ImageDecoder};
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(
        std::fs::File::open(path).ok()?,
    ))
    .ok()?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return None;
    }
    let side = max.clamp(1, 1600);
    let scale = (side as f64 / width.max(height) as f64).min(1.);
    let target = (
        (width as f64 * scale).round().max(1.) as u32,
        (height as f64 * scale).round().max(1.) as u32,
    );
    let mut frames = Vec::new();
    let mut bytes = 0_u64;
    for frame in decoder.into_frames() {
        let frame = frame.ok()?;
        let delay = frame.delay();
        let mut pixels = frame.into_buffer();
        if pixels.dimensions() != target {
            pixels = image::imageops::resize(
                &pixels,
                target.0,
                target.1,
                image::imageops::FilterType::Triangle,
            );
        }
        bytes += u64::from(target.0) * u64::from(target.1) * 4;
        if bytes > (128 << 20) || frames.len() >= 120 {
            frames.truncate(1);
            break;
        }
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        frames.push(image::Frame::from_parts(pixels, 0, 0, delay));
    }
    (!frames.is_empty()).then(|| Arc::new(RenderImage::new(frames)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_background_keeps_both_fitted_frames() {
        let file = std::env::temp_dir().join(format!(
            "horizon-background-{}-animated.gif",
            std::process::id()
        ));
        let make_frame = |color| {
            image::Frame::from_parts(
                image::RgbaImage::from_pixel(80, 40, image::Rgba(color)),
                0,
                0,
                image::Delay::from_numer_denom_ms(100, 1),
            )
        };
        {
            let file = std::fs::File::create(&file).unwrap();
            let mut encoder = image::codecs::gif::GifEncoder::new(file);
            encoder
                .encode_frames([make_frame([255, 0, 0, 255]), make_frame([0, 0, 255, 255])])
                .unwrap();
        }
        let picture = make(&file, Look::Fit(64)).unwrap();
        assert_eq!(picture.frame_count(), 2);
        assert_eq!(picture.size(0), picture.size(1));
        assert!(picture.size(0).width.0 <= 64);
        let _ = std::fs::remove_file(file);
    }
}
