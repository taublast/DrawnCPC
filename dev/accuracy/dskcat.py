"""Lists the files on a CPC disk image (DSK or extended DSK): format (data / system) and names."""
import sys

for path in sys.argv[1:]:
    d = open(path, 'rb').read()
    ext = d[:8] == b'EXTENDED'
    tracks, sides = d[0x30], d[0x31]
    off = 0x100
    sizes = [d[0x34 + i] * 256 for i in range(tracks * sides)] if ext else [int.from_bytes(d[0x32:0x34], 'little')] * (tracks * sides)
    t0 = d[off:off + sizes[0]]
    n = t0[0x15]
    infos = [t0[0x18 + 8 * i:0x20 + 8 * i] for i in range(n)]
    ids = [i[2] for i in infos]
    first = min(ids)
    fmt = 'data' if first == 0xC1 else 'system' if first == 0x41 else hex(first)
    # Directory: first 4 sectors of the first data track (track 0 for data, track 2 for system).
    track = 0 if fmt == 'data' else 2
    o = off + sum(sizes[:track])
    t = d[o:o + sizes[track]]
    n = t[0x15]
    infos = [t[0x18 + 8 * i:0x20 + 8 * i] for i in range(n)]
    data = t[0x100:]
    secs = {}
    p = 0
    for i in infos:
        size = 128 << i[3]
        secs[i[2]] = data[p:p + size]
        p += size
    directory = b''.join(secs.get(first + k, b'') for k in range(4))
    names = set()
    for e in range(0, len(directory), 32):
        ent = directory[e:e + 32]
        if ent[0] == 0xE5 or len(ent) < 12:
            continue
        name = bytes(c & 0x7F for c in ent[1:9]).decode('ascii', 'replace').strip()
        extn = bytes(c & 0x7F for c in ent[9:12]).decode('ascii', 'replace').strip()
        names.add(f'{name}.{extn}')
    print(path.split('\\')[-1].split('/')[-1], fmt, sorted(names))
