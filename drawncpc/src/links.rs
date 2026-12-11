//! The site's `/links` catalog: every title of the four sources as static pages, A to Z, each with
//! what the app's title page shows (year, author, kind, description), a link to its source and a
//! Play link that opens it in DrawnCPC. The disks stay at their sources. Built on the desktop with
//! `cargo run --release --features links --bin links -- <cache folder> <web folder>`; the pages go
//! to `<web folder>/links` and its sitemap to `<web folder>/links/sitemap.xml` (robots.txt names it).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::remote;
use crate::software::{Entry, Kind};

/// Titles on one page.
const PAGE_SIZE: usize = 200;
/// A description longer than this is cut at a word.
const DESCRIPTION_CHARS: usize = 420;
const SITE: &str = "https://cpc.drawnui.net";

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(cache), Some(web)) = (args.get(1), args.get(2)) else {
        eprintln!("links <cache folder> <web folder>");
        std::process::exit(2);
    };
    let cache = PathBuf::from(cache);
    let _ = std::fs::create_dir_all(&cache);
    let mut titles: Vec<(Kind, Entry)> = Vec::new();
    titles.extend(archive(&cache).into_iter().map(|e| (Kind::Archive, e)));
    titles.extend(cpc_power(&cache).into_iter().map(|e| (Kind::CpcPower, e)));
    titles.extend(genesis(&cache).into_iter().map(|e| (Kind::Genesis, e)));
    titles.extend(pouet(&cache).into_iter().map(|e| (Kind::Pouet, e)));
    let pages = write_pages(&mut titles, &Path::new(web).join("links"));
    eprintln!("{} titles, {pages} pages", titles.len());
}

/// `url`'s body, kept in `cache/<name>` so a second run reads the file.
fn cached(cache: &Path, name: &str, url: &str) -> Option<Vec<u8>> {
    let file = cache.join(name);
    if let Ok(bytes) = std::fs::read(&file) {
        return Some(bytes);
    }
    let mut response = match ureq::get(url).header("User-Agent", "DrawnCPC links builder (https://cpc.drawnui.net)").call() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{url}: {e}");
            return None;
        }
    };
    let bytes = response.body_mut().with_config().limit(256 << 20).read_to_vec().ok()?;
    let _ = std::fs::write(&file, &bytes);
    Some(bytes)
}

/// The Internet Archive's library with each item's description: its search answers with them,
/// a thousand titles a request.
fn archive(cache: &Path) -> Vec<Entry> {
    let mut entries = Vec::new();
    for page in 1.. {
        let url = remote::archive_search_url(page).replace("&fl%5B%5D=title", "&fl%5B%5D=title&fl%5B%5D=description");
        let Some(json) = cached(cache, &format!("archive-{page}.json"), &url) else { break };
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&json) else { break };
        let total = value.pointer("/response/numFound").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
        let docs = value.pointer("/response/docs").and_then(|d| d.as_array()).cloned().unwrap_or_default();
        let done = docs.is_empty() || page * remote::ARCHIVE_PAGE >= total;
        for doc in docs {
            let Some(id) = doc.get("identifier").and_then(|i| i.as_str()) else { continue };
            let title = doc.get("title").and_then(|t| t.as_str()).unwrap_or(id).trim();
            let mut entry = remote::archive_entry(id.to_owned(), title);
            // One string, or a list of them.
            let description = match doc.get("description") {
                Some(serde_json::Value::String(d)) => d.clone(),
                Some(serde_json::Value::Array(list)) => list.iter().filter_map(|d| d.as_str()).collect::<Vec<_>>().join("\n"),
                _ => String::new(),
            };
            entry.description = archive_text(&description);
            entries.push(entry);
        }
        if done {
            break;
        }
    }
    entries
}

/// The search gives descriptions as plain text: MobyGames' facts, then "Description" and the
/// text the app shows. Only that text is kept.
fn archive_text(text: &str) -> String {
    let text = remote::archive_description(text);
    let text = text.split_once(" Description ").map_or(text.as_str(), |(_, after)| after);
    text.split("From Mobygames").next().unwrap_or(text).trim().to_owned()
}

fn cpc_power(cache: &Path) -> Vec<Entry> {
    cached(cache, "cpc-power.html", &remote::cpc_power_export_url()).map_or_else(Vec::new, |b| remote::cpc_power_export(&remote::latin1(&b)))
}

