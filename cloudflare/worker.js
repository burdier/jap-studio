// Languages published by scripts/i18n-landing.py: "/" is English (x-default) and the
// rest live under /<lang>/. Only "/" goes through here (assets.run_worker_first in wrangler.jsonc).
const LANGS = ["en", "es", "pt", "fr", "ja"];
const BOT = /bot|crawl|spider|slurp|facebookexternalhit|embedly|preview|lighthouse/i;

// Cookie chosen in the switcher > (bots stay on English) > Accept-Language.
function preferredLang(request) {
  const saved = /(?:^|;\s*)jap_lang=([a-z]{2})/.exec(request.headers.get("Cookie") || "");
  if (saved && LANGS.includes(saved[1])) return saved[1];
  if (BOT.test(request.headers.get("User-Agent") || "")) return "en";
  const ranked = (request.headers.get("Accept-Language") || "")
    .split(",")
    .map((part, i) => {
      const [tag, ...params] = part.trim().split(";");
      const q = params.map(p => p.trim()).find(p => p.startsWith("q="));
      return { lang: tag.trim().toLowerCase().slice(0, 2), q: q ? Number(q.slice(2)) : 1, i };
    })
    .filter(x => x.q > 0 && LANGS.includes(x.lang))
    .sort((a, b) => b.q - a.q || a.i - b.i);
  return ranked.length ? ranked[0].lang : "en";
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname;
    const isGet = request.method === "GET" || request.method === "HEAD";
    const isRoot = path === "/" && isGet;
    const isDocsRoot = (path === "/docs" || path === "/docs/") && isGet;
    if (isRoot || isDocsRoot) {
      const lang = preferredLang(request);
      if (lang !== "en") {
        const suffix = isDocsRoot ? "/docs/" : "/";
        return new Response(null, {
          status: 302,
          headers: {
            Location: `/${lang}${suffix}${url.search}`,
            Vary: "Accept-Language, Cookie",
            "Cache-Control": "private, max-age=0",
          },
        });
      }
    }
    const res = await env.ASSETS.fetch(request);
    const headers = new Headers(res.headers);
    headers.set("X-Content-Type-Options", "nosniff");
    headers.set("Referrer-Policy", "strict-origin-when-cross-origin");
    if (path.endsWith(".mp4") || path.endsWith(".png") || path.endsWith(".svg") || path.endsWith(".ico")) {
      headers.set("Cache-Control", "public, max-age=86400, stale-while-revalidate=604800");
    } else if (path.endsWith(".pdf")) {
      headers.set("Cache-Control", "public, max-age=3600, stale-while-revalidate=86400");
    } else if (isRoot || isDocsRoot) {
      headers.set("Content-Language", "en");
      headers.set("Vary", "Accept-Language, Cookie");
      headers.set("Cache-Control", "private, max-age=300");
    } else if (path.endsWith("/") || path.endsWith(".html")) {
      headers.set("Cache-Control", "public, max-age=300, stale-while-revalidate=3600");
    }
    return new Response(res.body, { status: res.status, statusText: res.statusText, headers });
  }
};
