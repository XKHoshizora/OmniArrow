use super::*;
use tempfile::TempDir;

fn fixture() -> (TempDir, Context, Window) {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut win = Window::new(
        crate::app::tests::window_fixture(dir.path()),
        dir.path().join("window-v1.json"),
        &ctx,
    );
    // Keep unrelated window tests offline, including tray wake-up tests.
    win.prefs.last_check = crate::update::now();
    (dir, ctx, win)
}

// Release the shared loopback port before SERIAL unlocks, even on assertion failure.
struct StopPair([Arc<App>; 2]);
impl Drop for StopPair {
    fn drop(&mut self) {
        for app in &self.0 {
            app.stop();
        }
    }
}

#[test]
fn daily_checks_default_on_and_preserve_an_existing_choice() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("window-v1.json");
    let fresh = Preferences::read(&path);
    assert!(fresh.auto_check && !fresh.guide_done && !fresh.dark);
    assert_eq!(fresh.close, CloseChoice::Ask);
    assert_eq!(fresh.last_check, 0);
    assert!(!path.exists());
    std::fs::write(&path, br#"{"dark":true,"guide_done":true}"#).unwrap();
    let earlier = Preferences::read(&path);
    assert!(earlier.auto_check && earlier.dark && earlier.guide_done);
    for on in [false, true] {
        let saved = Preferences {
            auto_check: on,
            last_check: 1234,
            ..earlier
        };
        saved.write(&path).unwrap();
        let restored = Preferences::read(&path);
        assert_eq!(restored.auto_check, on);
        assert_eq!(restored.last_check, 1234);
        assert!(restored.dark && restored.guide_done);
    }
}

#[test]
fn invalid_preferences_do_not_enable_background_network_requests() {
    let (_dir, ctx, mut w) = fixture();
    let invalid = br#"{"auto_check":false,"dark":"#;
    std::fs::write(&w.path, invalid).unwrap();
    w.prefs = Preferences::read(&w.path);
    w.update_tick(&ctx);
    assert!(!w.prefs.auto_check && !w.updater.busy());
    assert_eq!(std::fs::read(&w.path).unwrap(), invalid);
}

#[test]
fn tray_does_not_start_a_due_check() {
    let (_dir, ctx, mut w) = fixture();
    w.prefs.last_check = 0;
    w.background.set(true);
    w.update_tick(&ctx);
    assert!(w.prefs.auto_check && !w.updater.busy() && !w.path.exists());
}

