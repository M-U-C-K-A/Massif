//! "What's new in Massif X.Y.Z": what the versions since the last one run
//! here brought, shown once after an update, however it was made (by itself
//! as Massif quit, by the updater, by a new download or a package), and from
//! Help ▸ What's new. The notes come with the program (`build.rs`), so that
//! it works offline.

use crate::theme::{self, Icon, Palette, RichTextExt};
use crate::update::{REPOSITORY, RUNNING, Version};
use eframe::egui::{self, Align, RichText, Ui};

/// The last versions' sections of the release notes, those waiting in
/// `.github/notes` in the top one.
pub const NOTES: &str = include_str!(concat!(env!("OUT_DIR"), "/whats_new.md"));

/// How many notes are listed, of one version and in all: past that the
/// full notes are there to read.
const PER_VERSION: usize = 8;
const IN_ALL: usize = 24;

/// One note, in short.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub title: String,
    /// Its first sentence; empty when the title says it all.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct News {
    /// The version the title names.
    pub version: String,
    /// The version before, after an update.
    pub from: Option<String>,
    /// The notes by version, newest first.
    pub versions: Vec<(String, Vec<Item>)>,
    /// Some notes are not listed.
    pub more: bool,
}

/// The version updated from, if this is the first start since: `saved` is
/// the last one that ran here as the settings have it, `replaced` the one
/// the updater says it just took the place of. The settings' word counts
/// first: the updater says the same again if Massif is closed within its
/// first seconds. With neither, it is a first install, or settings of
/// before the version was kept: nothing is known, nothing is told.
pub fn updated_from(saved: Option<&str>, replaced: Option<&str>, running: &str) -> Option<String> {
    let from = [saved, replaced].into_iter().flatten().find_map(Version::parse)?;
    (from < Version::parse(running)?).then(|| from.to_string())
}

impl News {
    /// What came after `from`, up to `running`; none if nothing is noted.
    pub fn since(notes: &str, from: &str, running: &str) -> Option<Self> {
        let old = Version::parse(from)?;
        let new = Version::parse(running)?;
        // By its numbers, so that a beta has the section of its version.
        let mut versions: Vec<_> = sections(notes).into_iter().filter(|(v, _)| *v > old && v.numbers <= new.numbers).collect();
        let (mut left, mut more) = (IN_ALL, false);
        for (_, items) in &mut versions {
            let keep = left.min(PER_VERSION);
            more |= items.len() > keep;
            items.truncate(keep);
            left -= items.len();
        }
        versions.retain(|(_, items)| !items.is_empty());
        let versions: Vec<_> = versions.into_iter().map(|(v, items)| (v.to_string(), items)).collect();
        (!versions.is_empty()).then(|| Self { version: running.to_owned(), from: Some(from.to_owned()), versions, more })
    }

    /// The notes of `running`, or of the last version before it that has
    /// some.
    pub fn latest(notes: &str, running: &str) -> Option<Self> {
        let new = Version::parse(running)?;
        let (version, mut items) = sections(notes).into_iter().find(|(v, items)| v.numbers <= new.numbers && !items.is_empty())?;
        let more = items.len() > IN_ALL;
        items.truncate(IN_ALL);
        // A beta of it is called by its own name.
        let version = if version.numbers == new.numbers { running.to_owned() } else { version.to_string() };
        Some(Self { versions: vec![(version.clone(), items)], version, from: None, more })
    }
}

/// The page of the full notes: the release's, or the file they are written
/// in for a build that is no release.
pub fn page() -> String {
    if crate::update_install::RELEASE { format!("https://github.com/{REPOSITORY}/releases/tag/v{RUNNING}") } else { format!("https://github.com/{REPOSITORY}/blob/main/.github/RELEASE_NOTES.md") }
}

