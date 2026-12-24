#!/usr/bin/env python3
"""Builds the website: website/home.html, and the guide (docs/guide/*.md) as pages.

    pip install markdown==3.11
    python3 scripts/website/build.py [folder]     # website/_site by default

The guide is written once, in docs/guide, readable on GitHub as it is. Its links to other pages of
the guide become links between pages, those to other files of the repository go to GitHub, and a
link to a page, a section or a picture that does not exist stops the build (as in CI)."""
import hashlib
import html
import json
import pathlib
import re
import shutil
import sys

import markdown

import consoles

ROOT = consoles.ROOT
SITE = ROOT / "website"
REPO = "https://github.com/Lightmaster00/borne"
URL = "https://lightmaster00.github.io/borne/"

# The guide's menu: (group, [(file, short name)]).
MENU = [
    ("Start here", [("docs/guide/README.md", "The guide"), ("docs/guide/install.md", "Install"), ("docs/guide/first-start.md", "First start"),
                    ("docs/guide/consoles.md", "Consoles and system files")]),
    ("Every day", [("docs/guide/library.md", "Your library"), ("docs/guide/playing.md", "Playing"), ("docs/guide/controllers.md", "Controllers"),
                   ("docs/guide/saves.md", "Saves"), ("docs/guide/profiles.md", "Profiles"), ("docs/guide/together.md", "Playing together")]),
    ("Reference", [("docs/guide/settings.md", "Settings"), ("docs/guide/troubleshooting.md", "When something goes wrong"),
                   ("docs/guide/privacy.md", "Privacy"), ("docs/COMPATIBILITY.md", "Where Borne runs"), ("CHANGELOG.md", "What's new")]),
]
PAGES = [p for _, group in MENU for p in group]


def slug_of(path):
    return {"docs/guide/README.md": "index", "docs/COMPATIBILITY.md": "compatibility", "CHANGELOG.md": "changelog"}.get(path, pathlib.Path(path).stem)


SLUGS = {path: slug_of(path) for path, _ in PAGES}


def anchor(text, sep="-"):
    """GitHub's anchor of a heading, so that a link works on both."""
    return re.sub(r"[^\w\- ]", "", html.unescape(text).lower()).strip().replace(" ", sep)


def version_tag(path):
    return hashlib.sha1((SITE / path).read_bytes()).hexdigest()[:8]


def layout(title, description, body, root, page):
    social = URL + "assets/social.jpg"
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(title)}</title>
<meta name="description" content="{html.escape(description)}">
<link rel="canonical" href="{URL}{page}">
<meta property="og:type" content="website">
<meta property="og:url" content="{URL}{page}">
<meta property="og:title" content="{html.escape(title)}">
<meta property="og:description" content="{html.escape(description)}">
<meta property="og:image" content="{social}">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#0C0D10">
<link rel="icon" href="{root}assets/favicon.png">
<link rel="apple-touch-icon" href="{root}assets/apple-touch-icon.png">
<link rel="preload" href="{root}assets/fonts/BricolageGrotesque-ExtraBold.ttf" as="font" type="font/ttf" crossorigin>
<link rel="stylesheet" href="{root}style.css?v={version_tag('style.css')}">
<script src="{root}site.js?v={version_tag('site.js')}" defer></script>
</head>
<body data-root="{root}">
<a class="skip" href="#main">Skip to content</a>
<div class="app">
<header class="top">
  <a href="{root}./" class="brand"><img src="{root}assets/logo.svg" alt="Borne" width="139" height="35"></a>
  <nav class="tabs" aria-label="Site">
    <a href="{root}#download">Download</a>
    <a href="{root}docs/"{' aria-current="page"' if page.startswith('docs/') else ''}>Guide</a>
    <a href="{root}docs/consoles.html">Consoles</a>
    <a href="{REPO}">GitHub</a>
  </nav>
