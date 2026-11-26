import sys
sys.path.insert(0, 'tests/tools')
from a3_grid import R, mk, score
from collections import defaultdict

print('## trade-off (N = words, Y = dB over room); invented words removed / total, real words removed / total')
print('| N | Y dB | tune invented | tune real | held-out invented | held-out real |')
print('|---|---|---|---|---|---|')
for N in (1, 2, 3):
    for Y in (2, 3, 4, 5, 6, 8, 10, 12):
        t = score(mk(Y, N, 0), 'tune'); h = score(mk(Y, N, 0), 'held_out')
        print('| %d | %d | %d / %d (%.0f %%) | %d / %d (%.2f %%) | %d / %d (%.0f %%) | %d / %d (%.2f %%) |' % (
            N, Y, t[0], t[1], 100 * t[0] / t[1], t[2], t[3], 100 * t[2] / t[3],
            h[0], h[1], 100 * h[0] / h[1], h[2], h[3], 100 * h[2] / h[3]))

print()
print('## chosen rule N=2, Y=5, per set and split')
agg = defaultdict(lambda: [0, 0, 0, 0, 0.0])
rule = mk(5, 2, 0)
for r in R:
    for key in (r['lang'] + '/' + r['set'] + ' ' + r['split'],):
        a = agg[key]
        iw = r['nw'] - r['real']
        a[1] += iw; a[3] += r['real']
        if rule(r):
            a[0] += iw; a[2] += r['real']
for k, v in sorted(agg.items()):
    print('%-32s invented %3d/%3d  real %2d/%4d' % (k, v[0], v[1], v[2], v[3]))

print()
print('## invented words per hour of non-speech audio, predicted offline (probes only)')
import json, glob
perhour = defaultdict(lambda: [0, 0, 0.0])
for r in R:
    if r['kind'] != 'nonspeech':
        continue
    k = r['lang'] + '/' + r['set']
    perhour[k][0] += r['nw']
    if not rule(r):
        perhour[k][1] += r['nw']
# audio seconds per probe group: 4 clips x 120 s
for k, v in sorted(perhour.items()):
    hrs = 480 / 3600
    print('%-18s before %7.0f / h   after %7.0f / h' % (k, v[0] / hrs, v[1] / hrs))
