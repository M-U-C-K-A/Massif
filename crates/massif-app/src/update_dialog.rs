//! The dialog of a newer version (its notes, and the way to it), and what
//! the pill at the top of the window says of an update.

use crate::theme::{self, Palette, RichTextExt};
use crate::update::{RUNNING, Release};
use crate::update_install::{self as install, Installer, Step};
use eframe::egui::{self, Align, RichText, Ui};
use lucide_icons::Icon;
use massif_update::Kind;

/// What the user chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Update,
    Stop,
    Restart,
    OpenPage,
    OpenPackage,
    ShowPackage,
    Skip,
    Close,
}

/// A size, as a download's is said.
fn megabytes(bytes: u64) -> String {
    tr!("{n} MB", n = bytes.div_ceil(1_000_000))
}

/// The words of the pill and of the home screen's line.
pub fn state(installer: &Installer, version: &str) -> String {
    match &installer.step {
        Step::Fetching(f) => match f.share() {
            Some(share) => tr!("Massif {version}: {percent}%", version, percent = (share * 100.0) as u32),
            None => tr!("Massif {version}: checking…", version),
        },
        Step::Ready(v) if v == version => tr!("Restart to update").to_owned(),
        _ => tr!("Massif {version} is out", version),
    }
}

/// The dialog's content, `height` for the notes. `busy`: a job runs, which a
/// restart would cut.
pub fn ui(ui: &mut Ui, installer: &mut Installer, release: &Release, by_itself: &mut bool, busy: bool, height: f32) -> Option<Choice> {
    let pal = Palette::of(ui);
    let version = release.tag_name.trim_start_matches('v').to_owned();
    let can = installer.can();
    let ready = installer.is_ready(release);
    let mut choice = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(theme::glyph(Icon::CircleArrowUp).to_string()).size(17.0).color(pal.accent));
        let title = if ready { tr!("Massif {version} is ready", version) } else { tr!("Massif {version} is out", version) };
        ui.label(RichText::new(title).bold().size(15.0));
    });
    ui.add_space(2.0);
    let size = installer.size(release).map(megabytes);
    let about = match (&can, &size) {
        _ if ready => tr!("It takes the place of {running} when Massif restarts, or by itself when you next quit. Your maps and settings stay as they are.", running = RUNNING),
        (Err(why), _) => format!("{} {}", install::cannot(*why), tr!("You have {running}. Download the new version from its page, then install it as you did this one; your maps and settings stay.", running = RUNNING)),
        (Ok(Kind::Deb), _) => tr!("You have {running}. Massif downloads the new package and opens it for the system to install, which asks for the administrator's password.", running = RUNNING),
        (Ok(_), Some(size)) => tr!("You have {running}. The new version ({size}) is downloaded while you go on working. Your maps and settings stay as they are.", running = RUNNING, size),
        (Ok(_), None) => tr!("You have {running}. The new version is downloaded while you go on working. Your maps and settings stay as they are.", running = RUNNING),
    };
    ui.add(egui::Label::new(RichText::new(about).color(pal.weak)).wrap());
    if let Some(f) = installer.failure.as_ref().filter(|f| f.version == version && !ready) {
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(tr!("Massif {version} was tried on this computer and did not start: {running} was put back.", version = f.version, running = RUNNING)).color(pal.text)).wrap());
    }
    ui.add_space(10.0);
    let notes = crate::help::blocks(&release.notes_since(RUNNING));
    if !notes.is_empty() {
        crate::widgets::well(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("update notes").max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width());
                crate::help::blocks_ui(ui, &notes);
            });
        });
        ui.add_space(12.0);
    }
    // One that did not start here may not the next time: its page is a way.
    let mut page_too = installer.failure.as_ref().is_some_and(|f| f.version == version);
    let failed = match &installer.step {
        Step::Fetching(f) => {
            let what = match f.share() {
                Some(_) => tr!("Downloading: {done} of {total}", done = megabytes(f.done()), total = megabytes(f.total())),
                None => tr!("Checking the new version…").to_owned(),
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(what).color(pal.text));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(tr!("Stop")).clicked() {
                        choice = Some(Choice::Stop);
                    }
                    let width = (ui.available_width() - 12.0).max(60.0);
                    crate::widgets::progress(ui, f.share(), width);
                });
            });
            ui.add_space(10.0);
            false
        }
        Step::Failed(why) => {
            ui.add(egui::Label::new(RichText::new(install::failed(why)).color(pal.text)).wrap());
            ui.add_space(10.0);
            true
        }
        Step::Package(..) => {
            ui.add(egui::Label::new(RichText::new(tr!("The package is in your downloads. Once the system has installed it, quit Massif and open it again.")).color(pal.text)).wrap());
            ui.add_space(10.0);
            false
        }
        _ => false,
    };
    page_too |= failed;
    if matches!(can, Ok(kind) if kind != Kind::Deb) {
        ui.horizontal(|ui| {
            crate::widgets::switch(ui, by_itself).on_hover_text(tr!("Each new version is downloaded as soon as it is out, and put in place when you quit Massif. Settings ▸ Updates has it too."));
            ui.label(tr!("Do this by itself from now on"));
        });
        ui.add_space(12.0);
    }
    ui.horizontal(|ui| {
        if ui.button(tr!("Skip this version")).clicked() {
            choice = Some(Choice::Skip);
        }
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let page = tr!("{glyph}  Open the release page", glyph = theme::glyph(Icon::ExternalLink));
            match (&installer.step, &can) {
                _ if ready => {
                    let restart = theme::primary_button(ui, tr!("Restart to update"));
                    if ui.add_enabled(!busy, restart).on_disabled_hover_text(tr!("Once what is being done in the background has ended")).clicked() {
                        choice = Some(Choice::Restart);
                    }
                }
                (Step::Package(..), _) => {
                    if ui.add(theme::primary_button(ui, tr!("Open the package"))).clicked() {
                        choice = Some(Choice::OpenPackage);
                    }
                    if ui.button(tr!("Show the file")).clicked() {
                        choice = Some(Choice::ShowPackage);
                    }
                }
                (Step::Fetching(_), _) => {}
                (_, Ok(_)) => {
                    if ui.add(theme::primary_button(ui, if failed { tr!("Try again") } else { tr!("Update now") })).clicked() {
                        choice = Some(Choice::Update);
                    }
                    if page_too && ui.button(page).clicked() {
                        choice = Some(Choice::OpenPage);
                    }
                }
                (_, Err(_)) => {
                    if ui.add(theme::primary_button(ui, page)).clicked() {
                        choice = Some(Choice::OpenPage);
                    }
                }
            }
            let close = if matches!(installer.step, Step::Fetching(_)) {
                tr!("Go on working")
            } else if ready {
                tr!("When I quit")
            } else {
                tr!("Later")
            };
            if ui.button(close).clicked() {
                choice = Some(Choice::Close);
            }
        });
    });
    choice
}
