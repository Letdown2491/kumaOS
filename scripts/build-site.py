#!/usr/bin/env python3
"""Make the website's guide pages from docs/: scripts/build-site.py

Run it after you change a guide, then commit the pages it changes. It
also makes the What's new and Licenses pages from the text below. The
other pages in site/ are written by hand. For each release, update:

- NEWS below
- the version, size and download links in site/download.html
- the download size in site/index.html
- the version number in site/help.html
- any screenshots, shortcuts, apps, requirements and limits that changed
"""

import html
import re
from pathlib import Path

DOCS = Path(__file__).resolve().parent.parent
OUT = DOCS / 'site'
GH = 'https://github.com/Letdown2491/kumaOS'
SITE = 'https://getkumaos.com'

GUIDES = [  # doc, page, menu name
    ('docs/install.md', 'install', 'Install kumaOS'),
    ('docs/moving.md', 'moving', 'Move to kumaOS'),
    ('docs/using.md', 'using', 'Use kumaOS'),
    ('docs/configuration.md', 'settings', 'Settings reference'),
    ('docs/backups.md', 'backups', 'Back up and recover files'),
    ('docs/troubleshooting.md', 'troubleshooting', 'Fix a problem'),
    ('docs/nostr.md', 'nostr', 'Use Nostr'),
    ('docs/building.md', 'building', 'Build your own image'),
    ('docs/contract.md', 'promises', 'Our promises'),
]
PAGE = {Path(d).name: p for d, p, _ in GUIDES}

# For guides whose first paragraph makes no sense on its own in search
# results and link previews.
SUMMARIES = {
    'moving': 'Find out how to move to kumaOS from the system you have now, what to back up, and how to go back.',
    'backups': 'Use snapshots and backups to protect your files, and find out how to get them back.',
    'troubleshooting': 'Find out what’s wrong with kumaOS and how to fix it.',
}


def slug(s):
    s = re.sub(r'[`*]', '', s).lower()
    return re.sub(r'[^\w\- ]', '', s).replace(' ', '-')


def target(href):
    if href.startswith(('http', '#')):
        return href
    path, _, frag = href.partition('#')
    name = Path(path).name
    if name == 'SECURITY.md':
        # The site doesn't have the rest of that page's sections.
        return {'': 'security.html',
                'verifying-a-release': 'download.html#check',
                'reporting-a-vulnerability': 'security.html#report'}.get(
                    frag, f'{GH}/blob/main/SECURITY.md#{frag}')
    if name in PAGE:
        return PAGE[name] + '.html' + ('#' + frag if frag else '')
    linked = (DOCS / 'docs' / path).resolve()
    if linked.is_file() and DOCS in linked.parents:
        return f'{GH}/blob/main/{linked.relative_to(DOCS)}' + ('#' + frag if frag else '')
    raise SystemExit(f'no page for link {href}')


def inline(s):
    codes = []
    def keep(m):
        codes.append(f'<code>{html.escape(m[1], quote=False)}</code>')
        return f'\x00{len(codes) - 1}\x00'
    s = re.sub(r'`([^`]+)`', keep, s)
    s = html.escape(s, quote=False)
    s = re.sub(r'\[([^\]]+)\]\(([^)]+)\)',
               lambda m: f'<a href="{html.escape(target(m[2]))}">{m[1]}</a>', s)
    s = re.sub(r'\*\*(.+?)\*\*', r'<strong>\1</strong>', s, flags=re.S)
    s = re.sub(r'\x00(\d+)\x00', lambda m: codes[int(m[1])], s)
    return s.replace("'", '’') if '<code>' not in s and 'href' not in s else \
        ''.join(p if p.startswith('<') else p.replace("'", '’')
                for p in re.split(r'(<code>.*?</code>|<[^>]+>)', s, flags=re.S))


ITEM = re.compile(r'(- |\d+\. )')