#[test]
fn previews_need_a_second_local_action_and_are_bound_to_one_connection() {
    use std::sync::atomic::Ordering;
    let (_dir, ctx, mut w) = fixture();
    let d = Device {
        preview: true,
        view_invites: true,
        id: "peer".into(),
        name: "Studio".into(),
        os: "macOS".into(),
        ..Default::default()
    };
    let out = Arc::new(crate::router::Outbox::default());
    let peer = w.app.previews.connect(&d, &out, true).unwrap();
    click_label(&mut w, &ctx, "设备画面");
    assert_eq!(w.panel, Panel::Views);
    click_label(&mut w, &ctx, "桌面壁纸");
    assert_eq!(w.panel, Panel::Grant(0, Mode::Wallpaper));
    assert_eq!(peer.info().selected, Mode::Static);
    click_label(&mut w, &ctx, "取消");
    click_label(&mut w, &ctx, "Studio  ·  macOS");
    click_label(&mut w, &ctx, "互看实时屏幕");
    assert_eq!(w.panel, Panel::Grant(peer.session, Mode::Live));
    assert!(w.app.previews.confirming.load(Ordering::Acquire));
    assert!(!w.app.previews.sharing());
    click_label(&mut w, &ctx, "取消");
    assert!(!w.app.previews.confirming.load(Ordering::Acquire));
    click_label(&mut w, &ctx, "互看桌面壁纸");
    click_label(&mut w, &ctx, "邀请互看壁纸");
    assert_eq!(w.panel, Panel::Main);
    assert!(matches!(peer.info().exchange, Exchange::Outgoing(_)));
    assert_eq!(peer.info().selected, Mode::Static);
    click_label(&mut w, &ctx, "取消邀请");
    assert!(!w.app.previews.sharing());
    let mut request = vec![0, 0, 0, 6, 1, 2, 1];
    request.extend(123u64.to_le_bytes());
    peer.receive(&request).unwrap();
    assert!(!w.app.previews.confirming.load(Ordering::Acquire));
    click_label(&mut w, &ctx, "查看邀请");
    assert!(w.app.previews.confirming.load(Ordering::Acquire));
    click_label(&mut w, &ctx, "拒绝");
    assert!(!w.app.previews.sharing());
    request[8] = 2;
    peer.receive(&request).unwrap();
    click_label(&mut w, &ctx, "查看邀请");
    click_label(&mut w, &ctx, "同意互看屏幕");
    assert!(w.app.previews.sharing());
    assert_eq!(peer.info().selected, Mode::Live);
    assert_eq!(peer.info().grant, Mode::Live);
    assert!(!w.app.previews.confirming.load(Ordering::Acquire));
    click_label(&mut w, &ctx, "结束互看");
    assert!(!w.app.previews.sharing());
    request[8] = 3;
    peer.receive(&request).unwrap();
    click_label(&mut w, &ctx, "查看邀请");
    w.app.previews.disconnect(Some(peer));
    let next = w.app.previews.connect(&d, &out, true).unwrap();
    frame(&mut w, &ctx, vec![]);
    assert_eq!(next.info().grant, Mode::Static);
    assert!(!w.app.previews.confirming.load(Ordering::Acquire));
    assert!(!w.path.exists());
}
#[test]
fn paired_windows_show_the_right_picture_and_stop_independently_of_input() {
    use crate::app::tests::{SERIAL, make, pair, router, wait_for};
    use crate::router::Event::Move;
    let _guard = SERIAL.lock();
    let (_dir, hc, mut host) = fixture();
    let dir = tempfile::tempdir().unwrap();
    let (guest, input) = make(dir.path(), "Guest", "macOS", 1440, 900);
    let gc = Context::default();
    let mut guest = Window::new(guest, dir.path().join("window-v1.json"), &gc);
    let _stop = StopPair([guest.app.clone(), host.app.clone()]);
    let id = pair(&host.app, &guest.app, "right");
    let remote = |w: &Window| w.app.previews.all().into_iter().find(|p| p.session != 0);
    wait_for(|| remote(&host).is_some() && remote(&guest).is_some());
    let (a, b) = (remote(&host).unwrap(), remote(&guest).unwrap());
    let open_guest_preview = |host: &mut Window| {
        click_label(host, &hc, "Guest");
        assert_eq!(host.panel, Panel::Main);
        click_label(host, &hc, tr!(configure_view));
        assert_eq!(host.panel, Panel::Peer(a.session));
    };
    let matches = |w: &Window, id: &str, mode, rgb: [u8; 3]| {
        w.pictures.get(id).is_some_and(|(f, _, m)| {
            *m == mode && f.rgb() == rgb.repeat(crate::preview::W * crate::preview::H)
        })
    };
    // Distinct sources and modes make a stale frame or an accidental self
    // mirror on the other computer's card observable even with good counters.
    for (mode, ask, accept, from_host, from_guest) in [
        (
            Mode::Wallpaper,
            "互看桌面壁纸",
            "同意互看壁纸",
            [255, 0, 0],
            [0, 255, 0],
        ),
        (
            Mode::Live,
            "互看实时屏幕",
            "同意互看屏幕",
            [0, 0, 255],
            [255, 255, 0],
        ),
    ] {
        open_guest_preview(&mut host);
        assert_eq!(host.panel, Panel::Peer(a.session));
        click_label(&mut host, &hc, ask);
        click_label(
            &mut host,
            &hc,
            if mode == Mode::Wallpaper {
                "邀请互看壁纸"
            } else {
                "邀请互看屏幕"
            },
        );
        wait_for(|| matches!(b.info().exchange, Exchange::Incoming(_)));
        frame(&mut host, &hc, vec![]);
        frame(&mut guest, &gc, vec![]);
        assert!(host.pictures.is_empty() && guest.pictures.is_empty());
        click_label(&mut guest, &gc, "查看邀请");
        click_label(&mut guest, &gc, accept);
        wait_for(|| {
            frame(&mut host, &hc, vec![]);
            frame(&mut guest, &gc, vec![]);
            a.sample_color(from_host);
            b.sample_color(from_guest);
            matches(&host, &id, mode, from_guest)
                && matches(&guest, &b.device.id, mode, from_host)
                && matches(&host, LOCAL, mode, from_host)
                && matches(&guest, LOCAL, mode, from_guest)
        });
        for (label, target) in [("鼠标", "mouse"), ("键盘", "keyboard")] {
            let picture = host.pictures[&id].0.clone();
            click_label(&mut host, &hc, label);
            assert_eq!(host.panel, Panel::Target(target));
            frame(&mut host, &hc, vec![]);
            assert!(Arc::ptr_eq(&host.pictures[&id].0, &picture));
            assert!(matches(&host, LOCAL, mode, from_host));
            assert_eq!(b.info().requested, mode);
            host.dismiss();
            frame(&mut host, &hc, vec![]);
            assert!(Arc::ptr_eq(&host.pictures[&id].0, &picture));
            let counts = a.counts();
            assert_eq!(counts["drawn"], counts["rx"]);
        }
        let active = a.info().exchange;
        let tile = painted_center(&mut host, &hc, "Guest");
        frame(&mut host, &hc, vec![Event::PointerMoved(tile)]);
        for pressed in [true, false] {
            frame(
                &mut host,
                &hc,
                vec![pointer_event(tile, PointerButton::Secondary, pressed)],
            );
        }
        assert_eq!(host.workspace.active_menu(), Some(id.as_str()));
        frame(&mut host, &hc, vec![key_event(Key::Escape)]);
        assert_eq!(host.workspace.active_menu(), None);
        assert!(host.app.snapshot().paused.is_empty());
        click_label(&mut host, &hc, "Guest");
        click_label(&mut host, &hc, tr!(pause_input));
        wait_for(|| guest.app.snapshot().receiver_paused);
        assert!(host.app.snapshot().paused.contains(&id));
        assert!(!router(&host.app).lock().motion(1919, 540, 10, 0));
        assert_eq!(a.info().exchange, active);
        assert_eq!(b.info().grant, mode);
        assert!(matches(&host, &id, mode, from_guest));
        click_label(&mut host, &hc, tr!(resume_input));
        wait_for(|| !guest.app.snapshot().receiver_paused);
        assert_eq!(a.info().exchange, active);
        assert!(matches(&host, &id, mode, from_guest));
        open_guest_preview(&mut host);
        click_label(&mut host, &hc, ask);
        assert_eq!(host.panel, Panel::Peer(a.session));
        assert_eq!(a.info().exchange, active);
        host.dismiss();

        // The close question still overlays a visible board. Verify both cards,
        // and that live frames actually advance rather than freezing a texture.
        host.close_request(&hc);
        frame(&mut host, &hc, vec![]);
        assert!(matches(&host, LOCAL, mode, from_host));
        assert!(matches(&host, &id, mode, from_guest));
        if mode == Mode::Live {
            let next = [0, 255, 255];
            wait_for(|| {
                frame(&mut host, &hc, vec![]);
                frame(&mut guest, &gc, vec![]);
                a.sample_color(from_host);
                b.sample_color(next);
                matches(&host, &id, mode, next)
            });
            let counts = a.counts();
            assert_eq!(counts["drawn"], counts["rx"]);
        }
        assert_eq!(host.panel, Panel::Close);
        assert_eq!(b.info().requested, mode);
        click_label(&mut host, &hc, tr!(cancel));
        assert_eq!(host.panel, Panel::Main);
        assert_eq!(a.info().exchange, active);
    }
    click_label(&mut guest, &gc, "结束互看");
    wait_for(|| a.info().exchange == Exchange::Idle);
    frame(&mut host, &hc, vec![]);
    frame(&mut guest, &gc, vec![]);
    assert!(host.pictures.is_empty() && guest.pictures.is_empty());
    assert!(!host.app.previews.sharing() && !guest.app.previews.sharing());
    open_guest_preview(&mut host);
    click_label(&mut host, &hc, "只看对方");
    click_label(&mut host, &hc, "请求查看桌面壁纸");
    wait_for(|| matches!(b.info().exchange, Exchange::Incoming(_)));
    click_label(&mut guest, &gc, "查看邀请");
    click_label(&mut guest, &gc, "允许查看我的壁纸");
    wait_for(|| {
        frame(&mut host, &hc, vec![]);
        frame(&mut guest, &gc, vec![]);
        a.sample_color([255, 0, 0]);
        b.sample_color([0, 255, 0]);
        matches(&host, &id, Mode::Wallpaper, [0, 255, 0])
    });
    assert!(!host.app.previews.sharing() && guest.app.previews.sharing());
    assert_eq!(host.pictures.len(), 1);
    assert!(guest.pictures.is_empty());
    open_guest_preview(&mut host);
    assert!(host.receive_only);
    host.dismiss();
    click_label(&mut host, &hc, "停止查看");
    wait_for(|| !guest.app.previews.sharing());
    assert!(router(&host.app).lock().motion(1919, 540, 10, 0));
    wait_for(|| input.lock().contains(&Move(6, 450)));
    host.app.stop();
    wait_for(|| guest.app.snapshot().host_paused);
    guest.app.stop();
}

#[test]
fn visible_dialogs_keep_the_preview_until_the_window_is_hidden() {
    let (_dir, ctx, mut w) = fixture();
    let me = w.app.previews.all().pop().unwrap();
    me.select(Mode::Wallpaper);
    me.allow(Mode::Wallpaper);
    me.sample_color([0, 255, 0]);
    frame(&mut w, &ctx, vec![]);
    let original = w.pictures[LOCAL].1.id();
    let check = |w: &Window| {
        assert_eq!(me.info().requested, Mode::Wallpaper, "{:?}", w.panel);
        assert_eq!(w.pictures[LOCAL].1.id(), original);
        assert!(!w.app.previews.sharing());
    };
    for panel in [
        Panel::Welcome,
        Panel::Guide,
        Panel::Add,
        Panel::Host,
        Panel::Join,
        Panel::Views,
        Panel::ForgetHost("192.0.2.1".into()),
    ] {
        w.panel = panel;
        frame(&mut w, &ctx, vec![]);
        check(&w);
    }
    w.begin_confirmation(Panel::Grant(0, Mode::Live));
    frame(&mut w, &ctx, vec![]);
    check(&w);
    assert_eq!(me.info().grant, Mode::Wallpaper);
    w.dismiss();
    w.navigate(Panel::Settings, &w.app.snapshot());
    for (tab, page) in [
        (tr!(configure), SettingsPage::General),
        (tr!(device_prefs), SettingsPage::Devices),
        (tr!(network_tab), SettingsPage::Network),
        (tr!(updates), SettingsPage::Updates),
    ] {
        click_label(&mut w, &ctx, tab);
        assert_eq!(w.settings_page, page);
        check(&w);
    }
    w.close_request(&ctx);
    frame(&mut w, &ctx, vec![]);
    check(&w);
    click_label(&mut w, &ctx, tr!(cancel));
    assert_eq!(w.panel, Panel::Settings);
    check(&w);

    let mut minimized = RawInput::default();
    minimized
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .minimized = Some(true);
    let _ = ctx.run(minimized, |ctx| w.draw(ctx, &w.app.snapshot()));
    assert_eq!(me.info().requested, Mode::Static);
    assert!(w.pictures.is_empty());
    frame(&mut w, &ctx, vec![]);
    assert_eq!(me.info().requested, Mode::Wallpaper);
    assert!(w.pictures.is_empty());
    me.sample_color([255, 0, 0]);
    frame(&mut w, &ctx, vec![]);
    assert_ne!(w.pictures[LOCAL].1.id(), original);
    w.tray_available = true;
    w.close_request(&ctx);
    click_label(&mut w, &ctx, tr!(background));
    assert!(w.background.get() && w.pictures.is_empty());
    assert_eq!(me.info().requested, Mode::Static);
    assert_eq!(me.info().selected, Mode::Wallpaper);
    let (tx, rx) = mpsc::channel();
    w.events = rx;
    tx.send(shell::Event::Show).unwrap();
    w.tick(&ctx);
    frame(&mut w, &ctx, vec![]);
    assert_eq!(w.panel, Panel::Settings);
    assert_eq!(me.info().requested, Mode::Wallpaper);
    assert!(w.pictures.is_empty());
}

