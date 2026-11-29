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
        return reply(body, answer.status, answer.headers.get("content-type") || "application/octet-stream");
      }
      // A plain read: through the edge cache.
      const cache = caches.default;
      const key = new Request("https://drawncpc-cors.cache/" + encodeURIComponent(target.href));
      const hit = await cache.match(key);
      if (hit) return hit;
      // A title's file from any host: only a CPC file comes back.
      if (!allowed(target)) {
        const answer = await fileFromSite(target);
        if (!answer.ok) return reply("the site answered " + answer.status, 502);
        if (Number(answer.headers.get("content-length") || 0) > FILE_LIMIT) return reply("the file is larger than 16 MB", 413);
        const body = await answer.arrayBuffer();
        if (body.byteLength > FILE_LIMIT) return reply("the file is larger than 16 MB", 413);
        if (!cpcFile(body)) return reply("that address does not give a CPC file", 415);
        const response = new Response(body, {
          status: 200,
          headers: { ...CORS, "Content-Type": "application/octet-stream", "Cache-Control": "public, max-age=" + 7 * 86400 },
        });
        ctx.waitUntil(cache.put(key, response.clone()));
        return response;
      }
      const answer = await fromSite(target, "", null);
      const type = answer.headers.get("content-type") || "application/octet-stream";
      const response = new Response(answer.body, {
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
