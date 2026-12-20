//! Match only the poster selected by macOS. Never enumerate the provider's library.
use super::{Frame, H, W, pack};
use std::path::{Path, PathBuf};

pub(super) const BUNDLE: &str = "whbalzac.Dongtaizhuomian";

fn documents(home: &Path) -> PathBuf {
    home.join("Library/Containers")
        .join(BUNDLE)
        .join("Data/Documents")
}

pub(super) fn managed(home: &Path, poster: &Path) -> bool {
    home.is_absolute()
        && poster
            .parent()
            .is_some_and(|p| p == documents(home).join("Wallpaper"))
        && poster
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("jpeg"))
}

// The only accepted movie is a non-linked local MP4 with the exact same ID as
// the system poster, in the sibling Videos directory. There is no search by date.
fn movie_path(home: &Path, poster: &Path) -> Option<PathBuf> {
    if !managed(home, poster) {
        return None;
    }
    let mut name = poster.file_stem()?.to_os_string();
    if name == "." || name == ".." {
        return None;
    }
    name.push(".mp4");
    Some(documents(home).join("Videos").join(name))
}

// Bound to the active wallpaper by the access gate. A partial success
// must not keep reopening a protected sibling at every refresh.
#[derive(Default, Clone, Copy)]
pub(super) struct Blocked {
    poster: bool,
    video: bool,
}

// The provider may have separate grants for its Wallpaper and Videos
// folders. A blocked movie must not discard an accessible poster, or vice
// versa. A known link or non-file is never a hint to search elsewhere.
pub(super) fn read_pair(
    home: &Path,
    poster: &Path,
    running: bool,
    blocked: &mut Blocked,
    still: impl FnOnce() -> Option<Frame>,
    video: impl FnOnce(&Path) -> Option<Frame>,
) -> std::io::Result<(Option<Frame>, bool)> {
    let Some(movie) = movie_path(home, poster) else {
        return Ok((None, false));
    };
    let mut denied = None;
    let mut readable = |path: &Path, skip: &mut bool| {
        if *skip {
            denied = Some(std::io::ErrorKind::PermissionDenied.into());
            return Some(false);
        }
        let result = regular_under(home, path).and_then(|regular| {
            if regular {
                std::fs::File::open(path)?;
            }
            Ok(regular)
        });
        match result {
            Ok(true) => Some(true),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                *skip = true;
                denied = Some(e);
                Some(false)
            }
            _ => None,
        }
    };
    let Some(has_poster) = readable(poster, &mut blocked.poster) else {
        return Ok((None, false));
    };
    if running
        && readable(&movie, &mut blocked.video) == Some(true)
        && let Some(frame) = video(&movie)
    {
        return Ok((Some(frame), true));
    }
    if has_poster && let Some(frame) = still().filter(has_content) {
        return Ok((Some(frame), false));
    }
    match denied {
        Some(e) => Err(e),
        None => Ok((None, false)),
    }
}

pub(super) fn regular_under(home: &Path, path: &Path) -> std::io::Result<bool> {
    if !path.starts_with(home) {
        return Ok(false);
    }
    for dir in path
        .ancestors()
        .skip(1)
        .take_while(|p| *p != home)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        if !dir.symlink_metadata()?.is_dir() {
            return Ok(false);
        }
    }
    let meta = path.symlink_metadata()?;
    Ok(meta.is_file() && meta.len() > 0 && meta.len() <= 1024 * 1024 * 1024)
}

// Only use this for the known dynamic provider. A plain black wallpaper selected
// by the user outside this provider is a perfectly legitimate still.
pub(super) fn has_content(frame: &Frame) -> bool {
    let visible = frame.0.as_chunks::<2>().0.iter().filter(|&v| {
        let c = u16::from_le_bytes(*v);
        c >> 11 > 1 || (c >> 5) & 63 > 3 || c & 31 > 1
    });
    // One hot pixel on a provider's black placeholder is not a cover.
    visible.take(8).count() == 8
}

