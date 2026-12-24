//! The big CPC archives as Software sources: the Internet Archive's CPC software library (its
//! search and metadata API) and CPC-Power (its pages, read as a browser shows them: one page for
//! each thing the user does, never a crawl). DrawnCPC only points at what they carry.

use crate::i18n::{n_, tr};
use crate::software::{Details, Dump, Entry, Remote};

// ---------------------------------------------------------------- the Internet Archive

/// Titles a search page of the Internet Archive gives (its most).
pub const ARCHIVE_PAGE: usize = 1000;

pub fn archive_search_url(page: usize) -> String {
    format!(
        "https://archive.org/advancedsearch.php?q=collection%3Asoftwarelibrary_cpc&fl%5B%5D=identifier&fl%5B%5D=title&sort%5B%5D=identifier+asc&rows={ARCHIVE_PAGE}&page={page}&output=json"
    )
}

pub fn archive_metadata_url(id: &str) -> String {
    format!("https://archive.org/metadata/{id}")
}

// ---------------------------------------------------------------- The browser's CORS helper

/// The CORS helper the browser build reads CPC-Power, Genesis8bit and pouet.net through (the
/// Worker in `cors-worker/`), its `/fetch` address set when the browser version is built
/// (DRAWNCPC_PROXY). Without it those sources stay desktop only. The desktop never needs it.
pub const PROXY: Option<&str> = if cfg!(target_os = "emscripten") { option_env!("DRAWNCPC_PROXY") } else { None };

/// The helper's store: a title's file kept the first time it came through the helper, by its id.
pub fn stored_url(id: &str) -> String {
    format!("{}?stored={}", PROXY.unwrap_or("https://cpc.drawnui.net/fetch"), percent(id))
}

/// A helper address that asks the helper to keep the file it brings, with its card.
#[cfg_attr(not(target_os = "emscripten"), allow(dead_code))]
pub fn with_card(address: &str, card: &str) -> String {
    match PROXY {
        Some(proxy) if !card.is_empty() && address.starts_with(proxy) => format!("{address}&card={}", percent(card)),
        _ => address.to_owned(),
    }
}

/// The sites the helper reads for the page (its allow-list holds the same).
const PROXIED: [&str; 4] = ["cpc-power.com", "genesis8bit.fr", "pouet.net", "scene.org"];

/// Whether the CPC-Power, Genesis8bit and pouet.net sources are offered: always on the desktop,
/// in the browser with the helper.
pub fn proxied_sources() -> bool {
    !cfg!(target_os = "emscripten") || PROXY.is_some()
}

fn proxied_host(url: &str) -> bool {
    let host = url.split("://").nth(1).and_then(|rest| rest.split(['/', '?', '#']).next()).unwrap_or("");
    PROXIED.iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

/// The address to read `url` at: in the browser, a site of the allow-list through the helper.
pub fn via(url: &str) -> String {
    match PROXY {
        Some(proxy) if proxied_host(url) => format!("{proxy}?url={}", percent(url)),
        _ => url.to_owned(),
    }
}

/// The address a title's file is downloaded from: in the browser, a host off the allow-list goes
/// through the helper too (pouet.net links to files on many sites that a page may not read
/// directly); archive.org lets a page read its files itself. The desktop reads every site itself.
#[cfg_attr(not(target_os = "emscripten"), allow(dead_code))]
pub fn via_file(url: &str) -> String {
    let host = url.split("://").nth(1).and_then(|rest| rest.split(['/', '?', '#']).next()).unwrap_or("");
    match PROXY {
        // Our own site (the kept titles) is the page's own: read directly.
        Some(proxy) if !proxied_host(url) && host != "archive.org" && !host.ends_with(".archive.org") && host != "cpc.drawnui.net" => format!("{proxy}?file=1&url={}", percent(url)),
        _ => via(url),
    }
}

/// A ZIP larger than this is not downloaded whole when its host serves parts of a file: only its
/// CPC files are (the browser's CORS helper does the same).
// The browser's helper reads big ZIPs itself (cors-worker).
#[cfg_attr(target_os = "emscripten", allow(dead_code))]
pub const WHOLE_ZIP_LIMIT: u64 = 16 << 20;

/// Whether a file in a ZIP is one DrawnCPC reads: a disk, a tape, a tune, or a ZIP holding them.
#[cfg_attr(target_os = "emscripten", allow(dead_code))]
fn cpc_name(name: &str) -> bool {
    let name = name.to_lowercase();
    [".dsk", ".cdt", ".tzx", ".ym", ".zip"].iter().any(|x| name.ends_with(x))
}

/// The CPC files of a ZIP of `size` bytes, read in parts (`part(from, to)`, both included): its
/// directory from its end, then those files, put together as a ZIP of their own (none: an empty
/// ZIP).
#[cfg_attr(target_os = "emscripten", allow(dead_code))]
pub fn cpc_files_of_zip(size: u64, mut part: impl FnMut(u64, u64) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
    let u16le = |b: &[u8], at: usize| b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize);
    let u32le = |b: &[u8], at: usize| b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    let bad = || tr("the ZIP's directory cannot be read").to_string();
    let tail_from = size.saturating_sub(65_557);
    let tail = part(tail_from, size - 1)?;
    let end = (0..tail.len().saturating_sub(21)).rev().find(|&i| u32le(&tail, i) == Some(0x0605_4b50)).ok_or_else(bad)?;
    let dir_size = u32le(&tail, end + 12).ok_or_else(bad)? as u64;
    let dir_at = u32le(&tail, end + 16).ok_or_else(bad)? as u64;
    let dir = if dir_at >= tail_from {
        tail.get((dir_at - tail_from) as usize..(dir_at - tail_from + dir_size) as usize).ok_or_else(bad)?.to_vec()
    } else {
        part(dir_at, dir_at + dir_size - 1)?
    };
    let (mut locals, mut centrals, mut total) = (Vec::<Vec<u8>>::new(), Vec::<Vec<u8>>::new(), 0u64);
    let mut at = 0;
    while u32le(&dir, at) == Some(0x0201_4b50) {
        let compressed = u32le(&dir, at + 20).ok_or_else(bad)? as u64;
        let name_length = u16le(&dir, at + 28).ok_or_else(bad)?;
        let length = 46 + name_length + u16le(&dir, at + 30).ok_or_else(bad)? + u16le(&dir, at + 32).ok_or_else(bad)?;
        let name = String::from_utf8_lossy(dir.get(at + 46..at + 46 + name_length).ok_or_else(bad)?).into_owned();
        if cpc_name(&name) && total + compressed <= WHOLE_ZIP_LIMIT {
            let offset = u32le(&dir, at + 42).ok_or_else(bad)? as u64;
            let head = part(offset, offset + 29)?;
            let data_at = 30 + u16le(&head, 26).ok_or_else(bad)? as u64 + u16le(&head, 28).ok_or_else(bad)? as u64;
            let mut central = dir.get(at..at + length).ok_or_else(bad)?.to_vec();
            let written = locals.iter().map(Vec::len).sum::<usize>() as u32;
            central[42..46].copy_from_slice(&written.to_le_bytes());
            locals.push(part(offset, offset + data_at + compressed - 1)?);
            centrals.push(central);
            total += compressed;
        }
        at += length;
    }
    let (written, central_size) = (locals.iter().map(Vec::len).sum::<usize>() as u32, centrals.iter().map(Vec::len).sum::<usize>() as u32);
    let mut zip: Vec<u8> = locals.concat();
    zip.extend(centrals.concat());
    zip.extend(b"PK\x05\x06\0\0\0\0");
    zip.extend((centrals.len() as u16).to_le_bytes());
    zip.extend((centrals.len() as u16).to_le_bytes());
    zip.extend(central_size.to_le_bytes());
    zip.extend(written.to_le_bytes());
    zip.extend([0, 0]);
    Ok(zip)
}