fn genesis(cache: &Path) -> Vec<Entry> {
    remote::GENESIS_PAGES
        .iter()
        .flat_map(|(page, kind)| {
            let html = cached(cache, &format!("genesis-{page}.html"), &remote::genesis_page_url(page));
            html.map_or_else(Vec::new, |b| remote::genesis_list(&remote::latin1(&b), page, kind))
        })
        .collect()
}

fn pouet(cache: &Path) -> Vec<Entry> {
    let Some(index) = cached(cache, "pouet-dumps.json", remote::POUET_DUMPS) else { return Vec::new() };
    let Some((date, url)) = remote::pouet_newest_dump(&index) else { return Vec::new() };
    let Some(gz) = cached(cache, &format!("pouet-{date}.json.gz"), &url) else { return Vec::new() };
    let prods = crate::zip::gunzip(&gz).and_then(|json| remote::pouet_cpc_prods(&json)).unwrap_or_default();
    prods.iter().map(remote::pouet_entry).collect()
}

/// The letter a title is filed under: A to Z, everything else under "0".
fn letter(title: &str) -> char {
    match title.trim_start_matches(|c: char| !c.is_alphanumeric()).chars().next().map(|c| c.to_ascii_uppercase()) {
        Some(c @ 'A'..='Z') => c,
        _ => '0',
    }
}

fn letter_name(letter: char) -> &'static str {
    if letter == '0' { "0-9" } else { "" }
}

fn slug(letter: char) -> String {
    if letter == '0' { "0-9".into() } else { letter.to_ascii_lowercase().to_string() }
}

fn page_path(letter: char, page: usize) -> String {
    if page == 1 { format!("/links/{}/", slug(letter)) } else { format!("/links/{}/{page}/", slug(letter)) }
}

fn source_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Archive => "Internet Archive",
        Kind::CpcPower => "CPC-Power",
        Kind::Genesis => "Genesis8bit",
        Kind::Pouet => "pouet.net",
        Kind::Index => "DrawnCPC",
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn short(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= DESCRIPTION_CHARS {
        return text;
    }
    let cut: String = text.chars().take(DESCRIPTION_CHARS).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head).trim_end_matches([',', ';', ':', '.']))
}

