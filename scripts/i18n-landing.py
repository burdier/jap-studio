#!/usr/bin/env python3
"""Translate the landing page (landing/index.html, in English) to /es/, /pt/, /fr/ and /ja/.

The English page is the source. This script extracts its visible strings, looks them up
in the reviewable cache i18n/landing/<lang>.json, and generates static indexable pages
linked with hreflang, self-referential canonicals, and an alternate-aware sitemap.

  python3 scripts/i18n-landing.py build              # cache only
  python3 scripts/i18n-landing.py build --translate  # translate new strings with Workers AI
  python3 scripts/i18n-landing.py build --strict     # fail if any translation is missing
  python3 scripts/i18n-landing.py validate es        # inspect a cache without writing

--translate requires CLOUDFLARE_API_TOKEN (Workers AI permission) and optionally
CLOUDFLARE_ACCOUNT_ID. Missing translations are published in English with a warning.
To fix a translation, edit the "t" field in the cache and re-run build.

Translated content: text nodes in <body> (with inline markup), title/aria-label/alt/placeholder
attributes, <title>, description/OG/Twitter meta tags, JSON-LD, and in the main script the
title/sub/tag/quip/html fields of COMPONENTS, literal strings in T()/text()/scribble(), and
anything wrapped in L("...") or L(`...`).
"""

import argparse
import datetime
import hashlib
import html
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LANDING = ROOT / "landing"
SOURCE = LANDING / "index.html"
CACHE_DIR = ROOT / "i18n" / "landing"
SITE = "https://jap.sevenpitch.dev"
BASE = "en"
PAGES = [
    ("", LANDING / "index.html"),
    ("docs", LANDING / "docs" / "index.html"),
]
# code: (native name, og:locale, name for the translator)
LANGS = {
    "en": ("English", "en_US", "English"),
    "es": ("Español", "es_ES", "Spanish"),
    "pt": ("Português", "pt_BR", "Brazilian Portuguese"),
    "fr": ("Français", "fr_FR", "French"),
    "ja": ("日本語", "ja_JP", "Japanese"),
}
SWITCH_LABEL = {"en": "Language", "es": "Idioma", "pt": "Idioma", "fr": "Langue", "ja": "言語"}
DEFAULT_ACCOUNT = "5cdf8bf2a8971c17014c8573798d4b7e"
AI_MODEL = "@cf/meta/llama-3.3-70b-instruct-fp8-fast"

VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}
INLINE = {"a", "b", "i", "em", "strong", "span", "code", "small", "kbd", "br", "sup", "sub", "mark", "abbr", "u", "s"}
SKIP = {"script", "style", "svg", "pre", "code", "textarea", "template", "noscript", "head"}
ATTRS = ("title", "aria-label", "alt", "placeholder")
META_KEYS = {"description", "og:title", "og:description", "og:image:alt",
             "twitter:title", "twitter:description", "twitter:image:alt"}


def page_url(lang, page=""):
    prefix = f"{SITE}/" if lang == BASE else f"{SITE}/{lang}/"
    return f"{prefix}{page}/" if page else prefix


# ---------- HTML tree with source text offsets ----------

class Node:
    def __init__(self, tag, attrs, start, inner_start, parent):
        self.tag, self.attrs, self.start, self.inner_start = tag, attrs, start, inner_start
        self.inner_end = inner_start
        self.children, self.parent = [], parent


class Text:
    def __init__(self, start, data):
        self.start, self.end, self.data = start, start + len(data), data