/// A title's file, on a thread: from the first address that answers; a ZIP over
/// `WHOLE_ZIP_LIMIT` from a host that serves parts of a file gives its CPC files only. Empty when
/// none answers.
#[cfg(not(target_os = "emscripten"))]
pub fn download_start(addresses: Vec<String>) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let get = |url: &str| -> Result<Vec<u8>, String> {
            let mut response = ureq::get(url).header("User-Agent", "Mozilla/5.0 DrawnCPC").call().map_err(|e| e.to_string())?;
            let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
            let size = header("content-length").parse::<u64>().unwrap_or(0);
            let zip = url.split(['?', '#']).next().unwrap_or("").to_lowercase().ends_with(".zip") || header("content-type").contains("zip");
            if size > WHOLE_ZIP_LIMIT && zip && header("accept-ranges") == "bytes" {
                drop(response);
                return cpc_files_of_zip(size, |from, to| {
                    let mut answer = ureq::get(url).header("User-Agent", "Mozilla/5.0 DrawnCPC").header("Range", &format!("bytes={from}-{to}")).call().map_err(|e| e.to_string())?;
                    if answer.status() != 206 {
                        return Err(tr("the site does not serve parts of the file").into());
                    }
                    answer.body_mut().with_config().limit(to - from + 1).read_to_vec().map_err(|e| e.to_string())
                });
            }
            response.body_mut().with_config().limit(1 << 30).read_to_vec().map_err(|e| e.to_string())
        };
        // A web page in place of the file (a site's "gone" page answered as 200) is no file.
        let bytes = addresses.iter().find_map(|url| get(url).ok().filter(|b| !b.is_empty() && !b.trim_ascii_start().starts_with(b"<"))).unwrap_or_default();
        let _ = tx.send(bytes);
    });
    rx
}

/// Through the helper: `url` read in a session (`cookie`), with a form sent (`form`).
#[cfg(target_os = "emscripten")]
fn via_session(url: &str, cookie: &str, form: Option<&str>) -> String {
    let proxy = PROXY.unwrap_or_default();
    let mut address = format!("{proxy}?url={}&cookie={}", percent(url), percent(cookie));
    if let Some(form) = form {
        address.push_str(&format!("&form={}", percent(form)));
    }
    address
}

/// Where its files are read from. A browser page reads them through archive.org's `cors` route:
/// the same files with the header that lets a page from another site read them.
#[cfg(not(target_os = "emscripten"))]
const ARCHIVE_FILES: &str = "https://archive.org/download";
#[cfg(target_os = "emscripten")]
const ARCHIVE_FILES: &str = "https://archive.org/cors";

pub fn archive_thumbnail(id: &str) -> String {
    if cfg!(target_os = "emscripten") { format!("{ARCHIVE_FILES}/{id}/__ia_thumb.jpg") } else { format!("https://archive.org/services/img/{id}") }
}

/// A search page: how many titles the collection holds, and this page's.
pub fn archive_list(json: &[u8]) -> Option<(usize, Vec<Entry>)> {
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;
    let response = value.get("response")?;
    let total = response.get("numFound")?.as_u64()? as usize;
    let entries = response
        .get("docs")?
        .as_array()?
        .iter()
        .filter_map(|doc| {
            let id = doc.get("identifier")?.as_str()?.to_owned();
            let full = doc.get("title").and_then(|t| t.as_str()).unwrap_or(&id).trim().to_owned();
            Some(archive_entry(id, &full))
        })
        .collect();
    Some((total, entries))
}

/// An item of the Internet Archive's library, from its identifier and its TOSEC title.
pub fn archive_entry(id: String, full_title: &str) -> Entry {
    let (title, year, author) = tosec(full_title);
    Entry {
        screenshot: archive_thumbnail(&id),
        page: format!("https://archive.org/details/{id}"),
        remote: Remote::Archive(id.clone()),
        details: Details::Wanted,
        full_title: full_title.to_owned(),
        id,
        title,
        year,
        author,
        ..Default::default()
    }
}

/// A title of CPC-Power, from what its search page shows.
pub fn cpc_power_entry(num: u32, title: String, year: Option<u32>, author: String, kind: String) -> Entry {
    Entry {
        id: format!("cpc-power-{num}"),
        title,
        year,
        author,
        kind,
        screenshot: cpc_power_screenshot(num, 2),
        page: cpc_power_detail_url(num),
        remote: Remote::CpcPower(num),
        details: Details::Wanted,
        ..Default::default()
    }
}

/// A TOSEC name, "Title (1986)(Publisher)[flags]": the title, the year, the publisher.
fn tosec(name: &str) -> (String, Option<u32>, String) {
    let Some(open) = name.find(" (") else { return (name.to_owned(), None, String::new()) };
    let title = name[..open].trim().to_owned();
    let groups: Vec<&str> = name[open..].split(['(', ')']).map(str::trim).filter(|g| !g.is_empty() && !g.starts_with('[')).collect();
    let year = groups.first().and_then(|g| g.get(..4)).and_then(|y| y.parse().ok());
    let author = groups.get(1).filter(|p| **p != "-").map(|p| p.to_string()).unwrap_or_default();
    (title, year, author)
}

/// An item's description as text: MobyGames' Description paragraph when the item carries it,
/// not the facts before it.
pub fn archive_description(html: &str) -> String {
    let text = html.split("<b>Description</b>").nth(1).unwrap_or(html);
    let text = text.split("From Mobygames").next().unwrap_or(text);
    html_text(text)
}

/// An item's metadata: its description, its emulator screenshot, its disk.
pub fn archive_details(id: &str, json: &[u8]) -> Option<(String, Option<String>, Option<String>)> {
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;
    // MobyGames' text when the item carries it: its Description paragraph, not the facts before.
    let description = value.pointer("/metadata/description").and_then(|d| d.as_str()).map(archive_description).unwrap_or_default();
    let files: Vec<&str> = value.get("files")?.as_array()?.iter().filter_map(|f| f.get("name")?.as_str()).collect();
    let url = |name: &str| format!("{ARCHIVE_FILES}/{id}/{}", percent(name));
    let screenshot = files.iter().find(|n| n.to_lowercase().ends_with("_screenshot.png")).map(|n| url(n));
    let disk = files
        .iter()
        .find(|n| n.to_lowercase().ends_with(".dsk"))
        .or_else(|| files.iter().find(|n| n.to_lowercase().ends_with(".zip")))
        .map(|n| url(n));
    Some((description, screenshot, disk))
}

// ---------------------------------------------------------------- CPC-Power

pub const CPC_POWER: &str = "https://www.cpc-power.com/";

/// Its database exported: every title as a line of CSV, in a text box of the page.
pub fn cpc_power_export_url() -> String {
    format!("{CPC_POWER}index.php?page=database&lettre=all&lemot=&r1=1&r2=1&r3=1&exporter=1")
}

pub fn cpc_power_detail_url(num: u32) -> String {
    format!("{CPC_POWER}index.php?page=detail&num={num}")
}

