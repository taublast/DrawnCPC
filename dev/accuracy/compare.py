"""Compares DrawnCPC's Shaker captures with AMSpiriT-lite's, screen by screen.

Both are mapped to the CPC's 27 colours (nearest, three levels a channel), aligned by the shift that
matches most pixels (the two emulators frame the border differently), then scored: the share of
pixels of the same colour where both have a picture. Writes scores.csv and prints the summary.
python compare.py <shaker folder>"""
import csv, json, os, sys
import numpy as np
from PIL import Image

root = sys.argv[1]
LEVELS = np.array([0, 128, 255])


def cpc(path):
    a = np.asarray(Image.open(path).convert('RGB'), dtype=np.int16)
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
    a, b = cpc(ours), cpc(ref)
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
    return best


tests = json.load(open(os.path.join(root, 'portal', 'tests.json'), encoding='utf-8'))
rows = []
for test in tests:
    for sub in test['subtests']:
        if 0 not in sub.get('crtcs', []):
            continue
        code = sub['hex'].upper()
        ours = os.path.join(root, 'out', 'crtc0', f'{code}.png')
        ref = os.path.join(root, 'lite', 'crtc0', f"{sub['hex']}.webp")
        name = f"{test['id']}_{sub.get('subfolder') + '_' if sub.get('subfolder') else ''}{sub['subTest']}"
        if not os.path.exists(ours):
            rows.append((test['id'], name, code, 'not captured', '', '', ''))
            continue
        if not os.path.exists(ref):
            rows.append((test['id'], name, code, 'no reference', '', '', ''))
            continue
        m, dy, dx = score(ours, ref)
        verdict = 'match' if m >= 0.995 else 'close' if m >= 0.97 else 'differs'
        rows.append((test['id'], name, code, verdict, f'{m:.4f}', dy, dx))
with open(os.path.join(root, 'scores.csv'), 'w', newline='') as f:
    csv.writer(f).writerows([('test', 'screen', 'ssm', 'verdict', 'same_pixels', 'dy', 'dx')] + rows)
count = {}
for r in rows:
    count[r[3]] = count.get(r[3], 0) + 1
print(count)
