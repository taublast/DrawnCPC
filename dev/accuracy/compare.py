"""Compares DrawnCPC's Shaker captures with AMSpiriT-lite's, screen by screen.

AMSpiriT-lite's captures are lossy WebP (colour at half resolution, which smears 1-line stripes), so
DrawnCPC's capture goes through the same compression first. Both are then mapped to the CPC's 27
colours (nearest, three levels a channel), aligned by the shift that matches most pixels (the two
emulators frame the border differently), and scored: the share of pixels whose channels are all
within TOLERANCE of the reference's.
Writes scores.csv (scores-crtcN.csv for another type) and prints the summary.
python compare.py <shaker folder> [captures folder, default <shaker folder>/out] [CRTC type, default 0]"""
import csv, io, json, os, sys
import numpy as np
from PIL import Image

root = sys.argv[1]
captures = sys.argv[2] if len(sys.argv) > 2 else os.path.join(root, 'out')
crtc = int(sys.argv[3]) if len(sys.argv) > 3 else 0
LEVELS = np.array([0, 128, 255])


# Two pixels are the same colour when every channel is within this of the other's: the CPC's levels
# are 128 apart, and WebP moves a 1-line stripe's colour up to about half a level.
TOLERANCE = 60


def rgb(path, webp=False):
    img = Image.open(path).convert('RGB')
    if webp:
        buf = io.BytesIO()
        img.save(buf, 'WEBP', quality=90)
        img = Image.open(io.BytesIO(buf.getvalue())).convert('RGB')
    return np.asarray(img, dtype=np.int16)


def cpc(path, webp=False):
    a = rgb(path, webp)
    idx = np.abs(a[..., None] - LEVELS).argmin(-1)  # per channel: 0, 1, 2
    return idx[..., 0] * 9 + idx[..., 1] * 3 + idx[..., 2]


def best_shift(a, b, span_y=40, span_x=40, step=2):
    h, w = min(a.shape[0], b.shape[0]), min(a.shape[1], b.shape[1])
    best = (-1.0, 0, 0)
    for dy in range(-span_y, span_y + 1, step):
        for dx in range(-span_x, span_x + 1, step):
            ya, yb = max(0, dy), max(0, -dy)
            xa, xb = max(0, dx), max(0, -dx)
            hh, ww = min(a.shape[0] - ya, b.shape[0] - yb), min(a.shape[1] - xa, b.shape[1] - xb)
            if hh < h // 2 or ww < w // 2:
                continue
            m = (a[ya:ya + hh:2, xa:xa + ww:2] == b[yb:yb + hh:2, xb:xb + ww:2]).mean()
            if m > best[0]:
                best = (m, dy, dx)
    return best


def score(ours, ref):
    a, b = cpc(ours, webp=True), cpc(ref)
    _, dy, dx = best_shift(a, b)
    # Refine to the pixel around the coarse shift.
    best = (-1.0, dy, dx)
    for y in range(dy - 2, dy + 3):
        for x in range(dx - 2, dx + 3):
            ya, yb = max(0, y), max(0, -y)
            xa, xb = max(0, x), max(0, -x)
            hh, ww = min(a.shape[0] - ya, b.shape[0] - yb), min(a.shape[1] - xa, b.shape[1] - xb)
            m = (a[ya:ya + hh, xa:xa + ww] == b[yb:yb + hh, xb:xb + ww]).mean()
            if m > best[0]:
                best = (m, y, x)
    # Score at that shift with a tolerance: nearest-colour mapping flips a smeared stripe that sits
    # near the middle between two levels, in one picture and not in the other.
    _, y, x = best
    a, b = rgb(ours, webp=True), rgb(ref)
    ya, yb = max(0, y), max(0, -y)
    xa, xb = max(0, x), max(0, -x)
    hh, ww = min(a.shape[0] - ya, b.shape[0] - yb), min(a.shape[1] - xa, b.shape[1] - xb)
    same = (np.abs(a[ya:ya + hh, xa:xa + ww] - b[yb:yb + hh, xb:xb + ww]).max(-1) < TOLERANCE).mean()
    return same, y, x


tests = json.load(open(os.path.join(root, 'portal', 'tests.json'), encoding='utf-8'))
rows = []
for test in tests:
    for sub in test['subtests']:
        if crtc not in sub.get('crtcs', []):
            continue
        code = sub['hex'].upper()
        ours = os.path.join(captures, f'crtc{crtc}', f'{code}.png')
        ref = os.path.join(root, 'lite', f'crtc{crtc}', f"{sub['hex']}.webp")
        name = f"{test['id']}_{sub.get('subfolder') + '_' if sub.get('subfolder') else ''}{sub['subTest']}"
        if not os.path.exists(ours):
            rows.append((test['id'], name, code, 'not captured', '', '', ''))
            continue
        # A reference the site does not have was saved as its HTML error page, not a WebP.
        if not os.path.exists(ref) or open(ref, 'rb').read(4) != b'RIFF':
            rows.append((test['id'], name, code, 'no reference', '', '', ''))
            continue
        m, dy, dx = score(ours, ref)
        verdict = 'match' if m >= 0.995 else 'close' if m >= 0.97 else 'differs'
        rows.append((test['id'], name, code, verdict, f'{m:.4f}', dy, dx))
with open(os.path.join(root, 'scores.csv' if crtc == 0 else f'scores-crtc{crtc}.csv'), 'w', newline='') as f:
    csv.writer(f).writerows([('test', 'screen', 'ssm', 'verdict', 'same_pixels', 'dy', 'dx')] + rows)
count = {}
for r in rows:
    count[r[3]] = count.get(r[3], 0) + 1
print(count)