const LETTERS: [char; 27] = ['0', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z'];

const STYLE: &str = "body{margin:0;background:#1b1e27;color:#e7eaf3;font:16px/1.5 system-ui,-apple-system,'Segoe UI',sans-serif}\
main,header,footer{max-width:880px;margin:0 auto;padding:0 20px}\
header{padding-top:24px}a{color:#6ea8fe}a:hover{color:#9cc3ff}\
.top{display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap}\
.brand{font-weight:600;font-size:20px;text-decoration:none;color:#e7eaf3}\
.open{background:#3dc46a;color:#0d1a12;font-weight:600;padding:8px 16px;border-radius:8px;text-decoration:none}.open:hover{background:#5bd884;color:#0d1a12}\
h1{font-size:28px;margin:24px 0 8px}.lead{color:#9aa1b5;margin:0 0 16px}\
nav.letters{display:flex;flex-wrap:wrap;gap:6px;margin:16px 0}nav.letters a{display:inline-block;min-width:34px;text-align:center;padding:6px 8px;border-radius:6px;background:#272c3a;text-decoration:none;color:#e7eaf3}\
nav.letters a:hover{background:#343b4f}nav.letters small{display:block;font-size:12px;color:#9aa1b5}nav.letters a[aria-current]{background:#6ea8fe;color:#0d1426}\
article{display:flex;gap:16px;align-items:flex-start;background:#272c3a;border:1px solid #343b4f;border-radius:10px;padding:14px 16px;margin:12px 0}\
article img{flex:none;width:128px;height:96px;object-fit:cover;border-radius:6px;background:#121218}article>div{min-width:0}\
@media(max-width:520px){article{flex-direction:column}article img{width:100%;height:auto;aspect-ratio:4/3}}\
article h2{font-size:18px;margin:0 0 4px}.meta{color:#9aa1b5;font-size:14px;margin:0 0 8px}article p{margin:0 0 8px}\
.links a{margin-right:16px}.play{font-weight:600}\
nav.pages{display:flex;flex-wrap:wrap;gap:6px;margin:20px 0}nav.pages a{padding:4px 10px;border-radius:6px;background:#272c3a;text-decoration:none}nav.pages a[aria-current]{background:#6ea8fe;color:#0d1426}\
footer{color:#9aa1b5;font-size:14px;padding:24px 20px 40px}";

const RIGHTS: &str = "DrawnCPC hosts no disk or tape images. This catalog shows titles, descriptions and pictures as Internet Archive, CPC-Power, Genesis8bit and pouet.net publish them, with links to them. Play loads each disk straight from its source into your browser. Names and trademarks belong to their owners. Own the rights to a title and want it gone from the catalog? Write to <a href=\"mailto:support@drawnui.net\">support@drawnui.net</a> and we remove it.";

/// 26232 as "26,232".
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The letters; the index shows how many titles each holds.
fn letters_nav(current: Option<char>, counts: &[(char, usize)]) -> String {
    let mut nav = String::from("<nav class=\"letters\" aria-label=\"Titles by first letter\">");
    for (l, n) in counts.iter().filter(|(_, n)| *n > 0) {
        let name = if *l == '0' { "0-9".to_string() } else { l.to_string() };
        let name = if current.is_none() { format!("{name}<small>{}</small>", thousands(*n)) } else { name };
        let current = if current == Some(*l) { " aria-current=\"page\"" } else { "" };
        let _ = write!(nav, "<a href=\"{}\"{current}>{name}</a>", page_path(*l, 1));
    }
    nav.push_str("</nav>");
    nav
}

fn page(title: &str, description: &str, path: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>{title}</title>\n<meta name=\"description\" content=\"{description}\">\n<link rel=\"canonical\" href=\"{SITE}{path}\">\n\
<link rel=\"icon\" href=\"/favicon.ico\">\n<meta property=\"og:title\" content=\"{title}\">\n<meta property=\"og:description\" content=\"{description}\">\n\
<meta property=\"og:image\" content=\"{SITE}/og.jpg\">\n<style>{STYLE}</style>\n</head>\n<body>\n\
<header><div class=\"top\"><a class=\"brand\" href=\"/\">DrawnCPC</a><a class=\"open\" href=\"/\">Open the emulator</a></div></header>\n\
<main>\n{body}\n</main>\n<footer><p>{RIGHTS}</p></footer>\n</body>\n</html>\n"
    )
}

