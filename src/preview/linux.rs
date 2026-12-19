use super::*;
use std::{path::Path, process::Command};
use x11rb::{
    connection::Connection,
    protocol::{
        screensaver::ConnectionExt as _,
        xproto::{ConnectionExt as _, ImageFormat, ImageOrder},
    },
};

fn query(name: &str, args: &[&str]) -> Option<String> {
    let result = Command::new(name).args(args).output().ok()?;
    if !result.status.success() {
        return None;
    }
    Some(
        String::from_utf8(result.stdout)
            .ok()?
            .trim()
            .trim_matches('\'')
            .to_owned(),
    )
}

pub(super) fn unlocked() -> bool {
    // Never guess on desktops without session or screen saver information.
    if query(
        "loginctl",
        &["show-session", "self", "--property=LockedHint", "--value"],
    )
    .as_deref()
        != Some("no")
    {
        return false;
    }
    let Ok((conn, idx)) = x11rb::connect(None) else {
        return false;
    };
    let root = conn.setup().roots[idx].root;
    conn.screensaver_query_info(root)
        .ok()
        .and_then(|c| c.reply().ok())
        .is_some_and(|r| r.state == 0)
}

fn file_url(url: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut it = url.strip_prefix("file://")?.bytes();
    while let Some(b) = it.next() {
        if b == b'%' {
            let hi = (it.next()? as char).to_digit(16)?;
            let lo = (it.next()? as char).to_digit(16)?;
            out.push((hi * 16 + lo) as u8);
        } else {
            out.push(b)
        }
    }
    String::from_utf8(out)
        .ok()
        .filter(|s| s.starts_with('/') && !s.starts_with("//"))
}
fn background() -> Option<Frame> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    if desktop.contains("xfce") {
        let list = query("xfconf-query", &["-c", "xfce4-desktop", "-l"])?;
        let key = list.lines().find(|k| {
            k.starts_with("/backdrop/screen0/") && k.ends_with("/workspace0/last-image")
        })?;
        let path = query("xfconf-query", &["-c", "xfce4-desktop", "-p", key])?;
        return wallpaper(Path::new(&path));
    }
    let schema = if desktop.contains("cinnamon") {
        "org.cinnamon.desktop.background"
    } else if desktop.contains("mate") {
        "org.mate.background"
    } else if desktop.contains("gnome") || desktop.contains("unity") {
        "org.gnome.desktop.background"
    } else {
        return None;
    };
    let dark = query(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "color-scheme"],
    )
    .as_deref()
        == Some("prefer-dark");
    if schema == "org.mate.background" {
        return wallpaper(Path::new(&query(
            "gsettings",
            &["get", schema, "picture-filename"],
        )?));
    }
    let uri = if dark {
        query("gsettings", &["get", schema, "picture-uri-dark"])
    } else {
        None
    }
    .or_else(|| query("gsettings", &["get", schema, "picture-uri"]))?;
    wallpaper(Path::new(&file_url(&uri)?))
}

pub(super) fn capture(mode: Mode) -> Option<Frame> {
    match mode {
        Mode::Wallpaper => background(),
        Mode::Live => screen(),
        Mode::Static => None,
    }
}

fn screen() -> Option<Frame> {
    let (conn, idx) = x11rb::connect(None).ok()?;
    let setup = conn.setup();
    let root = &setup.roots[idx];
    let geom = conn.get_geometry(root.root).ok()?.reply().ok()?;
    let (w, h) = (geom.width as usize, geom.height as usize);
    let fmt = setup
        .pixmap_formats
        .iter()
        .find(|f| f.depth == geom.depth)?;
    let visual = root
        .allowed_depths
        .iter()
        .flat_map(|d| &d.visuals)
        .find(|v| v.visual_id == root.root_visual)?;
    if w == 0
        || h == 0
        || w * h > 24_000_000
        || fmt.bits_per_pixel != 32
        || setup.image_byte_order != ImageOrder::LSB_FIRST
        || (visual.red_mask, visual.green_mask, visual.blue_mask) != (0xff0000, 0xff00, 0xff)
    {
        return None;
    }
    // X11 has no built-in thumbnail request. Limit temporary memory and release the
    // reply on each iteration, including on 32-bit ARM.
    let mut rgb = [[0u8; 3]; W * H];
    for start in (0..h).step_by(256) {
        let lines = (h - start).min(256);
        let data = conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                root.root,
                0,
                start.try_into().ok()?,
                geom.width,
                lines as u16,
                u32::MAX,
            )
            .ok()?
            .reply()
            .ok()?
            .data;
        if data.len() != w * lines * 4 {
            return None;
        }
        for y in 0..H {
            let row = y * h / H;
            if (start..start + lines).contains(&row) {
                for x in 0..W {
                    let i = ((row - start) * w + x * w / W) * 4;
                    rgb[y * W + x] = [data[i + 2], data[i + 1], data[i]];
                }
            }
        }
    }
    Some(pack(|x, y| rgb[y * W + x]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_urls_only() {
        assert_eq!(
            file_url("file:///home/a%20b.png").as_deref(),
            Some("/home/a b.png")
        );
        assert!(file_url("file://server/image").is_none());
        assert!(file_url("https://example.com/image").is_none());
    }
    #[test]
    #[ignore = "isolated virtual displays only"]
    fn three_virtual_desktops_thumbnail() {
        let to = std::env::var("OA_TEST_THIRD").expect("use scripts/test-x11.sh");
        let from = std::env::var("OA_TEST_HOST").expect("use scripts/test-x11.sh");
        assert_ne!(from, to);
        assert_eq!(std::env::var("DISPLAY").unwrap(), to);
        assert!(to.starts_with(':') && to[1..].parse::<u16>().unwrap() >= 90);
        let (conn, idx) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[idx].root;
        let attr =
            x11rb::protocol::xproto::ChangeWindowAttributesAux::new().background_pixel(0xff00ffu32);
        conn.change_window_attributes(root, &attr)
            .unwrap()
            .check()
            .unwrap();
        conn.clear_area(false, root, 0, 0, 0, 0)
            .unwrap()
            .check()
            .unwrap();
        let count = std::env::var("OA_TEST_FRAMES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1)
            .clamp(1, 120);
        let mut timings = Vec::new();
        for _ in 0..count {
            let start = std::time::Instant::now();
            let thumbnail = screen().unwrap();
            assert_eq!(thumbnail.0.len(), BYTES);
            assert_eq!(&thumbnail.rgb()[..3], &[255, 0, 255]);
            timings.push(start.elapsed().as_micros());
        }
        timings.sort_unstable();
        eprintln!(
            "X11 private thumbnail frames={count} median_us={} p95_us={}",
            timings[count / 2],
            timings[95 * count / 100]
        );
    }
}
