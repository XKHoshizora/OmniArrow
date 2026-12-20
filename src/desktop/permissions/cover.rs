//! A selection is a draft. Only the local confirmation below may attach
//! its thumbnail to an existing wallpaper grant for the named peer.
use super::*;
use crate::preview::{Frame as Picture, H, W};
use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSModalResponseOK, NSOpenPanel};
use objc2_foundation::NSArray;

enum Selection {
    Canceled,
    Failed,
    Preview(Picture),
}

struct Picker {
    panel: Retained<NSOpenPanel>,
    result: mpsc::Receiver<Selection>,
}

impl Drop for Picker {
    fn drop(&mut self) {
        if self.panel.sheetParent().is_some() {
            // SAFETY: a nil sender is valid for cancel:. Do not leave a
            // system sheet open if this connection ends during selection.
            unsafe { self.panel.cancel(None) };
        }
    }
}

impl Picker {
    fn open(ctx: Context) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let parent = NSApplication::sharedApplication(mtm).keyWindow()?;
        if parent.title().to_string() != "Omni Arrow" || parent.attachedSheet().is_some() {
            return None;
        }
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseDirectories(false);
        panel.setCanChooseFiles(true);
        panel.setAllowsMultipleSelection(false);
        panel.setResolvesAliases(false);
        panel.setCanDownloadUbiquitousContents(false);
        panel.setPrompt(Some(&NSString::from_str(tr!(cover_preview))));
        panel.setMessage(Some(&NSString::from_str(tr!(cover_pick_help))));
        let types = [
            "jpg", "jpeg", "png", "heic", "heif", "tif", "tiff", "bmp", "mov", "mp4", "m4v",
        ]
        .map(NSString::from_str);
        // Extension filtering keeps the panel and the local decoder in sync.
        #[allow(deprecated)]
        panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&types)));
        let (tx, result) = mpsc::channel();
        let source = panel.clone();
        let done = RcBlock::new(move |answer| {
            if answer != NSModalResponseOK {
                let _ = tx.send(Selection::Canceled);
                ctx.request_repaint();
                return;
            }
            let Some(path) = source
                .URL()
                .filter(|url| url.isFileURL())
                .and_then(|url| url.path())
                .map(|s| PathBuf::from(s.to_string()))
            else {
                let _ = tx.send(Selection::Failed);
                ctx.request_repaint();
                return;
            };
            let send = tx.clone();
            let repaint = ctx.clone();
            if std::thread::Builder::new()
                .spawn(move || {
                    let preview = preview::selected_cover(&path)
                        .map_or(Selection::Failed, Selection::Preview);
                    let _ = send.send(preview);
                    repaint.request_repaint();
                })
                .is_err()
            {
                let _ = tx.send(Selection::Failed);
                ctx.request_repaint();
            }
        });
        panel.beginSheetModalForWindow_completionHandler(&parent, &done);
        Some(Self { panel, result })
    }
}

#[derive(Default)]
pub(in crate::desktop) struct CoverDialog {
    worker: u64,
    picker: Option<Picker>,
    draft: Option<(Arc<Picture>, TextureHandle)>,
    opened_settings: bool,
    reading: bool,
}

impl CoverDialog {
    pub(in crate::desktop) fn new(worker: u64) -> Self {
        Self {
            worker,
            ..Default::default()
        }
    }
}

impl Window {
    fn choose_cover(&mut self, ctx: &Context) {
        self.error.clear();
        self.cover.picker = Picker::open(ctx.clone());
        if self.cover.picker.is_none() {
            self.error = tr!(cover_failed).into();
        }
    }

