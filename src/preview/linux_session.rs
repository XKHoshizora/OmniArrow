//! Check the session owning this X server, not just the app's process.
//! A desktop launcher can place us in a user service outside the login scope.
use std::{collections::HashMap, env, os::unix::fs::MetadataExt, time::Duration};
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::{
        dpms::{self, ConnectionExt as _, DPMSMode},
        screensaver::{ConnectionExt as _, State},
        xproto::{AtomEnum, ConnectionExt as _, Window},
    },
};
use zbus::{
    blocking::{Connection as Bus, connection::Builder},
    zvariant::{OwnedObjectPath, OwnedValue},
};

const TIMEOUT: Duration = Duration::from_millis(400);
const LOGIN: &str = "org.freedesktop.login1";
type Properties = HashMap<String, OwnedValue>;

fn properties(bus: &Bus, path: &str, interface: &str) -> Option<Properties> {
    // A single fresh snapshot. Never cache a previous unlocked result.
    bus.call_method(
        Some(LOGIN),
        path,
        Some("org.freedesktop.DBus.Properties"),
        "GetAll",
        &(interface,),
    )
    .ok()?
    .body()
    .deserialize()
    .ok()
}

fn display_number(display: &str) -> Option<u32> {
    let local = display
        .strip_prefix(':')
        .or_else(|| display.strip_prefix("unix:"))?;
    let (number, screen) = local.split_once('.').unwrap_or((local, "0"));
    if !number
        .bytes()
        .chain(screen.bytes())
        .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    screen.parse::<u32>().ok()?;
    number.parse().ok()
}