#[test]
fn local_wallpaper_never_grants_a_peer() {
    let (_dir, ctx, mut w) = fixture();
    click_label(&mut w, &ctx, "设备画面");
    click_label(&mut w, &ctx, "桌面壁纸");
    assert_eq!(w.panel, Panel::Grant(0, Mode::Wallpaper));
    click_label(&mut w, &ctx, "开启本机预览");
    let me = w.app.previews.all()[0].clone();
    assert_eq!(me.info().selected, Mode::Wallpaper);
    assert!(!w.app.previews.sharing());
    w.pause_views();
    assert_eq!(me.info().requested, Mode::Static);
    assert!(!w.path.exists());
}
#[test]
fn close_defaults_to_ask_and_cancel_never_persists() {
    let (_dir, ctx, mut w) = fixture();
    assert_eq!(w.prefs.close, CloseChoice::Ask);
    w.panel = Panel::Settings;
    w.close_request(&ctx);
    assert_eq!(w.panel, Panel::Close);
    w.remember = true;
    w.close_request(&ctx);
    w.dismiss();
    assert_eq!(w.panel, Panel::Settings);
    assert!(!w.remember && !w.path.exists() && !w.ending);
    w.close_request(&ctx);
    assert_eq!(w.panel, Panel::Close);
    w.apply_close(CloseChoice::Background, &ctx);
    assert!(!w.background.get() && !w.ending && !w.path.exists());
    w.close_request(&ctx);
    assert_eq!(w.panel, Panel::Close);
    w.apply_close(CloseChoice::Quit, &ctx);
    assert!(w.ending && !w.path.exists());
}

#[test]
fn remember_reopen_and_restore_ask_without_touching_device_config() {
    let (dir, ctx, mut w) = fixture();
    let before = std::fs::read(dir.path().join("Studio")).unwrap();
    w.tray_available = true;
    w.close_request(&ctx);
    w.remember = true;
    w.apply_close(CloseChoice::Background, &ctx);
    assert!(w.background.get() && !w.ending);
    assert_eq!(Preferences::read(&w.path).close, CloseChoice::Background);
    let (tx, rx) = mpsc::channel();
    w.events = rx;
    tx.send(shell::Event::Show).unwrap();
    w.tick(&ctx);
    assert!(!w.background.get() && w.panel == Panel::Main);
    w.close_request(&ctx);
    assert!(w.background.get() && w.panel == Panel::Main);
    tx.send(shell::Event::Show).unwrap();
    w.tick(&ctx);
    assert!(w.save(Preferences {
        close: CloseChoice::Ask,
        dark: true,
        ..w.prefs
    }));
    w.close_request(&ctx);
    assert_eq!(w.panel, Panel::Close);
    w.remember = true;
    w.apply_close(CloseChoice::Quit, &ctx);
    let p = Preferences::read(&w.path);
    assert!(w.ending && p.dark && p.close == CloseChoice::Quit);
    assert_eq!(before, std::fs::read(dir.path().join("Studio")).unwrap());
    std::fs::write(&w.path, "bad json").unwrap();
    assert_eq!(Preferences::read(&w.path).close, CloseChoice::Ask);
}

