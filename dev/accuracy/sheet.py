"""Side-by-side sheets: DrawnCPC's capture | the real CPC photo | AMSpiriT's capture, per screen.
python sheet.py <ours dir> <photos dir> <amspirit dir or -> <out.png> NAME [NAME...]"""
import sys
from PIL import Image, ImageDraw

ours, photos, amspirit, out, names = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5:]
W, H = 384, 280
rows = []
for name in names:
    cells = []
    for folder, ext in [(ours, 'png'), (photos, 'webp'), (amspirit, 'webp')]:
        try:
            im = Image.open(f'{folder}/{name}.{ext}').convert('RGB')
            im.thumbnail((W, H))
        except Exception:
            im = Image.new('RGB', (W, H), (60, 0, 0))
        cell = Image.new('RGB', (W, H), (30, 30, 30))
        cell.paste(im, ((W - im.width) // 2, (H - im.height) // 2))
        cells.append(cell)
    rows.append((name, cells))
sheet = Image.new('RGB', (3 * W + 4 * 6, len(rows) * (H + 24) + 6), (18, 18, 24))
d = ImageDraw.Draw(sheet)
for r, (name, cells) in enumerate(rows):
    y = 6 + r * (H + 24)
    d.text((8, y), f'{name}   DrawnCPC | real CPC | AMSpiriT', fill=(230, 230, 230))
    for c, cell in enumerate(cells):
        sheet.paste(cell, (6 + c * (W + 6), y + 18))
sheet.save(out)