/// The notes of each `## New in X.Y.Z`: its paragraphs that start with a
/// bold title.
fn sections(notes: &str) -> Vec<(Version, Vec<Item>)> {
    let mut out: Vec<(Version, Vec<Item>)> = Vec::new();
    // The last title had nothing after it on its line: the next line is its.
    let mut bare = false;
    for line in notes.lines().map(str::trim) {
        if let Some(title) = line.strip_prefix("## ") {
            if let Some(version) = title.split_whitespace().find_map(Version::parse) {
                out.push((version, Vec::new()));
            }
            bare = false;
            continue;
        }
        let Some((_, items)) = out.last_mut() else { continue };
        if let Some((title, text)) = line.strip_prefix("**").and_then(|l| l.split_once("**")) {
            let text = first_sentence(text);
            bare = text.is_empty();
            items.push(Item { title: plain(title).trim_end_matches(['.', ':']).to_owned(), text });
        } else if bare && !line.is_empty() {
            if let Some(item) = items.last_mut() {
                item.text = first_sentence(line.strip_prefix("- ").unwrap_or(line));
            }
            bare = false;
        }
    }
    out
}

/// `text` with its links as their words alone.
fn plain(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(open) = rest.find('[') {
        let link = rest[open..].find("](").and_then(|mid| Some((open + mid, open + mid + rest[open + mid..].find(')')?)));
        let Some((mid, end)) = link else { break };
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..mid]);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// The first sentence: up to a full stop outside brackets that a space and
/// anything but a small letter follow.
fn first_sentence(text: &str) -> String {
    let text = plain(text);
    let mut depth = 0i32;
    for (at, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            '.' | '!' | '?' if depth <= 0 => {
                // What closes with the sentence goes with it.
                let after = &text[at + 1..];
                let rest = after.trim_start_matches(['*', '`', '"', '”', ')']);
                let next = rest.trim_start();
                if next.is_empty() || (next.len() < rest.len() && !next.starts_with(char::is_lowercase)) {
                    return text[..text.len() - rest.len()].to_owned();
                }
            }
            _ => {}
        }
    }
    text
}

/// What the user chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Continue,
    OpenPage,
}