</header>
{body}
<footer class="foot">
  <p>Free software, GPL-3.0-or-later. Not affiliated with RomM, any emulator or any console maker. Borne holds no game, BIOS or key, and links to none: use copies of games you own.</p>
  <p><a href="{root}docs/privacy.html">Privacy</a> <a href="{REPO}/blob/main/CODE_SIGNING_POLICY.md">Code signing</a> <a href="{REPO}/blob/main/SECURITY.md">Security</a> <a href="{REPO}/issues">Report a problem</a></p>
</footer>
</div>
</body>
</html>
"""


class Page:
    def __init__(self, path, name):
        self.path, self.name, self.slug = path, name, SLUGS[path]
        text = (ROOT / path).read_text()
        md = markdown.Markdown(extensions=["tables", "fenced_code", "toc"], extension_configs={"toc": {"slugify": anchor, "toc_depth": "2-3"}})
        body = md.convert(re.sub(r"<!--.*?-->", "", text, flags=re.S))
        self.title = html.unescape(re.sub("<[^>]+>", "", re.search(r"<h1[^>]*>(.*?)</h1>", body, re.S).group(1)))
        self.toc = [t for h in md.toc_tokens for t in ([h] if h["level"] == 2 else h["children"])]
        self.anchors = set(re.findall(r'\bid="([^"]+)"', body))
        self.body = body
        first = re.search(r"</h1>\s*<p>(.*?)</p>", body, re.S)
        self.description = " ".join(html.unescape(re.sub("<[^>]+>", "", first.group(1))).split())[:180] if first else self.title

    def links(self, pages, errors):
        """The Markdown's links and pictures, as the site's."""
        here = (ROOT / self.path).parent

        def one(m):
            attr, url = m.group(1), html.unescape(m.group(2))
            if re.match(r"[a-z]+:", url):
                return m.group(0)
            target, _, frag = url.partition("#")
            file = (here / target).resolve() if target else ROOT / self.path
            rel = file.relative_to(ROOT).as_posix()
            if not file.exists():
                errors.append(f"{self.path}: {url} does not exist")
                return m.group(0)
            if attr == "src":
                return f'loading="lazy" width="1600" height="900" src="../{file.relative_to(SITE).as_posix()}"'
            page = next((p for p in pages if p.path == rel), None)
            if not page:
                return f'href="{REPO}/blob/main/{rel}{"#" + frag if frag else ""}"'
            if frag and frag not in page.anchors:
                errors.append(f"{self.path}: {url}: no such section")
            to = "" if page is self else "./" if page.slug == "index" else page.slug + ".html"
            return f'href="{to}{"#" + frag if frag else ""}"'

        body = re.sub(r'\b(href|src)="([^"]*)"', one, self.body)
        body = re.sub(r"<table>.*?</table>", lambda m: f'<div class="scroll" tabindex="0">{m.group(0)}</div>', body, flags=re.S)
        body = re.sub(r"<p>(<img [^>]*>)</p>", r'<p class="shot">\1</p>', body)
        self.body = re.sub(r'<h([23]) id="([^"]+)">(.*?)</h\1>', r'<h\1 id="\2">\3 <a class="hash" href="#\2" aria-label="Link to this section">#</a></h\1>', body, flags=re.S)

    def sections(self):
        """[(anchor, heading, text)] for the search."""
        parts = re.split(r'<h[23] id="([^"]+)">(.*?)</h[23]>', self.body, flags=re.S)
        plain = lambda s: " ".join(html.unescape(re.sub("<[^>]+>", " ", re.sub(r'<a class="hash".*?</a>', "", s))).split())
        yield "", self.title, plain(re.sub(r"<h1.*?</h1>", "", parts[0], flags=re.S))
        for i in range(1, len(parts), 3):
            yield parts[i], plain(parts[i + 1]), plain(parts[i + 2])


def guide(out):
    pages, errors = [Page(p, n) for p, n in PAGES], []
    unknown = {p.relative_to(ROOT).as_posix() for p in (ROOT / "docs/guide").glob("*.md")} - set(SLUGS)
    if unknown:
        errors.append(f"not in the menu: {', '.join(sorted(unknown))}")
    for p in pages:
        p.links(pages, errors)
    if errors:
        sys.exit("\n".join(errors))
    (out / "docs").mkdir()
    index = []
    for n, p in enumerate(pages):
        menu = ""
        for group, items in MENU:
            menu += f"<p>{group}</p><ul>" + "".join(
                f'<li><a href="{"./" if SLUGS[f] == "index" else SLUGS[f] + ".html"}"{" aria-current=\"page\"" if f == p.path else ""}>{name}</a></li>' for f, name in items) + "</ul>"
        near = lambda q, cls, word: f'<a class="{cls}" href="{"./" if q.slug == "index" else q.slug + ".html"}"><small>{word}</small>{q.name}</a>'
        turn = (near(pages[n - 1], "prev", "Before") if n else "") + (near(pages[n + 1], "next", "Next") if n + 1 < len(pages) else "")
        toc = "".join(f'<li><a href="#{t["id"]}">{t["name"]}</a></li>' for t in p.toc) if 1 < len(p.toc) < 16 else ""
        body = f"""<div class="guide">
  <aside class="side">
    <div class="find"><label for="q">Search the guide</label><input id="q" type="search" placeholder="saves, BIOS, buttons…" autocomplete="off"><ol id="found" hidden></ol></div>
    <details class="menu"><summary>All pages</summary><nav aria-label="Guide">{menu}</nav></details>
  </aside>
  <main id="main" class="page">
    <article>{p.body}</article>
    <nav class="turn" aria-label="Pages">{turn}</nav>
    <p class="edit"><a href="{REPO}/edit/main/{p.path}">Improve this page on GitHub</a></p>
  </main>
  {f'<nav class="toc" aria-label="On this page"><p>On this page</p><ul>{toc}</ul></nav>' if toc else ''}