// Only for the selected provider's movie. Work in RGBA before RGB565 packing
// removes detail in shadows. Never alter a normal still or a screen capture.
pub(super) struct Poster {
    pixels: Vec<u8>,
    highlights: u32,
    score: u32,
}

impl Poster {
    pub(super) fn sample(pixels: Vec<u8>) -> Option<Self> {
        if pixels.len() != W * H * 4 {
            return None;
        }
        let mut histogram = [0u32; 256];
        let mut visible = 0;
        for &[r, g, b, _] in pixels.as_chunks::<4>().0 {
            if r.max(g).max(b) >= 16 {
                visible += 1;
            }
            let luma = (54 * r as usize + 183 * g as usize + 19 * b as usize) >> 8;
            histogram[luma] += 1;
        }
        if visible < 8 {
            return None;
        }
        let percentile = |target: usize| {
            let mut count = 0;
            histogram
                .iter()
                .position(|n| {
                    count += *n as usize;
                    count >= target
                })
                .unwrap_or(255) as u32
        };
        let highlights = percentile(W * H * 99 / 100);
        let contrast = highlights - percentile(W * H / 10);
        let score = highlights + contrast + (visible * 64 / (W * H)) as u32;
        Some(Self {
            pixels,
            highlights,
            score,
        })
    }

    pub(super) fn prefer(&self, other: &Self) -> bool {
        self.score > other.score
    }

    pub(super) fn clear_enough(&self) -> bool {
        self.highlights >= 48
    }

