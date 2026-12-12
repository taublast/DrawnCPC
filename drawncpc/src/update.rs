//! New versions, on the desktop: when the window comes to the front (at most every 5 minutes) the
//! latest release on GitHub is compared with this build, and a newer one is offered in a card:
//! Download opens its release page, Later keeps quiet about that version until the app starts
//! again. The browser page has its own check (web/index.html), against the build deployed there.

use crate::App;
use crate::i18n::{tr, trf};
use crate::tools::{ACCENT, BUTTON, SELECTED};
use drawnui::prelude::*;

const LATEST: &str = "https://api.github.com/repos/taublast/DrawnCPC/releases/latest";
const EVERY_MS: f64 = 300_000.0;

#[derive(Default)]
pub struct Update {
    /// When the last check started (`Instant` of the app's clock), if one did.
    checked: Option<std::time::Instant>,
    /// The version offered now, or put off with Later.
    offered: Option<String>,
    later: Option<String>,
    page: String,
    card: Handle<SkiaShape>,
    text: Handle<SkiaLabel>,
    download: Handle<SkiaButton>,
    /// Tests: a release answer read at the next frame, as if GitHub had sent it.
    #[cfg(test)]
    answer: Option<Vec<u8>>,
}

/// `latest` ("v1.0.16" or "1.0.16") is newer than `current`.
pub fn newer(latest: &str, current: &str) -> bool {
    let parts = |v: &str| v.trim().trim_start_matches(['v', 'V']).split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    parts(latest) > parts(current)
}

/// The window came to the front: asks GitHub for the latest release, unless asked lately or a
/// card shows already.
pub fn check(app: &mut App, cx: &mut Cx) {
    if cfg!(target_os = "emscripten") || app.update.offered.is_some() || app.update.checked.is_some_and(|t| (t.elapsed().as_millis() as f64) < EVERY_MS) {
        return;
    }
    app.update.checked = Some(std::time::Instant::now());
    // Tests hand their answers in (`answer`): no request to GitHub, none in the test's asset queue.
    if cfg!(test) {
        return;
    }
    cx.fetch_bytes(LATEST, |cx, bytes| cx.postpone_before_draw(move |app: &mut App, cx| arrived(app, cx, &bytes)));
}

fn arrived(app: &mut App, cx: &mut Cx, bytes: &[u8]) {
    let Ok(release) = serde_json::from_slice::<serde_json::Value>(bytes) else { return };
    let (Some(tag), Some(page)) = (release["tag_name"].as_str(), release["html_url"].as_str()) else { return };
    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    if !newer(&version, env!("CARGO_PKG_VERSION")) || app.update.later.as_deref() == Some(version.as_str()) {
        return;
    }
    if let Some(mut text) = cx.get_mut(app.update.text) {
        text.set_text(ready(&version));
    }
    app.update.page = page.to_owned();
    app.update.offered = Some(version);
    show(app, cx, true);
}

/// Escape while the card shows: Later.
pub fn escape(app: &mut App, event: &KeyEvent, cx: &mut Cx) -> bool {
    let later = event.kind == KeyKind::Down && event.key == "Escape" && !event.handled && app.update.offered.is_some();
    if later {
        app.update.later = app.update.offered.take();
        show(app, cx, false);
    }
    later
}

/// The first frame: the check at start.
pub fn first(app: &mut App, cx: &mut Cx) {
    #[cfg(test)]
    if let Some(answer) = app.update.answer.take() {
        arrived(app, cx, &answer);
    }
    if app.update.checked.is_none() {
        check(app, cx);
    }
}

fn show(app: &mut App, cx: &mut Cx, on: bool) {
    if let Some(mut card) = cx.get_mut(app.update.card) {
        card.set_is_visible(on);
    }
    if on {
        cx.focus(Some(app.update.download));
    } else {
        cx.focus(Some(app.screen));
    }
}

fn button(text: &str, hint: &str, strong: bool, run: impl Fn(&mut App, &mut Cx) + 'static) -> Build<SkiaButton> {
    let (rest, hover) = if strong { (SELECTED, 0xFF26497F) } else { (BUTTON, crate::menu::BUTTON_HOVER) };
    crate::tools::button(text, hint, run)
        .background_color(Color::new(rest))
        .stroke_color(if strong { Color::new(ACCENT) } else { Color::TRANSPARENT })
        .stroke_width(1)
        .on_hovered(move |me, _app: &mut App, _cx, on| me.set_background_color(Color::new(if on { hover } else { rest })))
}

