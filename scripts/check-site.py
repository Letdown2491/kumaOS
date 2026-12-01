#!/usr/bin/env python3
"""Check the website: scripts/check-site.py site

Looks for broken links, missing files, things loaded from other sites,
missing link previews, and basic page problems. It never uses the network, so it does not check
links to other sites.
"""

import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit

# Attributes that load a file, where an <a href> only links to one.
LOADS = {"src", "srcset", "poster", "data"}
# <link> types that only describe the page.
DESCRIBES = {"canonical", "alternate", "me", "license"}
SITE = "https://getkumaos.com/"
# What apps use to show a preview of a link. Each page needs one of each.
PREVIEW = [
    "og:type", "og:site_name", "og:title", "og:description", "og:url",
    "og:image", "og:image:type", "og:image:width", "og:image:height",
    "og:image:alt", "twitter:card",
]


class Page(HTMLParser):
    def __init__(self, text):
        super().__init__()
        self.problems, self.links, self.loads = [], [], []
        self.ids, self.css = set(), []
        self.meta, self.canonical, self.icons = {}, [], set()
        self.lang = self.viewport = self.doctype = False
        self.title, self.headings = "", 0
        self.inside = None
        self.feed(text)
        self.close()

    def handle_decl(self, decl):
        self.doctype |= decl.lower() == "doctype html"

    def handle_starttag(self, tag, attrs):
        names = dict(attrs)
        self.inside = tag if tag in ("title", "style") else None
        if tag == "base":
            self.problems.append("<base> changes where every link goes")
        self.lang |= tag == "html" and bool(names.get("lang"))
        self.viewport |= tag == "meta" and names.get("name") == "viewport"
        if tag == "meta":
            name = names.get("property") or names.get("name")
            self.meta.setdefault(name, []).append((names.get("content") or "").strip())
        if tag == "link":
            kinds = (names.get("rel") or "").lower().split()
            self.icons |= {"icon", "apple-touch-icon"} & set(kinds)
            if "canonical" in kinds:
                self.canonical.append(names.get("href"))
        self.headings += tag == "h1"
        if names.get("id"):
            if names["id"] in self.ids:
                self.problems.append(f"id {names['id']!r} is used twice")
            self.ids.add(names["id"])
        if tag == "img":
            for need in ("alt", "width", "height"):
                # alt="" is right for a picture that is only decoration
                if names.get(need) is None:
                    self.problems.append(f"{names.get('src')}: <img> has no {need}")
        if names.get("style"):
            self.css.append(names["style"])
        for key, value in attrs:
            if value is None:
                continue
            if key in ("href", "xlink:href") and tag != "link":
                (self.links if tag in ("a", "area") else self.loads).append(value)
            elif key == "href":
                kinds = set((names.get("rel") or "").lower().split())
                (self.links if kinds and kinds <= DESCRIBES else self.loads).append(value)
            elif key == "srcset":
                self.loads += [part.split()[0] for part in value.split(",") if part.split()]
            elif key in LOADS:
                self.loads.append(value)

    def handle_endtag(self, tag):
        if tag == self.inside:
            self.inside = None

    def handle_data(self, data):
        if self.inside == "title":
            self.title += data
        elif self.inside == "style":
            self.css.append(data)

    def check(self):
        for ok, problem in [
            (self.doctype, "no <!doctype html>"),
            (self.lang, "<html> has no lang"),
            (self.viewport, "no viewport <meta>, so phones show it tiny"),
            (self.title.strip(), "no <title>"),
            (self.headings == 1, f"{self.headings} <h1> headings, not one"),
        ]:
            if not ok:
                self.problems.append(problem)
        return self.problems

    def check_preview(self, name, root):
        for key in ["description", *PREVIEW]:
            found = self.meta.get(key, [])
            if len(found) != 1 or not found[0]:
                self.problems.append(f"needs one {key} <meta> with text in it")
        for kind in sorted({"icon", "apple-touch-icon"} - self.icons):
            self.problems.append(f'no <link rel="{kind}">')

        def first(key):
            return self.meta.get(key, [""])[0]

        url = SITE + ("" if name == "index.html" else name)
        if self.canonical != [url]:
            self.problems.append(f"needs one canonical link, to {url}")
        if first("og:url") != url:
            self.problems.append(f"og:url should be {url}")
        if self.title.strip() not in (first("og:title"), first("og:title") + " | kumaOS"):
            self.problems.append("og:title does not match <title>")
        if first("og:description") != first("description"):
            self.problems.append("og:description does not match the description")
        # Apps load this from outside the website, so it has to be a full
        # address. It also has to be one of our own files.
        image = first("og:image")
        path = (root / image.removeprefix(SITE)).resolve()
        if not image.startswith(SITE) or root not in path.parents or not path.is_file():
            self.problems.append(f"og:image {image} is not a file on this website")


def css_loads(css):
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    found = re.findall(r"""url\(\s*["']?([^"')]+)""", css)
    return found + re.findall(r"""@import\s+["']([^"']+)""", css)


def main(root):
    root = Path(root).resolve()
    if not root.is_dir():
        print("there is no website yet")
        return 0
    problems, pages = [], {}
    for path in sorted(root.rglob("*")):
        # Publishing follows links, so one could publish any file.
        if path.is_symlink():
            problems.append(f"{path.relative_to(root)}: is a symbolic link")
        elif path.suffix == ".html":
            pages[path] = Page(path.read_text(encoding="utf-8"))
    if not (root / "index.html").is_file():
        problems.append("index.html is missing")

    def follow(source, url, loads):
        name = source.relative_to(root)
        parts = urlsplit(url.strip())
        if loads and parts.scheme == "data":
            return
        if parts.scheme or parts.netloc:
            if loads:
                problems.append(f"{name}: loads {url} from another site")
            elif parts.scheme not in ("https", "mailto"):
                problems.append(f"{name}: {url} should start with https://")
            return
        target = source
        if parts.path:
            base = root if parts.path.startswith("/") else source.parent
            target = (base / unquote(parts.path).lstrip("/")).resolve()
            if target != root and root not in target.parents:
                problems.append(f"{name}: {url} is outside the website")
                return
            if target.is_dir():
                target /= "index.html"
            # GitHub Pages serves /install from install.html
            elif not target.exists() and not target.suffix:
                target = target.with_name(target.name + ".html")
            hidden = any(part.startswith(".") for part in target.relative_to(root).parts)
            if not target.is_file() or hidden:
                problems.append(f"{name}: {url} does not exist")
                return
        fragment = unquote(parts.fragment)
        if fragment and target in pages and fragment not in pages[target].ids | {"top"}:
            problems.append(f"{name}: nothing on that page has the id in {url}")

    for path, page in pages.items():
        page.check_preview(path.relative_to(root).as_posix(), root)
        problems += [f"{path.relative_to(root)}: {problem}" for problem in page.check()]
        for url in page.links:
            follow(path, url, False)
        for url in page.loads + [url for css in page.css for url in css_loads(css)]:
            follow(path, url, True)
    for path in sorted(root.rglob("*.css")):
        if not path.is_symlink():
            for url in css_loads(path.read_text(encoding="utf-8")):
                follow(path, url, True)

    for problem in problems:
        print(f"::error::{problem}")
    if not problems:
        print(f"checked {len(pages)} pages")
    return bool(problems)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: check-site.py FOLDER")
    sys.exit(main(sys.argv[1]))
