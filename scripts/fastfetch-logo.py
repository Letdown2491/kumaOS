#!/usr/bin/env python3
"""Draw the website icon as fastfetch's logo.

Usage: scripts/fastfetch-logo.py > assets/fastfetch-logo.ansi

Scales site/images/icon.png to 24 pixels with ImageMagick, snaps each pixel
to the icon's two colors, and draws two pixel rows per text line with
half-block characters in 24-bit color. The result is 24 columns by 12 lines.
"""
import re
import subprocess
import sys

SIZE = 24
GREEN = (20, 84, 62)
CREAM = (245, 236, 170)

text = subprocess.run(
    ["magick", "site/images/icon.png", "-background", "none", "-filter", "Lanczos",
     "-resize", f"{SIZE}x{SIZE}", "txt:-"],
    check=True, capture_output=True, text=True,
).stdout
pixels = {}
for line in text.splitlines():
    m = re.match(r"(\d+),(\d+): \((\d+),(\d+),(\d+),(\d+)", line)
    if m:
        x, y, r, g, b, a = map(int, m.groups())
        pixels[x, y] = None if a < 128 else (CREAM if r + g + b > 420 else GREEN)


def rgb(layer, color):
    return f"\x1b[{layer};2;{color[0]};{color[1]};{color[2]}m"


out = []
for y in range(0, SIZE, 2):
    line, state = "", (None, None)
    for x in range(SIZE):
        top, bottom = pixels[x, y], pixels[x, y + 1]
        if top and bottom:
            want, char = (top, bottom), "▀"
        elif top or bottom:
            want, char = (top or bottom, None), "▀" if top else "▄"
        else:
            want, char = (None, None), " "
        if want != state:
            line += "\x1b[0m"
            if want[0]:
                line += rgb(38, want[0])
            if want[1]:
                line += rgb(48, want[1])
            state = want
        line += char
    out.append(line + "\x1b[0m")
sys.stdout.write("\n".join(out) + "\n")