pub fn cpc_power_dumps_url(num: u32) -> String {
    format!("{CPC_POWER}index.php?page=detail&onglet=dumps&num={num}")
}

/// Screenshot `slot` of title `num` (1 is often the loading screen, 2 the game).
pub fn cpc_power_screenshot(num: u32, slot: u32) -> String {
    format!("{CPC_POWER}extra_lire_fichier.php?extra=cpcold&fiche={num}&slot={slot}&part=A&type=.png")
}

/// A page's text: UTF-8 (its title pages), else ISO-8859-1 (its search pages).
pub fn latin1(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|b| *b as char).collect(),
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let to = text[from..].find(end)? + from;
    Some(&text[from..to])
}

/// The titles of the database export: "ID;TITLE;YEAR;EDITOR;CATEGORY1;..." lines, the category
/// written "GAME -> Kind" (in French on the site).
pub fn cpc_power_export(html: &str) -> Vec<Entry> {
    let Some(csv) = between(html, "name=\"liste_exportation\">", "</textarea>") else { return Vec::new() };
    decode_entities(csv)
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.trim_end_matches('\r').split(';').collect();
            let num: u32 = fields.first()?.trim().parse().ok()?;
            let title = fields.get(1)?.trim().to_owned();
            let year = fields.get(2).and_then(|y| y.trim().parse::<u32>().ok()).filter(|y| *y > 1980);
            // "_Public_Domain_", "_PROTOTYPE_": the site's own labels, as words.
            let author = fields.get(3).map(|a| a.trim().trim_matches('_').replace('_', " ")).unwrap_or_default();
            let kind = match fields.get(4).map(|c| c.split(" -> ").next().unwrap_or("").trim()) {
                Some("JEU") => n_("Game"),
                Some("UTILITAIRE") => n_("Utility"),
                Some("DEMO") => n_("Demo"),
                Some("COMPILATION") => n_("Compilation"),
                Some("EDUCATIF") => n_("Educational"),
                Some("DIVERS") => n_("Misc"),
                _ => "",
            };
            Some(cpc_power_entry(num, title, year, author, kind.to_owned()))
        })
        .collect()
}

/// A title's page: its description (the site writes them in French).
pub fn cpc_power_description(html: &str) -> String {
    // Its own paragraph, after the "- DESCRIPTION -" heading: what follows it (scripts, a form)
    // is not the description.
    if let Some(at) = html.find("- DESCRIPTION -</div>") {
        let rest = &html[at..];
        if let Some(open) = rest.find("class=\"paragraphe\">").or_else(|| rest.find("class='paragraphe'>"))
            && let Some(close) = rest[open..].find("</div>")
        {
            let inner = &rest[open..open + close];
            let inner = &inner[inner.find('>').map_or(0, |i| i + 1)..];
            return html_text(&inner.replace("<br />", "\n").replace("<br>", "\n")).trim().to_owned();
        }
    }
    let text = html_text(&html.replace("<br />", "\n"));
    let Some(at) = text.find("- DESCRIPTION -") else { return String::new() };
    let rest = &text[at + "- DESCRIPTION -".len()..];
    let end = rest.find("\n- ").unwrap_or(rest.len());
    rest[..end].trim().to_owned()
}

/// A title's disks, from its dumps tab: each disk image's name and download keys.
pub fn cpc_power_dumps(num: u32, html: &str) -> Vec<Dump> {
    let mut dumps = Vec::new();
    for part in html.split("popup_download_part(").skip(1) {
        let Some((keys, rest)) = part.split_once(')') else { continue };
        let keys: Vec<u32> = keys.split(',').filter_map(|k| k.trim().parse().ok()).collect();
        let [fiche, slot, rank] = keys[..] else { continue };
        let name = rest.split("</a>").nth(1).and_then(|r| r.split("<br").next()).map(html_text).unwrap_or_default();
        let lower = name.to_lowercase();
        if fiche == num && (lower.ends_with(".dsk") || lower.ends_with(".cdt")) && !dumps.iter().any(|d: &Dump| d.name == name) {
            dumps.push(Dump { name, slot, rank });
        }
    }
    dumps
}

// ---------------------------------------------------------------- Genesis8bit

pub const GENESIS: &str = "https://www.genesis8bit.fr/frontend/";

/// Its file pages that hold CPC software, and what each holds (its "conversions" page holds PC
/// remakes, left out).
pub const GENESIS_PAGES: [(&str, &str); 8] = [
    ("gamefree", n_("Free game")),
    ("gamecal", n_("Ex-commercial game")),
    ("demos", n_("Demo")),
    ("zines", n_("Disk zine")),
    ("music", n_("Music")),
    ("graphic", n_("Graphics")),
    ("utility", n_("Utility")),
    ("programm", n_("Programming")),
];

pub fn genesis_page_url(page: &str) -> String {
    format!("{GENESIS}{page}.php")
}

/// The ZIP files a Genesis8bit page lists (a table: the file, then its English and French
/// description), each a title of `kind`.
pub fn genesis_list(html: &str, page: &str, kind: &str) -> Vec<Entry> {
    html.split("<tr>")
        .skip(1)
        .filter_map(|row| {
            let at = row.find("<a href=\"")? + 9;
            let href = &row[at..at + row[at..].find('"')?];
            if !href.to_lowercase().ends_with(".zip") {
                return None;
            }
            let file = href.rsplit('/').next()?.to_owned();
            let download = match href.strip_prefix("http://") {
                Some(rest) => format!("https://{rest}"),
                None if href.starts_with("https://") => href.to_owned(),
                None => format!("https://www.genesis8bit.fr{href}"),
            };
            let text = genesis_description(row);
            let (title, author) = genesis_title(&text, &file);
            Some(Entry {
                id: format!("genesis8bit-{page}-{}", file.to_lowercase()),
                title,
                year: genesis_year(&text),
                author,
                kind: kind.to_owned(),
                description: text,
                page: genesis_page_url(page),
                download,
                details: Details::Ready,
                ..Default::default()
            })
        })
        .collect()
}

/// A row's English description: its `<p lang="en">`, or the first paragraph of its `<pre>` (the
/// English one, the French follows); the French one when there is no English.
fn genesis_description(row: &str) -> String {
    let inner = |open: &str, close: &str| {
        let at = row.find(open)? + open.len();
        let end = row[at..].find(close)?;
        Some(&row[at..at + end])
    };
    let one_line = |html: &str| html_text(html).split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(en) = inner("<p lang=\"en\">", "</p>").map(one_line).filter(|t| !t.is_empty()) {
        return en;
    }
    if let Some(fr) = inner("<p lang=\"fr\">", "</p>").map(one_line).filter(|t| !t.is_empty()) {
        return fr;
    }
    // A <pre>, or the text of the last cell.
    let pre = inner("<pre>", "</pre>").or_else(|| row.rfind("<td>").map(|at| &row[at + 4..])).unwrap_or_default().replace('\r', "");
    let first = pre.split("\n\n").map(str::trim).find(|p| !p.is_empty()).unwrap_or_default();
    one_line(first)
}

