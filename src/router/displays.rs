//! Geometry lives only for the lifetime of an authenticated input route.
//! It is never a pairing preference, canvas offset or preview permission.
use super::{Geometry, LOCAL, Outbox, Point, Router};
use crate::layout::Link;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub enum DisplayChange {
    Changed(u64, Geometry),
    Mapped(u64),
}

impl Router {
    pub fn geometry(&self) -> &Geometry {
        &self.displays[LOCAL]
    }

    pub fn size_of(&self, id: &str) -> Option<Point> {
        self.displays.get(id).map(Geometry::size)
    }

    pub fn set_local_geometry(&mut self, geometry: Geometry) {
        if self.geometry() == &geometry {
            return;
        }
        (self.local.w, self.local.h) = geometry.size();
        self.displays.insert(LOCAL.into(), geometry);
        // Any pending native operation is in the old coordinate space.
        if self.warp.is_some() {
            self.warp = Some(self.geometry().center());
        }
        // Routes are determined by the canvas, not by the local desktop
        // bounds. Do not reset the separate input owner or its held keys.
        #[cfg(windows)]
        self.capture.cancel_entry();
        self.publish_board();
    }

    pub(super) fn project(&self, link: &Link, from: &str, x: i32, y: i32) -> Option<Point> {
        let (to, edge) = link.other(from);
        let source = &self.displays[from];
        let dest = &self.displays[to];
        let (width, height) = source.size();
        let (side, pixel) = match edge {
            "left" => (0, y.clamp(0, height - 1)),
            "right" => (1, y.clamp(0, height - 1)),
            "up" => (2, x.clamp(0, width - 1)),
            "down" => (3, x.clamp(0, width - 1)),
            _ => return None,
        };
        let exit = source.side(side);
        let entry = dest.side(side ^ 1);
        let rank = link.project(from, exit.rank(pixel)?, exit.length, entry.length)?;
        Some(dest.entry(side ^ 1, rank))
    }

    // Serialize the acknowledgement with the same router lock that chooses
    // the next target. A retired transport cannot resize its replacement.
    pub fn remap(
        &mut self,
        id: &str,
        out: &Outbox,
        revision: u64,
        geometry: Geometry,
    ) -> Result<()> {
        ensure!(
            self.peers
                .get(id)
                .is_some_and(|(_, live)| std::ptr::eq(live.as_ref(), out)),
            "stale display"
        );
        {
            let mut b = out.buffer.lock();
            ensure!(
                revision > b.acknowledged && !b.closed,
                "stale display revision"
            );
            b.acknowledged = revision;
            b.discard_pointer_samples();
            b.display = Some(DisplayChange::Mapped(revision));
            out.ready.notify_one();
        }
        #[cfg(windows)]
        let owns_input = !self.relay_resize(id);
        #[cfg(not(windows))]
        let owns_input = true;
        self.install_peer_geometry(id, geometry, owns_input);
        Ok(())
    }

    pub(super) fn install_peer_geometry(&mut self, id: &str, geometry: Geometry, owns_input: bool) {
        #[cfg(windows)]
        self.capture.cancel_entry_to(id);
        if owns_input && self.focus.mouse == id {
            self.set_mouse(LOCAL, self.geometry().center());
        }
        let peer = &mut self.peers.get_mut(id).unwrap().0;
        (peer.w, peer.h) = geometry.size();
        self.displays.insert(id.to_owned(), geometry);
        self.publish_board();
    }
}

impl Outbox {
    // A single replaceable slot bounds resize storms. Already written
    // movements stay ahead of the acknowledgement on the ordered stream.
    pub fn changed_display(&self, geometry: Geometry) {
        let mut b = self.buffer.lock();
        b.requested += 1;
        b.display = Some(DisplayChange::Changed(b.requested, geometry));
        self.ready.notify_one();
    }

    pub fn mapped_display(&self, revision: u64) -> Result<()> {
        let mut b = self.buffer.lock();
        ensure!(
            revision > b.acknowledged && revision <= b.requested,
            "unexpected display revision"
        );
        b.acknowledged = revision;
        Ok(())
    }

    pub fn mapping_pending(&self) -> bool {
        let b = self.buffer.lock();
        b.requested != b.acknowledged
    }
}
