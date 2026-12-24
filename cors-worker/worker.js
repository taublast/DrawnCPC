// DrawnCPC's optional CORS helper for the browser build (see README, "The browser build and CORS").
//
// A web page may only read answers from another site when that site allows it (CORS). The
// CPC-Power, Genesis8bit and pouet.net sites do not, so the browser build asks this Worker instead:
// it fetches the address for the page, from an allow-list of hosts only, and answers with the
// header that lets the page read it. Lists and pictures are kept in the edge cache.
//
//   GET /fetch?url=<address>                 the answer, as it came
//   GET /fetch?url=<address>&file=1          a title's file from any host (pouet.net links to
//                                            many): returned only when it is a CPC file (ZIP, disk,
//                                            tape, archive) of at most 16 MB, so this is no open proxy
//   GET /fetch?url=<address>&want=cookie     {"cookie": "<session cookie the site set>"}
//   GET /fetch?url=<address>&cookie=<c>      the same with that session cookie
//   GET /fetch?url=<address>&cookie=<c>&form=<a=b&c=d>
//                                            a form POST; when the site answers that the download
//                                            starts in a few seconds (CPC-Power's check), the file
//                                            is asked for again after that wait and returned
//   GET /fetch?pouet=cpc                     pouet.net's CPC prods only, from its newest weekly dump
//                                            (15 MB packed, 160 MB of JSON): {"dump_date", "prods"}

// The sites the browser build reads through this Worker, and no others.
const HOSTS = [
  "cpc-power.com",
  "genesis8bit.fr",
  "pouet.net",
  "scene.org",
];

const CORS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, HEAD, OPTIONS",
  "Access-Control-Max-Age": "86400",
};