/// The title (the description up to its first comma, without its "by ...") and the author (after
/// "by"); the file's name when the description starts with no name.
fn genesis_title(text: &str, file: &str) -> (String, String) {
    // Text that opens with ASCII art (a logo, a box drawn with ¦ and -): its first real words.
    let named = if text.starts_with(|c: char| c.is_alphanumeric() || c == '\'' || c == '"') { text } else { art_name(text).unwrap_or(text) };
    let first = named.split(", ").next().unwrap_or_default().trim().trim_matches(['\'', '"']);
    let (mut title, mut author) = match first.split_once(" by ") {
        Some((title, author)) => (title.trim().trim_matches(['\'', '"']).to_owned(), author.trim().to_owned()),
        None => (first.to_owned(), String::new()),
    };
    if author.is_empty()
        && let Some((_, after)) = text.split_once(" by ")
    {
        author = after.split(',').next().unwrap_or_default().trim().to_owned();
    }
    // "MadRam in july 1996", "Roudoudou for windows", "... 2 .DSK": only the name stays.
    for end in [" in ", " for ", ". ", " .DSK", " (c)"] {
        if let Some(at) = author.find(end) {
            author.truncate(at);
        }
    }
    let author = author.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ').to_owned();
    // A long run of words is a sentence, not a name.
    let author = if author.len() > 40 { String::new() } else { author };
    if title.chars().filter(|c| c.is_alphabetic()).count() < 2 {
        title = file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_uppercase();
    }
    (title, author)
}

/// The first run of real words in text drawn with ASCII art: two words of 3 letters or more, or
/// one of 5.
fn art_name(text: &str) -> Option<&str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || " .,'&()!:+-".contains(c)))
        .flat_map(|piece| piece.split("--"))
        .map(|piece| piece.trim_matches(|c: char| c == ' ' || c == '-' || c == '.' || c == ','))
        .find(|piece| {
            let words: Vec<&str> = piece.split(' ').filter(|w| w.chars().filter(char::is_ascii_alphabetic).count() >= 3).collect();
            words.len() >= 2 || words.first().is_some_and(|w| w.len() >= 5)
        })
}

/// The first year from 1984 (the CPC's) on in the text.
fn genesis_year(text: &str) -> Option<u32> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|w| w.len() == 4)
        .filter_map(|w| w.parse::<u32>().ok())
        .find(|y| (1984..=2030).contains(y))
}

// ---------------------------------------------------------------- pouet.net

/// Pouet's list of its weekly dumps of every prod.
pub const POUET_DUMPS: &str = "https://data.pouet.net/json.php";

/// The newest dump in the list: its date and the address of its prods (gzip).
/// Our helper's short list of pouet.net's CPC prods (`/fetch?pouet=cpc`, about 40 KB instead of
/// the 15 MB dump), on the desktop too.
pub fn pouet_cpc_url() -> String {
    format!("{}?pouet=cpc", PROXY.unwrap_or("https://cpc.drawnui.net/fetch"))
}

/// That list: the dump's date and its CPC prods.
pub fn pouet_cpc_list(json: &[u8]) -> Option<(String, Vec<PouetProd>)> {
    let date = serde_json::from_slice::<serde_json::Value>(json).ok()?.get("dump_date")?.as_str()?.to_owned();
    let prods = pouet_cpc_prods(json)?;
    (!prods.is_empty()).then_some((date, prods))
}

pub fn pouet_newest_dump(json: &[u8]) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;
    let dumps = value.get("dumps")?.as_object()?;
    dumps.iter().filter_map(|(date, d)| {
        let url = d.get("prods")?.get("url")?.as_str()?;
        url.ends_with(".gz").then(|| (date.clone(), url.to_owned()))
    }).max_by(|a, b| a.0.cmp(&b.0))
}

/// A prod as the dump has it: only what the list needs is read.
#[derive(serde::Deserialize)]
struct DumpProd {
    id: String,
    name: String,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(rename = "releaseDate", default)]
    release: Option<String>,
    #[serde(default)]
    download: Option<String>,
    #[serde(default)]
    screenshot: Option<String>,
    #[serde(default)]
    platforms: serde_json::Value,
    #[serde(default)]
    groups: serde_json::Value,
    #[serde(default)]
    party: serde_json::Value,
    #[serde(default)]
    party_compo_name: Option<String>,
    #[serde(default)]
    party_place: Option<serde_json::Value>,
    #[serde(default)]
    party_year: Option<serde_json::Value>,
}

#[derive(serde::Deserialize)]
struct PouetDump {
    prods: Vec<DumpProd>,
}

/// A prod for the CPC, as the list keeps it.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct PouetProd {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub year: Option<u32>,
    pub groups: String,
    pub about: String,
    pub screenshot: String,
    pub download: String,
}

/// The CPC's prods in the dump (`json`, unpacked): those for the Amstrad CPC (Plus-only ones need
/// hardware the emulator does not have).
pub fn pouet_cpc_prods(json: &[u8]) -> Option<Vec<PouetProd>> {
    let dump: PouetDump = serde_json::from_slice(json).ok()?;
    let text = |v: &serde_json::Value, key: &str| v.get(key).and_then(|s| s.as_str()).unwrap_or_default().to_owned();
    let number = |v: &Option<serde_json::Value>| match v {
        Some(serde_json::Value::String(s)) => s.parse::<u32>().ok(),
        Some(serde_json::Value::Number(n)) => n.as_u64().map(|n| n as u32),
        _ => None,
    };
    Some(
        dump.prods
            .into_iter()
            .filter(|p| match &p.platforms {
                serde_json::Value::Object(map) => map.values().any(|v| text(v, "name") == "Amstrad CPC"),
                _ => false,
            })
            .map(|p| {
                let groups = p.groups.as_array().map(|g| g.iter().map(|g| text(g, "name")).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" & ")).unwrap_or_default();
                let kind = pouet_kind(&p.kind);
                let release = p.release.clone().unwrap_or_default();
                let year = release.get(..4).and_then(|y| y.parse::<u32>().ok()).filter(|y| *y > 1980);
                let mut about = kind.clone();
                if !groups.is_empty() {
                    about += &format!(" by {groups}");
                }
                if !release.is_empty() && !release.starts_with("0000") {
                    about += &format!(", released {release}");
                }
                let party = text(&p.party, "name");
                if !party.is_empty() {
                    about += &format!(", at {party}");
                    if let Some(y) = number(&p.party_year) {
                        about += &format!(" {y}");
                    }
                    let compo = p.party_compo_name.clone().unwrap_or_default();
                    match (compo.is_empty(), number(&p.party_place)) {
                        (false, Some(place)) if place > 0 => about += &format!(" ({compo} compo, place {place})"),
                        (false, _) => about += &format!(" ({compo} compo)"),
                        (true, Some(place)) if place > 0 => about += &format!(" (place {place})"),
                        _ => {}
                    }
                }
                about.push('.');
                let screenshot = p.screenshot.unwrap_or_default().replacen("http://", "https://", 1);
                // A scene.org "view" page: its "get" address is the file.
                let download = p.download.unwrap_or_default().replacen("files.scene.org/view/", "files.scene.org/get/", 1);
                PouetProd { id: p.id, name: p.name, kind, year, groups, about, screenshot, download }
            })
            .collect(),
    )
}

/// Where a download is tried, in order: scene.org's files from its mirrors one by one (the one it
/// picks itself may not answer), anything else from its own address.
pub fn download_addresses(url: &str) -> Vec<String> {
    match url.split_once("files.scene.org/get/") {
        Some((_, path)) => ["de-https", "nl-https", "us-https"].iter().map(|m| format!("https://files.scene.org/get:{m}/{path}")).chain([url.to_owned()]).collect(),
        None => vec![url.to_owned()],
    }
}