fn ready(version: &str) -> String {
    trf("DrawnCPC {version} is ready to download.", &[("version", version)])
}

/// The card, hidden until a newer release is found; over everything, at the top. Built again
/// with the window (a language change), it keeps showing what it offered.
pub fn card(app: &mut App) -> Build<SkiaShape> {
    let offered = app.update.offered.clone();
    SkiaShape::new()
        .corner_radius(12)
        .background_color(Color::new(0xFF20242F))
        .stroke_color(Color::new(0xFF3B4256))
        .stroke_width(1)
        .padding((22, 18))
        .width_request(380)
        .horizontal_options(LayoutOptions::Center)
        .vertical_options(LayoutOptions::Start)
        .margin((0.0, 64.0, 0.0, 0.0))
        .is_visible(offered.is_some())
        .accessibility_role(Aria::ALERT_DIALOG)
        .accessibility_label(tr("New version of DrawnCPC"))
        .children(SkiaStack::new().spacing(8).fill_x().children((
            SkiaLabel::new(tr("New version of DrawnCPC")).font_size(16).text_color(Color::new(0xFFE7EAF3)),
            SkiaLabel::new(offered.as_deref().map(ready).unwrap_or_default()).font_size(14).text_color(Color::new(0xFF9AA1B5)).fill_x().assign(&mut app.update.text),
            SkiaRow::new().spacing(8).horizontal_options(LayoutOptions::End).margin((0.0, 8.0, 0.0, 0.0)).children((
                button(tr("Later"), tr("Hides this until DrawnCPC starts again"), false, |app: &mut App, cx| {
                    app.update.later = app.update.offered.take();
                    show(app, cx, false);
                }),
                button(tr("Download"), tr("Opens the release page in the browser"), true, |app: &mut App, cx| {
                    cx.open_url(&app.update.page.clone());
                    app.update.later = app.update.offered.take();
                    show(app, cx, false);
                })
                .assign(&mut app.update.download),
            )),
        )))
        .assign(&mut app.update.card)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("v1.0.16", "1.0.15"));
        assert!(newer("1.1.0", "1.0.99"));
        assert!(newer("v1.0.10", "1.0.9"));
        assert!(!newer("v1.0.15", "1.0.15"));
        assert!(!newer("1.0.14", "1.0.15"));
    }

    #[test]
    fn a_newer_release_shows_the_card_and_later_puts_it_off() {
        let mut h = crate::tests::host(1000, 700);
        crate::tests::run_ms(&mut h, 300.0);
        // The check at start already went out: the test gives the answers.
        assert!(h.ui.state.update.checked.is_some());
        let release = br#"{"tag_name":"v99.0.0","html_url":"https://github.com/taublast/DrawnCPC/releases/tag/v99.0.0"}"#;
        h.ui.state.update.answer = Some(release.to_vec());
        crate::tests::run_ms(&mut h, 100.0);
        let card = h.ui.state.update.card;
        assert!(crate::tests::shown(&h, card), "no card for a newer release");
        assert_eq!(h.ui.focused(), Some(ControlId::from(h.ui.state.update.download)), "Download does not have the keyboard");
        crate::tests::shot(&mut h, "update_card");
        crate::tests::key(&mut h, "Escape");
        crate::tests::run_ms(&mut h, 100.0);
        assert!(!crate::tests::shown(&h, card), "Escape did not put it off");
        h.ui.state.update.answer = Some(release.to_vec());
        crate::tests::run_ms(&mut h, 100.0);
        assert!(!crate::tests::shown(&h, card), "the version put off came back");
        // The same release as this build: nothing to offer.
        let same = format!(r#"{{"tag_name":"v{}","html_url":"x"}}"#, env!("CARGO_PKG_VERSION"));
        h.ui.state.update.later = None;
        h.ui.state.update.answer = Some(same.into_bytes());
        crate::tests::run_ms(&mut h, 100.0);
        assert!(!crate::tests::shown(&h, card));
    }
}