fn frame(w: &mut Window, ctx: &Context, events: Vec<Event>) {
    cursor_frame(w, ctx, events, true);
}
fn cursor_frame(w: &mut Window, ctx: &Context, events: Vec<Event>, focused: bool) -> CursorIcon {
    let input = RawInput {
        screen_rect: Some(rect(0., 0., 1100., 722.)),
        events,
        focused,
        ..Default::default()
    };
    ctx.run(input, |ctx| w.draw(ctx, &w.app.snapshot()))
        .platform_output
        .cursor_icon
}
fn click(w: &mut Window, ctx: &Context, pos: Pos2) {
    frame(w, ctx, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            w,
            ctx,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
}

#[test]
fn card_menu_paints_and_activates_one_row_at_a_time() {
    let (_dir, ctx, mut w) = fixture();
    let mut s = w.app.snapshot();
    let d = Device {
        preview: true,
        view_invites: true,
        online: true,
        name: "Menu test".into(),
        id: "menu-test".into(),
        os: "Linux".into(),
        side: "down".into(),
        w: 1920,
        h: 1080,
    };
    let out = Arc::new(crate::router::Outbox::default());
    let peer = w.app.previews.connect(&d, &out, true).unwrap();
    s.devices.push(d);
    s.positions = crate::layout::aligned(&s.devices);
    let mut draw = |events| {
        ctx.run(
            RawInput {
                screen_rect: Some(rect(0., 0., 1100., 722.)),
                events,
                ..Default::default()
            },
            |ctx| w.draw(ctx, &s),
        )
    };
    let center = |out: &FullOutput, name: &str| {
        out.shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing menu label {name}"))
    };
    draw(vec![]);
    let tile = center(&draw(vec![]), "Menu test");
    draw(vec![Event::PointerMoved(tile)]);
    for pressed in [true, false] {
        draw(vec![pointer_event(tile, PointerButton::Secondary, pressed)]);
    }
    for _ in 0..12 {
        draw(vec![]);
    }
    let menu = draw(vec![]);
    let pause = center(&menu, tr!(pause_input));
    let preview = center(&menu, tr!(configure_view));
    for (event, expected) in [
        (Event::PointerMoved(pause), pause),
        (Event::PointerMoved(preview), preview),
        (key_event(Key::ArrowUp), pause),
        (key_event(Key::ArrowDown), preview),
    ] {
        let result = draw(vec![event.clone()]);
        let fills = result
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(r)
                    if r.fill == Palette::new(false).wash
                        && (r.rect.contains(pause) || r.rect.contains(preview)) =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(fills.len(), 1, "{event:?}");
        assert!(
            fills[0].contains(expected),
            "{event:?} expected {expected:?} got {fills:?}"
        );
        assert!(fills[0].height() <= preview.y - pause.y - 3.);
    }
    draw(vec![key_event(Key::Enter)]);
    assert_eq!(w.panel, Panel::Peer(peer.session));
    assert!(w.workspace.active_menu().is_none());
}

#[test]
fn update_status_animates_only_while_visible_and_busy() {
    use crate::update::{Problem, State};
    let (_dir, ctx, mut window) = fixture();
    window.panel = Panel::Settings;
    window.settings_page = SettingsPage::Updates;
    window.updater.state = State::Checking;
    ctx.style_mut(|style| style.animation_time = 0.14);
    let mut t = 0.;
    let mut draw = |w: &mut Window| {
        t += 0.125;
        let output = ctx.run(
            RawInput {
                screen_rect: Some(rect(0., 0., 840., 568.)),
                time: Some(t),
                ..Default::default()
            },
            |ctx| w.draw(ctx, &w.app.snapshot()),
        );
        output
            .shapes
            .into_iter()
            .find_map(|shape| match shape.shape {
                Shape::Path(path) if path.points.len() == 25 && !path.closed => {
                    Some(path.points[0])
                }
                _ => None,
            })
    };
    for _ in 0..4 {
        draw(&mut window);
    }
    let a = draw(&mut window).unwrap();
    let b = draw(&mut window).unwrap();
    assert!(a.distance(b) > 3.);
    window.settings_page = SettingsPage::Network;
    assert!(draw(&mut window).is_none());
    window.settings_page = SettingsPage::Updates;
    ctx.style_mut(|style| style.animation_time = 0.);
    assert!(draw(&mut window).is_none());
    ctx.style_mut(|style| style.animation_time = 0.14);
    window.background.set(true);
    assert!(draw(&mut window).is_none());
    window.background.set(false);
    window.updater.state = State::Installing;
    assert!(draw(&mut window).is_some());
    for state in [State::Failed(Problem::Network), State::Current, State::Idle] {
        window.updater.state = state;
        assert!(draw(&mut window).is_none());
    }
}

#[test]
fn one_strip_manages_multiple_views_without_ending_receive_only_sessions() {
    let (_dir, ctx, mut w) = fixture();
    let out = Arc::new(crate::router::Outbox::default());
    let peer = |name: &str| {
        w.app
            .previews
            .connect(
                &Device {
                    preview: true,
                    view_invites: true,
                    name: name.into(),
                    id: name.into(),
                    ..Default::default()
                },
                &out,
                true,
            )
            .unwrap()
    };
    let (a, b, c, d, e) = (
        peer("Desk"),
        peer("Lab"),
        peer("View"),
        peer("Pending"),
        peer("Invite"),
    );
    a.resume_mutual(Mode::Live);
    b.resume_mutual(Mode::Live);
    let summary = tr!(mutual_count, 2, Mode::Live.label());
    let top = painted_center(&mut w, &ctx, &summary);
    click(&mut w, &ctx, top);
    assert_eq!(w.panel, Panel::Sharing);
    painted_center(&mut w, &ctx, "Desk");
    painted_center(&mut w, &ctx, "Lab");
    click_label(&mut w, &ctx, tr!(end_mutual));
    assert_ne!(
        a.info().exchange == Exchange::Idle,
        b.info().exchange == Exchange::Idle
    );
    w.dismiss();
    a.resume_mutual(Mode::Live);
    b.resume_mutual(Mode::Live);
    assert!(c.request(Mode::Live, false));
    let accept = |p: &Peer| {
        let v = p.info().exchange.invite().unwrap();
        let mut yes = vec![0, 0, 0, 6, 2, v.mode as u8, u8::from(v.mutual)];
        yes.extend(v.id.to_le_bytes());
        yes
    };
    c.receive(&accept(&c)).unwrap();
    assert!(d.request(Mode::Wallpaper, true));
    let late = accept(&d);
    let mut incoming = vec![0, 0, 0, 6, 1, 2, 1];
    incoming.extend(123u64.to_le_bytes());
    e.receive(&incoming).unwrap();
    let stop = painted_center(&mut w, &ctx, tr!(stop_all_sends));
    assert!((top.y - stop.y).abs() < 3.);
    click(&mut w, &ctx, stop);
    d.receive(&late).unwrap();
    for p in [a, b, d] {
        assert_eq!(p.info().exchange, Exchange::Idle);
        assert_eq!(p.info().grant, Mode::Static);
    }
    assert_eq!(c.info().selected, Mode::Live);
    assert!(matches!(c.info().exchange, Exchange::Active(_)));
    assert!(matches!(e.info().exchange, Exchange::Incoming(_)));
    assert_eq!(e.info().grant, Mode::Static);
    assert_eq!(w.app.previews.all().len(), 6);
    assert!(e.respond(e.info().exchange.invite().unwrap(), false));
    assert!(e.request(Mode::Wallpaper, false));
    e.receive(&accept(&e)).unwrap();
    painted_center(&mut w, &ctx, &tr!(view_receiving_count, 2));
    assert_eq!(e.info().grant, Mode::Static);
}

#[test]
fn link_motion_can_be_changed_from_the_native_preferences() {
    use crate::activity::LinkEffect;
    let (_dir, ctx, mut w) = fixture();
    w.navigate(Panel::Settings, &w.app.snapshot());
    for (label, expected) in [
        (tr!(link_traffic), LinkEffect::Traffic),
        (tr!(link_static), LinkEffect::Static),
        (tr!(link_breathe), LinkEffect::Breathe),
    ] {
        click_label(&mut w, &ctx, label);
        let s = w.app.snapshot();
        assert_eq!(s.link_effect, expected);
        assert_eq!(s.role, "idle");
        assert!(s.traffic.is_empty());
    }
}

// Locate the rendered glyph in the native atlas. Icon-only controls still
// have to be both visible and actionable at the smallest window size.
fn painted_icon(ctx: &Context, out: &FullOutput, g: Glyph) -> Rect {
    let atlas = ctx
        .data(|data| data.get_temp::<TextureHandle>(Id::new("symbols")))
        .unwrap();
    out.shapes
        .iter()
        .rev()
        .find_map(|shape| {
            let Shape::Mesh(mesh) = &shape.shape else {
                return None;
            };
            if mesh.texture_id != atlas.id() {
                return None;
            }
            let uv = mesh.vertices.first()?.uv;
            let tile =
                (uv.x * 8.).round() as usize + 8 * (uv.y * SYMBOL_ROWS as f32).round() as usize;
            let bounds = mesh.calc_bounds();
            (tile == g as usize && shape.clip_rect.contains_rect(bounds)).then_some(bounds)
        })
        .expect("missing or clipped icon")
}

#[test]
fn settings_keep_tabs_refresh_and_footer_fixed_while_the_list_scrolls() {
    use crate::i18n::{Language, RENDER_LOCALE};
    for lang in [Language::Zh, Language::En, Language::Ja] {
        RENDER_LOCALE.set(Some(lang));
        let (_dir, ctx, mut w) = fixture();
        assert!(w.prefs.auto_check && !w.updater.busy());
        let mut s = w.app.snapshot();
        s.addresses = (1..=40).map(|n| format!("192.168.{n}.7")).collect();
        w.panel = Panel::Settings;
        w.settings_page = SettingsPage::Network;
        let screen = rect(0., 0., 840., 568.);
        let mut run = |events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| w.draw(ctx, &s),
            )
        };
        for _ in 0..5 {
            run(vec![]);
        }
        let first = run(vec![]);
        let locate = |out: &FullOutput, name: &str| {
            out.shapes.iter().rev().find_map(|shape| {
                if let Shape::Text(t) = &shape.shape
                    && t.galley.text() == name
                {
                    let r = t.galley.rect.translate(t.pos.to_vec2());
                    if shape
                        .clip_rect
                        .intersect(screen)
                        .expand(0.5)
                        .contains_rect(r)
                    {
                        return Some(r);
                    }
                }
                None
            })
        };
        let names = [
            tr!(configure),
            tr!(device_prefs),
            tr!(network_tab),
            tr!(updates),
            tr!(addresses),
            tr!(quit_app),
        ];
        let refresh = painted_icon(&ctx, &first, Glyph::Refresh);
        let before = names
            .map(|name| locate(&first, name).unwrap_or_else(|| panic!("{lang:?} missing {name}")));
        assert!(locate(&first, "192.168.2.7").is_some());
        let pos = pos2(415., 270.);
        run(vec![Event::PointerMoved(pos)]);
        run(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0., -550.),
            modifiers: Modifiers::NONE,
        }]);
        for _ in 0..35 {
            run(vec![]);
        }
        let end = run(vec![]);
        assert_eq!(painted_icon(&ctx, &end, Glyph::Refresh), refresh);
        for (name, r) in names.into_iter().zip(before) {
            assert_eq!(locate(&end, name), Some(r), "{lang:?} moved {name}");
        }
        assert!(locate(&end, "192.168.2.7").is_none());
        assert!(s.addresses[5..].iter().any(|a| locate(&end, a).is_some()));
        RENDER_LOCALE.set(None);
    }
}