    pub(super) fn wallpaper_permission(&mut self, ui: &mut Ui, peer: &Arc<Peer>, p: Palette) {
        let Some((worker, manual)) = peer
            .cover_scope()
            .filter(|(scope, _)| *scope == self.cover.worker)
        else {
            self.dismiss();
            return;
        };
        let local = peer.session == 0;
        let ctx = ui.ctx().clone();
        if let Some(picker) = &self.cover.picker {
            match picker.result.try_recv() {
                Ok(Selection::Preview(frame)) => {
                    let image = ColorImage::from_rgb([W, H], &frame.rgb());
                    let texture = ctx.load_texture("cover-draft", image, TextureOptions::LINEAR);
                    self.cover.draft = Some((Arc::new(frame), texture));
                }
                Ok(Selection::Canceled) => {}
                Err(mpsc::TryRecvError::Empty) => {
                    note(ui, tr!(preparing), p);
                    return;
                }
                _ => self.error = tr!(cover_failed).into(),
            }
            self.cover.picker = None;
        }
        if let Some((frame, texture)) = &self.cover.draft {
            let title = if local {
                tr!(cover_local).to_owned()
            } else {
                tr!(cover_to, peer.device.name)
            };
            label(ui, &title, p);
            ui.vertical_centered(|ui| {
                ui.add(Image::new((texture.id(), vec2(208., 117.))).corner_radius(9));
            });
            note(ui, tr!(cover_scope), p);
            if action(
                ui,
                if local {
                    tr!(cover_apply)
                } else {
                    tr!(cover_send)
                },
                Some(Glyph::Check),
                Kind::Solid,
                true,
                p,
            ) {
                let ok = peer.set_cover(worker, Some(frame.clone()));
                self.dismiss();
                self.toast(
                    &ctx,
                    if ok {
                        tr!(cover_applied)
                    } else {
                        tr!(expired_view)
                    },
                );
            } else if action(
                ui,
                tr!(cover_replace),
                Some(Glyph::Wallpaper),
                Kind::Line,
                true,
                p,
            ) {
                self.choose_cover(&ctx);
            } else if action(ui, tr!(cancel), None, Kind::Quiet, true, p) {
                self.dismiss();
            }
            return;
        }
        let state = preview::wall_stage();
        let waiting = matches!(state, Some(Stage::Reading | Stage::Requested));
        if self.cover.reading && !waiting {
            self.cover.reading = false;
            if state == Some(Stage::Allowed) {
                self.dismiss();
                self.toast(&ctx, tr!(permit_checked));
                return;
            }
        }
        let blocked = matches!(state, Some(Stage::Denied | Stage::Explain));
        let unavailable = peer.info().permission == Some(Mode::Wallpaper);
        if manual {
            label(ui, tr!(cover_in_use), p);
        } else if blocked {
            label(ui, tr!(permit_wall_hint), p);
        } else if unavailable {
            label(ui, tr!(local_cover_missing), p);
        }
        note(ui, tr!(permit_wall_why), p);
        note(ui, tr!(use_local_input), p);
        if action(
            ui,
            tr!(cover_choose),
            Some(Glyph::Wallpaper),
            Kind::Solid,
            !waiting,
            p,
        ) {
            self.choose_cover(&ctx);
            return;
        }
        if manual {
            if action(
                ui,
                tr!(cover_restore),
                Some(Glyph::Refresh),
                Kind::Line,
                true,
                p,
            ) {
                peer.set_cover(worker, None);
                self.dismiss();
                return;
            }
        } else if blocked || self.cover.reading {
            ui.add_space(3.);
            note(ui, tr!(permit_wall_steps), p);
            if action(
                ui,
                tr!(permit_settings),
                Some(Glyph::Settings),
                Kind::Line,
                !waiting,
                p,
            ) {
                Access::Files.settings();
                self.cover.opened_settings = true;
            }
            // A new macOS 27 container denial does not prompt. Re-check only
            // on a local gesture after Settings, never in an automatic loop.
            if (self.cover.opened_settings
                || self.cover.reading
                || state == Some(Stage::Explain) && preview::wall_can_prompt())
                && action(
                    ui,
                    if waiting {
                        tr!(preparing)
                    } else {
                        tr!(permit_wall_read)
                    },
                    Some(Glyph::Shield),
                    Kind::Line,
                    !waiting,
                    p,
                )
            {
                self.error.clear();
                self.cover.reading = true;
                self.cover.opened_settings = false;
                preview::request_wallpaper();
            }
        }
        let skip = local && unavailable && !manual;
        if action(
            ui,
            if skip {
                tr!(permit_wall_skip)
            } else {
                tr!(cancel)
            },
            None,
            Kind::Quiet,
            true,
            p,
        ) {
            if skip {
                peer.select(Mode::Static);
                peer.allow(Mode::Static);
            }
            self.dismiss();
        }
        ctx.request_repaint_after(Duration::from_millis(300));
    }
}
