//! Working on a map with others (File ▸ Work Together…): the window, the
//! question before joining, and the session as the open map follows it.
//! What the others and the host say is `massif_team`'s; what a change is,
//! `massif_core::live`'s. After Archietect's work in
//! Prometheus-Laboratories/Matlas.

use super::*;
use massif_core::live::{DropReason, List, Outcome, Session, Spot};
use massif_team::{Guest, Host, Invite, News, Person, Pointer, Role, Stage, Turn, Wake, Why};
use std::sync::Arc;
use std::time::Duration;

/// The most time of a frame spent on what the others did: a large change
/// goes on in the next.
const FRAME: Duration = Duration::from_millis(6);

enum Side {
    Host(Host),
    Guest(Guest),
}

#[derive(Default)]
pub(super) struct TeamUi {
    pub(super) open: bool,
    side: Option<Side>,
    /// The session of the open map, and its generation.
    session: Option<(u64, Session)>,
    /// The revision of the map last looked at.
    seen: u64,
    /// The shared map came: whether to open it was asked already.
    asked_to_open: bool,
    link: String,
    /// The invitation being asked about.
    joining: Option<Invite>,
    /// Where the others reach this computer.
    address: String,
    port: u16,
    /// Why the last one ended, said in the window.
    ended: Option<String>,
}

fn role_label(role: Option<Role>) -> &'static str {
    match role {
        None => tr!("Host"),
        Some(Role::Editor) => tr!("Editor"),
        Some(Role::Viewer) => tr!("Viewer"),
    }
}

/// Why a connection was not made or ended, as a sentence.
fn why_label(why: &Why) -> String {
    match why {
        Why::NoAnswer(e) if e.is_empty() => tr!("Nobody answers at this address.").into(),
        Why::NoAnswer(e) => tr!("Nobody answers at this address: {e}", e),
        Why::NotMassif => tr!("What answers there is not a Massif sharing a map.").into(),
        Why::OtherVersion => tr!("The other Massif is of another version: both need the same one.").into(),
        Why::OldLink => tr!("This link no longer opens this map: ask the host for a new one.").into(),
        Why::Full => tr!("As many people as can be are on this map.").into(),
        Why::Ended => tr!("The host stopped sharing the map.").into(),
        Why::Removed => tr!("The host removed you from the map.").into(),
        Why::Lost => tr!("The connection was lost.").into(),
        Why::TooSlow => tr!("The connection is too slow for this map.").into(),
        Why::Damaged => tr!("What the other Massif sent does not read.").into(),
    }
}

fn drop_label(why: DropReason) -> &'static str {
    match why {
        DropReason::Gone => tr!("someone removed what it changes"),
        DropReason::Taken => tr!("someone was there before"),
        DropReason::TooMuch => tr!("it is too large to be shared"),
        DropReason::Damaged => tr!("it does not read"),
        DropReason::NotYours => tr!("you are a viewer of this map"),
        DropReason::Refused => tr!("the host did not take it"),
        DropReason::Changed => tr!("someone changed it since"),
    }
}

fn wake(ctx: &egui::Context) -> Wake {
    let ctx = ctx.clone();
    Arc::new(move || ctx.request_repaint())
}

impl TeamUi {
    /// Whether the open map is shared: undo is then the session's.
    pub(super) fn is_live(&self) -> bool {
        self.session.is_some()
    }

    pub(super) fn can_undo(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.1.can_undo())
    }

    pub(super) fn can_redo(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.1.can_redo())
    }

    fn people(&self) -> Vec<Person> {
        match &self.side {
            Some(Side::Host(h)) => h.people(),
            Some(Side::Guest(g)) => g.people().to_vec(),
            None => Vec::new(),
        }
    }

    fn me(&self) -> u32 {
        if let Some(Side::Guest(g)) = &self.side { g.me() } else { 0 }
    }

    /// Where the others are on dimension `dim`, to draw over a map.
    pub(super) fn pointers(&self, dim: massif_core::world::DimensionKind) -> Vec<(String, f64, f64)> {
        let me = self.me();
        self.people().into_iter().filter(|p| p.id != me).filter_map(|p| p.at.filter(|a| a.dim == dim).map(|a| (p.name, a.x, a.z))).collect()
    }
}

