"""Grades scores.csv (match >= 0.99, close >= 0.93, else differs), totals per test, writes
per-test.csv and one side-by-side sheet per test that has non-matching screens.
python grade.py <shaker folder> <sheet.py>"""
import csv, json, os, subprocess, sys

root, sheet = sys.argv[1], sys.argv[2]
names = {t['id']: t['name'] for t in json.load(open(os.path.join(root, 'portal', 'tests.json'), encoding='utf-8'))}
rows = list(csv.DictReader(open(os.path.join(root, 'scores.csv'))))
for r in rows:
    if r['same_pixels']:
        p = float(r['same_pixels'])
        r['grade'] = 'match' if p >= 0.99 else 'close' if p >= 0.93 else 'differs'
    else:
        r['grade'] = r['verdict']
tests = {}
for r in rows:
    tests.setdefault(r['test'], []).append(r)
out = []
os.makedirs(os.path.join(root, 'sheets'), exist_ok=True)
for test, rs in tests.items():
    g = [r['grade'] for r in rs]
    n, m, c, d, x = len(g), g.count('match'), g.count('close'), g.count('differs'), g.count('not captured')
    verdict = 'pass' if m == n else 'pass, small differences' if d + x == 0 else 'differs' if m + c > 0 else 'fails'
    out.append((test, names.get(test, ''), n, m, c, d, x, verdict))
    bad = [r['ssm'] for r in rs if r['grade'] != 'match'][:12]
    if bad:
        subprocess.run([sys.executable, sheet, os.path.join(root, 'out', 'crtc0'), os.path.join(root, 'photos', 'crtc0'),
                        os.path.join(root, 'lite', 'crtc0'), os.path.join(root, 'sheets', f'{test}.png')] + bad, check=False)
with open(os.path.join(root, 'per-test.csv'), 'w', newline='') as f:
    csv.writer(f).writerows([('test', 'name', 'screens', 'match', 'close', 'differs', 'not captured', 'verdict')] + out)
tot = {k: sum(1 for r in rows if r['grade'] == k) for k in ('match', 'close', 'differs', 'not captured')}
vt = {}
for o in out:
    vt[o[-1]] = vt.get(o[-1], 0) + 1
print('screens', len(rows), tot)
print('tests', len(out), vt)
