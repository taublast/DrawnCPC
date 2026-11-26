"""Downloads Shakerland's references for one CRTC type one file at a time, 2.5 s apart: the
real-CPC photo and AMSpiriT-lite's capture of every subtest. Skips files already there.
python fetch_photos.py <shaker folder> [crtc type, default 0]"""
import json, os, sys, time, urllib.request

root = sys.argv[1]
crtc = int(sys.argv[2]) if len(sys.argv) > 2 else 0
tests = json.load(open(os.path.join(root, 'portal', 'tests.json'), encoding='utf-8'))
sources = [('photos', 'cpc/CPC'), ('lite', 'amspirit/lite-1.15')]
done = missing = 0
for test in tests:
    for sub in test['subtests']:
        if crtc not in sub.get('crtcs', []):
            continue
        parts = [test['id'], f'CRTC{crtc}'] + ([sub['subfolder']] if sub.get('subfolder') else []) + [sub['subTest']]
        for folder, arch in sources:
            out = os.path.join(root, folder, f'crtc{crtc}', f"{sub['hex']}.webp")
            if os.path.exists(out):
                continue
            os.makedirs(os.path.dirname(out), exist_ok=True)
            url = f"https://shaker.logonsystem.eu/images/{arch}/{'_'.join(parts)}.webp"
            try:
                req = urllib.request.Request(url, headers={'User-Agent': 'Mozilla/5.0'})
                data = urllib.request.urlopen(req, timeout=30).read()
                open(out, 'wb').write(data)
                done += 1
            except Exception as e:
                missing += 1
                print('missing', folder, url, e, flush=True)
            time.sleep(2.5)
print('done', done, 'missing', missing, flush=True)