// How long the edge keeps an answer: pictures and files for a week, lists and pages for 6 hours.
function edgeSeconds(url, type) {
  if (/^image\//.test(type) || /\.(png|jpe?g|gif|dsk|cdt|zip)$/i.test(url.pathname)) return 7 * 86400;
  return 6 * 3600;
}

function allowed(url) {
  return url.protocol === "https:" || url.protocol === "http:"
    ? HOSTS.some((h) => url.hostname === h || url.hostname.endsWith("." + h))
    : false;
}

// A title's file from a host off the allow-list: at most this size, and one of these kinds.
const FILE_LIMIT = 16 * 1024 * 1024;
const FILE_MAGIC = [
  [0x50, 0x4b, 0x03, 0x04], // ZIP
  [0x50, 0x4b, 0x05, 0x06], // ZIP, empty
  [0x1f, 0x8b], // gzip
  [0x52, 0x61, 0x72, 0x21], // RAR (the app says it cannot unpack it)
  [0x37, 0x7a, 0xbc, 0xaf], // 7-Zip (same)
];
// Disk images, tapes, YM tunes.
const FILE_TEXT = ["MV - CPC", "EXTENDED CPC DSK", "ZXTape!"];

function cpcFile(bytes) {
  const head = new Uint8Array(bytes.slice(0, 32));
  const starts = (sig) => sig.every((b, i) => head[i] === b);
  const text = new TextDecoder("latin1").decode(head);
  return FILE_MAGIC.some(starts) || FILE_TEXT.some((t) => text.startsWith(t)) || /^YM\d!/.test(text) || text.slice(2, 7) === "-lh5-";
}

// The files a title's ZIP is read for: disks, tapes, tunes and the ZIPs that may hold them.
const CPC_NAME = /\.(dsk|cdt|tzx|ym|zip)$/i;

// A ZIP too large to pass whole (a release with its video), from a host that serves parts of a
// file: its directory is read from its end, then only its CPC files, which come back as a ZIP of
// their own (none: an empty ZIP, so the app says the download holds no CPC file).
async function cpcFilesOfZip(url, size) {
  const part = async (from, to) => {
    const answer = await fetch(url, { headers: { "User-Agent": "Mozilla/5.0 DrawnCPC", Range: `bytes=${from}-${to}` } });
    if (answer.status !== 206) throw new Error("the site does not serve parts of the file");
    return new Uint8Array(await answer.arrayBuffer());
  };
  const view = (bytes) => new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const tailFrom = Math.max(0, size - 65557);
  const tail = await part(tailFrom, size - 1);
  let end = -1;
  for (let i = tail.length - 22; i >= 0; i--) {
    if (view(tail).getUint32(i, true) === 0x06054b50) { end = i; break; }
  }
  if (end < 0) throw new Error("no ZIP directory");
  const dirSize = view(tail).getUint32(end + 12, true);
  const dirAt = view(tail).getUint32(end + 16, true);
  if (dirAt === 0xffffffff) throw new Error("ZIP64 is not read");
  const dir = dirAt >= tailFrom ? tail.slice(dirAt - tailFrom, dirAt - tailFrom + dirSize) : await part(dirAt, dirAt + dirSize - 1);
  const locals = [];
  const centrals = [];
  let total = 0;
  let written = 0;
  for (let at = 0; at + 46 <= dir.length && view(dir).getUint32(at, true) === 0x02014b50; ) {
    const d = view(dir);
    const compressed = d.getUint32(at + 20, true);
    const nameLength = d.getUint16(at + 28, true);
    const length = 46 + nameLength + d.getUint16(at + 30, true) + d.getUint16(at + 32, true);
    const name = new TextDecoder("latin1").decode(dir.slice(at + 46, at + 46 + nameLength));
    if (CPC_NAME.test(name) && total + compressed <= FILE_LIMIT) {
      const offset = d.getUint32(at + 42, true);
      const head = await part(offset, offset + 29);
      const dataAt = 30 + view(head).getUint16(26, true) + view(head).getUint16(28, true);
      const local = await part(offset, offset + dataAt + compressed - 1);
      const central = dir.slice(at, at + length);
      view(central).setUint32(42, written, true);
      locals.push(local);
      centrals.push(central);
      written += local.length;
      total += compressed;
    }
    at += length;
  }
  const centralSize = centrals.reduce((n, c) => n + c.length, 0);
  const eocd = new Uint8Array(22);
  const e = view(eocd);
  e.setUint32(0, 0x06054b50, true);
  e.setUint16(8, centrals.length, true);
  e.setUint16(10, centrals.length, true);
  e.setUint32(12, centralSize, true);
  e.setUint32(16, written, true);
  const out = new Uint8Array(written + centralSize + 22);
  let at = 0;
  for (const chunk of [...locals, ...centrals, eocd]) {
    out.set(chunk, at);
    at += chunk.length;
  }
  return out.buffer;
}

// pouet.net's newest dump, read as it arrives: each prod object of its "prods" array is cut out of
// the text by counting braces (outside strings), and only those for the Amstrad CPC are kept. The
// whole dump never sits in memory (160 MB, more than a Worker has).
async function pouetCpc() {
  const index = await (await fromSite(new URL("https://data.pouet.net/json.php"), "", null)).json();
  const date = Object.keys(index.dumps || {}).sort().pop();
  const url = date && index.dumps[date].prods && index.dumps[date].prods.url;
  if (!url) throw new Error("no dump listed");
  const answer = await fromSite(new URL(url), "", null);
  if (!answer.ok) throw new Error("the dump answered " + answer.status);
  const text = answer.body.pipeThrough(new DecompressionStream("gzip")).pipeThrough(new TextDecoderStream());
  const prods = [];
  let depth = 0, inString = false, escaped = false, start = -1, carry = "";
  for await (const chunk of text) {
    const s = carry + chunk;
    for (let i = carry.length; i < s.length; i++) {
      const c = s.charCodeAt(i);
      if (inString) {
        if (escaped) escaped = false;
        else if (c === 92) escaped = true;
        else if (c === 34) inString = false;
      } else if (c === 34) inString = true;
      else if (c === 123) { if (++depth === 2) start = i; }
      else if (c === 125) {
        if (depth-- === 2) {
          const one = s.slice(start, i + 1);
          start = -1;
          if (one.includes('"Amstrad CPC"')) {
            const p = JSON.parse(one);
            if (Object.values(p.platforms || {}).some((v) => v && v.name === "Amstrad CPC")) {
              const { id, name, type, releaseDate, download, screenshot, platforms, groups, party, party_compo_name, party_place, party_year } = p;
              prods.push({ id, name, type, releaseDate, download, screenshot, platforms, groups, party, party_compo_name, party_place, party_year });
            }
          }
        }
      }
    }
    // A prod cut by the chunk's end is carried into the next one.
    if (start >= 0) { carry = s.slice(start); start = 0; } else carry = "";
  }
  return JSON.stringify({ dump_date: date, prods });
}

// The store (optional R2 binding STORE): a title's file is kept the first time it comes through
// here, named by the app's id for the title (`card`, JSON: id, title, year, author, kind,
// description, screenshot, page, from), with its card and screenshot. `stored=<id>` serves it
// afterwards, whatever happens to the site that had it.
const STORE_ID = /^[A-Za-z0-9_-]{1,120}$/;

function keep(env, ctx, card, body) {
  if (!env.STORE || !card) return;
  let c;
  try {
    c = JSON.parse(card);
  } catch {
    return;
  }
  if (typeof c.id !== "string" || !STORE_ID.test(c.id) || !cpcFile(body)) return console.log("store: refused " + c.id);
  ctx.waitUntil(
    (async () => {
      if (await env.STORE.head("files/" + c.id)) return;
      await env.STORE.put("files/" + c.id, body);
      c.kept = new Date().toISOString();
      await env.STORE.put("cards/" + c.id + ".json", JSON.stringify(c), { httpMetadata: { contentType: "application/json" } });
      if (typeof c.screenshot === "string" && /^https?:\/\//.test(c.screenshot)) {
        const shot = await fetch(c.screenshot, { headers: { "User-Agent": "Mozilla/5.0 DrawnCPC" } }).catch(() => null);
        const type = shot && shot.ok ? shot.headers.get("content-type") || "" : "";
        if (/^image\//.test(type)) await env.STORE.put("shots/" + c.id, await shot.arrayBuffer(), { httpMetadata: { contentType: type } });
      }
    })().catch((e) => console.log("store: " + e.message)),
  );
}

function reply(body, status, type) {
  return new Response(body, { status, headers: { ...CORS, "Content-Type": type || "text/plain; charset=utf-8" } });
}

async function fromSite(url, cookie, form) {
  const headers = { "User-Agent": "Mozilla/5.0 DrawnCPC", "Accept-Language": "en" };
  if (cookie) headers["Cookie"] = cookie;
  if (form !== null) {
    headers["Content-Type"] = "application/x-www-form-urlencoded";
    return fetch(url, { method: "POST", headers, body: form, redirect: "follow" });
  }
  return fetch(url, { headers, redirect: "follow" });
}

// A file host's own steps before the file: redirects, some of them setting a cookie the next
// one checks (a first visit gets a cookie and comes back). Followed by hand with the cookies kept.
async function fileFromSite(url) {
  const jar = new Map();
  let at = url;
  for (let hop = 0; hop < 10; hop++) {
    const headers = { "User-Agent": "Mozilla/5.0 DrawnCPC", "Accept-Language": "en" };
    if (jar.size) headers["Cookie"] = [...jar].map(([k, v]) => k + "=" + v).join("; ");
    const answer = await fetch(at, { headers, redirect: "manual" });
    const set = answer.headers.getSetCookie ? answer.headers.getSetCookie() : [answer.headers.get("set-cookie") || ""];
    for (const c of set) {
      const pair = (c || "").split(";")[0];
      const eq = pair.indexOf("=");
      if (eq > 0) jar.set(pair.slice(0, eq).trim(), pair.slice(eq + 1).trim());
    }
    const next = answer.status >= 300 && answer.status < 400 ? answer.headers.get("location") : null;
    if (!next) return answer;
    at = new URL(next, at);
  }
  throw new Error("too many redirects");
}

function sessionCookie(response) {
  const all = response.headers.getSetCookie ? response.headers.getSetCookie() : [response.headers.get("set-cookie") || ""];
  const found = all.find((c) => c && c.includes("="));
  return found ? found.split(";")[0] : "";
}

export default {
  async fetch(request, env, ctx) {
    if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: CORS });
    if (request.method !== "GET" && request.method !== "HEAD") return reply("GET only", 405);
    const self = new URL(request.url);
    if (self.pathname !== "/fetch") return reply("not found", 404);
    const stored = self.searchParams.get("stored");
    if (stored !== null) {
      const object = env.STORE && STORE_ID.test(stored) ? await env.STORE.get("files/" + stored) : null;
      // Not kept yet: an empty answer (no error in the page's console), the app moves on.
      if (!object) return new Response(null, { status: 204, headers: CORS });
      return new Response(object.body, { headers: { ...CORS, "Content-Type": "application/octet-stream", "Cache-Control": "public, max-age=86400" } });
    }
    const card = self.searchParams.get("card");
    if (self.searchParams.get("pouet") === "cpc") {
      const cache = caches.default;
      const key = new Request("https://drawncpc-cors.cache/pouet-cpc");
      const hit = await cache.match(key);
      if (hit) return hit;
      try {
        const response = new Response(await pouetCpc(), {
          headers: { ...CORS, "Content-Type": "application/json", "Cache-Control": "public, max-age=" + 6 * 3600 },
        });
        ctx.waitUntil(cache.put(key, response.clone()));
        return response;
      } catch (e) {
        return reply("pouet.net did not answer: " + e.message, 502);
      }
    }
    let target;
    try {
      target = new URL(self.searchParams.get("url") || "");
    } catch {
      return reply("url= is missing or not an address", 400);
    }
    const file = self.searchParams.get("file") === "1";
    if (!allowed(target) && !file) return reply("this host is not on the allow-list", 403);
    const cookie = self.searchParams.get("cookie") || "";
    const form = self.searchParams.get("form");
    const want = self.searchParams.get("want");
    try {
      // The session cookie a page sets (CPC-Power's download check starts a session).
      if (want === "cookie") {
        const answer = await fromSite(target, "", null);
        return reply(JSON.stringify({ cookie: sessionCookie(answer) }), 200, "application/json");
      }
      // A form sent in a session: not cached.
      if (form !== null || cookie) {
        let answer = await fromSite(target, cookie, form);
        let body = await answer.arrayBuffer();
        const text = new TextDecoder("latin1").decode(body.slice(0, 4096));
        if (form !== null && text.includes("DOWNLOAD start")) {
          // The page starts the download after 5 seconds: the same address asked again in the
          // session, as a browser would, gives the file.
          await new Promise((r) => setTimeout(r, 5000));
          answer = await fromSite(target, cookie, null);
          body = await answer.arrayBuffer();
        }
        if (answer.ok) keep(env, ctx, card, body.slice(0));
        return reply(body, answer.status, answer.headers.get("content-type") || "application/octet-stream");
      }
      // A plain read: through the edge cache.
      const cache = caches.default;
      const key = new Request("https://drawncpc-cors.cache/" + encodeURIComponent(target.href));
      const hit = await cache.match(key);
      if (hit) {
        if (card) keep(env, ctx, card, await hit.clone().arrayBuffer());
        return hit;
      }
      // A title's file from any host: only a CPC file comes back.
      if (!allowed(target)) {
        const answer = await fileFromSite(target);
        if (!answer.ok) return reply("the site answered " + answer.status, 502);
        const size = Number(answer.headers.get("content-length") || 0);
        let body;
        if (size > FILE_LIMIT) {
          const at = answer.url || target.href;
          const zip = /\.zip$/i.test(new URL(at).pathname) || /zip/i.test(answer.headers.get("content-type") || "");
          if (answer.body) await answer.body.cancel();
          if (!zip || answer.headers.get("accept-ranges") !== "bytes") return reply("the file is larger than 16 MB", 413);
          body = await cpcFilesOfZip(at, size);
        } else {
          body = await answer.arrayBuffer();
        }
        if (body.byteLength > FILE_LIMIT) return reply("the file is larger than 16 MB", 413);
        if (!cpcFile(body)) return reply("that address does not give a CPC file", 415);
        keep(env, ctx, card, body.slice(0));
        const response = new Response(body, {
          status: 200,
          headers: { ...CORS, "Content-Type": "application/octet-stream", "Cache-Control": "public, max-age=" + 7 * 86400 },
        });
        ctx.waitUntil(cache.put(key, response.clone()));
        return response;
      }
      const answer = await fromSite(target, "", null);
      const type = answer.headers.get("content-type") || "application/octet-stream";
      let content = answer.body;
      if (card && answer.ok) {
        content = await answer.arrayBuffer();
        keep(env, ctx, card, content.slice(0));
      }
      const response = new Response(content, {
        status: answer.status,
        headers: { ...CORS, "Content-Type": type, "Cache-Control": "public, max-age=" + edgeSeconds(target, type) },
      });
      if (answer.ok) ctx.waitUntil(cache.put(key, response.clone()));
      return response;
    } catch (e) {
      return reply("the site did not answer: " + e.message, 502);
    }
  },
};