def blocks(lines):
    out, i = [], 0
    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
        elif line.startswith('```'):
            j = i + 1
            while not lines[j].startswith('```'):
                j += 1
            body = '\n'.join(re.sub(r'^\$ ', '', x) for x in lines[i + 1:j])
            out.append(f'<pre tabindex="0">{html.escape(body, quote=False)}</pre>')
            i = j + 1
        elif m := re.match(r'(#{2,3}) (.+)', line):
            n = len(m[1])
            out.append(f'<h{n} id="{slug(m[2])}">{inline(m[2])}</h{n}>')
            i += 1
        elif line.startswith('>'):
            j = i
            while j < len(lines) and lines[j].startswith('>'):
                j += 1
            inner = '\n'.join(blocks([x[1:].lstrip() for x in lines[i:j]]))
            out.append(f'<div class="warn">{inner}</div>')
            i = j
        elif line.startswith('|'):
            j = i
            while j < len(lines) and lines[j].startswith('|'):
                j += 1
            rows = [[c.strip() for c in x.strip().strip('|').split('|')] for x in lines[i:j]]
            assert all(len(r) == len(rows[0]) for r in rows), rows
            head = ''.join(f'<th scope="col">{inline(c)}</th>' for c in rows[0])
            body = ''.join('<tr>' + ''.join(f'<td>{inline(c)}</td>' for c in r) + '</tr>\n' for r in rows[2:])
            out.append(f'<div class="table" tabindex="0" role="region" aria-label="Table"><table><thead><tr>{head}</tr></thead>\n<tbody>\n{body}</tbody></table></div>')
            i = j
        elif m := ITEM.match(line):
            tag = 'ul' if line.startswith('-') else 'ol'
            items, cur, width = [], None, 0
            while i < len(lines):
                cur_line = lines[i]
                if (k := ITEM.match(cur_line)) and (tag == 'ul') == cur_line.startswith('-'):
                    cur, width = [cur_line[k.end():]], k.end()
                    items.append(cur)
                elif not cur_line.strip():
                    nxt = next((x for x in lines[i + 1:] if x.strip()), '')
                    if not (nxt.startswith('  ') or (ITEM.match(nxt) and (tag == 'ul') == nxt.startswith('-'))):
                        break
                    cur.append('')
                elif cur_line.startswith('  '):
                    cur.append(cur_line[width:] if not cur_line[:width].strip() else cur_line.lstrip())
                else:
                    break
                i += 1
            lis = []
            for it in items:
                inner = blocks(it)
                if len(inner) == 1 and inner[0].startswith('<p>'):
                    inner = [inner[0][3:-4]]
                lis.append('<li>' + '\n'.join(inner) + '</li>')
            out.append(f'<{tag}>\n' + '\n'.join(lis) + f'\n</{tag}>')
        else:
            j = i
            while j < len(lines) and lines[j].strip() and not lines[j].startswith(('```', '#', '>', '|')) \
                    and not (j > i and ITEM.match(lines[j])):
                j += 1
            out.append(f'<p>{inline(chr(10).join(lines[i:j]))}</p>')
            i = j
    return out


