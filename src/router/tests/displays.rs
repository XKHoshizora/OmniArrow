use super::*;

fn stacked() -> Geometry {
    let (origin, map) = Geometry::native(vec![[0, 0, 1600, 900], [-320, 900, 1280, 800]]).unwrap();
    assert_eq!(origin, (-320, 0));
    assert_eq!(map.size(), (1920, 1700));
    map
}

#[test]
fn stacked_host_projects_the_active_display_and_all_return_pixels_are_visible() {
    let mut r = desk();
    r.set_local_geometry(stacked());
    let out = Arc::new(Outbox::default());
    r.connect(device("peer", "right", 1920, 1080), out.clone());
    for y in 0..1080 {
        assert!(r.motion(1919, 450, 5, 0));
        assert_eq!(out.next(), Some(Event::Move(6, 540)));
        r.motion(0, 0, -20, y - 540);
        let (x, at) = r.poll().2.unwrap();
        assert_eq!(x, 1913);
        assert!(r.geometry().visible((x, at)));
        assert_eq!(at, (y * 899 + 539) / 1079);
        if y == 540 {
            assert_eq!(at, 450);
        }
        while out.pending_input() > 0 {
            out.next();
        }
    }
    // A lower monitor inset from the right is not next to this peer.
    assert!(!r.motion(1279, 1300, 4, 0));
    assert!(!r.motion(1919, 1300, 4, 0));
}

#[test]
fn receiver_and_rearranged_host_use_the_same_geometry_after_resize() {
    let mut r = desk();
    let out = Arc::new(Outbox::default());
    r.connect_display(device("left", "left", 1920, 1700), out.clone(), stacked());
    assert!(r.motion(0, 540, -4, 0));
    assert_eq!(out.next(), Some(Event::Move(1913, 450)));
    assert!(r.input(Event::Button(1, true)));
    r.motion(0, 0, 0, 1200);
    assert!(stacked().visible(r.pos));
    let rotated = Geometry::native(vec![[-900, -400, 900, 1600], [0, 0, 1600, 900]])
        .unwrap()
        .1;
    r.remap("left", &out, 1, rotated).unwrap();
    assert_eq!(r.focus.mouse, LOCAL);
    assert_eq!(r.size_of("left"), Some((2500, 1600)));
    assert!(matches!(
        out.packet(),
        Some(Packet::Display(DisplayChange::Mapped(1)))
    ));
    assert!(
        !out.events()
            .iter()
            .any(|e| matches!(e, Event::Move(..) | Event::Button(..)))
    );
    while out.pending_input() > 0 {
        out.next();
    }
    r.poll();
    assert!(r.motion(0, 540, -2, 0));
    assert_eq!(out.next(), Some(Event::Move(2493, 850)));
    assert!(r.input(Event::Button(1, false)));
    r.set_local_geometry(stacked());
    r.motion(0, 0, 10, 0);
    assert_eq!(r.poll().2, Some((6, 1300)));
    r.disconnect("left");
    let replacement = connect(&mut r, "left");
    assert!(r.remap("left", &out, 2, stacked()).is_err());
    assert_eq!(r.size_of("left"), Some((1280, 720)));
    assert!(replacement.events().is_empty());
}

#[test]
fn mirror_fractional_scale_holes_and_internal_edges() {
    let mut r = desk();
    let (_, g) = Geometry::native(vec![
        [-1536, -864, 1536, 864],
        [-1536, -864, 1536, 864],
        [0, 0, 1280, 1024],
        [-1536, 1024, 1536, 864],
    ])
    .unwrap();
    assert_eq!(g.side(0).length, 1728);
    assert!(g.visible(g.center()));
    r.set_local_geometry(g);
    let left = connect(&mut r, "left");
    connect(&mut r, "right");
    assert!(!r.motion(1535, 380, 2, 0));
    assert!(!r.motion(0, 900, -5, 0));
    for (at, expected) in [(0, 0), (863, 359), (1888, 360), (2751, 719)] {
        assert!(r.motion(0, at, -5, 0));
        assert_eq!(left.next(), Some(Event::Move(1273, expected)));
        r.motion(0, 0, 20, 0);
        let p = r.poll().2.unwrap();
        assert!(r.geometry().visible(p));
        assert!((p.1 - at).abs() <= 2);
        while left.pending_input() > 0 {
            left.next();
        }
    }
}

#[test]
fn only_anonymous_bounded_display_rectangles_round_trip() {
    let map = stacked();
    let encoded = serde_json::to_string(&map).unwrap();
    assert_eq!(encoded, "[[0,900,1280,800],[320,0,1600,900]]");
    assert_eq!(serde_json::from_str::<Geometry>(&encoded).unwrap(), map);
    for invalid in [
        "[]",
        "[[-1,0,800,600]]",
        "[[0,1,800,600]]",
        "[[0,0,1,100]]",
        "[[0,0,100,32769]]",
        "[[0,0,100,100],[2147483647,0,300,100]]",
    ] {
        assert!(serde_json::from_str::<Geometry>(invalid).is_err());
    }
    assert!(Geometry::native(vec![[i32::MIN, 0, 64, 64], [0, 0, 64, 64]]).is_err());
    assert!(Geometry::native(vec![[0, 0, 64, 64]; 17]).is_err());
    let max = Geometry::single(32768, 32768);
    assert_eq!(max.nearest((i32::MAX, i32::MIN)), (32767, 0));
}
