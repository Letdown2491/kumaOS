#!/usr/bin/env python3
"""Draw kuma's logo and boot screen pictures: scripts/render-art.py

assets/kuma-logo.svg is the one source of the logo. This draws, with
ImageMagick:

- the boot screen's logo, password field and dot in assets/kuma-plymouth/
- the website's icons: site/images/icon.png, site/images/apple-touch-icon.png
  (square, since Apple rounds its own corners) and site/favicon.ico

Run it after you change the logo, then run scripts/fastfetch-logo.py and
commit what changed. The boot screen pictures are drawn at three times the
size the theme shows them on a 1280x800 screen, so they stay sharp when it
scales them up for a bigger one.
"""
import subprocess
import tempfile
from contextlib import contextmanager
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOGO = ROOT / 'assets/kuma-logo.svg'
THEME = ROOT / 'assets/kuma-plymouth'
CREAM = '#F5ECAA'


def magick(*args):
    subprocess.run(['magick', *map(str, args)], check=True)


def svg(source, size, out, extra=()):
    # -strip keeps dates and tool versions out of the files, so drawing
    # the same picture twice gives the same bytes.
    magick('-background', 'none', '-density', 1200, source, '-resize', f'{size}x{size}',
           *extra, '-strip', f'PNG32:{out}')


@contextmanager
def scratch():
    # Files drawn on the way to a final picture go in a temporary folder,
    # never in assets/kuma-plymouth/: build.rs embeds every file there,
    # so one left behind by a failed run would ship in the image.
    with tempfile.TemporaryDirectory() as folder:
        yield Path(folder)


def main():
    svg(LOGO, 576, THEME / 'logo.png')
    svg(LOGO, 96, ROOT / 'site/images/icon.png')
    with scratch() as folder:
        flat = folder / 'square.svg'
        flat.write_text(LOGO.read_text().replace(' rx="30" ry="30"', ''))
        svg(flat, 180, ROOT / 'site/images/apple-touch-icon.png')
        sizes = []
        for size in (48, 32, 16):
            out = folder / f'icon-{size}.png'
            svg(LOGO, size, out)
            sizes.append(out)
        magick(*[f'PNG32:{p}' for p in sizes], ROOT / 'site/favicon.ico')

    # The password field: a 360x44 pill with a thin cream outline at half
    # strength, and the 12 px dot shown for each typed character.
    field = (f'<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="132">'
             f'<rect x="3" y="3" width="1074" height="126" rx="63" fill="none" '
             f'stroke="{CREAM}" stroke-opacity="0.5" stroke-width="4.5"/></svg>')
    dot = (f'<svg xmlns="http://www.w3.org/2000/svg" width="36" height="36">'
           f'<circle cx="18" cy="18" r="18" fill="{CREAM}"/></svg>')
    for name, text in (('field', field), ('dot', dot)):
        with scratch() as folder:
            source = folder / f'{name}.svg'
            source.write_text(text)
            magick('-background', 'none', '-density', 96, source, '-strip', f'PNG32:{THEME / name}.png')


if __name__ == '__main__':
    main()