#[test]
fn drag_local_on_the_canvas_and_reopen_saved_layout() {
    let (_dir, ctx, mut w) = fixture();
    let initial = w.app.snapshot().positions;
    let from = pos2(380., 390.);
    let to = from + vec2(88., -60.);
    for _ in 0..5 {
        frame(&mut w, &ctx, vec![]);
    }
    frame(&mut w, &ctx, vec![Event::PointerMoved(from)]);
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(&mut w, &ctx, vec![press(from, true)]);
    frame(&mut w, &ctx, vec![Event::PointerMoved(to)]);
    assert!(w.drag.is_some());
    frame(&mut w, &ctx, vec![press(to, false)]);
    let saved = w.app.snapshot().positions;
    assert_ne!(saved, initial);
    assert!(saved[LOCAL].x > 0 && saved[LOCAL].y < 0);
    assert_eq!(w.panel, Panel::Main);
    assert!(w.app.snapshot().can_undo);
    click_label(&mut w, &ctx, "100%");
    frame(
        &mut w,
        &ctx,
        vec![Event::Key {
            key: Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    assert_eq!(w.app.snapshot().positions, initial);
    assert!(w.app.snapshot().can_redo);
    frame(
        &mut w,
        &ctx,
        vec![Event::Key {
            key: Key::Y,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    assert_eq!(w.app.snapshot().positions, saved);
    assert!(w.simple("resetLayout"));
    assert_eq!(w.app.snapshot().positions, initial);
}

// Select painted labels, so differences in desktop fonts and DPI do not
// change the hit test. Input stays inside this egui context.
fn painted_center(w: &mut Window, ctx: &Context, name: &str) -> Pos2 {
    for _ in 0..4 {
        frame(w, ctx, vec![]);
    }
    let input = RawInput {
        screen_rect: Some(rect(0., 0., 1100., 722.)),
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| w.draw(ctx, &w.app.snapshot()));
    out.shapes
        .iter()
        .rev()
        .find_map(|shape| {
            if let Shape::Text(t) = &shape.shape
                && t.galley.text() == name
            {
                return Some(t.pos + t.galley.rect.center().to_vec2());
            }
            None
        })
        .unwrap_or_else(|| panic!("label missing: {name}"))
}

fn click_label(w: &mut Window, ctx: &Context, name: &str) {
    let pos = painted_center(w, ctx, name);
    click(w, ctx, pos);
}

#[test]
fn first_run_choices_never_start_sharing_or_request_a_preview() {
    let (dir, ctx, mut w) = fixture();
    w.offer_quick_start();
    assert_eq!(w.panel, Panel::Welcome);
    click_label(&mut w, &ctx, tr!(use_here));
    assert_eq!(w.panel, Panel::Add);
    assert_eq!(w.side, "right");
    assert!(w.guided);
    click_label(&mut w, &ctx, tr!(back));
    assert_eq!(w.panel, Panel::Welcome);
    click_label(&mut w, &ctx, tr!(use_there));
    assert_eq!(w.panel, Panel::Join);
    assert!(w.join_address.is_empty());
    click_label(&mut w, &ctx, tr!(back));
    click_label(&mut w, &ctx, tr!(skip));
    assert_eq!(w.panel, Panel::Main);
    assert!(!w.guided && !w.guiding_connection);
    assert!(Preferences::read(&w.path).guide_done);
    let mut restored = Window::new(w.app.clone(), w.path.clone(), &ctx);
    restored.offer_quick_start();
    assert_eq!(restored.panel, Panel::Main);
    click_label(&mut restored, &ctx, tr!(toolbar_guide));
    assert_eq!(restored.panel, Panel::Welcome);
    restored.dismiss();
    restored.navigate(Panel::Settings, &restored.app.snapshot());
    for _ in 0..4 {
        frame(&mut restored, &ctx, vec![]);
    }
    let input = RawInput {
        screen_rect: Some(rect(0., 0., 1100., 722.)),
        ..Default::default()
    };
    let rendered = ctx.run(input, |ctx| restored.draw(ctx, &restored.app.snapshot()));
    click(
        &mut restored,
        &ctx,
        painted_icon(&ctx, &rendered, Glyph::Guide).center(),
    );
    assert_eq!(restored.panel, Panel::Welcome);
    assert_eq!(w.app.snapshot().role, "idle");
    let peers = w.app.previews.all();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].session, 0);
    assert_eq!(peers[0].info().selected, Mode::Static);
    assert_eq!(peers[0].info().requested, Mode::Static);
    assert!(!w.app.previews.sharing());
    assert!(dir.path().exists());
}

#[test]
fn upgrading_an_existing_profile_does_not_interrupt_with_onboarding() {
    let (dir, _, mut w) = fixture();
    std::fs::write(dir.path().join("device-v1.json"), b"{}").unwrap();
    w.offer_quick_start();
    assert_eq!(w.panel, Panel::Main);
}

#[test]
fn quick_start_footer_and_close_actions_fit_all_locales_at_minimum_size() {
    use crate::i18n::{Language, RENDER_LOCALE};
    for lang in [Language::Zh, Language::En, Language::Ja] {
        RENDER_LOCALE.set(Some(lang));
        let (_dir, ctx, mut w) = fixture();
        w.tray_available = true;
        let screen = rect(0., 0., 840., 568.);
        for (panel, names) in [
            (
                Panel::Welcome,
                vec![tr!(choose_role), tr!(use_here), tr!(use_there), tr!(skip)],
            ),
            (
                Panel::Settings,
                vec![tr!(quit_app), tr!(link_motion), tr!(always_ask)],
            ),
            (
                Panel::Close,
                vec![tr!(cancel), tr!(quit), tr!(background), tr!(remember_close)],
            ),
            (
                Panel::Main,
                vec![
                    tr!(pin),
                    tr!(return_home),
                    tr!(toolbar_guide),
                    tr!(join),
                    tr!(add),
                ],
            ),
        ] {
            w.navigate(panel, &w.app.snapshot());
            for frame in 0..6 {
                let out = ctx.run(
                    RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ctx| w.draw(ctx, &w.app.snapshot()),
                );
                if frame < 4 {
                    continue;
                }
                let mut found = Vec::new();
                for &name in &names {
                    let bounds = out
                        .shapes
                        .iter()
                        .rev()
                        .find_map(|shape| {
                            if let Shape::Text(t) = &shape.shape
                                && t.galley.text() == name
                            {
                                // Centered galleys may start to the left of their anchor.
                                let rect = t.galley.rect.translate(t.pos.to_vec2());
                                if shape
                                    .clip_rect
                                    .intersect(screen)
                                    .expand(1.)
                                    .contains_rect(rect)
                                {
                                    return Some(rect);
                                }
                            }
                            None
                        })
                        .unwrap_or_else(|| {
                            panic!("{lang:?} {:?} missing or clipped: {name}", w.panel)
                        });
                    assert!(
                        !found.iter().any(|b: &Rect| b.intersects(bounds)),
                        "overlapping: {name}"
                    );
                    found.push(bounds);
                }
            }
        }
        RENDER_LOCALE.set(None);
    }
}

#[test]
fn reopening_close_and_settings_never_clips_the_actions() {
    let (_dir, ctx, mut w) = fixture();
    w.tray_available = true;
    let mut s = w.app.snapshot();
    w.panel = Panel::Settings;
    for i in 0..8 {
        let screen = if i % 3 == 0 {
            rect(0., 0., 840., 568.)
        } else {
            rect(0., 0., 1100., 722.)
        };
        s.role = if i % 2 == 0 { "receiver" } else { "idle" };
        let check = |w: &mut Window, names: &[&str]| {
            for frame in 0..6 {
                let out = ctx.run(
                    RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ctx| w.draw(ctx, &s),
                );
                if frame < 3 {
                    continue;
                }
                for &name in names {
                    assert!(
                        out.shapes.iter().any(|shape| {
                            if let Shape::Text(t) = &shape.shape
                                && t.galley.text() == name
                            {
                                let bounds = t.galley.rect.translate(t.pos.to_vec2());
                                return shape.clip_rect.intersect(screen).contains_rect(bounds);
                            }
                            false
                        }),
                        "Missing or clipped on opening {i} at {screen:?}: {name}"
                    );
                }
            }
        };
        check(&mut w, &["呼吸", "静态", "传输方向", "退出 Omni Arrow"]);
        w.close_request(&ctx);
        check(&mut w, &["不再询问", "取消", "退出应用", "后台运行"]);
        w.dismiss();
        assert_eq!(w.panel, Panel::Settings);
    }
}

#[test]
fn close_dialog_checkbox_only_commits_with_a_choice() {
    let (_dir, ctx, mut w) = fixture();
    w.tray_available = true;
    w.close_request(&ctx);
    click_label(&mut w, &ctx, "不再询问");
    assert!(w.remember);
    click_label(&mut w, &ctx, "取消");
    assert_eq!(w.panel, Panel::Main);
    assert!(!w.path.exists() && !w.remember);
    w.close_request(&ctx);
    click_label(&mut w, &ctx, "不再询问");
    click_label(&mut w, &ctx, "后台运行");
    assert!(w.background.get());
    assert_eq!(Preferences::read(&w.path).close, CloseChoice::Background);
    let (tx, rx) = mpsc::channel();
    w.events = rx;
    tx.send(shell::Event::Show).unwrap();
    w.tick(&ctx);
    w.navigate(Panel::Settings, &w.app.snapshot());
    click_label(&mut w, &ctx, "后台运行");
    click_label(&mut w, &ctx, "每次询问");
    assert_eq!(Preferences::read(&w.path).close, CloseChoice::Ask);
    w.close_request(&ctx);
    click_label(&mut w, &ctx, "退出应用");
    assert!(w.ending);
    assert_eq!(Preferences::read(&w.path).close, CloseChoice::Ask);
}

#[test]
fn background_preserves_a_paired_session_across_reopen() {
    use crate::app::tests::{SERIAL, wait_for};
    let _guard = SERIAL.lock();
    let (_host_dir, hc, mut h) = fixture();
    let (_peer_dir, pc, mut peer) = fixture();
    let _stop = StopPair([peer.app.clone(), h.app.clone()]);
    h.tray_available = true;
    let (tx, rx) = mpsc::channel();
    h.events = rx;
    click_label(&mut h, &hc, "添加设备");
    click_label(&mut h, &hc, "右侧");
    click_label(&mut h, &hc, "创建邀请");
    assert_eq!(h.panel, Panel::Waiting);
    wait_for(|| h.app.snapshot().ready);
    click_label(&mut peer, &pc, "连接主机");
    assert_eq!(peer.panel, Panel::Join);
    peer.join_address = h.app.snapshot().address;
    click_label(&mut peer, &pc, "连接主机");
    wait_for(|| h.app.snapshot().pair.is_some() && peer.app.snapshot().pair.is_some());
    assert_eq!(
        h.app.snapshot().pair.unwrap().code,
        peer.app.snapshot().pair.unwrap().code
    );
    click_label(&mut peer, &pc, "一致，确认配对");
    assert!(!peer.app.snapshot().ready);
    click_label(&mut h, &hc, "一致，确认配对");
    wait_for(|| peer.app.snapshot().ready && h.app.snapshot().devices.iter().any(|d| d.online));
    frame(&mut h, &hc, vec![]);
    assert_eq!(h.panel, Panel::Main);
    h.close_request(&hc);
    click_label(&mut h, &hc, "后台运行");
    assert!(h.background.get() && h.app.snapshot().devices[0].online);
    assert_eq!(h.app.snapshot().devices[0].side, "right");
    tx.send(shell::Event::Show).unwrap();
    h.tick(&hc);
    assert!(!h.background.get() && peer.app.snapshot().ready);
    // Drag the paired display over the visible add buttons in a 1100 × 722 window.
    // Every move changes the screen rect as well as the next hit target.
    let mut from = pos2(650., 394.);
    for (side, to) in [
        ("up", pos2(382., 224.)),
        ("left", pos2(158., 394.)),
        ("down", pos2(382., 579.)),
        ("right", pos2(650., 394.)),
    ] {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&mut h, &hc, vec![Event::PointerMoved(from)]);
        frame(&mut h, &hc, vec![button(from, true)]);
        frame(&mut h, &hc, vec![Event::PointerMoved(to)]);
        assert!(h.drag.is_some());
        frame(&mut h, &hc, vec![button(to, false)]);
        assert!(h.drag.is_none());
        let state = h.app.snapshot();
        assert!(state.ready && state.devices[0].online);
        assert_eq!(state.devices[0].side, side);
        assert_eq!(h.panel, Panel::Main);
        from = to;
    }
    click_label(&mut h, &hc, "停止共享");
    h.auto_attempted = true;
    wait_for(|| {
        h.tick(&hc);
        h.busy.is_none() && h.app.snapshot().role == "idle" && peer.app.snapshot().host_paused
    });
    click_label(&mut h, &hc, "启动共享");
    assert_eq!(h.panel, Panel::Main);
    wait_for(|| peer.app.snapshot().ready && h.app.snapshot().devices[0].online);
    h.app.stop_by_user().unwrap();
    wait_for(|| peer.app.snapshot().host_paused);
    let output = pc.run(
        RawInput {
            screen_rect: Some(rect(0., 0., 1100., 722.)),
            ..Default::default()
        },
        |ctx| peer.draw(ctx, &peer.app.snapshot()),
    );
    let has = |t: &str| {
        output.shapes.iter().any(|s| {
            matches!(
                &s.shape, epaint::Shape::Text(label) if label.galley.text() == t
            )
        })
    };
    assert!(has(tr!(waiting_locally)) && has(tr!(wait_resume)));
    assert!(has(tr!(saved_host)) && !has(tr!(linked_hint)));
    click_label(&mut peer, &pc, "取消重连");
    // The network loop exits before the stop command clears the saved destination.
    peer.auto_attempted = true;
    wait_for(|| {
        peer.tick(&pc);
        peer.busy.is_none() && peer.app.snapshot().role == "idle"
    });
    assert!(peer.error.is_empty());
    assert!(peer.app.continuity().last.is_none());
}

#[test]
fn hidden_receiver_delivers_motion_click_and_keys_in_all_modes() {
    use crate::app::tests::{SERIAL, make, pair, router, wait_for};
    use crate::router::Event::{Button, Key, Move};
    let _guard = SERIAL.lock();
    let (_host_dir, _hc, host) = fixture();
    let peer_dir = tempfile::tempdir().unwrap();
    let (app, events) = make(peer_dir.path(), "Receiver", "macOS", 1280, 720);
    let ctx = Context::default();
    let mut peer = Window::new(app, peer_dir.path().join("window-v1.json"), &ctx);
    let _stop = StopPair([peer.app.clone(), host.app.clone()]);
    peer.tray_available = true;
    let id = pair(&host.app, &peer.app, "right");
    peer.close_request(&ctx);
    click_label(&mut peer, &ctx, "后台运行");
    let route = router(&host.app);
    for mode in [Follow::Smart, Follow::Click, Follow::Always] {
        host.app
            .command(Command {
                action: "mode".into(),
                mode: Some(mode),
                ..Default::default()
            })
            .unwrap();
        {
            let mut r = route.lock();
            assert!(r.motion(1919, 540, 1, 0));
            assert_eq!(r.focus.mouse, id);
            assert_eq!(r.focus.keyboard == LOCAL, mode == Follow::Click);
            if mode == Follow::Click {
                assert!(!r.input(Key(32, true)));
                assert!(!r.input(Key(32, false)));
            }
            for event in [
                Button(1, true),
                Button(1, false),
                Key(18, true),
                Key(18, false),
            ] {
                assert!(r.input(event));
            }
            r.motion(0, 0, -20, 0);
            assert_eq!(r.focus.mouse, LOCAL);
            r.home();
            r.poll();
        }
        wait_for(|| events.lock().len() >= 5);
        assert_eq!(
            *events.lock(),
            [
                Move(6, 360),
                Button(1, true),
                Button(1, false),
                Key(18, true),
                Key(18, false)
            ]
        );
        events.lock().clear();
        assert!(peer.background.get() && peer.app.snapshot().ready);
    }
    host.app.stop();
    wait_for(|| peer.app.snapshot().host_paused);
    peer.app.stop();
}

#[test]
fn desktop_pointer_changes_all_three_policies_and_the_modal_blocks_clicks() {
    let (_dir, ctx, mut w) = fixture();
    for (y, mode) in [
        (445., Follow::Click),
        (535., Follow::Always),
        (350., Follow::Smart),
    ] {
        click(&mut w, &ctx, pos2(900., y));
        assert_eq!(w.app.snapshot().mode, mode);
    }
    // The three traffic lights sit on the left on macOS. Other desktops
    // reserve 138 points on the right for the window controls.
    let settings = if cfg!(target_os = "macos") {
        1059.
    } else {
        921.
    };
    click(&mut w, &ctx, pos2(settings, 34.));
    assert_eq!(w.panel, Panel::Settings);
    for _ in 0..4 {
        frame(&mut w, &ctx, vec![]);
    }
    click(&mut w, &ctx, pos2(900., 445.));
    assert_eq!(w.app.snapshot().mode, Follow::Smart);
    assert_eq!(w.panel, Panel::Main);
    frame(&mut w, &ctx, vec![]);
    click(&mut w, &ctx, pos2(382., 200.));
    assert_eq!(w.panel, Panel::Add);
    assert_eq!(w.side, "up");
    assert_eq!(w.app.snapshot().role, "idle");
}

#[test]
fn advanced_networks_fit_small_windows_and_bad_codes_stay_local() {
    let (_dir, ctx, mut w) = fixture();
    let mut s = w.app.snapshot();
    s.addresses = (1..16).map(|i| format!("192.168.{i}.2")).collect();
    w.panel = Panel::Add;
    w.side = "right".into();
    w.network_options = true;
    let screen = rect(0., 0., 840., 568.);
    for frame in 0..6 {
        let out = ctx.run(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| w.draw(ctx, &s),
        );
        if frame < 3 {
            continue;
        }
        assert!(screen.contains_rect(painted_icon(&ctx, &out, Glyph::Refresh).expand(6.)));
        for name in [tr!(auto_network), "创建邀请"] {
            assert!(out.shapes.iter().any(|shape|matches!(&shape.shape,Shape::Text(t) if t.galley.text()==name && shape.clip_rect.intersect(screen).contains_rect(t.galley.rect.translate(t.pos.to_vec2()).expand2(vec2(0.,9.))))),"clipped {name}");
        }
    }
    w.navigate(Panel::Join, &s);
    w.join_address = "O01 ILL".into();
    click_label(&mut w, &ctx, "连接主机");
    assert_eq!(w.panel, Panel::Join);
    assert_eq!(w.app.snapshot().role, "idle");
}

// Check the actual ink bounds in the same font atlas used to paint text.
// A shared layout row alone did not catch the non-UI Yu Gothic line gap.
#[test]
fn japanese_latin_and_digits_share_a_visual_baseline() {
    use crate::i18n::{Language, RENDER_LOCALE};
    let ctx = Context::default();
    RENDER_LOCALE.set(Some(Language::Ja));
    fonts(&ctx);
    RENDER_LOCALE.set(None);
    for dpi in [1.0, 1.25, 1.5, 2.0] {
        ctx.set_pixels_per_point(dpi);
        let mut worst_run = 0_f32;
        let mut worst_label = 0_f32;
        let _ = ctx.run(Default::default(), |ctx| {
            ctx.fonts_mut(|f| {
                for lang in [Language::Zh, Language::Ja] {
                    let label = f.layout_no_wrap(
                        lang.label().into(),
                        language_font(lang, false),
                        Color32::WHITE,
                    );
                    for glyph in &label.rows[0].glyphs {
                        let center =
                            glyph.pos.y + glyph.uv_rect.offset.y + glyph.uv_rect.size.y * 0.5;
                        worst_label = worst_label.max((center - label.size().y * 0.5).abs());
                        assert!(
                            !glyph.uv_rect.is_nothing()
                                && (center - label.size().y * 0.5).abs() <= 1.0 + 1.0 / dpi,
                            "language label {lang:?} {} at {dpi}x, center {center}",
                            glyph.chr
                        );
                    }
                }
                for size in [12., 14., 16., 20.] {
                    for bold in [false, true] {
                        let run = f.layout_no_wrap(
                            "画面日本LAN6".into(),
                            font(size, bold),
                            Color32::WHITE,
                        );
                        let centers = run.rows[0]
                            .glyphs
                            .iter()
                            .map(|g| {
                                assert!(!g.uv_rect.is_nothing());
                                g.pos.y + g.uv_rect.offset.y + g.uv_rect.size.y * 0.5
                            })
                            .collect::<Vec<_>>();
                        let cjk = centers[..4].iter().sum::<f32>() / 4.;
                        let latin = centers[4..].iter().sum::<f32>() / 4.;
                        worst_run = worst_run.max((cjk - latin).abs());
                        assert!(
                            (cjk - latin).abs() <= 1.0 / dpi + size * 0.055,
                            "Japanese mixed text drift at {size}pt {dpi}x bold={bold}: {centers:?}"
                        );
                    }
                }
            });
        });
        eprintln!(
            "Mixed text at {dpi}x, maximum mean center difference {worst_run:.3} pt, selector offset {worst_label:.3} pt"
        );
    }
}

fn key_event(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn pointer_event(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn minimize_and_tiny_resize_preserve_the_last_usable_camera() {
    let (_dir, ctx, mut w) = fixture();
    let mut s = w.app.snapshot();
    for (side, os) in [("left", "macOS"), ("down", "Linux")] {
        s.devices.push(Device {
            id: side.into(),
            name: os.into(),
            os: os.into(),
            side: side.into(),
            w: 1440,
            h: 900,
            ..Default::default()
        });
    }
    s.positions = crate::layout::aligned(&s.devices);
    let normal = vec2(1100., 722.);
    let draw = |w: &mut Window, size, minimized, events| {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .minimized = minimized;
        ctx.run(input, |ctx| w.draw(ctx, &s))
    };
    for _ in 0..3 {
        draw(&mut w, normal, None, vec![]);
    }
    draw(
        &mut w,
        normal,
        None,
        vec![Event::PointerMoved(pos2(400., 320.)), Event::Zoom(1.25)],
    );
    let camera = w.workspace.camera().unwrap();
    for (size, minimized) in [
        (vec2(159., 27.), Some(false)),
        (vec2(310., 620.), None),
        (vec2(1100., 210.), None),
        (vec2(1100., 278.), None),
        (normal, Some(true)),
    ] {
        w.drag = Some((LOCAL.into(), Vec2::ZERO));
        draw(&mut w, size, minimized, vec![]);
        assert!(w.drag.is_none());
        assert_eq!(w.workspace.camera(), Some(camera));
        let restored = draw(&mut w, normal, Some(false), vec![]);
        assert_eq!(w.workspace.camera(), Some(camera));
        assert!(
            restored
                .shapes
                .iter()
                .any(|shape| matches!(&shape.shape, Shape::Text(t) if t.galley.text() == "Studio"))
        );
    }
    draw(&mut w, normal, None, vec![key_event(Key::F)]);
    assert!(w.workspace.camera().is_none());
}

#[test]
fn canvas_address_chip_claims_only_its_own_gestures() {
    let (_dir, ctx, mut w) = fixture();
    let center = painted_center(&mut w, &ctx, "Studio");
    let chip = center + vec2(0., 44.);
    let rest = center + vec2(88., 57.);
    for pt in [chip, rest] {
        assert_eq!(
            cursor_frame(&mut w, &ctx, vec![Event::PointerMoved(pt)], true),
            CursorIcon::PointingHand
        );
    }
    // This context has no OS adapter. The synthetic copy output is dropped.
    frame(&mut w, &ctx, vec![Event::PointerMoved(chip)]);
    frame(
        &mut w,
        &ctx,
        vec![pointer_event(chip, PointerButton::Primary, true)],
    );
    let end = chip + vec2(45., 25.);
    frame(&mut w, &ctx, vec![Event::PointerMoved(end)]);
    assert!(w.drag.is_none());
    frame(
        &mut w,
        &ctx,
        vec![pointer_event(end, PointerButton::Primary, false)],
    );
    assert!(w.notice.is_none() && w.panel == Panel::Main);
    click(&mut w, &ctx, chip);
    assert!(
        w.notice
            .as_ref()
            .is_some_and(|(text, _)| text == tr!(copied_local))
    );
    assert_eq!(w.panel, Panel::Main);
    click(&mut w, &ctx, rest);
    assert_eq!(w.panel, Panel::Views);
}

#[test]
fn canvas_forbidden_drop_resumes_on_reentry_and_never_commits_outside() {
    let (_dir, ctx, mut w) = fixture();
    let center = painted_center(&mut w, &ctx, "Studio");
    let layout = w.app.snapshot().positions;
    let outside = pos2(1050., 450.);
    frame(&mut w, &ctx, vec![Event::PointerMoved(center)]);
    frame(
        &mut w,
        &ctx,
        vec![pointer_event(center, PointerButton::Primary, true)],
    );
    frame(
        &mut w,
        &ctx,
        vec![Event::PointerMoved(center + vec2(21., 12.))],
    );
    for (pt, expected) in [
        (outside, CursorIcon::NotAllowed),
        (center, CursorIcon::Grabbing),
        (outside, CursorIcon::NotAllowed),
    ] {
        assert_eq!(
            cursor_frame(&mut w, &ctx, vec![Event::PointerMoved(pt)], true),
            expected
        );
    }
    frame(
        &mut w,
        &ctx,
        vec![pointer_event(outside, PointerButton::Primary, false)],
    );
    assert!(w.drag.is_none());
    assert_eq!(layout, w.app.snapshot().positions);
}

#[test]
fn canvas_cursor_changes_only_during_drag_and_clears_on_cancel() {
    for finish in ["release", "escape", "blur"] {
        for card in [true, false] {
            let (_dir, ctx, mut w) = fixture();
            let center = painted_center(&mut w, &ctx, "Studio");
            let start = if card { center } else { pos2(65., 185.) };
            let end = start + vec2(26., 11.);
            let mut show = |events, focus| cursor_frame(&mut w, &ctx, events, focus);
            let icon = show(vec![Event::PointerMoved(start)], true);
            if card {
                assert_eq!(icon, CursorIcon::PointingHand);
            } else {
                assert_eq!(icon, CursorIcon::Default);
            }
            let press = pointer_event(start, PointerButton::Primary, true);
            assert_ne!(show(vec![press], true), CursorIcon::Grabbing);
            assert_eq!(
                show(vec![Event::PointerMoved(end)], true),
                CursorIcon::Grabbing
            );
            let events = match finish {
                "release" => vec![pointer_event(end, PointerButton::Primary, false)],
                "escape" => vec![key_event(Key::Escape)],
                _ => vec![],
            };
            let icon = show(events, finish != "blur");
            assert!(!matches!(icon, CursorIcon::Grab | CursorIcon::Grabbing));
            assert!(w.drag.is_none());
        }
    }
}

#[test]
fn camera_is_local_and_escape_never_commits_a_drag() {
    let (_dir, ctx, mut w) = fixture();
    ctx.style_mut(|style| style.animation_time = 0.);
    let positions = w.app.snapshot().positions;
    let original = painted_center(&mut w, &ctx, "Studio");
    let origin = pos2(65., 185.);
    let delta = vec2(41., -12.);
    frame(&mut w, &ctx, vec![Event::PointerMoved(origin)]);
    frame(
        &mut w,
        &ctx,
        vec![pointer_event(origin, PointerButton::Primary, true)],
    );
    frame(&mut w, &ctx, vec![Event::PointerMoved(origin + delta)]);
    frame(
        &mut w,
        &ctx,
        vec![pointer_event(origin + delta, PointerButton::Primary, false)],
    );
    let after = painted_center(&mut w, &ctx, "Studio");
    assert!(after.distance(original + delta) < 1.);
    frame(
        &mut w,
        &ctx,
        vec![
            Event::PointerMoved(after),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., 100.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let camera = w.workspace.camera().unwrap();
    assert!(camera.1 > 1.2);
    w.panel = Panel::Settings;
    frame(&mut w, &ctx, vec![]);
    assert_eq!(w.workspace.camera(), Some(camera));
    w.dismiss();
    frame(&mut w, &ctx, vec![key_event(Key::F)]);
    assert!(w.workspace.camera().is_none());
    let current = painted_center(&mut w, &ctx, "Studio");
    assert_eq!(current, original);
    frame(&mut w, &ctx, vec![Event::PointerMoved(current)]);
    frame(
        &mut w,
        &ctx,
        vec![pointer_event(current, PointerButton::Primary, true)],
    );
    frame(&mut w, &ctx, vec![Event::PointerMoved(current + delta)]);
    assert!(w.drag.is_some());
    frame(&mut w, &ctx, vec![key_event(Key::Escape)]);
    frame(
        &mut w,
        &ctx,
        vec![pointer_event(
            current + delta,
            PointerButton::Primary,
            false,
        )],
    );
    assert!(w.drag.is_none() && !w.app.snapshot().can_undo);
    assert_eq!(w.app.snapshot().positions, positions);
    assert_eq!(w.panel, Panel::Main);
}