/// Pouet's prod types as the cards show them.
fn pouet_kind(kind: &str) -> String {
    match kind {
        "demo" => n_("Demo").into(),
        "intro" => n_("Intro").into(),
        "diskmag" => n_("Diskmag").into(),
        "musicdisk" => n_("Music disk").into(),
        "game" => n_("Game").into(),
        "demotool" => n_("Tool").into(),
        "cracktro" => n_("Cracktro").into(),
        "slideshow" => n_("Slideshow").into(),
        "invitation" => n_("Invitation").into(),
        "procedural graphics" => n_("Graphics").into(),
        other => {
            let mut chars = other.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
        }
    }
}

/// A prod of pouet's list as a title of the catalogue.
pub fn pouet_entry(p: &PouetProd) -> Entry {
    Entry {
        id: format!("pouet-{}", p.id),
        title: p.name.clone(),
        year: p.year,
        author: p.groups.clone(),
        kind: p.kind.clone(),
        description: p.about.clone(),
        screenshot: p.screenshot.clone(),
        page: format!("https://www.pouet.net/prod.php?which={}", p.id),
        download: p.download.clone(),
        details: Details::Ready,
        ..Default::default()
    }
}

// ---------------------------------------------------------------- text

/// Text of an HTML fragment: tags out, entities decoded, blank runs folded.
pub fn html_text(html: &str) -> String {
    // Scripts and styles are code, not text.
    let mut html = html.to_owned();
    for tag in ["script", "style"] {
        while let Some(start) = html.to_lowercase().find(&format!("<{tag}")) {
            let end = html.to_lowercase()[start..].find(&format!("</{tag}>")).map_or(html.len(), |e| start + e + tag.len() + 3);
            html.replace_range(start..end, " ");
        }
    }
    let html = html.as_str();
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    let text = decode_entities(&text);
    text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

const LATIN1_NAMES: [&str; 96] = [
    "nbsp", "iexcl", "cent", "pound", "curren", "yen", "brvbar", "sect", "uml", "copy", "ordf", "laquo", "not", "shy", "reg", "macr",
    "deg", "plusmn", "sup2", "sup3", "acute", "micro", "para", "middot", "cedil", "sup1", "ordm", "raquo", "frac14", "frac12", "frac34", "iquest",
    "Agrave", "Aacute", "Acirc", "Atilde", "Auml", "Aring", "AElig", "Ccedil", "Egrave", "Eacute", "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml",
    "ETH", "Ntilde", "Ograve", "Oacute", "Ocirc", "Otilde", "Ouml", "times", "Oslash", "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute", "THORN", "szlig",
    "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil", "egrave", "eacute", "ecirc", "euml", "igrave", "iacute", "icirc", "iuml",
    "eth", "ntilde", "ograve", "oacute", "ocirc", "otilde", "ouml", "divide", "oslash", "ugrave", "uacute", "ucirc", "uuml", "yacute", "thorn", "yuml",
];

fn decode_entities(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let Some(end) = rest[..rest.len().min(10)].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            // A space, as the rest of the text has.
            "nbsp" => Some(' '),
            "hellip" => Some('…'),
            "lsquo" => Some('‘'),
            "rsquo" => Some('’'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "bull" => Some('•'),
            "euro" => Some('€'),
            "trade" => Some('™'),
            _ => match name.strip_prefix('#') {
                Some(number) => match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => number.parse::<u32>().ok(),
                }
                .and_then(char::from_u32),
                // The Latin-1 names of HTML 4, in the order of their characters from 160 on.
                None => LATIN1_NAMES.iter().position(|n| *n == name).and_then(|i| char::from_u32(160 + i as u32)),
            },
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn percent(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

// ---------------------------------------------------------------- CPC-Power's download check

/// What the download check of CPC-Power answers.
pub enum Check {
    /// Its two pictures: the letters with their positions, and the order to type them in.
    Pictures { cookie: String, letters: Vec<u8>, order: Vec<u8> },
    /// The letters were right: the ZIP with the disk.
    Disk(Vec<u8>),
    /// The letters were wrong.
    Wrong,
    Failed(String),
}

#[cfg(not(target_os = "emscripten"))]
fn agent_get(url: &str, cookie: Option<&str>) -> Result<(Option<String>, Vec<u8>), String> {
    let mut request = ureq::get(url).header("User-Agent", "Mozilla/5.0 DrawnCPC").header("Accept-Language", "en");
    if let Some(cookie) = cookie {
        request = request.header("Cookie", cookie);
    }
    let mut response = request.call().map_err(|e| e.to_string())?;
    let cookie = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with("PHPSESSID="))
        .and_then(|v| v.split(';').next())
        .map(str::to_owned);
    let body = response.body_mut().with_config().limit(16 << 20).read_to_vec().map_err(|e| e.to_string())?;
    Ok((cookie, body))
}

/// Opens the download check of disk `dump` of title `num`, on a thread.
#[cfg(not(target_os = "emscripten"))]
pub fn check_start(_cx: &mut drawnui::prelude::Cx, num: u32, dump: &Dump) -> std::sync::mpsc::Receiver<Check> {
    let (tx, rx) = std::sync::mpsc::channel();
    let url = format!("{CPC_POWER}extraZipDownloadPart.php?fiche={num}&slot={}&rang={}", dump.slot, dump.rank);
    std::thread::spawn(move || {
        let run = || -> Result<Check, String> {
            let (cookie, _) = agent_get(&url, None)?;
            let cookie = cookie.ok_or(tr("the site gave no session"))?;
            let (_, letters) = agent_get(&format!("{CPC_POWER}captchaImgCode.php"), Some(&cookie))?;
            let (_, order) = agent_get(&format!("{CPC_POWER}captchaImgOrdre.php"), Some(&cookie))?;
            Ok(Check::Pictures { cookie, letters, order })
        };
        let _ = tx.send(run().unwrap_or_else(Check::Failed));
    });
    rx
}

/// What the site answers to the letters: the file (a DSK, or a ZIP holding one), a page that
/// starts the download in a few seconds, or the check again (the letters were wrong).
#[derive(Debug, PartialEq)]
pub enum CheckReply {
    File,
    StartsSoon,
    Wrong,
}

pub fn check_reply(body: &[u8]) -> CheckReply {
    if body.starts_with(b"PK") || body.starts_with(b"MV - CPC") || body.starts_with(b"EXTENDED") || body.starts_with(b"ZXTape!") {
        return CheckReply::File;
    }
    if String::from_utf8_lossy(body).contains("DOWNLOAD start") {
        return CheckReply::StartsSoon;
    }
    CheckReply::Wrong
}

/// Sends the letters typed for the download check, on a thread. Right letters answer with a page
/// that refreshes after 5 seconds, as a browser would; the same address asked again in the
/// checked session gives the file.
#[cfg(not(target_os = "emscripten"))]
pub fn check_answer(_cx: &mut drawnui::prelude::Cx, cookie: String, letters: String, _card: String) -> std::sync::mpsc::Receiver<Check> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let run = || -> Result<Check, String> {
            let url = format!("{CPC_POWER}extraZipDownloadPart.php?test=1");
            let mut response = ureq::post(&url)
                .header("User-Agent", "Mozilla/5.0 DrawnCPC")
                .header("Accept-Language", "en")
                .header("Cookie", &cookie)
                .send_form([("visualkey", letters.as_str())])
                .map_err(|e| e.to_string())?;
            let mut body = response.body_mut().with_config().limit(16 << 20).read_to_vec().map_err(|e| e.to_string())?;
            if check_reply(&body) == CheckReply::StartsSoon {
                std::thread::sleep(std::time::Duration::from_secs(5));
                body = agent_get(&url, Some(&cookie))?.1;
            }
            Ok(match check_reply(&body) {
                CheckReply::File => Check::Disk(body),
                CheckReply::StartsSoon => Check::Failed(tr("the site did not start the download").into()),
                CheckReply::Wrong => Check::Wrong,
            })
        };
        let _ = tx.send(run().unwrap_or_else(Check::Failed));
    });
    rx
}

