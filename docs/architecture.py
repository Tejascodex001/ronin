#!/usr/bin/env python3
"""Draws the picture in the README: docs/architecture-light.svg and -dark.svg. Every line goes straight down or straight across."""
import pathlib

L, C, R = (10, 180), (270, 280), (650, 200)   # the three columns: left edge, width
BOXES = [  # column, top, height, title, lines, round
    (C, 10, 60, "You", ["voice, typing or phone"], True),
    (C, 120, 70, "1. Fixed rules", ["plain commands, no model"], False),
    (C, 250, 70, "2. Quick model", ["everyday words"], False),
    (C, 380, 90, "3. Brain", ["Claude, ChatGPT, others,", "or private on this device"], False),
    (C, 550, 70, "Safety rules", ["go ahead, ask you, or never"], False),
    (C, 670, 90, "Tools", ["screen, browser, files, commands,", "calendar, documents, video"], False),
    (C, 810, 60, "Your device", ["the web and your services"], True),
    (R, 120, 200, "Done at once", ["open, scroll, volume"], False),
    (R, 380, 90, "Last look", ["is it really done?"], False),
    (R, 550, 70, "Answer", ["on the panel, and spoken"], True),
    (L, 550, 70, "Other agents", ["over MCP"], True),
]
LINES = [  # from, to, words, where the words stand, arrow at both ends
    ((410, 70), (410, 120), "", None, False),
    ((410, 190), (410, 250), "no", (422, 225, "start"), False),
    ((410, 320), (410, 380), "not sure", (422, 355, "start"), False),
    ((550, 155), (650, 155), "knows it", (600, 146, "middle"), False),
    ((550, 285), (650, 285), "sure", (600, 276, "middle"), False),
    ((550, 405), (650, 405), "finished", (600, 396, "middle"), False),
    ((650, 445), (550, 445), "not yet", (600, 464, "middle"), False),
    ((380, 470), (380, 550), "asks for a tool", (370, 515, "end"), False),
    ((440, 550), (440, 470), "what happened", (450, 515, "start"), False),
    ((410, 620), (410, 670), "", None, True),
    ((410, 760), (410, 810), "", None, True),
    ((750, 470), (750, 550), "yes", (762, 515, "start"), False),
    ((190, 585), (270, 585), "", None, False),
]

def svg(text, soft, box, edge, line):
    o = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 860 880" font-family="-apple-system, system-ui, \'Segoe UI\', Helvetica, Arial, sans-serif" font-size="15" role="img" aria-label="How Ronin fits together">',
         f'<defs><marker id="a" viewBox="0 0 10 10" refX="10" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="{line}"/></marker></defs>']
    for (x, y), (u, v), words, at, both in LINES:
        o.append(f'<path d="M{x} {y}L{u} {v}" stroke="{line}" stroke-width="1.5" fill="none" marker-end="url(#a)"{" marker-start=" + chr(34) + "url(#a)" + chr(34) if both else ""}/>')
        if at: o.append(f'<text x="{at[0]}" y="{at[1]}" text-anchor="{at[2]}" fill="{soft}" font-size="14">{words}</text>')
    for (x, w), y, h, title, rows, is_round in BOXES:
        o.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{h / 2 if is_round else 8:g}" fill="{box}" stroke="{edge}" stroke-width="1.5"/>')
        top = y + h / 2 - len(rows) * 10 + 5
        o.append(f'<text x="{x + w / 2:g}" y="{top:g}" text-anchor="middle" fill="{text}" font-weight="600" font-size="16">{title}</text>')
        for i, r in enumerate(rows): o.append(f'<text x="{x + w / 2:g}" y="{top + 20 * (i + 1):g}" text-anchor="middle" fill="{soft}">{r}</text>')
    return "\n".join(o + ["</svg>"]) + "\n"

if __name__ == "__main__":
    here = pathlib.Path(__file__).parent
    (here / "architecture-light.svg").write_text(svg("#1f2328", "#59636e", "#f6f8fa", "#0969da", "#59636e"))
    (here / "architecture-dark.svg").write_text(svg("#f0f6fc", "#9198a1", "#151b23", "#4493f8", "#9198a1"))