    pub(super) fn into_frame(self) -> Frame {
        // A gentle shadow lift for exceptionally dark video thumbnails only.
        // Scale all three channels together, keeping hue, black and white.
        let gain = (48.0 / self.highlights.max(1) as f32).clamp(1.0, 2.5);
        pack(|x, y| {
            let i = (y * W + x) * 4;
            let p = &self.pixels[i..];
            let rgb = [p[0], p[1], p[2]];
            if gain == 1.0 {
                return rgb;
            }
            let peak = rgb[0].max(rgb[1]).max(rgb[2]) as f32;
            let scale = gain * 255.0 / (255.0 + (gain - 1.0) * peak);
            rgb.map(|v| (v as f32 * scale).round() as u8)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn sample_a_dim_movie_before_quantizing_it() {
        let mut pixels = [0u8, 0, 0, 255].repeat(W * H);
        pixels[..4].copy_from_slice(&[255; 4]);
        assert!(Poster::sample(pixels.clone()).is_none());
        assert!(Poster::sample(vec![0; 31]).is_none());
        for p in pixels[8..4 * W * 4].as_chunks_mut::<4>().0 {
            p.copy_from_slice(&[4, 8, 16, 255]);
        }
        let early = Poster::sample(pixels.clone()).unwrap();
        for p in pixels[8..4 * W * 4].as_chunks_mut::<4>().0 {
            p.copy_from_slice(&[8, 16, 32, 255]);
        }
        let later = Poster::sample(pixels).unwrap();
        assert!(later.prefer(&early));
        assert!(!later.clear_enough());
        let rgb = later.into_frame().rgb();
        assert_eq!(&rgb[..6], &[255, 255, 255, 0, 0, 0]);
        assert!(rgb[6] > 8 && rgb[7] > 16 && rgb[8] > 32 && rgb[8] <= 80);
        let normal = Poster::sample([68, 105, 221, 255].repeat(W * H)).unwrap();
        assert!(normal.clear_enough());
        assert_eq!(normal.into_frame().0, pack(|_, _| [68, 105, 221]).0);
    }
    #[test]
    fn current_provider_only_exact_sibling_and_nonempty_files() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let root = documents(home);
        fs::create_dir_all(root.join("Wallpaper")).unwrap();
        fs::create_dir_all(root.join("Videos")).unwrap();
        let still = root.join("Wallpaper/a.b.jpeg");
        let clip = root.join("Videos/a.b.mp4");
        fs::write(&still, "synthetic").unwrap();
        fs::write(root.join("Videos/z.mp4"), "other").unwrap();
        let movie = |home: &Path, still: &Path| {
            let mut seen = None;
            read_pair(
                home,
                still,
                true,
                &mut Blocked::default(),
                || None,
                |p| {
                    seen = Some(p.to_path_buf());
                    None
                },
            )?;
            Ok::<_, std::io::Error>(seen)
        };
        assert!(movie(home, &still).unwrap().is_none());
        fs::write(&clip, "").unwrap();
        assert_eq!(movie(home, &still).unwrap(), None);
        fs::write(&clip, "matched").unwrap();
        assert_eq!(movie(home, &still).unwrap(), Some(clip.clone()));
        assert!(!managed(home, &root.join("Other/a.b.jpeg")));
        assert!(!managed(home, &root.join("Wallpaper/../Other/a.b.jpeg")));
        assert!(!managed(home, &root.join("Wallpaper/a.b.png")));
        #[cfg(unix)]
        {
            fs::rename(&clip, root.join("outside.mp4")).unwrap();
            std::os::unix::fs::symlink(root.join("outside.mp4"), &clip).unwrap();
            assert_eq!(movie(home, &still).unwrap(), None);
            fs::rename(root.join("Videos"), root.join("Other")).unwrap();
            fs::write(root.join("Other/a.b.mp4"), "another").unwrap();
            std::os::unix::fs::symlink(root.join("Other"), root.join("Videos")).unwrap();
            assert_eq!(movie(home, &still).unwrap(), None);
        }
    }
    #[test]
    fn active_still_survives_missing_movie_and_never_opens_other_movies() {
        let dir = tempfile::tempdir().unwrap();
        let root = documents(dir.path());
        fs::create_dir_all(root.join("Wallpaper")).unwrap();
        fs::create_dir_all(root.join("Videos")).unwrap();
        let poster = root.join("Wallpaper/current.jpeg");
        fs::write(&poster, "synthetic").unwrap();
        fs::write(root.join("Videos/not-current.mp4"), "other").unwrap();
        let picture = || Some(pack(|_, _| [60, 72, 210]));
        let mut blocked = Blocked::default();
        let (frame, movie) = read_pair(
            dir.path(),
            &poster,
            true,
            &mut blocked,
            picture,
            |_| panic!(),
        )
        .unwrap();
        assert!(frame.is_some() && !movie);
        fs::write(root.join("Videos/current.mp4"), "matching").unwrap();
        let (frame, movie) =
            read_pair(dir.path(), &poster, true, &mut blocked, picture, |_| None).unwrap();
        assert!(frame.is_some() && !movie);
        let (frame, movie) = read_pair(
            dir.path(),
            &poster,
            true,
            &mut blocked,
            || panic!(),
            |_| picture(),
        )
        .unwrap();
        assert!(frame.is_some() && movie);
        let (frame, movie) = read_pair(
            dir.path(),
            &poster,
            false,
            &mut blocked,
            picture,
            |_| panic!(),
        )
        .unwrap();
        assert!(frame.is_some() && !movie);
        blocked.video = true;
        let (frame, movie) = read_pair(
            dir.path(),
            &poster,
            true,
            &mut blocked,
            picture,
            |_| panic!(),
        )
        .unwrap();
        assert!(frame.is_some() && !movie);
        blocked = Blocked {
            poster: true,
            video: false,
        };
        let (frame, movie) = read_pair(
            dir.path(),
            &poster,
            true,
            &mut blocked,
            || panic!(),
            |_| picture(),
        )
        .unwrap();
        assert!(frame.is_some() && movie);
        blocked.video = true;
        let result = read_pair(
            dir.path(),
            &poster,
            true,
            &mut blocked,
            || panic!(),
            |_| panic!(),
        );
        assert!(matches!(result, Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied));
    }
    #[test]
    fn black_placeholder_and_dark_art_are_distinct() {
        assert!(!has_content(&super::super::pack(|_, _| [2, 3, 2])));
        assert!(has_content(&super::super::pack(|x, _| if x > 50 {
            [6, 20, 18]
        } else {
            [0, 0, 0]
        })));
    }
}