/// The dialog's content, at most `height` for the notes.
pub fn ui(ui: &mut Ui, news: &News, height: f32) -> Option<Choice> {
    let pal = Palette::of(ui);
    let mut choice = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(theme::glyph(Icon::Sparkles).to_string()).size(17.0).color(pal.accent));
        ui.label(RichText::new(tr!("What's new in Massif {version}", version = news.version)).bold().size(15.0));
    });
    if let Some(from) = &news.from {
        ui.add_space(2.0);
        ui.add(egui::Label::new(RichText::new(tr!("You had {from}. Your maps and settings are as you left them.", from)).color(pal.weak)).wrap());
    }
    ui.add_space(10.0);
    crate::widgets::well(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("what is new").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(theme::PAD);
            let several = news.versions.len() > 1;
            let body = theme::mix(pal.weak, pal.text, 0.55);
            for (k, (version, items)) in news.versions.iter().enumerate() {
                if several {
                    if k > 0 {
                        ui.add_space(6.0);
                    }
                    ui.label(RichText::new(tr!("Version {value}", value = version)).size(11.5).color(pal.weak));
                    ui.add_space(6.0);
                }
                for (n, item) in items.iter().enumerate() {
                    ui.add(egui::Label::new(RichText::new(&item.title).size(13.5).bold()).wrap());
                    if !item.text.is_empty() {
                        ui.add_space(2.0);
                        ui.add(egui::Label::new(crate::help::rich(ui, &item.text, 13.0, body)).wrap());
                    }
                    let last = k + 1 == news.versions.len() && n + 1 == items.len();
                    ui.add_space(if last { 0.0 } else { 12.0 });
                }
            }
            if news.more {
                ui.add_space(12.0);
                ui.add(egui::Label::new(RichText::new(tr!("And more, in the full notes.")).size(13.0).color(pal.weak)).wrap());
            }
            ui.add_space(theme::PAD);
        });
    });
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if ui.button(tr!("{glyph}  Full notes", glyph = theme::glyph(Icon::ExternalLink))).clicked() {
            choice = Some(Choice::OpenPage);
        }
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            if ui.add(theme::primary_button(ui, tr!("Continue"))).clicked() {
                choice = Some(Choice::Continue);
            }
        });
    });
    choice
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const FIXTURE: &str = "Massif is a map editor.\n\n## New in 9.1.0\n\nA small update.\n\n\
        **Importing a WorldPainter world asks which heights you want, and keeps the answer for the maps you import after it.** The two switches of version 9.0 are now one choice (smooth. Or not) by result. **Smooth** is what it did.\n\n\
        **Work on one map with others (beta).** Read [the guide](https://example.org/a.md), then press `Ctrl+S.` It opens.\n\n\
        **A title alone**\n\nIts words come under it. And more.\n\n\
        **Fixed.**\n- The sea is whole at the edge. Thanks to Swift.\n- Another.\n\n\
        ## New in 9.0.1\n\n**Streams meet the sea at its level.** A stream painted down to the sea joins it. Maps too.\n\n\
        ## New in 9.0.0\n\n**Old news.** Known already.\n";

    fn titles(news: &News) -> Vec<(&str, Vec<&str>)> {
        news.versions.iter().map(|(v, items)| (v.as_str(), items.iter().map(|i| i.title.as_str()).collect())).collect()
    }

    /// Told of once, after a version older than this one, and only when
    /// one is known.
    #[test]
    fn an_update_is_told_from_a_first_install() {
        let from = |saved, replaced| updated_from(saved, replaced, "1.6.3");
        assert_eq!(from(None, None), None, "a first install, or settings of before");
        assert_eq!(from(None, Some("1.6.2")).as_deref(), Some("1.6.2"), "the updater, over settings of before");
        assert_eq!(from(Some("1.6.2"), None).as_deref(), Some("1.6.2"), "by hand");
        assert_eq!(from(Some("1.6.2"), Some("1.6.2")).as_deref(), Some("1.6.2"));
        assert_eq!(from(Some("1.6.3"), None), None, "the same version");
        assert_eq!(from(Some("1.6.3"), Some("1.6.2")), None, "shown already, and closed before the updater was done");
        assert_eq!(from(Some("1.7.0"), None), None, "a version before this one put back");
        assert_eq!(from(Some("1.6.3-beta.1"), None).as_deref(), Some("1.6.3-beta.1"));
        assert_eq!(from(Some("?"), None), None);
    }

    #[test]
    fn the_notes_are_cut_to_titles_and_first_sentences() {
        let news = News::since(FIXTURE, "9.0.0", "9.1.0").unwrap();
        assert_eq!(titles(&news)[1], ("9.0.1", vec!["Streams meet the sea at its level"]));
        let texts: Vec<&str> = news.versions[0].1.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, ["The two switches of version 9.0 are now one choice (smooth. Or not) by result.", "Read the guide, then press `Ctrl+S.`", "Its words come under it.", "The sea is whole at the edge."]);
        assert_eq!(news.versions[0].1[1].title, "Work on one map with others (beta)");
        assert_eq!(titles(&News::since(FIXTURE, "9.0.1", "9.1.0").unwrap()).len(), 1);
        // A version is not told of what comes after it.
        assert_eq!(titles(&News::since(FIXTURE, "8.0.0", "9.0.1").unwrap()).iter().map(|v| v.0).collect::<Vec<_>>(), ["9.0.1", "9.0.0"]);
        // A beta: its version's section; nothing where there is none.
        assert_eq!(News::since(FIXTURE, "9.1.0-beta.1", "9.1.0-beta.2").unwrap().versions[0].0, "9.1.0");
        assert_eq!(News::since(FIXTURE, "9.1.0", "9.2.0-beta.1"), None);
        assert_eq!(News::since("## New in 9.2.0\n\nWhat changed is gathered here.\n", "9.1.0", "9.2.0"), None);
        // From the menu, the last version that has notes.
        assert_eq!(News::latest(FIXTURE, "9.2.0").unwrap().version, "9.1.0");
        assert_eq!(News::latest(FIXTURE, "9.1.0-beta.2").unwrap().version, "9.1.0-beta.2");
        assert_eq!(News::latest("", "9.1.0"), None);
    }

    /// The notes in the program: some for every version up to this one, and
    /// a list that can be read at a glance even after a big version.
    #[test]
    fn the_notes_built_in_read() {
        let news = News::latest(NOTES, RUNNING).expect("the menu has something to show");
        assert!(news.versions[0].1.iter().all(|i| !i.title.is_empty() && !i.title.contains("**")));
        let long = News::since(NOTES, "1.5.2", RUNNING).unwrap();
        assert!(long.more && long.versions.iter().map(|v| v.1.len()).sum::<usize>() <= IN_ALL);
        println!("{} bytes of notes", NOTES.len());
        for (v, items) in &long.versions {
            for i in items {
                println!("{v} | {} | {}", i.title, i.text);
            }
        }
    }
}