/// Writes every page and their sitemap (`links/sitemap.xml`). Returns how many pages.
fn write_pages(titles: &mut [(Kind, Entry)], out: &Path) -> usize {
    titles.sort_by_cached_key(|(_, e)| (letter(&e.title), e.title.to_lowercase(), e.year));
    let _ = std::fs::remove_dir_all(out);
    let counts: Vec<(char, usize)> = LETTERS.iter().map(|l| (*l, titles.iter().filter(|(_, e)| letter(&e.title) == *l).count())).collect();
    let mut sitemap = vec![format!("{SITE}/links/")];
    // The index: the letters with how many titles each.
    let mut body = String::from("<h1>Amstrad CPC games, demos and apps A to Z</h1>\n");
    let _ = write!(
        body,
        "<p class=\"lead\">{} Amstrad CPC titles from Internet Archive, CPC-Power, Genesis8bit and pouet.net. Pick a letter, then press Play: the title opens in DrawnCPC, the Amstrad CPC 6128 emulator in your browser, and starts.</p>\n",
        thousands(titles.len())
    );
    body.push_str(&letters_nav(None, &counts));
    write(out, "index.html", &page("Amstrad CPC games, demos and apps A to Z | DrawnCPC", "Every Amstrad CPC game, demo and app from Internet Archive, CPC-Power, Genesis8bit and pouet.net, A to Z. Press Play and it runs in your browser.", "/links/", &body));
    let mut written = 1;
    for (l, count) in counts.iter().filter(|(_, n)| *n > 0) {
        let of_letter: Vec<&(Kind, Entry)> = titles.iter().filter(|(_, e)| letter(&e.title) == *l).collect();
        let pages = count.div_ceil(PAGE_SIZE);
        let shown = if *l == '0' { letter_name(*l).to_string() } else { l.to_string() };
        for n in 1..=pages {
            let chunk = &of_letter[(n - 1) * PAGE_SIZE..(n * PAGE_SIZE).min(*count)];
            let path = page_path(*l, n);
            let part = if pages > 1 { format!(", page {n} of {pages}") } else { String::new() };
            let mut body = format!("<h1>Amstrad CPC titles: {shown}{part}</h1>\n<p class=\"lead\">{} games, demos and apps starting with {shown}. Press Play to start one in DrawnCPC, right in your browser.</p>\n", thousands(*count));
            body.push_str(&letters_nav(Some(*l), &counts));
            for (kind, e) in chunk {
                let mut meta: Vec<String> = Vec::new();
                if let Some(year) = e.year {
                    meta.push(year.to_string());
                }
                if !e.author.is_empty() {
                    meta.push(escape(&e.author));
                }
                if !e.kind.is_empty() {
                    meta.push(escape(&e.kind));
                }
                meta.push(source_name(*kind).to_string());
                // Covers of Internet Archive and pouet.net titles, loaded when scrolled to; CPC-Power's stay on its site.
                let cover = (*kind != Kind::CpcPower && !e.screenshot.is_empty())
                    .then(|| format!("<img src=\"{}\" alt=\"{}\" width=\"128\" height=\"96\" loading=\"lazy\" decoding=\"async\">", escape(&e.screenshot), escape(&e.title)))
                    .unwrap_or_default();
                let _ = write!(body, "<article>{cover}<div><h2>{}</h2><p class=\"meta\">{}</p>", escape(&e.title), meta.join(" · "));
                let description = short(&e.description);
                if !description.is_empty() {
                    let _ = write!(body, "<p>{}</p>", escape(&description));
                }
                // CPC-Power titles open on their page, where the visitor picks a disk or a tape.
                let action = if *kind == Kind::CpcPower { "Open in DrawnCPC" } else { "Play in the browser" };
                let _ = write!(
                    body,
                    "<p class=\"links\"><a class=\"play\" href=\"{}\">{action}</a><a href=\"{}\" rel=\"nofollow noopener\">On {}</a></p></div></article>\n",
                    escape(&crate::software::play_link(*kind, &e.id)),
                    escape(&e.page),
                    source_name(*kind)
                );
            }
            if pages > 1 {
                body.push_str("<nav class=\"pages\" aria-label=\"Pages\">");
                for p in 1..=pages {
                    let current = if p == n { " aria-current=\"page\"" } else { "" };
                    let _ = write!(body, "<a href=\"{}\"{current}>{p}</a>", page_path(*l, p));
                }
                body.push_str("</nav>");
            }
            let title = format!("Amstrad CPC games {shown}{part} | DrawnCPC");
            let description = format!("Amstrad CPC games, demos and apps starting with {shown}: play them in your browser with DrawnCPC.");
            write(&out.join(path.trim_start_matches("/links/")), "index.html", &page(&title, &description, &path, &body));
            sitemap.push(format!("{SITE}{path}"));
            written += 1;
        }
    }
    let urls: String = sitemap.iter().map(|u| format!("  <url><loc>{u}</loc></url>\n")).collect();
    write(out, "sitemap.xml", &format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{urls}</urlset>\n"));
    written
}

fn write(folder: &Path, name: &str, text: &str) {
    let _ = std::fs::create_dir_all(folder);
    std::fs::write(folder.join(name), text).expect("write a links page");
}

#[test]
fn titles_file_by_letter_and_long_descriptions_cut_at_a_word() {
    assert_eq!(letter("Arkanoid"), 'A');
    assert_eq!(letter("'Allo 'Allo"), 'A');
    assert_eq!(letter("1942"), '0');
    assert_eq!(letter("élite"), '0');
    let long = "word ".repeat(200);
    let cut = short(&long);
    assert!(cut.ends_with("word…") && cut.chars().count() <= DESCRIPTION_CHARS + 1, "{cut}");
    assert_eq!(page_path('A', 1), "/links/a/");
    assert_eq!(archive_text("Bomb Jack II (1987)(Elite) Released 1987 Genre Action Description Bomb Jack collects gold. From Mobygames.com"), "Bomb Jack collects gold.");
    assert_eq!(page_path('0', 2), "/links/0-9/2/");
    assert_eq!((thousands(7), thousands(1919), thousands(26232)), ("7".into(), "1,919".into(), "26,232".into()));
}