class Tree(HTMLParser):
    def __init__(self, src):
        super().__init__(convert_charrefs=False)
        self.lines = [0] + [m.end() for m in re.finditer("\n", src)]
        self.root = Node("#root", {}, 0, 0, None)
        self.stack = [self.root]
        self.feed(src)
        self.close()

    def _pos(self):
        line, col = self.getpos()
        return self.lines[line - 1] + col

    def handle_starttag(self, tag, attrs):
        start = self._pos()
        node = Node(tag, dict(attrs), start, start + len(self.get_starttag_text()), self.stack[-1])
        self.stack[-1].children.append(node)
        if tag not in VOID:
            self.stack.append(node)

    def handle_startendtag(self, tag, attrs):
        start = self._pos()
        node = Node(tag, dict(attrs), start, start + len(self.get_starttag_text()), self.stack[-1])
        self.stack[-1].children.append(node)

    def handle_endtag(self, tag):
        pos = self._pos()
        for i in range(len(self.stack) - 1, 0, -1):
            if self.stack[i].tag == tag:
                for node in self.stack[i:]:
                    node.inner_end = pos
                del self.stack[i:]
                return

    def handle_data(self, data):
        self.stack[-1].children.append(Text(self._pos(), data))

    def handle_entityref(self, name):
        self.handle_data(f"&{name};")

    def handle_charref(self, name):
        self.handle_data(f"&#{name};")


def walk(node):
    yield node
    for child in node.children:
        if isinstance(child, Node):
            yield from walk(child)


# ---------- segments: source text -> stable masked form ----------

TAG_RE = re.compile(r"<(/?)([a-zA-Z][\w-]*)([^>]*)>")
TOKEN_RE = re.compile(r"</?[a-zA-Z][\w-]*?\d+>|\{\{\d+\}\}")
PLACEHOLDER_RE = re.compile(r"\{[a-z_]+\}")


class Segment:
    """A translatable string: [start, end) range in the source and how to rewrite it."""

    def __init__(self, start, end, masked, parts, escape):
        self.start, self.end, self.masked, self.parts, self.escape = start, end, masked, parts, escape
        self.key = hashlib.sha1(masked.encode()).hexdigest()[:12]

    def render(self, translated, translate_attrs):
        out = translated
        for token, original in self.parts.items():
            if not token.startswith("</") and token.startswith("<"):
                original = translate_attrs(original)
            out = out.replace(token, original)
        return self.escape(out)


def worth_translating(text):
    if not re.search(r"[^\W\d_]", text):
        return False
    return not (text.isascii() and not re.search(r"[a-z]", TOKEN_RE.sub("", text)))


def mask_html(raw):
    """Replace tags with <b0>…</b0> and <code>/<br> with {{n}} so the translator
    only sees text. Returns (masked, {token: original})."""
    out, parts, stack, pos, k = [], {}, [], 0, 0
    for m in TAG_RE.finditer(raw):
        if m.start() < pos:
            continue
        out.append(raw[pos:m.start()])
        closing, name = m.group(1), m.group(2).lower()
        if not closing and name == "code":
            end = raw.find("</code>", m.end())
            end = len(raw) if end < 0 else end + len("</code>")
            token = "{{%d}}" % k
            parts[token], pos = raw[m.start():end], end
        elif not closing and (name in VOID or m.group(3).rstrip().endswith("/")):
            token = "{{%d}}" % k
            parts[token], pos = m.group(0), m.end()
        elif not closing:
            token = f"<{name}{k}>"
            parts[token], pos = m.group(0), m.end()
            stack.append((name, k))
        else:
            idx = next((i for i in range(len(stack) - 1, -1, -1) if stack[i][0] == name), None)
            if idx is None:
                raise ValueError(f"unopened closing tag in segment: {raw!r}")
            _, open_k = stack.pop(idx)
            token = f"</{name}{open_k}>"
            parts[token], pos = m.group(0), m.end()
            out.append(token)
            continue
        out.append(token)
        k += 1
    out.append(raw[pos:])
    return re.sub(r"\s+", " ", "".join(out)).strip(), parts


def valid_translation(masked, translated):
    if not isinstance(translated, str) or not translated.strip():
        return False
    for token in TOKEN_RE.findall(masked):
        if translated.count(token) != 1:
            return False
    for token in TOKEN_RE.findall(masked):
        if token.startswith("</"):
            opening = "<" + token[2:]
            if translated.index(opening) > translated.index(token):
                return False
    if set(TOKEN_RE.findall(translated)) - set(TOKEN_RE.findall(masked)):
        return False
    if "<" in TOKEN_RE.sub("", translated) and "<" not in TOKEN_RE.sub("", masked):
        return False
    return sorted(PLACEHOLDER_RE.findall(masked)) == sorted(PLACEHOLDER_RE.findall(translated))


