//! Deterministic screenshots. This module is absent from release builds.
use super::*;

pub(super) fn scene() -> String {
    if std::env::var_os("OA_PREVIEW_TO").is_none() {
        return String::new();
    }
    std::env::var("OA_PREVIEW").unwrap_or_default()
}

// Read-only presentation data. Never grant or request an actual preview in a scene.
pub(super) fn sample_choices(mut prefs: crate::config::Continuity) -> crate::config::Continuity {
    if scene().contains("saved") {
        for (id, name, mode) in [
            ("demo0", "MacBook Pro", Mode::Live),
            ("demo1", "DevBox", Mode::Wallpaper),
        ] {
            prefs.views.insert(
                id.into(),
                crate::config::ViewChoice {
                    name: name.into(),
                    mode,
                    resume_pin: Some(String::new()),
                },
            );
        }
    }
    prefs
}

pub(super) fn sample_info(peer: &Peer, mut info: crate::preview::Info) -> crate::preview::Info {
    let scene = scene();
    if scene.contains("sharing") {
        let v = Invite {
            id: peer.session,
            mode: Mode::Live,
            mutual: true,
        };
        if peer.device.id == "demo1" && scene.contains("mixed") {
            info.exchange = Exchange::Incoming(v);
        } else {
            info.exchange = Exchange::Active(v);
            info.grant = v.mode;
        }
    }
    info
}

// Frame-indexed, synthetic layout for visual regression. No input is sent
// to the native capture backend or another process.
pub(super) fn sample_drag(ctx: &Context) -> bool {
    let scene = scene();
    let frame = ctx.cumulative_frame_nr().saturating_sub(5);
    scene.contains("cable-drag") && (!scene.contains("drop") || (8..64).contains(&frame))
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
        let movie = scene.contains("movie");
        let frame = ctx.cumulative_frame_nr().saturating_sub(5);
        // The renderer may return a capture several repaints after the
        // request. Identify each image by its requested frame, including
        // when two are delivered in the same update.
        for (index, image) in ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    Event::Screenshot {
                        user_data, image, ..
                    } => Some((
                        *user_data.data.as_ref()?.downcast_ref::<u64>()?,
                        image.clone(),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>()
        }) {
            let path = PathBuf::from(std::env::var_os("OA_PREVIEW_TO").unwrap());
            let path = if movie {
                path.join(format!("frame-{index:03}.png"))
            } else {
                path
            };
            image::save_buffer(
                path,
                image.as_raw(),
                image.width() as u32,
                image.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            if !movie || index == 95 {
                self.quit(ctx);
            }
        }
        if ctx.cumulative_frame_nr() == 5 || (movie && (1..96).contains(&frame)) {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(frame)));
        }
        self.prefs.dark = scene.contains("dark");
        skin(ctx, self.prefs.dark);
        if (!movie && !scene.contains("checking")) || scene.contains("reduced") {
            ctx.style_mut(|style| style.animation_time = 0.);
        }
        ctx.request_repaint();
        s.local.name = "Studio PC".into();
        if scene.contains("static") {
            s.link_effect = crate::activity::LinkEffect::Static;
        } else if scene.contains("traffic") {
            s.link_effect = crate::activity::LinkEffect::Traffic;
            if scene.contains("traffic-demo") {
                s.traffic.insert(
                    "demo0".into(),
                    crate::activity::Traffic {
                        input: true,
                        sent: true,
                        received: true,
                    },
                );
            }
        }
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
        if scene.contains("cable") && s.devices.len() == 2 {
            use crate::layout::Position;
            s.devices[0].side = "left".into();
            s.devices[1].side = "down".into();
            let t = (frame as f32 / 95.).min(1.);
            let offset = if scene.contains("fork") {
                -530
            } else if movie && scene.contains("drop") {
                // Before press, across the junction, then the committed
                // position after release with enough time to settle.
                let u = (frame.saturating_sub(9) as f32 / 48.).min(1.);
                (-70. - 460. * u * u * (3. - 2. * u)).round() as i32
            } else if movie && sample_drag(ctx) && !scene.contains("fixed") {
                (-70. - 490. * (std::f32::consts::PI * t).sin().powi(2)).round() as i32
            } else {
                -70
            };
            s.positions.insert(
                "demo0".into(),
                Position {
                    x: if scene.contains("long") { -2110 } else { -1200 },
                    y: 0,
                },
            );
            s.positions
                .insert("demo1".into(), Position { x: offset, y: 1510 });
            if movie && !scene.contains("drag") && (31..67).contains(&frame) {
                s.focus.mouse = "demo0".into();
                s.focus.keyboard = "demo0".into();
            }
        }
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
        if scene.contains("checking") {
            self.updater.state = crate::update::State::Checking;
        }
        if scene.contains("daily") {
            self.prefs.auto_check = true;
            self.prefs.last_check = crate::update::now();
        }
        if scene.contains("sharing") && self.app.previews.all().len() == 1 {
            let out = Arc::new(crate::router::Outbox::default());
            for device in s.devices.iter().filter(|d| d.online) {
                self.app.previews.connect(device, &out, true);
            }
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
        self.settings_page = if scene.contains("devicetab") {
            SettingsPage::Devices
        } else if scene.contains("nettab") {
            SettingsPage::Network
        } else if scene.contains("updatetab") {
            SettingsPage::Updates
        } else {
            SettingsPage::General
        };
        self.guided = scene.contains("guided");
        self.panel = if scene.contains("manager") {
            Panel::Sharing
        } else if scene.contains("actions") {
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