/// The browser: the download check through the CORS helper, the same steps as on the desktop
/// (the helper waits the 5 seconds the site asks for after the letters).
#[cfg(target_os = "emscripten")]
pub fn check_start(cx: &mut drawnui::prelude::Cx, num: u32, dump: &Dump) -> std::sync::mpsc::Receiver<Check> {
    let (tx, rx) = std::sync::mpsc::channel();
    let Some(proxy) = PROXY else {
        let _ = tx.send(Check::Failed(tr("this browser version has no CORS helper").into()));
        return rx;
    };
    let url = format!("{CPC_POWER}extraZipDownloadPart.php?fiche={num}&slot={}&rang={}", dump.slot, dump.rank);
    cx.fetch_bytes(&format!("{proxy}?want=cookie&url={}", percent(&url)), move |cx, json| {
        let cookie = serde_json::from_slice::<serde_json::Value>(&json)
            .ok()
            .and_then(|v| v.get("cookie")?.as_str().map(str::to_owned))
            .filter(|c| !c.is_empty());
        let Some(cookie) = cookie else {
            let _ = tx.send(Check::Failed(tr("the site gave no session").into()));
            return;
        };
        let letters_at = via_session(&format!("{CPC_POWER}captchaImgCode.php"), &cookie, None);
        let order_at = via_session(&format!("{CPC_POWER}captchaImgOrdre.php"), &cookie, None);
        cx.fetch_bytes(&letters_at, move |cx, letters| {
            cx.fetch_bytes(&order_at, move |_cx, order| {
                let _ = tx.send(Check::Pictures { cookie, letters, order });
            });
        });
    });
    rx
}