def escape_attr(text):
    return text.replace("&", "&amp;").replace('"', "&quot;").replace("<", "&lt;").replace(">", "&gt;")


def escape_html_text(text):
    return text  # masked text already preserves source HTML entities


def escape_js_double(text):
    return text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", " ")


def escape_js_template(text):
    return text.replace("\\", "\\\\").replace("`", "\\`").replace("${", "\\${")


def stripped_range(src, start, end):
    while start < end and src[start].isspace():
        start += 1
    while end > start and src[end - 1].isspace():
        end -= 1
    return start, end


class Extractor:
    def __init__(self, src):
        self.src = src
        self.tree = Tree(src)
        self.regions = [(m.start(), m.end()) for m in
                        re.finditer(r"<!-- i18n:(\w+) -->.*?<!-- /i18n:\1 -->", src, re.S)]
        self.segments = []
        self.attr_nodes = []  # nodes whose entire start tag is rewritten
        self.inside_segment = set()
        self.jsonld = []  # (start, end, data)

    def in_region(self, pos):
        return any(a <= pos < b for a, b in self.regions)

    def add_html(self, start, end, escape=escape_html_text):
        start, end = stripped_range(self.src, start, end)
        raw = self.src[start:end]
        if not raw or self.in_region(start):
            return
        masked, parts = mask_html(raw)
        if worth_translating(TOKEN_RE.sub("", masked)):
            self.segments.append(Segment(start, end, masked, parts, escape))

    def add_text(self, start, end, unescape, escape):
        start, end = stripped_range(self.src, start, end)
        raw = self.src[start:end]
        if not raw or self.in_region(start):
            return
        text = re.sub(r"\s+", " ", unescape(raw)).strip()
        if worth_translating(text):
            self.segments.append(Segment(start, end, text, {}, escape))

    def run(self):
        for node in walk(self.tree.root):
            if node.tag == "title":
                self.add_text(node.inner_start, node.inner_end, html.unescape, escape_attr)
            elif node.tag == "body":
                self.body(node)
            elif node.tag == "script" and node.attrs.get("type") == "application/ld+json":
                self.jsonld.append((node.inner_start, node.inner_end))
            elif node.tag == "script" and "type" not in node.attrs:
                script_body = self.src[node.inner_start:node.inner_end]
                if "COMPONENTS" in script_body or "L(" in script_body:
                    self.script(node.inner_start, node.inner_end)
        for node in walk(self.tree.root):
            if node in self.inside_segment or self.in_region(node.start):
                continue
            if any(a in node.attrs for a in ATTRS) or (node.tag == "meta" and self.meta_key(node)):
                self.attr_nodes.append(node)
        return self

    @staticmethod
    def meta_key(node):
        return (node.attrs.get("name") or node.attrs.get("property") or "") in META_KEYS

    def body(self, node):
        if node.tag in SKIP:
            return
        has_text = any(isinstance(c, Text) and c.data.strip() for c in node.children)
        if has_text and node.tag != "body" and self.inline_only(node):
            self.add_html(node.inner_start, node.inner_end)
            self.inside_segment.update(n for n in walk(node) if n is not node)
            return
        for child in node.children:
            if isinstance(child, Text):
                if child.data.strip():
                    self.add_html(child.start, child.end)
            else:
                self.body(child)

    def inline_only(self, node):
        return all(isinstance(c, Text) or (c.tag in INLINE and self.inline_only(c)) for c in node.children)

    def script(self, start, end):
        code = self.src[start:end]
        dq = r'"((?:[^"\\\n]|\\.)*)"'
        patterns = [
            (rf"\b(?:title|sub|tag|quip):\s*{dq}", "js"),
            (r"\bhtml:\s*`([^`]*)`", "jshtml"),
            (rf"\b(?:T|text)\(g,\s*[^,()]+,\s*[^,()]+,\s*{dq}", "js"),
            (rf"\bscribble\([^,()]+,\s*[^,()]+,\s*{dq}", "js"),
            (rf"\bL\({dq}\)", "js"),
            (r"\bL\(`([^`]*)`\)", "jshtml"),
        ]
        for pattern, kind in patterns:
            for m in re.finditer(pattern, code):
                a, b = start + m.start(1), start + m.end(1)
                if kind == "js":
                    self.add_text(a, b, lambda s: s, escape_js_double)
                else:
                    if "${" in m.group(1):
                        raise ValueError(f"template with ${{}} in translatable text: {m.group(0)[:60]}")
                    self.add_html(a, b, escape_js_template)