/// Someone's pointer on the map: a dot and their name.
pub(super) fn draw_pointer(painter: &egui::Painter, pal: &Palette, at: egui::Pos2, name: &str) {
    painter.circle(at, 5.0, pal.accent, Stroke::new(2.0, pal.app_bg));
    let text = painter.layout_no_wrap(name.to_owned(), egui::FontId::proportional(12.0), pal.text);
    let r = egui::Rect::from_min_size(at + egui::vec2(9.0, 4.0), text.size() + egui::vec2(12.0, 6.0));
    painter.rect(r, r.height() / 2.0, pal.app_bg, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    painter.galley(r.min + egui::vec2(6.0, 3.0), text, pal.text);
}

impl MassifApp {
    /// The name the others see.
    fn team_name(&self) -> String {
        let name = self.settings.pack_author.trim();
        massif_team::clean_name(if name.is_empty() { tr!("Someone") } else { name })
    }

    /// Whether something runs that will write over the whole map: what the
    /// others do waits until it is done, so that it is not lost under it.
    fn team_waits(&self, ctx: &egui::Context) -> bool {
        self.doc.history.is_recording() || ctx.input(|i| i.pointer.any_down()) || self.blocking_job().is_some() || self.terrain_panel.as_ref().is_some_and(|p| p.applying.is_some())
    }

    /// Once a frame: what one did goes out, what the others did comes in.
    pub(super) fn follow_team(&mut self, ctx: &egui::Context) {
        if self.team.side.is_none() {
            return;
        }
        // Another map opened: the session was of the one before.
        if self.team.session.as_ref().is_some_and(|s| s.0 != self.doc.generation) {
            self.team.session = None;
            self.team.side = None;
            self.say(ctx, tr!("You left the shared map: another was opened"), false, None);
            return;
        }
        if let Some(Side::Guest(g)) = &self.team.side {
            match g.stage() {
                Stage::Ended(why) => return self.team_ended(ctx, &why),
                // Something was done to the open map while the shared one
                // came: asked about, once; then the window has a button.
                Stage::Ready if !self.team.asked_to_open && self.dialog.is_none() && !self.team_waits(ctx) => {
                    self.team.asked_to_open = true;
                    return self.request(ctx, Pending::OpenShared);
                }
                Stage::In => {}
                _ => return,
            }
        }
        if self.team_waits(ctx) {
            return;
        }
        let Some((_, session)) = &mut self.team.session else { return };
        let at = self.hover.map(|(x, z)| Pointer { dim: self.doc.world.dims[self.doc.dim].kind, x: x as f64, z: z as f64 });
        let look = self.doc.revision != self.team.seen || !session.is_quiet(&self.doc.world);
        let place = self.doc.place();
        let turn = match &mut self.team.side {
            Some(Side::Host(h)) => {
                h.point(at);
                h.turn(&mut self.doc.world, session, look, FRAME)
            }
            Some(Side::Guest(g)) => {
                g.point(at);
                g.turn(&mut self.doc.world, session, look, FRAME)
            }
            None => return,
        };
        // A pointer that has just stopped is told where.
        if ctx.input(|i| i.pointer.is_moving()) {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        self.took_turn(ctx, turn, place);
    }

    /// The map and the interface after `turn` changed the map.
    fn took_turn(&mut self, ctx: &egui::Context, turn: Turn, place: crate::doc::Place) {
        if !turn.spots.is_empty() {
            self.doc.changed_by_others(place);
            let t = &mut self.tools;
            for m in &turn.moved {
                let hand = match m.list {
                    List::Terrains => &mut t.terrain,
                    List::Biomes => &mut t.biome,
                    List::Covers => &mut t.cover,
                    List::ObjectLayers => &mut t.object_layer,
                    List::Pockets => &mut t.pocket_layer,
                    List::TreeSizes => &mut t.tree_size,
                    List::Combined => &mut t.combined,
                    List::Streams => &mut t.stream,
                    List::Notes => &mut t.annotation,
                    _ => continue,
                };
                if u32::from(*hand) == m.from {
                    *hand = m.to.and_then(|n| u16::try_from(n).ok()).unwrap_or(0);
                }
            }
            // The ground, the structures and what is sculpted say themselves
            // which tiles they changed; the rest is drawn whole.
            if turn.spots.iter().any(|s| !matches!(s, Spot::Tile(..) | Spot::Voxels(..) | Spot::Structures(_) | Spot::Settlements(_))) {
                self.redraw_all();
            }
            ctx.request_repaint();
        }
        self.team.seen = self.doc.revision;
        if let Some(n) = turn.notes.first() {
            let (what, why) = (&n.what, drop_label(n.why));
            let mut said = tr!("Not kept, {what}: {why}", what, why);
            let more = turn.notes.len() - 1;
            if more > 0 {
                said.push_str(&trn!(" (and {n} more)", " (and {n} more)", n = more));
            }
            self.say(ctx, said, true, None);
        }
        for n in turn.news {
            let said = match n {
                News::Joined { name, role: Role::Editor } => tr!("{name} joined the map", name),
                News::Joined { name, role: Role::Viewer } => tr!("{name} joined the map as a viewer", name),
                News::Left { name, .. } => tr!("{name} left the map", name),
                News::NowA(Role::Editor) => tr!("You can change the map now").into(),
                News::NowA(Role::Viewer) => tr!("You are a viewer now: what you change is put back").into(),
            };
            self.say(ctx, said, false, None);
        }
    }

    /// Undo or redo of a shared map: one's own last change, whatever the
    /// others did since.
    pub(super) fn team_undo(&mut self, ctx: &egui::Context, redo: bool) {
        if self.team_waits(ctx) {
            return;
        }
        self.follow_team(ctx);
        let place = self.doc.place();
        let Some((_, session)) = &mut self.team.session else { return };
        if !(if redo { session.can_redo() } else { session.can_undo() }) {
            return;
        }
        let out = if redo { session.redo(&mut self.doc.world) } else { session.undo(&mut self.doc.world) };
        let done = !out.spots.is_empty();
        let mut turn = Turn::default();
        self.team_own(out, &mut turn);
        self.took_turn(ctx, turn, place);
        if done {
            self.redraw_all();
            self.say(ctx, if redo { tr!("Redid your change") } else { tr!("Undid your last change") }, false, None);
        }
    }

    fn team_own(&mut self, out: Outcome, turn: &mut Turn) {
        let Some((_, session)) = &mut self.team.session else { return };
        match &mut self.team.side {
            Some(Side::Host(h)) => h.own(&mut self.doc.world, session, out, turn),
            Some(Side::Guest(g)) => g.own(out, turn),
            None => {}
        }
    }

    /// The map that came is opened: what was open has been dealt with.
    pub(super) fn open_shared(&mut self, ctx: &egui::Context) {
        let Some(Side::Guest(g)) = &mut self.team.side else { return };
        let Some((session, world)) = g.take() else { return };
        self.next_generation += 1;
        self.doc = Document::new(world, None, self.next_generation);
        // A copy of one's own, in no file yet: closing it asks.
        self.doc.mark_changed();
        self.team.seen = self.doc.revision;
        self.team.session = Some((self.next_generation, session));
        (self.rename, self.home, self.sample) = (None, None, None);
        self.has_map = true;
        self.team.open = false;
        let name = self.doc.world.meta.name.clone();
        self.say(ctx, tr!("You are on the shared map “{name}”", name), false, None);
    }

    pub(super) fn join_team(&mut self, ctx: &egui::Context, invite: Invite) {
        self.leave_team();
        let name = self.team_name();
        self.team.side = Some(Side::Guest(Guest::join(invite, &name, wake(ctx))));
        (self.team.asked_to_open, self.team.ended, self.team.open) = (false, None, true);
    }

    fn host_team(&mut self, ctx: &egui::Context) {
        self.leave_team();
        self.team.ended = None;
        let port = self.team.port;
        let host = match Host::start(port, &self.team_name(), wake(ctx)) {
            Ok(h) => h,
            Err(e) => {
                self.team.ended = Some(tr!("Port {port} could not be opened: {e}", port, e));
                return;
            }
        };
        match Session::host(&mut self.doc.world) {
            Ok(session) => {
                self.team.session = Some((self.doc.generation, session));
                self.team.seen = self.doc.revision;
                self.team.side = Some(Side::Host(host));
                self.doc.history.clear();
            }
            Err(what) => {
                let (n, first) = (what.len(), what.first().map(|d| d.what.clone()).unwrap_or_default());
                self.team.ended = Some(trn!("This map cannot be shared: {n} part of it is too large or out of bounds ({first})", "This map cannot be shared: {n} parts of it are too large or out of bounds ({first}…)", n = n, first));
            }
        }
    }

    /// Out of the shared map, which stays open as it is, one's own.
    fn leave_team(&mut self) {
        self.team.side = None;
        if let Some((generation, session)) = self.team.session.take()
            && generation == self.doc.generation
        {
            session.leave(&mut self.doc.world);
            self.doc.history.clear();
        }
    }

    fn team_ended(&mut self, ctx: &egui::Context, why: &Why) {
        let was_in = self.team.is_live();
        self.leave_team();
        let said = why_label(why);
        if was_in {
            self.say(ctx, tr!("{said} The map stays open here as it is: save it to keep it.", said), true, None);
        } else {
            (self.team.ended, self.team.open) = (Some(said), true);
        }
    }

    pub(super) fn team_window(&mut self, ctx: &egui::Context) {
        if !self.team.open || self.dialog.is_some() {
            return;
        }
        if self.team.port == 0 {
            self.team.port = massif_team::PORT;
        }
        if self.team.address.is_empty() {
            self.team.address = Host::own_address().unwrap_or_else(|| "127.0.0.1".into());
        }
        let mut act = None;
        // Each side of the window has a size of its own.
        let id = match (&self.team.joining, &self.team.side) {
            (Some(_), _) => "work together: join",
            (None, None) => "work together",
            (None, Some(Side::Host(_))) => "work together: host",
            (None, Some(Side::Guest(g))) if g.stage() == Stage::In => "work together: guest",
            (None, Some(Side::Guest(_))) => "work together: joining",
        };
        let response = modal(ctx, id).show(ctx, |ui| {
            ui.set_width(460.0);
            let pal = Palette::of(ui);
            ui.label(RichText::new(tr!("Work Together")).bold().size(16.0));
            if let Some(invite) = self.team.joining.clone() {
                self.join_question(ui, &pal, &invite, &mut act);
                return;
            }
            match &mut self.team.side {
                None => self.team_start(ui, &pal, &mut act),
                Some(_) => self.team_inside(ui, &pal, &mut act),
            }
        });
        if response.should_close() && act.is_none() {
            // Escape on the question goes back to the window.
            act = Some(if self.team.joining.is_some() { Act::NotJoin } else { Act::Close });
        }
        match act {
            None => {}
            Some(Act::Close) => (self.team.open, self.team.ended) = (false, None),
            Some(Act::Ask(invite)) => (self.team.joining, self.team.ended) = (Some(invite), None),
            Some(Act::NotJoin) => self.team.joining = None,
            Some(Act::Join) => {
                if let Some(invite) = self.team.joining.take() {
                    self.team.link.clear();
                    self.team.open = false;
                    // Unsaved work is asked about first.
                    self.request(ctx, Pending::Join(invite));
                }
            }
            Some(Act::Host) => self.host_team(ctx),
            Some(Act::Leave) => {
                self.leave_team();
                self.team.open = false;
            }
            Some(Act::OpenShared) => self.request(ctx, Pending::OpenShared),
        }
    }

    /// Neither hosting nor joined: both ways to begin.
    fn team_start(&mut self, ui: &mut Ui, pal: &Palette, act: &mut Option<Act>) {
        note(ui, pal, tr!("Several people on one map at the same time, each in their own Massif. The map goes from the host's computer to the others', encrypted, with no server in between."));
        if let Some(e) = &self.team.ended {
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(e).color(pal.danger)).wrap());
        }
        ui.add_space(10.0);
        crate::widgets::well(ui, |ui| {
            crate::widgets::row(ui, tr!("Your name"), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.settings.pack_author).hint_text(tr!("Someone")).char_limit(32).desired_width(220.0));
            });
        });
        ui.add_space(14.0);
        ui.label(RichText::new(tr!("Join a map")).medium());
        ui.add_space(4.0);
        foot(ui, |ui| {
            let invite = Invite::parse(&self.team.link);
            let clicked = ui.add_enabled(invite.is_some(), theme::primary_button(ui, tr!("Join…"))).clicked();
            let w = ui.available_width();
            let field = ui.add(egui::TextEdit::singleline(&mut self.team.link).hint_text(tr!("The link the host gave you: massif://join/…")).desired_width(w));
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (clicked || entered)
                && let Some(i) = invite
            {
                *act = Some(Act::Ask(i));
            }
        });
        if !self.team.link.trim().is_empty() && Invite::parse(&self.team.link).is_none() {
            note(ui, pal, tr!("This is not a whole invitation link. An address alone does not do: the link holds the key that encrypts the map."));
        }
        ui.add_space(14.0);
        ui.label(RichText::new(tr!("Share this map")).medium());
        note(ui, pal, tr!("Massif opens a port of this computer until you stop. On the same network the links work as they are; from elsewhere, forward the port on your router or use a VPN (Tailscale, ZeroTier…) and give its address."));
        ui.add_space(4.0);
        crate::widgets::well(ui, |ui| {
            crate::widgets::row(ui, tr!("Port"), |ui| {
                crate::widgets::drag(ui, egui::DragValue::new(&mut self.team.port).range(1024..=65535));
            });
        });
        ui.add_space(12.0);
        foot(ui, |ui| {
            let r = ui.add_enabled(self.has_map && self.home.is_none(), egui::Button::new(tr!("Share this map")));
            if r.on_disabled_hover_text(tr!("Open a map first")).clicked() {
                *act = Some(Act::Host);
            }
            if ui.button(tr!("Close")).clicked() {
                *act = Some(Act::Close);
            }
        });
    }

    /// Asked before any connection is made, whoever gave the link.
    fn join_question(&mut self, ui: &mut Ui, pal: &Palette, invite: &Invite, act: &mut Option<Act>) {
        ui.add_space(4.0);
        let (place, role) = (invite.place(), role_label(Some(invite.role)));
        ui.add(egui::Label::new(RichText::new(tr!("Join the map shared at {place}?", place)).medium()).wrap());
        ui.add_space(10.0);
        crate::widgets::well(ui, |ui| {
            crate::widgets::row(ui, tr!("You join as"), |ui| said(ui, role.into()));
            crate::widgets::row(ui, tr!("They see you as"), |ui| said(ui, self.team_name().into()));
        });
        ui.add_space(8.0);
        note(ui, pal, tr!("Massif connects to that computer, which learns your network address. Join only people you know."));
        if self.has_map {
            let name = &self.doc.world.meta.name;
            note(ui, pal, &if self.doc.is_modified() { tr!("Their map opens in place of “{name}”, whose changes you are asked to save first.", name) } else { tr!("Their map opens in place of “{name}”, which stays in its file.", name) });
        }
        ui.add_space(12.0);
        foot(ui, |ui| {
            if ui.add(theme::primary_button(ui, tr!("Join"))).clicked() {
                *act = Some(Act::Join);
            }
            if ui.button(tr!("Cancel")).clicked() {
                *act = Some(Act::NotJoin);
            }
        });
    }

    /// Hosting, or on someone's map.
    fn team_inside(&mut self, ui: &mut Ui, pal: &Palette, act: &mut Option<Act>) {
        let people = self.team.people();
        let me = self.team.me();
        let mut leave = tr!("Leave the map");
        match &mut self.team.side {
            Some(Side::Host(h)) => {
                leave = tr!("Stop sharing");
                note(ui, pal, tr!("This map is shared while this Massif is open. Whoever has a link can come in: give it to people you know."));
                ui.add_space(10.0);
                crate::widgets::well(ui, |ui| {
                    crate::widgets::row(ui, tr!("Your address"), |ui| {
                        said(ui, RichText::new(format!(":{}", h.port())).color(pal.weak));
                        ui.add(egui::TextEdit::singleline(&mut self.team.address).desired_width(190.0)).on_hover_text(tr!("Put into the links: how the others reach this computer. Its address on your network, a VPN's, or your router's public one"));
                    });
                    for (role, label) in [(Role::Editor, tr!("To change the map")), (Role::Viewer, tr!("To look only"))] {
                        crate::widgets::row(ui, label, |ui| {
                            let invite = h.invite(role, "x").at(&self.team.address);
                            let copied = egui::Id::unique(("team link", role));
                            let now = ui.input(|i| i.time);
                            let fresh = ui.data(|d| d.get_temp::<f64>(copied)).is_some_and(|t| now - t < 2.0);
                            let (icon, text) = if fresh { (Icon::Check, tr!("Copied")) } else { (Icon::Copy, tr!("Copy link")) };
                            if ui.add_enabled(invite.is_some(), egui::Button::new(theme::with_icon(icon, text))).clicked()
                                && let Some(mut i) = invite
                            {
                                // The port is the one opened here, unless the
                                // address says another (a router's).
                                i.port = if self.team.address.trim_end_matches(|c: char| c.is_ascii_digit()).ends_with(':') { i.port } else { h.port() };
                                ui.ctx().copy_text(i.link());
                                ui.data_mut(|d| d.insert_temp(copied, now));
                                ui.ctx().request_repaint_after(Duration::from_secs(2));
                            }
                        });
                    }
                });
                ui.add_space(4.0);
                if ui.button(theme::with_icon(Icon::RotateCw, tr!("New links"))).on_hover_text(tr!("The links given before open nothing more; those who are in stay")).clicked() {
                    h.renew_links();
                }
            }
            Some(Side::Guest(g)) => match g.stage() {
                Stage::In => {
                    let role = role_label(Some(g.role()));
                    note(ui, pal, &tr!("You are on this map as: {role}. Save it to keep a copy of your own.", role));
                }
                Stage::Ready => {
                    leave = tr!("Cancel");
                    note(ui, pal, tr!("The shared map is here."));
                    ui.add_space(8.0);
                    if ui.add(theme::primary_button(ui, tr!("Open it"))).clicked() {
                        *act = Some(Act::OpenShared);
                    }
                }
                stage => {
                    leave = tr!("Cancel");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        crate::loader::loader(ui, 16.0);
                        let place = g.invite().place();
                        ui.label(match stage {
                            Stage::Receiving(n) if n > 0 => tr!("The map comes: {human}", human = panels::human(n)),
                            Stage::Receiving(_) => tr!("Let in: the map comes…").into(),
                            _ => tr!("Connecting to {place}…", place),
                        });
                    });
                }
            },
            None => {}
        }
        if !people.is_empty() {
            ui.add_space(12.0);
            ui.label(RichText::new(tr!("On the map")).medium());
            ui.add_space(4.0);
            let host = matches!(self.team.side, Some(Side::Host(_)));
            let (mut remove, mut set) = (None, None);
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                crate::widgets::well(ui, |ui| {
                    for p in &people {
                        let name = if p.id == me { tr!("{name} (you)", name = p.name) } else { p.name.clone() };
                        crate::widgets::row(ui, &name, |ui| match p.role {
                            Some(role) if host => {
                                if ui.button(tr!("Remove")).on_hover_text(tr!("They leave the map, and new links are made: theirs opens nothing more")).clicked() {
                                    remove = Some(p.id);
                                }
                                if let Some(k) = crate::widgets::button_group(ui, &format!("team role {}", p.id), &[role_label(Some(Role::Editor)), role_label(Some(Role::Viewer))], &[role == Role::Editor, role == Role::Viewer]) {
                                    set = Some((p.id, if k == 0 { Role::Editor } else { Role::Viewer }));
                                }
                            }
                            role => said(ui, RichText::new(role_label(role)).color(pal.weak)),
                        });
                    }
                });
            });
            if let Some(Side::Host(h)) = &mut self.team.side {
                if let Some(id) = remove {
                    h.remove(id);
                }
                if let Some((id, role)) = set {
                    h.set_role(id, role);
                }
            }
        }
        ui.add_space(12.0);
        foot(ui, |ui| {
            if ui.button(tr!("Close")).clicked() {
                *act = Some(Act::Close);
            }
            if ui.button(leave).clicked() {
                *act = Some(Act::Leave);
            }
        });
    }
}

/// What the window asks for.
enum Act {
    Close,
    Ask(Invite),
    NotJoin,
    Join,
    Host,
    Leave,
    OpenShared,
}

/// The buttons at the foot of the window, from the right, on one line
/// however tall the window was before.
fn foot(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(Align::Center), add);
}

/// What a row says at its right, as far from the edge as its name.
fn said(ui: &mut Ui, text: RichText) {
    ui.add_space(8.0);
    ui.label(text);
}

fn note(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(pal.weak)).wrap());
}

#[cfg(test)]
#[path = "team_ui_tests.rs"]
mod tests;