</div>"""
        name = "" if p.slug == "index" else p.slug + ".html"
        (out / "docs" / f"{p.slug}.html").write_text(layout(f"{p.title} · Borne" if p.slug != "index" else p.title, p.description, body, "../", "docs/" + name))
        if p.slug != "changelog":
            index += [{"u": name + ("#" + a if a else ""), "p": p.name, "h": h, "t": t[:1500]} for a, h, t in p.sections()]
    (out / "docs/search.json").write_text(json.dumps(index, ensure_ascii=False, separators=(",", ":")))
    return ["docs/" + ("" if p.slug == "index" else p.slug + ".html") for p in pages]


def home(out):
    families = consoles.families()
    total = sum(len(rows) for _, rows in families)
    shelves = "".join(f"<div><h3>{html.escape(f)}</h3><p>{', '.join(html.escape(r[0]) for r in rows)}</p></div>" for f, rows in families)
    body = (SITE / "home.html").read_text().replace("{{consoles}}", shelves).replace("{{total}}", str(total)).replace("{{repo}}", REPO)
    for link in re.findall(r'(?:src|href|data-shot)="((?:docs|assets)/[^"#]*)', body):
        if not (out / link / "index.html" if link.endswith("/") else out / link).exists():
            sys.exit(f"website/home.html: {link} does not exist")
    (out / "index.html").write_text(layout("Borne: your RomM library, played from the couch",
                                          "Borne turns your RomM server into a couch console on Linux, macOS and Windows. Pick a game with the controller: it is downloaded, its emulator set up, and your saves kept on RomM.",
                                          body, "", ""))


def main():
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else SITE / "_site").resolve()
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    shutil.copytree(SITE / "assets", out / "assets")
    for f in ("style.css", "site.js"):
        shutil.copy(SITE / f, out / f)
    urls = guide(out)
    home(out)
    (out / "404.html").write_text(layout("Page not found · Borne", "This page does not exist.",
                                         '<main id="main" class="lost"><h1>This page is not on the shelf.</h1><p>It may have moved. The <a href="/borne/docs/">guide</a> has a search.</p></main>', "/borne/", "404.html"))
    (out / "sitemap.xml").write_text('<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">' + "".join(f"<url><loc>{URL}{u}</loc></url>" for u in [""] + urls) + "</urlset>\n")
    print(f"{len(urls) + 1} pages in {out}")


if __name__ == "__main__":
    main()