def page_html(page, title, lead, body, guides=True):
    heads = re.findall(r'<h2 id="([^"]+)">(.*?)</h2>', '\n'.join(body), re.S)
    toc = '\n'.join(f'<a href="#{i}">{re.sub("<[^>]+>", "", t)}</a>' for i, t in heads)
    nav = '\n'.join(
        f'<a href="{n.lower()}.html"' + (' aria-current="page"' if guides and n == 'Help' else '') + f'>{n}</a>'
        for n in ('Features', 'Desktop', 'Security', 'Help', 'About', 'Download'))
    more = ''
    if guides:
        more = '<nav aria-label="Guides"><strong>All guides</strong>\n' + '\n'.join(
            f'<a href="{p}.html"' + (' aria-current="page"' if p == page else '') + f'>{n}</a>'
            for _, p, n in GUIDES) + '\n</nav>'
    text = '\n'.join(body)
    summary = html.escape(SUMMARIES.get(page) or ' '.join(html.unescape(re.sub(r'<[^>]+>', '', lead)).split()))
    (OUT / f'{page}.html').write_text(f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="description" content="{summary}">
<title>{title} | kumaOS</title>
<link rel="canonical" href="{SITE}/{page}.html">
<meta property="og:type" content="website">
<meta property="og:site_name" content="kumaOS">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{summary}">
<meta property="og:url" content="{SITE}/{page}.html">
<meta property="og:image" content="{SITE}/images/preview.jpg">
<meta property="og:image:type" content="image/jpeg">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="Mountains and dark pine trees at sunrise, with the words: kumaOS, getkumaos.com">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="favicon.ico" sizes="16x16 32x32 48x48">
<link rel="icon" href="images/icon.png" type="image/png" sizes="96x96">
<link rel="apple-touch-icon" href="images/apple-touch-icon.png">
<link rel="stylesheet" href="fonts.css">
<link rel="stylesheet" href="style.css">
</head>
<body>
<div class="page">
<header class="bar">
<div class="bar-in">
<a class="mark" href="index.html" aria-label="kumaOS home">kumaOS</a>
<nav class="links" aria-label="Main">
{nav}
<a href="{GH}">GitHub</a>
</nav>
</div>
</header>
<main>
<section class="intro">
<div class="wrap">
<h1>{title}</h1>
{lead}
</div>
</section>
<section class="main">
<div class="wrap">
<div class="side">
<nav aria-label="On this page"><strong>On this page</strong>
{toc}
</nav>
{more}
</div>
<div class="text">
{text}
</div>
</div>
</section>
</main>
<footer class="foot">
<div class="foot-in">
<strong class="mark">kumaOS</strong>
<nav class="links" aria-label="More">
<a href="help.html">Help</a>
<a href="{GH}">GitHub</a>
<a href="whats-new.html">What’s changed</a>
<a href="licenses.html">License</a>
</nav>
</div>
</footer>
</div>
</body>
</html>
''')


def split(md):
    """Title, first paragraph and the rest."""
    title, rest = md.split('\n', 1)
    parts = rest.strip().split('\n\n', 1)
    return title[2:], f'<p>{inline(parts[0])}</p>', parts[1]


LICENSES = f'''# Licenses and credits

kuma's code uses the MIT license. Other software and artwork in kumaOS have their own licenses.

## kuma's license

```
{(DOCS / 'LICENSE').read_text().strip()}
```

## Artwork and fonts on this site

- **Mountain photo:** by [Cora Leach](https://unsplash.com/photos/p0jz4pmnl9E), under the [Unsplash License](https://unsplash.com/license). We cropped and recolored it.
- **Fonts:** Gabarito, Instrument Sans and JetBrains Mono, under the [SIL Open Font License](https://openfontlicense.org).

## Included in kumaOS

- **Color emoji:** [Noto Color Emoji](https://github.com/googlefonts/noto-emoji) by Google, under the [SIL Open Font License](https://openfontlicense.org).
- **Nostr tools for Git:** [ngit](https://github.com/DanConwayDev/ngit-cli) by Dan Conway, under the [MIT license](https://opensource.org/license/mit).

This isn't a full list. The [full credits on GitHub]({GH}/blob/main/assets/CREDITS.md) have more details.
'''

NEWS = f'''# What's new

These are the main changes in our latest releases. To update, see [Keep it up to date](using.md#keep-it-up-to-date).

## 45.17.0: December 22, 2026

- kumaUI is now version 1.0.0. Its settings, bar widgets and commands keep working until version 2.0.
- Joining a password-protected Wi-Fi network from the desktop works again.
- The computer waits for the lock screen before it sleeps, so waking it never shows your desktop first.
- If your own shortcuts use `kuma-shell msg layout` with a number, add 1 to it. Keyboard layouts now count from 1.

## 45.16.0: December 15, 2026

- Dates and numbers now use US English formats unless you chose a language. To keep the old ones, run `sudo localectl set-locale LANG=C.UTF-8` and restart.
- The installer asks for your web browser, your language and whether you type Chinese, Japanese or Korean. Your answers go into your own `kuma.toml`, and one update adds the language and typing support. See [Install kumaOS](install.md).
- Orchard is built in beside Flathub, so its apps show in app stores and you can list them in your file as `orchard-rocks:app.id`.
- kumaUI is now version 0.19.0. Name workspaces and give them icons from the bar, choose the workspace an app opens on, format USB drives in Koguma, and type through Fcitx 5 in kumaUI's apps. Kuma Updates shows settings waiting for an update.

## 45.15.0: December 14, 2026

- kuma's entries in the app menu have plain names, such as Kuma Setup and Kuma Health. Type `kuma` in the app menu to find them. Show Drift and Check for Updates are gone, so unpin them if they're on your dock.
- kumaUI is now version 0.18.0. Your desktop's settings come with a written promise, and going back to an older version keeps settings it doesn't know. Emoji show in notifications again.
- [Move to kumaOS](moving.md#from-another-kumaos-computer) explains how to take your desktop's settings to another kumaOS computer.

## 45.14.0: December 13, 2026

- If you keep private Git repositories on hashtree, check their addresses. Older versions could make one public when you pushed to it. See [Use Nostr and hashtree with Git](nostr.md#use-nostr-and-hashtree-with-git).
- kumaUI is now version 0.17.0. It fixes a lock screen problem that could get in the way of unlocking after many hours. Kamuy shows your graphics card (AMD only for now) and your drives' health, and the launcher finds settings too.
- `kuma doctor` no longer warns about kumaUI programs you built yourself from the right version.

## 45.13.0: December 10, 2026

- Your own niri settings go in `~/.config/niri/user.kdl`. If you added any to `local.kdl`, move them before you update. See [the release notes]({GH}/blob/main/CHANGELOG.md).
- kumaUI is now version 0.16.1. Alt+Tab opens the shell's own app switcher, with your apps from every workspace and screen. Kuma Updates lists firmware updates too.
- `kuma clean` only removes kuma's own leftovers, not other programs' Podman images.

## 45.12.0: December 9, 2026

- The boot screen shows the kumaOS logo. On an encrypted computer, the disk unlock prompt shows it too, with larger text and a password field.
- kumaUI is now version 0.15.0. Higuma opens links to files and folders, asks before closing a tab with a program running, and marks a tab when its bell rings. Tray menus show their entries.
- `kuma update` keeps htree between builds, so it only needs GitHub when htree's version changes.

## 45.11.0: December 4, 2026

- kuma's messages are in plain words. They say what happens to your computer, and what to run next. If you have scripts that read kuma's messages, read [the release notes]({GH}/blob/main/CHANGELOG.md) before you update.
- `kuma doctor` is easier to read. It also checks that your drives are healthy, and tells you when a firmware update is waiting.
- Thunderbolt docks and devices work without a terminal, and Steam can use the gyro, touchpads and remapping on more game controllers.
- kumaUI is now version 0.14.0. Every panel works from the keyboard, and Kamuy shows your battery on laptops.

## 45.10.0: December 3, 2026

- If you use COSMIC, move to niri before you update. COSMIC is no longer supported, and [the release notes]({GH}/blob/main/CHANGELOG.md) have the steps.
- The installer works with no internet. The desktop you try is the system you install, and it now includes the manuals and fonts it used to leave out.
- The Kuma Updates panel can install new kumaOS releases, and shows them apart from Fedora updates. Checking for a release no longer asks for your password.
- kumaUI is now version 0.13.0. Keep awake, in quick settings, stops the screen from locking, and a display change that leaves you without a picture is undone after 15 seconds.
- Signing in to `kuma vm` with your SSH key works again.

## 45.9.0: December 1, 2026

- Security fixes for `kuma run`, Homebrew, the file manager, the Nostr signer and more. Read [the release notes]({GH}/blob/main/CHANGELOG.md) before you update, because some systems need extra steps.
- You can install kumaOS on real disks again. The installer asks all its questions first, and nothing is erased until you type `erase`.
- You can restore your files from a backup when you install the published system.
- If you've built your own system, `kuma upgrade` now keeps your whole setup.
- On the login screen, you can type your password without waiting for the fingerprint reader. You can also unlock the screen with a saved fingerprint.
- kumaUI is now version 0.12.0, with a new quick settings panel. Press `Super + S` to open it.
- There's a new wallpaper, and the installer is smaller.

## 45.8.0: November 24, 2026

- kumaUI is now version 0.11.0.
- We updated the `url` library to fix a security problem, [RUSTSEC-2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592.html).
- If you built your own system, `kuma doctor` now tells you when there's a newer release.

## 45.7.3: November 22, 2026

- If the service that holds your saved passwords stops, kumaOS now notices and restarts it.
- `kuma doctor` now warns you if one of your own background services needs a program that's gone.
- kumaOS now includes the files Fedora uses for fingerprint sign-in. This also stops a repeated error in the system log.

## 45.7.2: November 21, 2026

- Fixed a problem that could leave your saved passwords and Nostr signer locked after you signed in.
- Fixed an error that could stop an upgrade if you had built your own system.
- kumaUI is now version 0.10.1.

## Older releases

You can read [every release note on GitHub]({GH}/blob/main/CHANGELOG.md).
'''

for doc, page, _ in GUIDES:
    title, lead, rest = split((DOCS / doc).read_text())
    page_html(page, title.replace("'", '’'), lead, blocks(rest.split('\n')))
for page, md in (('whats-new', NEWS), ('licenses', LICENSES)):
    title, lead, rest = split(md)
    page_html(page, title.replace("'", '’'), lead, blocks(rest.split('\n')), guides=False)