# ---------- JSON-LD ----------

def jsonld_strings(data, out, node_type=None):
    """List (container, key) pairs for translatable strings in JSON-LD."""
    if isinstance(data, dict):
        node_type = data.get("@type", node_type)
        for key, value in data.items():
            if isinstance(value, str) and (key in ("description", "text", "headline") or
                                           (key == "name" and node_type in ("Question", "VideoObject"))):
                out.append((data, key))
            elif key == "featureList" and isinstance(value, list):
                out.extend((value, i) for i in range(len(value)))
            else:
                jsonld_strings(value, out, node_type)
    elif isinstance(data, list):
        for item in data:
            jsonld_strings(item, out, node_type)
    return out


# ---------- cache and translation ----------

def load_cache(lang):
    path = CACHE_DIR / f"{lang}.json"
    if path.exists():
        return json.loads(path.read_text(encoding="utf-8"))
    return {}


def save_cache(lang, cache):
    CACHE_DIR.mkdir(parents=True, exist_ok=True)
    text = json.dumps(cache, ensure_ascii=False, indent=1) + "\n"
    (CACHE_DIR / f"{lang}.json").write_text(text, encoding="utf-8")


SYSTEM_PROMPT = """You translate the website of Jap Studio, an open source DAW (digital audio workstation) \
written in Rust + GPUI, from English to {lang}. You receive a JSON object of id -> English text and reply \
ONLY with a JSON object of the same ids -> translation.
Rules:
- Keep every token like <b3>, </b3>, <span1>, {{{{0}}}} and {{name}} exactly once and unchanged; move them \
only if the word order requires it.
- Do not translate product or feature names: Jap Studio, Hay, Elevate, Hay Synth, Hay Chord, Hay Comp, \
Hay Piano, Hay Sampler, Loro, Iroh, MPC, MPE, VST3, MCP, Lua, GPUI, Warp, Spectrum, Explorer, \
Freeze, Slide Y, Pressure Z, Voice Lab, Mod Matrix, Note Repeat, Choke, Overdub, Gemini CLI, Claude.
- Keep file extensions, commands (:fx.spectrum), units, numbers, arrows and emoji as they are.
- Use the usual music-production vocabulary of {lang}; short, natural marketing tone; same length when possible."""