fn vt(conn: &impl Connection, root: Window) -> Option<u32> {
    let atom = conn
        .intern_atom(true, b"XFree86_VT")
        .ok()?
        .reply()
        .ok()?
        .atom;
    if atom == 0 {
        return None;
    }
    let prop = conn
        .get_property(false, root, atom, AtomEnum::INTEGER, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    (prop.bytes_after == 0 && prop.value_len == 1)
        .then(|| prop.value32()?.next())
        .flatten()
        .filter(|v| *v != 0)
}

fn session_matches(
    mut props: Properties,
    uid: u32,
    display: u32,
    vt: Option<u32>,
    id: Option<&str>,
) -> Option<bool> {
    let (owner, _): (u32, OwnedObjectPath) = props.remove("User")?.try_into().ok()?;
    let flag = |k: &str| bool::try_from(props.get(k)?).ok();
    let text = |k: &str| <&str>::try_from(props.get(k)?).ok();
    if owner != uid
        || !flag("Active")?
        || flag("Remote")?
        || flag("LockedHint")?
        || text("State")? != "active"
        || text("Type")? != "x11"
        || text("Class")? != "user"
        || id.is_some_and(|v| Some(v) != text("Id"))
    {
        return Some(false);
    }
    // GNOME on Xorg often leaves Display empty. A matching physical VT
    // identifies the server independently of the app's environment.
    let name = text("Display")?;
    let terminal = u32::try_from(props.get("VTNr")?).ok()?;
    let same_vt = terminal != 0 && vt == Some(terminal);
    if terminal != 0 && vt.is_some() && !same_vt {
        return Some(false);
    }
    Some(if name.is_empty() {
        same_vt
    } else {
        display_number(name) == Some(display)
    })
}

fn desktop_active(gnome: bool) -> Option<bool> {
    let bus = Builder::session()
        .ok()?
        .method_timeout(TIMEOUT)
        .build()
        .ok()?;
    let (service, object) = if gnome {
        ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver")
    } else {
        (
            "org.freedesktop.ScreenSaver",
            "/org/freedesktop/ScreenSaver",
        )
    };
    let locked: bool = bus
        .call_method(Some(service), object, Some(service), "GetActive", &())
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    Some(!locked)
}

fn visible(
    saver: State,
    power: Option<DPMSMode>,
    gnome: bool,
    desktop: impl FnOnce() -> Option<bool>,
) -> bool {
    if !matches!(saver, State::OFF | State::DISABLED) || power.is_some_and(|v| v != DPMSMode::ON) {
        return false;
    }
    // A disabled X server timer is common with a desktop-managed locker.
    // Require explicit confirmation from that locker, including on GNOME
    // desktops where the server timer can remain off during a screen lock.
    (!gnome && saver == State::OFF) || desktop() == Some(true)
}

fn check() -> Option<bool> {
    let display = display_number(&env::var("DISPLAY").ok()?)?;
    let uid = std::fs::metadata("/proc/self").ok()?.uid();
    let (conn, idx) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[idx].root;
    let system = Builder::system()
        .ok()?
        .method_timeout(TIMEOUT)
        .build()
        .ok()?;
    let session = "org.freedesktop.login1.Session";
    let properties = properties(&system, "/org/freedesktop/login1/session/auto", session)
        .or_else(|| properties(&system, "/org/freedesktop/login1/session/self", session))?;
    if !session_matches(
        properties,
        uid,
        display,
        vt(&conn, root),
        env::var("XDG_SESSION_ID")
            .ok()
            .as_deref()
            .filter(|v| !v.is_empty()),
    )? {
        return Some(false);
    }
    let saver = conn.screensaver_query_info(root).ok()?.reply().ok()?.state;
    let power = if conn
        .extension_information(dpms::X11_EXTENSION_NAME)
        .ok()?
        .is_some()
    {
        let info = conn.dpms_info().ok()?.reply().ok()?;
        info.state.then_some(info.power_level)
    } else {
        None
    };
    let gnome = env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .any(|s| s.eq_ignore_ascii_case("gnome"));
    Some(visible(saver.into(), power, gnome, || {
        desktop_active(gnome)
    }))
}

pub(in crate::preview) fn unlocked() -> bool {
    check() == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::{ObjectPath, Str, Value};

    fn record(display: &str) -> Properties {
        let owner = Value::new((1000u32, ObjectPath::try_from("/user").unwrap()));
        let mut p = Properties::from([
            ("User".into(), owner.try_into().unwrap()),
            ("VTNr".into(), 2u32.into()),
            ("Active".into(), true.into()),
            ("Remote".into(), false.into()),
            ("LockedHint".into(), false.into()),
        ]);
        for (name, v) in [
            ("Display", display),
            ("Class", "user"),
            ("Type", "x11"),
            ("State", "active"),
            ("Id", "c2"),
        ] {
            p.insert(name.into(), Str::from(v.to_owned()).into());
        }
        p
    }

    #[test]
    fn binds_the_active_local_x11_session_even_from_a_user_service() {
        let yes = |p, vt| session_matches(p, 1000, 1, vt, None) == Some(true);
        assert!(yes(record(""), Some(2)));
        assert!(yes(record(":1.0"), None));
        assert!(yes(record("unix:1"), Some(2)));
        for display in [
            "",
            "localhost:1",
            "other:1",
            ":1.x",
            ":0",
            ":1.",
            ":1.0.0",
            ":+1",
        ] {
            assert!(!yes(record(display), None));
        }
        assert!(!yes(record(":0"), Some(2)));
        assert!(!yes(record(":1"), Some(1)));
        assert_ne!(session_matches(record(""), 0, 1, Some(2), None), Some(true));
        assert_ne!(
            session_matches(record(""), 1000, 1, Some(2), Some("c1")),
            Some(true)
        );
        for name in [
            "Active",
            "Remote",
            "LockedHint",
            "State",
            "User",
            "Class",
            "Type",
            "VTNr",
            "Display",
        ] {
            let mut p = record("");
            p.remove(name);
            assert!(!yes(p, Some(2)));
        }
        for (name, val) in [
            ("Active", false.into()),
            ("Remote", true.into()),
            ("LockedHint", true.into()),
            ("LockedHint", 0u32.into()),
            ("Class", Str::from("greeter").into()),
            ("State", Str::from("closing").into()),
            ("Type", Str::from("wayland").into()),
        ] {
            let mut p = record("");
            p.insert(name.into(), val);
            assert!(!yes(p, Some(2)));
        }
    }

    #[test]
    fn a_disabled_timer_needs_independent_lock_confirmation() {
        let on = Some(DPMSMode::ON);
        assert!(visible(State::DISABLED, on, true, || Some(true)));
        assert!(visible(State::OFF, on, false, || panic!()));
        for state in [State::OFF, State::DISABLED] {
            for power in [DPMSMode::OFF, DPMSMode::STANDBY, DPMSMode::SUSPEND] {
                assert!(!visible(state, Some(power), true, || Some(true)));
            }
            for answer in [None, Some(false)] {
                assert!(!visible(state, on, true, || answer));
                assert!(!visible(State::DISABLED, on, false, || answer));
            }
        }
        for active in [1, 2, 4, 255] {
            assert!(!visible(State::from(active), on, true, || Some(true)));
        }
    }

    #[test]
    #[ignore = "read-only, run via scripts/check_x11_session.py"]
    fn desktop_status_only() {
        let expected = match std::env::var("OA_TEST_EXPECT_UNLOCKED").as_deref() {
            Ok("0") => false,
            Ok("1") => true,
            _ => panic!("use scripts/check_x11_session.py"),
        };
        assert_eq!(unlocked(), expected);
    }
}
