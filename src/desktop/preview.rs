//! Deterministic screenshots. This module is absent from release builds.
use super::*;

pub(super) fn scene() -> String {
    if std::env::var_os("OA_PREVIEW_TO").is_none() {
        return String::new();
    }
    std::env::var("OA_PREVIEW").unwrap_or_default()
}

impl Window {
    // Artificial light and dark artwork, never derived from the desktop.
    pub(super) fn sample_covers(&mut self, ctx: &Context, s: &Snapshot) {
        use crate::preview::{Frame as Picture, H, W};
        for (i, d) in std::iter::once(&s.local)
            .chain(s.devices.iter())
            .enumerate()
        {
            if !d.online {
                continue;
            }
            let mut pixels = Vec::with_capacity(W * H);
            for y in 0..H {
                for x in 0..W {
                    let u = x as f32 / W as f32;
                    let v = y as f32 / H as f32;
                    let wave = (u * 7. + v * 4.).sin() * 0.07 + 0.56;
                    pixels.push(match i {
                        1 => {
                            let dot = (u - 0.63).hypot(v * 0.56 - 0.20);
                            if dot < 0.046 {
                                hex(0xfbecbd)
                            } else if v > wave {
                                hex(0x07101f)
                            } else {
                                tint(hex(0x000005), hex(0x174273), v + 0.1)
                            }
                        }
                        2 => Color32::WHITE,
                        _ => {
                            if v > wave {
                                tint(hex(0x8e534c), hex(0xf5ae89), u)
                            } else {
                                tint(hex(0x587daa), hex(0xffdec1), v * 1.8)
                            }
                        }
                    });
                }
            }
            let image = ColorImage::new([W, H], pixels);
            let texture = ctx.load_texture("artwork", image, TextureOptions::LINEAR);
            self.pictures.insert(
                d.id.clone(),
                (Arc::new(Picture(Vec::new())), texture, Mode::Wallpaper),
            );
        }
    }
    pub(super) fn preview(&mut self, ctx: &Context, mut s: Snapshot) -> Snapshot {
        let scene = scene();
        if scene.is_empty() {
            return s;
        }
        if let Some(image) = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        }) {
            let path = std::env::var_os("OA_PREVIEW_TO").unwrap();
            image::save_buffer(
                path,
                image.as_raw(),
                image.width() as u32,
                image.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            self.quit(ctx);
        } else if ctx.cumulative_frame_nr() == 5 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        self.prefs.dark = scene.contains("dark");
        skin(ctx, self.prefs.dark);
        ctx.style_mut(|style| style.animation_time = 0.);
        ctx.request_repaint();
        s.local.name = "Studio PC".into();
        s.local.w = 3440;
        s.local.h = 1440;
        s.local.os = "Windows".into();
        s.problem.clear();
        s.addresses = vec!["192.168.1.24".into()];
        self.address = s.addresses[0].clone();
        if scene.contains("many") {
            s.addresses
                .extend((2..16).map(|i| format!("192.168.{i}.24")));
        }
        self.side = "right".into();
        self.name = s.local.name.clone();
        if !scene.contains("empty") {
            s.ready = true;
            s.role = "host";
            s.address = self.address.clone();
            for (i, (side, name, os)) in [
                ("right", "MacBook Pro", "macOS"),
                ("left", "DevBox", "Linux"),
                ("up", "Studio Display", "macOS"),
                ("down", "ThinkPad", "Windows"),
            ]
            .into_iter()
            .enumerate()
            .take(if scene.contains("full") {
                4
            } else if scene.contains("single") {
                1
            } else {
                2
            }) {
                s.devices.push(Device {
                    preview: true,
                    view_invites: true,
                    id: format!("demo{i}"),
                    name: name.into(),
                    os: os.into(),
                    w: 2560,
                    h: 1600,
                    side: side.into(),
                    online: i != 3,
                });
            }
        }
        if scene.contains("row") {
            for d in &mut s.devices {
                d.side = "right".into();
            }
        }
        s.positions = crate::layout::aligned(&s.devices);
        if scene.contains("branches") && s.devices.len() >= 2 {
            for (index, y) in [-660, 660].into_iter().enumerate() {
                let id = &s.devices[index].id;
                s.positions
                    .insert(id.clone(), crate::layout::Position { x: 1380, y });
            }
            s.can_undo = true;
        }
        if scene.contains("input-off") {
            s.paused.insert("demo0".into());
            s.receiver_paused = true;
        }
        if scene.contains("actions") {
            ctx.input_mut(|i| i.focused = true);
            self.workspace.sample_menu();
        }
        if scene.contains("stagger")
            && let Some(at) = s.positions.get_mut("demo0")
        {
            at.y = 385;
        }
        if scene.contains("paused") || scene.contains("reconnecting") {
            s.role = "receiver";
            s.ready = false;
            s.reconnecting = true;
            s.host_paused = scene.contains("paused");
            s.address = "192.168.1.12".into();
            s.devices.clear();
        } else if scene.contains("receiver") && !s.devices.is_empty() {
            s.role = "receiver";
            s.controller = Some(s.devices.remove(0));
            if !scene.contains("legacy") {
                let side = ["left", "up", "down"]
                    .into_iter()
                    .find(|v| scene.contains(v))
                    .unwrap_or("right");
                let mut point = crate::layout::Position::default().step(side);
                if scene.contains("stagger") {
                    if point.x != 0 {
                        point.y = 385
                    } else {
                        point.x = -385
                    }
                }
                s.receiver_offset = Some(point);
                if scene.contains("split") {
                    s.focus
                        .keyboard
                        .clone_from(&s.controller.as_ref().unwrap().id);
                    s.focus.split = true;
                }
            }
            s.devices.clear();
        } else if scene.contains("focused")
            && let Some(d) = s.devices.first()
        {
            s.focus.mouse.clone_from(&d.id);
            s.focus.keyboard.clone_from(&d.id);
        }
        if scene.contains("views") && self.app.previews.all().len() == 1 && !s.devices.is_empty() {
            let out = Arc::new(crate::router::Outbox::default());
            let peer = self
                .app
                .previews
                .connect(&s.devices[0], &out, true)
                .unwrap();
            if scene.contains("request") {
                let mut packet = vec![0, 0, 0, 6, 1, 2, 1];
                packet.extend(7u64.to_le_bytes());
                peer.receive(&packet).unwrap();
            }
        }
        self.network_options = scene.contains("advanced");
        self.receive_only = scene.contains("oneway");
        let remote = self.app.previews.all().into_iter().find(|p| p.session != 0);
        self.settings_page = if scene.contains("nettab") {
            SettingsPage::Network
        } else if scene.contains("updatetab") {
            SettingsPage::Updates
        } else {
            SettingsPage::General
        };
        self.guided = scene.contains("guided");
        self.panel = if scene.contains("actions") {
            Panel::Main
        } else if scene.contains("welcome") {
            Panel::Welcome
        } else if scene.contains("request") && scene.contains("confirm") {
            let peer = remote.unwrap();
            Panel::Reply(peer.session, peer.info().exchange.invite().unwrap())
        } else if scene.contains("request") {
            Panel::Main
        } else if scene.contains("views-watch") {
            Panel::Peer(remote.unwrap().session)
        } else if scene.contains("views-send") {
            Panel::Grant(remote.unwrap().session, Mode::Live)
        } else if scene.contains("waiting") {
            s.role = "host";
            s.ready = true;
            s.address = self.address.clone();
            s.locator = crate::connect_code::encode(&s.address);
            s.remaining = 82;
            s.invite = "right".into();
            Panel::Waiting
        } else if scene.contains("views") {
            Panel::Views
        } else if scene.contains("close") {
            Panel::Close
        } else if scene.contains("settings") {
            Panel::Settings
        } else if scene.contains("add") {
            Panel::Add
        } else if scene.contains("join") {
            Panel::Join
        } else if scene.contains("pair") && !s.devices.is_empty() {
            s.pair = Some(crate::app::Pending {
                upgrading: scene.contains("upgrade"),
                peer: s.devices[0].clone(),
                code: "A392 61FD 2BC4".into(),
                side: "right".into(),
                approved: false,
            });
            Panel::Main
        } else {
            Panel::Main
        };
        s
    }
}
