//! Exercise the entire connection with three disposable X servers. This test
//! must only be invoked by scripts/test-x11.sh, never on a physical display.
use super::*;
use std::sync::Arc;
use x11rb::{
    connection::Connection,
    protocol::{Event as XEvent, xproto::*},
};

#[test]
#[ignore = "requires three isolated Xvfb displays"]
fn three_virtual_desktops() {
    let _guard = SERIAL.lock();
    let from = std::env::var("OA_TEST_HOST").expect("use scripts/test-x11.sh");
    let to = std::env::var("OA_TEST_PEER").expect("use scripts/test-x11.sh");
    let far = std::env::var("OA_TEST_THIRD").expect("use scripts/test-x11.sh");
    assert!(from != to && from != far && to != far);
    for display in [&from, &to, &far] {
        assert!(display.starts_with(':') && display[1..].parse::<u16>().unwrap() >= 90);
    }
    let (obs, screen) = x11rb::connect(Some(&to)).unwrap();
    let root = obs.setup().roots[screen].root;
    // A real focusable X11 window also checks printable input. Testing the
    // pointer's modifier mask alone would miss a broken text-key path.
    let field = obs.generate_id().unwrap();
    obs.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        field,
        root,
        0,
        0,
        1024,
        800,
        0,
        WindowClass::INPUT_OUTPUT,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new().event_mask(
            EventMask::BUTTON_PRESS
                | EventMask::BUTTON_RELEASE
                | EventMask::KEY_PRESS
                | EventMask::KEY_RELEASE,
        ),
    )
    .unwrap()
    .check()
    .unwrap();
    obs.map_window(field).unwrap().check().unwrap();
    let position = || obs.query_pointer(root).unwrap().reply().unwrap();
    let mut source = native::open_display(Some(&from)).unwrap();
    source.prepare_receiver().unwrap();
    let mut send = |e| source.inject(e).unwrap();
    let dir = tempdir().unwrap();
    let factory = |name: String| -> Factory { Arc::new(move || native::open_display(Some(&name))) };
    let h = App::with_desktop(
        dir.path().join("h"),
        factory(from.clone()),
        "Linux",
        vec![IP.into()],
    )
    .unwrap();
    let c = App::with_desktop(dir.path().join("c"), factory(to), "Linux", vec![IP.into()]).unwrap();
    let (fc, screen) = x11rb::connect(Some(&far)).unwrap();
    let far_position = || {
        fc.query_pointer(fc.setup().roots[screen].root)
            .unwrap()
            .reply()
            .unwrap()
    };
    let d =
        App::with_desktop(dir.path().join("d"), factory(far), "Linux", vec![IP.into()]).unwrap();
    let id = pair(&h, &c, "right");
    let third_id = pair(&h, &d, "right");
    assert_eq!(h.snapshot().positions[&third_id].x, 2000);
    let (hc, idx) = x11rb::connect(Some(&from)).unwrap();
    let home = || {
        hc.query_pointer(hc.setup().roots[idx].root)
            .unwrap()
            .reply()
            .unwrap()
    };
    // Smart mode keeps the local keyboard while browsing on the peer.
    send(Event::Key(30, true));
    send(Event::Key(30, false));
    thread::sleep(Duration::from_millis(30));
    send(Event::Move(1279, 360));
    wait_for(|| position().root_x == 6 && position().root_y == 400 && home().root_x == 640);
    assert_eq!(router(&h).lock().focus.keyboard, LOCAL);
    send(Event::Move(700, 380));
    wait_for(|| position().root_x == 66 && position().root_y == 420);
    send(Event::Button(1, true));
    wait_for(|| position().mask.contains(KeyButMask::BUTTON1));
    assert_eq!(router(&h).lock().focus.keyboard, id);
    send(Event::Button(1, false));
    wait_for(|| !position().mask.contains(KeyButMask::BUTTON1));
    wait_for(
        || matches!(obs.poll_for_event().unwrap(), Some(XEvent::ButtonPress(e)) if e.detail == 1 && e.event == field),
    );
    obs.set_input_focus(InputFocus::PARENT, field, x11rb::CURRENT_TIME)
        .unwrap()
        .check()
        .unwrap();
    let printable = |send: &mut dyn FnMut(Event)| {
        send(Event::Key(30, true));
        send(Event::Key(30, false));
        wait_for(
            || matches!(obs.poll_for_event().unwrap(), Some(XEvent::KeyPress(e)) if e.event == field && e.detail == 38),
        );
        wait_for(
            || matches!(obs.poll_for_event().unwrap(), Some(XEvent::KeyRelease(e)) if e.event == field && e.detail == 38),
        );
    };
    printable(&mut send);
    send(Event::Wheel(0, 1));
    wait_for(
        || matches!(obs.poll_for_event().unwrap(),Some(XEvent::ButtonPress(e)) if e.detail==4),
    );
    send(Event::Key(29, true));
    wait_for(|| position().mask.contains(KeyButMask::CONTROL));
    send(Event::Key(29, false));
    wait_for(|| !position().mask.contains(KeyButMask::CONTROL));
    // Freeze the keyboard on the peer, then return the mouse through the edge.
    send(Event::Key(87, true));
    send(Event::Key(87, false));
    wait_for(|| router(&h).lock().focus.split);
    send(Event::Move(600, 380));
    wait_for(|| home().root_x == 1273);
    assert_eq!(router(&h).lock().focus.keyboard, id);
    send(Event::Key(88, true));
    send(Event::Key(88, false));
    wait_for(|| router(&h).lock().focus.keyboard == LOCAL);
    do_it(&h, json!({"action":"split","split":false}));
    // Click-only mode, in both directions, including ungrab on a local click.
    do_it(&h, json!({"action":"mode","mode":"click"}));
    send(Event::Move(1279, 360));
    wait_for(|| home().root_x == 640 && position().root_x == 6);
    assert_eq!(router(&h).lock().focus.keyboard, LOCAL);
    send(Event::Button(1, true));
    send(Event::Button(1, false));
    wait_for(|| router(&h).lock().focus.keyboard == id);
    printable(&mut send);
    send(Event::Move(540, 360));
    wait_for(|| home().root_x == 1273);
    assert_eq!(router(&h).lock().focus.keyboard, id);
    send(Event::Button(1, true));
    send(Event::Button(1, false));
    wait_for(|| router(&h).lock().focus.keyboard == LOCAL);
    do_it(&h, json!({"action":"mode","mode":"always"}));
    send(Event::Move(1279, 360));
    wait_for(|| home().root_x == 640 && position().root_x == 6);
    printable(&mut send);
    // A confined pointer recentres between large relative moves. The middle
    // desktop must hand off directly to the far desktop, including modifiers.
    send(Event::Move(1240, 360));
    wait_for(|| home().root_x == 640 && position().root_x == 606);
    send(Event::Move(1240, 360));
    wait_for(|| home().root_x == 640 && far_position().root_x == 6 && far_position().root_y == 450);
    assert_eq!(router(&h).lock().focus.keyboard, third_id);
    send(Event::Key(29, true));
    wait_for(|| far_position().mask.contains(KeyButMask::CONTROL));
    assert!(!position().mask.contains(KeyButMask::CONTROL));
    send(Event::Key(29, false));
    wait_for(|| !far_position().mask.contains(KeyButMask::CONTROL));
    send(Event::Move(40, 360));
    wait_for(|| home().root_x == 640 && position().root_x == 1017);
    assert_eq!(router(&h).lock().focus.keyboard, id);
    send(Event::Move(40, 360));
    wait_for(|| home().root_x == 640 && position().root_x == 417);
    send(Event::Move(40, 360));
    wait_for(|| home().root_x == 1273 && router(&h).lock().focus.mouse == LOCAL);
    send(Event::Move(1279, 360));
    wait_for(|| home().root_x == 640 && position().root_x == 6);
    send(Event::Key(29, true));
    send(Event::Button(1, true));
    wait_for(|| {
        position()
            .mask
            .contains(KeyButMask::CONTROL | KeyButMask::BUTTON1)
    });
    // Simulate a transport loss rather than delivering normal up events.
    h.stop();
    wait_for(|| {
        !position()
            .mask
            .intersects(KeyButMask::CONTROL | KeyButMask::BUTTON1)
    });
    until(&c, |s| s["host_paused"] == true);
    until(&d, |s| s["host_paused"] == true);
    c.stop();
    d.stop();
    send(Event::Key(29, false));
    send(Event::Button(1, false));
}