def translate_batch(lang, items, token, account):
    url = f"https://api.cloudflare.com/client/v4/accounts/{account}/ai/run/{AI_MODEL}"
    body = {
        "messages": [
            {"role": "system", "content": SYSTEM_PROMPT.format(lang=LANGS[lang][2])},
            {"role": "user", "content": json.dumps(items, ensure_ascii=False)},
        ],
        "max_tokens": 8192,
        "temperature": 0.2,
    }
    req = urllib.request.Request(url, data=json.dumps(body).encode(), method="POST", headers={
        "Authorization": f"Bearer {token}", "Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=180) as res:
        payload = json.loads(res.read())
    response = payload.get("result", {}).get("response")
    if isinstance(response, dict):
        return response
    match = re.search(r"\{.*\}", response or "", re.S)
    return json.loads(match.group(0)) if match else {}


def fill_missing(lang, cache):
    token = os.environ.get("CLOUDFLARE_API_TOKEN")
    if not token:
        print(f"[{lang}] --translate without CLOUDFLARE_API_TOKEN: using cache only", file=sys.stderr)
        return
    account = os.environ.get("CLOUDFLARE_ACCOUNT_ID", DEFAULT_ACCOUNT)
    missing = [k for k, v in cache.items() if not v.get("t")]
    batch, size = [], 0
    for i, key in enumerate(missing):
        batch.append(key)
        size += len(cache[key]["src"])
        if size < 3000 and len(batch) < 20 and i + 1 < len(missing):
            continue
        try:
            result = translate_batch(lang, {k: cache[k]["src"] for k in batch}, token, account)
        except (urllib.error.URLError, json.JSONDecodeError, TimeoutError) as err:
            print(f"[{lang}] Workers AI failed: {err}", file=sys.stderr)
            return
        for k in batch:
            if valid_translation(cache[k]["src"], result.get(k)):
                cache[k]["t"] = result[k].strip()
            else:
                print(f"[{lang}] discarded translation ({k}): {result.get(k)!r}", file=sys.stderr)
        batch, size = [], 0


# ---------- generation ----------

def head_block(lang, page=""):
    url = page_url(lang, page)
    lines = [f'<link rel="canonical" href="{url}">']
    lines += [f'<link rel="alternate" hreflang="{code}" href="{page_url(code, page)}">' for code in LANGS]
    lines.append(f'<link rel="alternate" hreflang="x-default" href="{page_url(BASE, page)}">')
    lines.append(f'<meta property="og:url" content="{url}">')
    lines.append(f'<meta property="og:locale" content="{LANGS[lang][1]}">')
    lines += [f'<meta property="og:locale:alternate" content="{LANGS[c][1]}">' for c in LANGS if c != lang]
    return "\n".join(lines)


def switch_block(lang, indent, page=""):
    lines = [f'<div class="lang-switch" role="group" aria-label="{SWITCH_LABEL[lang]}">']
    for code, (name, _, _) in LANGS.items():
        base_href = "/" if code == BASE else f"/{code}/"
        href = f"{base_href}{page}/" if page else base_href
        current = ' aria-current="page"' if code == lang else ""
        lines.append(f'  <a href="{href}" hreflang="{code}" lang="{code}" title="{name}"{current}>{code.upper()}</a>')
    lines.append("</div>")
    return ("\n" + indent).join(lines)


def fill_regions(src, lang, page=""):
    def repl(m):
        indent = re.search(r"[ \t]*$", src[:m.start()]).group(0)
        body = head_block(lang, page) if m.group(1) == "head" else switch_block(lang, indent, page)
        return f"<!-- i18n:{m.group(1)} -->\n{indent}{body}\n{indent}<!-- /i18n:{m.group(1)} -->"
    return re.sub(r"<!-- i18n:(\w+) -->.*?<!-- /i18n:\1 -->", repl, src, flags=re.S)


def build_page(src, ext, lang, lookup, page=""):
    attr_re = re.compile(r'(\s(?:' + "|".join(ATTRS + ("content",)) + r')=")([^"]*)(")')

    def translate_attrs(tag_text, meta=False):
        def repl(m):
            name = m.group(1).strip()[:-2]
            if name == "content" and not meta:
                return m.group(0)
            text = re.sub(r"\s+", " ", html.unescape(m.group(2))).strip()
            out = lookup(text)
            return m.group(1) + escape_attr(out) + m.group(3) if out else m.group(0)
        return attr_re.sub(repl, tag_text)

    edits = []
    for seg in ext.segments:
        out = lookup(seg.masked)
        if out:
            edits.append((seg.start, seg.end, seg.render(out, translate_attrs)))
    for node in ext.attr_nodes:
        tag_text = src[node.start:node.inner_start]
        new = translate_attrs(tag_text, meta=node.tag == "meta" and Extractor.meta_key(node))
        if new != tag_text:
            edits.append((node.start, node.inner_start, new))
    for start, end in ext.jsonld:
        data = json.loads(src[start:end])
        for container, key in jsonld_strings(data, []):
            out = lookup(re.sub(r"\s+", " ", container[key]).strip())
            if out:
                container[key] = out
        text = json.dumps(data, ensure_ascii=False, indent=2)
        text = text.replace('"inLanguage": "en"', f'"inLanguage": "{lang}"')
        text = text.replace(f"{SITE}/#", f"{page_url(lang, page)}#")
        text = text.replace(f'"{page_url(BASE, page)}"', f'"{page_url(lang, page)}"')
        edits.append((start, end, "\n" + text + "\n"))

    edits.sort(key=lambda e: e[0])
    out, pos = [], 0
    for start, end, text in edits:
        if start < pos:
            raise ValueError(f"overlapping segments at {start}")
        out.append(src[pos:start])
        out.append(text)
        pos = end
    out.append(src[pos:])
    page_html = "".join(out)
    page_html = re.sub(r'<html lang="[^"]*"', f'<html lang="{lang}"', page_html, count=1)
    if lang != BASE:
        page_html = re.sub(r'href="/docs/(?=["#])', f'href="/{lang}/docs/', page_html)
        page_html = page_html.replace('href="/#', f'href="/{lang}/#')
        page_html = page_html.replace('href="/"', f'href="/{lang}/"')
    page_html = fill_regions(page_html, lang, page)
    # Pages live under /<lang>/: rewrite relative asset URLs to root-relative.
    page_html = re.sub(r'(\s(?:href|src|poster)=")(?!https?:|/|#|mailto:|data:)([^"]+")', r"\1/\2", page_html)
    if lang == "es":
        page_html = page_html.replace('href="/manual-jap-studio.pdf"', 'href="/manual-jap-studio-es.pdf"')
    return page_html


def sitemap(lastmod):
    video = """
    <video:video>
      <video:thumbnail_loc>{site}/lilypond-to-midi.jpg</video:thumbnail_loc>
      <video:title>From one note to a multitrack session</video:title>
      <video:description>Follow a note from a LilyPond score into a multitrack MIDI arrangement in Jap Studio.</video:description>
      <video:content_loc>{site}/lilypond-to-midi.mp4</video:content_loc>
      <video:duration>45</video:duration>
      <video:family_friendly>yes</video:family_friendly>
    </video:video>
    <video:video>
      <video:thumbnail_loc>{site}/og-image.png</video:thumbnail_loc>
      <video:title>Jap Studio product tour</video:title>
      <video:description>Hear the sound effects made in Jap Studio and see the instruments and mixer in action.</video:description>
      <video:content_loc>{site}/jap-studio-release.mp4</video:content_loc>
      <video:duration>67</video:duration>
      <video:family_friendly>yes</video:family_friendly>
    </video:video>""".format(site=SITE)
    urls = []
    for page, _ in PAGES:
        alt = "\n".join(f'    <xhtml:link rel="alternate" hreflang="{c}" href="{page_url(c, page)}"/>' for c in LANGS)
        alt += f'\n    <xhtml:link rel="alternate" hreflang="x-default" href="{page_url(BASE, page)}"/>'
        for code in LANGS:
            extra = video if (page == "" and code == BASE) else ""
            prio = "1.0" if (page == "" and code == BASE) else ("0.9" if page == "" else "0.85")
            urls.append(f"""  <url>
    <loc>{page_url(code, page)}</loc>
    <lastmod>{lastmod}</lastmod>
    <changefreq>weekly</changefreq>
    <priority>{prio}</priority>
{alt}{extra}
  </url>""")
    urls.append(f"""  <url>
    <loc>{SITE}/es/docs/tutoriales/</loc>
    <lastmod>{lastmod}</lastmod>
  </url>""")
    for suffix in ("", "-es"):
        urls.append(f"""  <url>
    <loc>{SITE}/manual-jap-studio{suffix}.pdf</loc>
    <xhtml:link rel="alternate" hreflang="en" href="{SITE}/manual-jap-studio.pdf"/>
    <xhtml:link rel="alternate" hreflang="es" href="{SITE}/manual-jap-studio-es.pdf"/>
    <lastmod>{lastmod}</lastmod>
    <changefreq>monthly</changefreq>
    <priority>0.8</priority>
  </url>""")
    return ('<?xml version="1.0" encoding="UTF-8"?>\n'
            '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"\n'
            '        xmlns:xhtml="http://www.w3.org/1999/xhtml"\n'
            '        xmlns:video="http://www.google.com/schemas/sitemap-video/1.1">\n'
            + "\n".join(urls) + "\n</urlset>\n")


def read(path):
    with open(path, encoding="utf-8", newline="") as f:
        return f.read()


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists() and read(path) == text:
        return
    with open(path, "w", encoding="utf-8", newline="") as f:
        f.write(text)
    print(f"wrote {path.relative_to(ROOT)}")


def extract_sources(src, ext):
    sources = [seg.masked for seg in ext.segments]
    for node in ext.attr_nodes:
        meta = node.tag == "meta" and Extractor.meta_key(node)
        sources += attr_texts_from_tag(src[node.start:node.inner_start], meta)
    for start, end in ext.jsonld:
        sources += [re.sub(r"\s+", " ", c[k]).strip() for c, k in jsonld_strings(json.loads(src[start:end]), [])]
    # Inner tags inside segments can also carry translatable attributes.
    for seg in ext.segments:
        for token, original in seg.parts.items():
            if token.startswith("<") and not token.startswith("</"):
                sources += attr_texts_from_tag(original)
    return sources


def build(args):
    parsed = []
    sources = []
    for page, path in PAGES:
        if not path.exists():
            continue
        src = fill_regions(read(path), BASE, page)
        write(path, src)
        ext = Extractor(src).run()
        parsed.append((page, src, ext))
        sources += extract_sources(src, ext)
    sources = [s for s in dict.fromkeys(sources) if worth_translating(TOKEN_RE.sub("", s))]

    missing_total = 0
    for lang in LANGS:
        if lang == BASE:
            continue
        old = load_cache(lang)
        cache = {}
        for text in sources:
            key = hashlib.sha1(text.encode()).hexdigest()[:12]
            prev = old.get(key, {})
            cache[key] = {"src": text, "t": prev.get("t")}
        if args.translate:
            fill_missing(lang, cache)
        bad = [k for k, v in cache.items() if v["t"] and not valid_translation(v["src"], v["t"])]
        for k in bad:
            print(f"[{lang}] invalid cached translation ({k}), ignoring: {cache[k]['t']!r}", file=sys.stderr)
            cache[k]["t"] = None
        save_cache(lang, cache)
        table = {v["src"]: v["t"] for v in cache.values() if v["t"]}
        missing = [v["src"] for v in cache.values() if not v["t"]]
        missing_total += len(missing)
        if missing:
            print(f"[{lang}] {len(missing)} untranslated strings (published in English)", file=sys.stderr)
        for page, src, ext in parsed:
            out_path = LANDING / lang / page / "index.html" if page else LANDING / lang / "index.html"
            write(out_path, build_page(src, ext, lang, table.get, page))

    lastmod = subprocess.run(["git", "log", "-1", "--format=%cs", "--", "landing/index.html", "landing/docs/index.html", "i18n/landing"],
                             cwd=ROOT, capture_output=True, text=True).stdout.strip()
    write(LANDING / "sitemap.xml", sitemap(lastmod or datetime.date.today().isoformat()))
    if args.strict and missing_total:
        sys.exit(f"missing {missing_total} translations")


def attr_texts_from_tag(tag_text, meta=False):
    names = ATTRS + (("content",) if meta else ())
    out = []
    for m in re.finditer(r'\s(' + "|".join(names) + r')="([^"]*)"', tag_text):
        out.append(re.sub(r"\s+", " ", html.unescape(m.group(2))).strip())
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("build", help="generate landing/<lang>/index.html and sitemap.xml")
    b.add_argument("--translate", action="store_true", help="translate missing strings with Workers AI")
    b.add_argument("--strict", action="store_true", help="exit with error if any translation is missing")
    v = sub.add_parser("validate", help="inspect a language cache without writing anything")
    v.add_argument("lang", choices=[c for c in LANGS if c != BASE])
    args = parser.parse_args()
    if args.cmd == "validate":
        validate(args.lang)
    else:
        build(args)


def validate(lang):
    cache = load_cache(lang)
    missing = [k for k, e in cache.items() if not e.get("t")]
    invalid = [k for k, e in cache.items() if e.get("t") and not valid_translation(e["src"], e["t"])]
    for k in invalid:
        print(f"invalid {k}: tokens or placeholders do not match\n  src: {cache[k]['src']}\n  t:   {cache[k]['t']}")
    print(f"[{lang}] {len(cache)} strings, {len(missing)} untranslated, {len(invalid)} invalid")
    if missing or invalid:
        sys.exit(1)


if __name__ == "__main__":
    main()
