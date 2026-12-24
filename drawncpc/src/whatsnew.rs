//! What's new: a user of an earlier version sees, once, a card with what the versions since then
//! brought. A first start shows nothing: it only notes the version. The version seen last is kept
//! in `seen-version.txt` in the data folder; an earlier user without it is recognized by the other
//! files the app keeps there, and gets the newest notes.

use crate::App;
use crate::i18n::{n_, tr};
use drawnui::prelude::*;
use std::path::Path;

/// Each release's notes, newest first: what users find new, in English (`tr` translates them).
const NOTES: &[(&str, &[&str])] = &[("1.0.21", &[n_("CPC 464 joins the 6128: pick English or French 464 in Settings > Hardware, with BASIC 1.0, 64 KB and a disk drive.")])];

#[derive(Default)]
pub struct WhatsNew {
    /// The notes to show, newest first; empty: no card.
    pub shown: Vec<&'static str>,
    /// The page opened already.
    opened: bool,
}

/// The notes of the versions after `seen` up to `current`; with no `seen`, those of `current`'s
/// newest entry.
fn notes_since(seen: Option<&str>, current: &str) -> Vec<&'static str> {
    let upto = NOTES.iter().filter(|(v, _)| !crate::update::newer(v, current));
    match seen {
        Some(seen) => upto.filter(|(v, _)| crate::update::newer(v, seen)).flat_map(|(_, n)| n.iter().copied()).collect(),
        None => upto.take(1).flat_map(|(_, n)| n.iter().copied()).collect(),
    }
}

impl WhatsNew {
    /// Reads and updates the version seen last, before anything else writes to `data`.
    pub fn load(data: Option<&Path>) -> Self {
        let Some(data) = data else { return Self::default() };
        // Writing the search engines' pages (drawnui SEO Pre-render) draws every screen as a visitor
        // finds it: no What's new over it, and the version seen stays as it was.
        if std::env::var_os("DRAWNUI_PRERENDER").is_some() {
            return Self::default();
        }
        let file = data.join("seen-version.txt");
        let current = env!("CARGO_PKG_VERSION");
        let seen = std::fs::read_to_string(&file).ok().map(|s| s.trim().to_owned());
        let earlier_user = std::fs::read_dir(data).is_ok_and(|mut d| d.next().is_some());
        let shown = match &seen {
            Some(seen) => notes_since(Some(seen), current),
            None if earlier_user => notes_since(None, current),
            None => Vec::new(),
        };
        if seen.as_deref() != Some(current) {
            let _ = std::fs::create_dir_all(data);
            let _ = std::fs::write(&file, current);
        }
        WhatsNew { shown, ..Default::default() }
    }
}

/// The first frame after the screen took the keyboard: the page opens over it, once.
pub fn first(app: &mut App, cx: &mut Cx) {
    if !app.whats_new.shown.is_empty() && !app.whats_new.opened {
        app.whats_new.opened = true;
        crate::settings::open_page(app, cx, "whats-new");
    }
}

/// The page, as About: a title, then the notes in a card.
pub fn page(app: &App) -> Vec<String> {
    app.whats_new.shown.iter().map(|n| tr(n).to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_earlier_users_see_the_notes_once() {
        let data = std::env::temp_dir().join(format!("drawncpc-whatsnew-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        // First start: nothing, the version is noted.
        assert!(WhatsNew::load(Some(&data)).shown.is_empty());
        assert!(WhatsNew::load(Some(&data)).shown.is_empty(), "shown on the second start");
        // An earlier user (settings, no seen version): the newest notes, then never again.
        std::fs::remove_file(data.join("seen-version.txt")).unwrap();
        std::fs::write(data.join("keys.txt"), "Model=English").unwrap();
        assert_eq!(WhatsNew::load(Some(&data)).shown, NOTES[0].1);
        assert!(WhatsNew::load(Some(&data)).shown.is_empty(), "shown twice");
        let _ = std::fs::remove_dir_all(&data);
        // Versions between: all their notes; none newer than this build.
        assert_eq!(notes_since(Some("0.0.1"), "99.0.0").len(), NOTES.iter().map(|(_, n)| n.len()).sum::<usize>());
        assert!(notes_since(Some("0.0.1"), "0.0.2").is_empty());
    }

    #[test]
    fn earlier_users_get_the_page_once() {
        let mut h = crate::tests::host(1000, 700);
        crate::tests::run_ms(&mut h, 300.0);
        assert_ne!(h.ui.state.tools.route, "whats-new", "a first start opened What's new");
        h.ui.state.whats_new.shown = NOTES[0].1.to_vec();
        crate::tests::run_ms(&mut h, 600.0);
        assert_eq!(h.ui.state.tools.route, "whats-new");
        crate::tests::shot(&mut h, "whats_new");
        crate::tests::key(&mut h, "Escape");
        crate::tests::run_ms(&mut h, 400.0);
        assert_eq!(h.ui.state.tools.route, "", "Escape did not go back to the CPC");
    }
}