#[cfg(target_os = "emscripten")]
pub fn check_answer(cx: &mut drawnui::prelude::Cx, cookie: String, letters: String, card: String) -> std::sync::mpsc::Receiver<Check> {
    let (tx, rx) = std::sync::mpsc::channel();
    let url = format!("{CPC_POWER}extraZipDownloadPart.php?test=1");
    let form = format!("visualkey={}", percent(&letters));
    cx.fetch_bytes(&with_card(&via_session(&url, &cookie, Some(&form)), &card), move |_cx, body| {
        let _ = tx.send(match check_reply(&body) {
            _ if body.is_empty() => Check::Failed(tr("no answer from cpc-power.com").into()),
            CheckReply::File => Check::Disk(body),
            CheckReply::StartsSoon => Check::Failed(tr("the site did not start the download").into()),
            CheckReply::Wrong => Check::Wrong,
        });
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_zip_read_in_parts_gives_only_its_cpc_files() {
        let zip = crate::zip::stored(&[("video.mp4", &[7u8; 5000]), ("game.dsk", b"MV - CPC disk"), ("readme.txt", b"hi"), ("tape.cdt", b"ZXTape!")]);
        let mut parts = 0;
        let small = cpc_files_of_zip(zip.len() as u64, |from, to| {
            parts += 1;
            Ok(zip[from as usize..=to as usize].to_vec())
        })
        .unwrap();
        assert_eq!(crate::zip::names(&small).unwrap(), ["game.dsk", "tape.cdt"]);
        assert_eq!(crate::zip::read(&small, "game.dsk").unwrap(), b"MV - CPC disk");
        assert_eq!(crate::zip::read(&small, "tape.cdt").unwrap(), b"ZXTape!");
        assert!(small.len() < 1000, "the video came along: {} bytes", small.len());
        // Its end, then a header and the file for each.
        assert_eq!(parts, 5);
        // None: an empty ZIP.
        let none = crate::zip::stored(&[("video.mp4", &[7u8; 100])]);
        let empty = cpc_files_of_zip(none.len() as u64, |from, to| Ok(none[from as usize..=to as usize].to_vec())).unwrap();
        assert_eq!(crate::zip::names(&empty).unwrap(), Vec::<String>::new());
    }

    /// GENESIS_PAGES_DIR=<folder with the pages saved as <page>.html>: every page reads, each row
    /// with a title and a download.
    /// POUET_DUMP=<a prods dump, .json.gz>: the CPC's prods, and how long reading takes.
    #[test]
    fn pouet_real_dump() {
        let Ok(path) = std::env::var("POUET_DUMP") else { return };
        let started = std::time::Instant::now();
        let json = crate::zip::gunzip(&std::fs::read(path).unwrap()).unwrap();
        let prods = pouet_cpc_prods(&json).unwrap();
        eprintln!("POUET {} CPC prods in {:?}; {:?}", prods.len(), started.elapsed(), prods.iter().take(3).map(|p| (&p.name, &p.kind, &p.groups, &p.download)).collect::<Vec<_>>());
        assert!(prods.len() > 500);
    }

    #[test]
    fn the_short_pouet_list_reads() {
        let json = br#"{"dump_date":"20261209","prods":[{"id":"555","name":"What A Cool Week-End!","type":"demo","releaseDate":"2000-09-15","download":"https://files.scene.org/x.dsk","screenshot":"","platforms":{"78":{"name":"Amstrad CPC"}},"groups":[{"name":"benediction"}],"party":null}]}"#;
        let (date, prods) = pouet_cpc_list(json).unwrap();
        assert_eq!((date.as_str(), prods.len(), prods[0].name.as_str()), ("20261209", 1, "What A Cool Week-End!"));
        assert!(pouet_cpc_list(b"pouet.net did not answer").is_none());
        assert!(pouet_cpc_list(br#"{"dump_date":"20261209","prods":[]}"#).is_none());
    }

    #[test]
    fn pouet_dump_gives_the_cpc_prods() {
        let dumps = br#"{"dumps":{"20261111":{"prods":{"url":"https://x/old.json.xz"}},"20261118":{"prods":{"url":"https://x/new.json.gz"}},"20261104":{"prods":{"url":"https://x/older.json.gz"}}}}"#;
        assert_eq!(pouet_newest_dump(dumps), Some(("20261118".into(), "https://x/new.json.gz".into())));
        let json = br#"{"dump_date":"x","prods":[
            {"id":"555","name":"What A Cool Week-End!","type":"demo","releaseDate":"2000-09-15","download":"https://files.scene.org/view/demos/x.dsk","screenshot":"http://content.pouet.net/s/555.png","platforms":{"78":{"name":"Amstrad CPC"}},"groups":[{"name":"benediction"}],"party":{"name":"aRTS"},"party_compo_name":"oldskool demo","party_place":"1","party_year":"1998"},
            {"id":"9","name":"Plus only","type":"demo","platforms":{"79":{"name":"Amstrad Plus"}},"groups":[]},
            {"id":"10","name":"C64 thing","type":"intro","platforms":{"1":{"name":"Commodore 64"}},"groups":[]},
            {"id":"11","name":"No platform","type":"intro","platforms":[],"groups":[]}
        ]}"#;
        let prods = pouet_cpc_prods(json).unwrap();
        assert_eq!(prods.len(), 1, "the CPC's only");
        let e = pouet_entry(&prods[0]);
        assert_eq!((e.title.as_str(), e.author.as_str(), e.kind.as_str(), e.year), ("What A Cool Week-End!", "benediction", "Demo", Some(2000)));
        assert_eq!(e.description, "Demo by benediction, released 2000-09-15, at aRTS 1998 (oldskool demo compo, place 1).");
        assert_eq!(e.download, "https://files.scene.org/get/demos/x.dsk");
        assert_eq!(download_addresses(&e.download)[0], "https://files.scene.org/get:de-https/demos/x.dsk");
        assert_eq!(download_addresses(&e.download).len(), 4, "three mirrors, then scene.org's pick");
        assert_eq!(download_addresses("https://x.org/a.zip"), ["https://x.org/a.zip"]);
        assert_eq!(e.screenshot, "https://content.pouet.net/s/555.png");
        assert_eq!(e.page, "https://www.pouet.net/prod.php?which=555");
    }

    #[test]
    fn genesis8bit_real_pages() {
        let Ok(dir) = std::env::var("GENESIS_PAGES_DIR") else { return };
        for (page, kind) in GENESIS_PAGES {
            let Ok(bytes) = std::fs::read(format!("{dir}/{page}.html")) else { continue };
            let list = genesis_list(&latin1(&bytes), page, kind);
            assert!(!list.is_empty(), "{page}");
            assert!(list.iter().all(|e| !e.title.is_empty() && e.download.ends_with(".zip") || e.download.ends_with(".ZIP")));
            let no_author = list.iter().filter(|e| e.author.is_empty()).count();
            let no_year = list.iter().filter(|e| e.year.is_none()).count();
            eprintln!("GEN {page}: {} titles, {no_author} without author, {no_year} without year; {:?}", list.len(), list.iter().take(4).map(|e| (&e.title, &e.author, e.year)).collect::<Vec<_>>());
        }
    }

    #[test]
    fn genesis8bit_pages_give_their_zips_with_title_author_and_year() {
        let sizes = "<tr><th>Name</th></tr>\n<tr><td><a href=\"http://www.genesis8bit.fr/frontend/demos/1stdemo.zip\">1stdemo.zip</a></td><td>45244</td><td>11-18-98</td><td>\n<pre>1st demo by Keule, a german Amstrad CPC demo\nin february 1989, 1 .DSK\n\n1st demo, une d&eacute;mo Amstrad CPC allemande en\nf&eacute;vrier 1989, 1 .DSK\n</pre></td></tr>\n<tr><td><a href=\"http://www.genesis8bit.fr/frontend/demos/x.lzh\">x.lzh</a></td><td>1</td><td>01-01-99</td><td><pre>Packed</pre></td></tr>";
        let list = genesis_list(sizes, "demos", "Demo");
        assert_eq!(list.len(), 1, "the LZH archive is left out");
        let demo = &list[0];
        assert_eq!((demo.title.as_str(), demo.author.as_str(), demo.year), ("1st demo", "Keule", Some(1989)));
        assert_eq!(demo.description, "1st demo by Keule, a german Amstrad CPC demo in february 1989, 1 .DSK");
        assert_eq!(demo.download, "https://www.genesis8bit.fr/frontend/demos/1stdemo.zip");
        assert_eq!((demo.id.as_str(), demo.kind.as_str()), ("genesis8bit-demos-1stdemo.zip", "Demo"));
        let paragraphs = "<tr><td><a href=\"/frontend/music/acidmus2.zip\">acidmus2.zip</a></td><td><p lang=\"en\">Acid Music Box 2, by Eliot, Tharghan,Greg, 16 Amstrad CPC tunes, 1995</p> <p lang=\"fr\">Acid Music Box 2</p></td> </tr><tr><td><a href=\"/frontend/gamecal/16308.zip\">16308.zip</a></td><td><p lang=\"en\"></p> <p lang=\"fr\">The Radical Collection volume 2, two more<br>ex-commercial games</p></td></tr><tr><td><a href=\"/frontend/demos/202122.zip\">202122.zip</a></td><td><p lang=\"en\">20, 21, 22 fevrier 1999, a french demo by Eliot</p></td></tr>";
        let list = genesis_list(paragraphs, "music", "Music");
        assert_eq!((list[0].title.as_str(), list[0].author.as_str(), list[0].year), ("Acid Music Box 2", "Eliot", Some(1995)));
        assert_eq!(list[0].download, "https://www.genesis8bit.fr/frontend/music/acidmus2.zip");
        assert_eq!(list[1].title, "The Radical Collection volume 2", "the French text when the English is empty");
        assert_eq!((list[2].title.as_str(), list[2].author.as_str()), ("202122", "Eliot"), "no name at the start: the file's");
        let art = |text: &str| genesis_title(text, "x.zip").0;
        assert_eq!(art(r"_____ / ___/ \__// -------- ¦ Coders Paradise issue 1 ¦ ¦ by Steve of Wizcat ¦"), "Coders Paradise issue 1");
        assert_eq!(art("--?- ? ¦ ¦ ?-- ¦ -- ¦ Tribal Mag issue 1 ¦ INTERNATIONAL DISCMAG"), "Tribal Mag issue 1");
        assert_eq!(art("???? XMAS Demo ????"), "XMAS Demo");
        assert_eq!(art("--== Asm intro 1 ==-- Amstrad CPC+ only 128Kb by Roudoudou"), "Asm intro 1");
        assert_eq!(art("-* GET IT ->\"POPTBALLS\" *- - >SHAREWARE RELEASE<"), "POPTBALLS");
        assert_eq!(art("'The last demo' by Fefesse and Cadet"), "The last demo");
        assert_eq!(decode_entities("&brvbar; &Eacute;t&eacute; &#233; &#xE9; &hellip; &bogus;"), "¦ Été é é … &bogus;");
    }

    #[test]
    fn tosec_names_read_as_title_year_publisher() {
        assert_eq!(tosec("Boulder Dash III (1986)(Prism Leisure)"), ("Boulder Dash III".into(), Some(1986), "Prism Leisure".into()));
        assert_eq!(tosec("Boulder Crash (19xx)( )"), ("Boulder Crash".into(), None, String::new()));
        assert_eq!(tosec("Maxidos v1.3 (19xx)(Nemesis)"), ("Maxidos v1.3".into(), None, "Nemesis".into()));
        assert_eq!(tosec("Ramdos (1988)(KDS Electronics)[cr X]"), ("Ramdos".into(), Some(1988), "KDS Electronics".into()));
    }

    #[test]
    fn archive_search_and_details_read() {
        let page = br#"{"response":{"numFound":3808,"docs":[{"identifier":"Boulder_Dash_III_1986_Prism_Leisure","title":"Boulder Dash III (1986)(Prism Leisure)"}]}}"#;
        let (total, list) = archive_list(page).unwrap();
        assert_eq!((total, list.len(), list[0].title.as_str(), list[0].year), (3808, 1, "Boulder Dash III", Some(1986)));
        let meta = br#"{"metadata":{"description":"<p><b>Description</b></p><p>Rockford digs &amp; runs.</p>"},"files":[{"name":"Boulder Dash III.dsk"},{"name":"x_screenshot.png"},{"name":"__ia_thumb.jpg"}]}"#;
        let (text, shot, disk) = archive_details("id1", meta).unwrap();
        assert_eq!(text, "Rockford digs & runs.");
        assert_eq!(shot.as_deref(), Some("https://archive.org/download/id1/x_screenshot.png"));
        assert_eq!(disk.as_deref(), Some("https://archive.org/download/id1/Boulder%20Dash%20III.dsk"));
    }

    #[test]
    fn cpc_power_pages_read() {
        // As its database export writes the list.
        let export = "<textarea class=\"texteareadmin\" name=\"liste_exportation\">ID;TITLE;YEAR;EDITOR;CATEGORY1;CATEGORY2;CATEGORY3;CATEGORY4;CATEGORY5;TYPEINS\r\n460;Boulder Dash;1985;Mirrorsoft;JEU -> R&eacute;flexion;-;-;-;-;NO\r\n10483;#PIRATE v7.6;19??;_Public_Domain_;COMPILATION -> Non Officielle;-;-;-;-;NO\r\n</textarea>";
        let list = cpc_power_export(export);
        assert_eq!(list.len(), 2);
        let e = &list[0];
        assert_eq!((e.title.as_str(), e.year, e.author.as_str(), e.kind.as_str()), ("Boulder Dash", Some(1985), "Mirrorsoft", "Game"));
        assert_eq!(e.remote, Remote::CpcPower(460));
        assert_eq!((list[1].year, list[1].author.as_str(), list[1].kind.as_str()), (None, "Public Domain", "Compilation"));
        let detail = "<b>- DESCRIPTION -</b><br />Vous incarnez un b&eacute;ret vert.<br />- DIVERS -<br />x";
        assert_eq!(cpc_power_description(detail), "Vous incarnez un béret vert.");
        // The page as it is now: the description in its own paragraph, a script after it.
        let detail = "<div class='soustitre'>- DESCRIPTION -</div><div class=\"paragraphe\">#PIRATE est une Compilation<br />de Logiciels Divers...</div><p>x</p><script type=\"text/javascript\">var origL=384; function ZoomOui(monID) {}</script>";
        assert_eq!(cpc_power_description(detail), "#PIRATE est une Compilation\nde Logiciels Divers...");
        assert_eq!(html_text("a<script>var x = 1;</script>b<style>p {}</style>c"), "a b c");
        // The download check's answers.
        assert_eq!(check_reply(b"EXTENDED CPC DSK File\r\nDisk-Info\r\n"), CheckReply::File);
        assert_eq!(check_reply(b"PK\x03\x04"), CheckReply::File);
        assert_eq!(check_reply(b"ZXTape!\x1a\x01\x14"), CheckReply::File);
        // Which sites the browser reads through its CORS helper.
        assert!(proxied_host("https://www.cpc-power.com/index.php?page=detail"));
        assert!(proxied_host("https://files.scene.org/get/x.zip"));
        assert!(proxied_host("http://data.pouet.net/json.php"));
        assert!(!proxied_host("https://archive.org/cors/x/y.dsk"));
        assert!(!proxied_host("https://evil.com/?u=cpc-power.com"));
        assert_eq!(via("https://www.cpc-power.com/"), "https://www.cpc-power.com/", "the desktop reads the sites itself");
        assert_eq!(check_reply(b"<html><head><meta http-equiv=\"refresh\" content=\"5\"></head><body>DOWNLOAD start in 5 seconds</body></html>"), CheckReply::StartsSoon);
        assert_eq!(check_reply(b"<form name=\"fuckspam\"><input name=\"visualkey\" /></form>"), CheckReply::Wrong);
        let dumps = "<a href=\"#\" onClick=\"popup_download_part(1009,10,0);return false;\"><img /></a> Green Beret (UK) (1986) [Original].dsk<br /> <a onClick=\"popup_download_part(1009,20,0);return false;\"><img /></a> Green Beret (Face A).cdt<br />";
        let list = cpc_power_dumps(1009, dumps);
        assert_eq!(list.len(), 2, "its disks and its tapes");
        assert_eq!((list[0].name.as_str(), list[0].slot, list[0].rank), ("Green Beret (UK) (1986) [Original].dsk", 10, 0));
        assert!(!list[0].is_tape());
        assert_eq!((list[1].name.as_str(), list[1].slot, list[1].rank), ("Green Beret (Face A).cdt", 20, 0));
        assert!(list[1].is_tape());
    }
}

#[cfg(test)]
mod real_pages {
    /// DRAWNCPC_REMOTE_PAGES=<folder with cpcexport.html, cpcd.html, cpcdumps.html, iam.json, ia1.json
    /// saved from the sites>: what the parsers read from the real pages (a check by eye).
    #[test]
    fn real_pages() {
        let Ok(folder) = std::env::var("DRAWNCPC_REMOTE_PAGES") else { return };
        let read = |name: &str| std::fs::read(format!("{folder}/{name}")).unwrap();
        let list = super::cpc_power_export(&super::latin1(&read("cpcexport.html")));
        eprintln!("EXPORT {} titles: {:?}", list.len(), list.iter().take(5).map(|e| (&e.title, e.year, &e.author, &e.kind)).collect::<Vec<_>>());
        eprintln!("DESCRIPTION {:?}", super::cpc_power_description(&super::latin1(&read("cpcd.html"))));
        eprintln!("DUMPS {:?}", super::cpc_power_dumps(1009, &super::latin1(&read("cpcdumps.html"))));
        eprintln!("ARCHIVE {:?}", super::archive_list(&read("ia1.json")).map(|(n, l)| (n, l.into_iter().map(|e| (e.title, e.year, e.author)).collect::<Vec<_>>())));
        eprintln!("ITEM {:?}", super::archive_details("Boulder_Dash_III_1986_Prism_Leisure", &read("iam.json")).map(|(d, s, k)| (d.chars().take(160).collect::<String>(), s, k)));
    }
}

#[cfg(all(test, not(target_os = "emscripten")))]
mod live {
    /// DRAWNCPC_LIVE=1: a 667 MB ZIP holding no CPC file comes as an empty ZIP, read in parts; a
    /// small one comes whole.
    #[test]
    fn a_large_zip_is_read_in_parts() {
        if std::env::var("DRAWNCPC_LIVE").is_err() {
            return;
        }
        let get = |url: &str| super::download_start(vec![url.to_owned()]).recv().unwrap();
        let large = get("https://ftp.untergrund.net/users/raft/cpc_prods/Amstair/amstair_TRSi.zip");
        assert_eq!(crate::zip::names(&large).unwrap(), Vec::<String>::new());
        let small = get("https://ftp.untergrund.net/users/optimus/cpcarchive/demos/2002/croc.zip");
        assert_eq!(crate::zip::names(&small).unwrap(), ["CrocoChanel.dsk"]);
    }

    /// DRAWNCPC_LIVE=1: one request to each archive, read by the parsers (needs the network).
    #[test]
    fn live() {
        if std::env::var("DRAWNCPC_LIVE").is_err() {
            return;
        }
        let get = |url: &str| ureq::get(url).header("User-Agent", "Mozilla/5.0 DrawnCPC").call().unwrap().body_mut().with_config().limit(32 << 20).read_to_vec().unwrap();
        let (total, list) = super::archive_list(&get(&super::archive_search_url(1))).unwrap();
        eprintln!("LIVE archive: {total} titles, first page {} ({:?} ...)", list.len(), list.iter().take(3).map(|e| &e.title).collect::<Vec<_>>());
        std::thread::sleep(std::time::Duration::from_secs(3));
        let list = super::cpc_power_export(&super::latin1(&get(&super::cpc_power_export_url())));
        eprintln!("LIVE cpc-power: {} titles", list.len());
    }
}
