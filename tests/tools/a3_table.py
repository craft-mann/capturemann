import json, glob, sys
sys.path.insert(0, 'tests/tools')
import a3_sweep as s

M = json.load(open('/Users/trungtran/cm-audio-gate-data/sets/manifest.json'))
byid = {c['id']: c for c in M['clips']}


def spans(c):
    meta = byid[c['clip']]
    if meta.get('speech_spans'):
        return [(a - .5, b + .5) for a, b in meta['speech_spans']]
    if meta.get('rttm'):
        out = []
        for l in open('/Users/trungtran/cm-audio-gate-data/sets/' + meta['rttm']):
            p = l.split()
            out.append((float(p[0]) - .5, float(p[0]) + float(p[1]) + .5))
        return out
    return None


def rows():
    R = []
    for c in s.load(__import__('os').environ.get('A3_DIR', 'verification/benchmarks/hallucination-rule-0.3.8-features')):
        sp = spans(c) if c['kind'] != 'nonspeech' else []
        for ln in c['lines']:
            f = s.feats(c, ln)
            ws = [x for x in ln['words'] if x[3]]
            if not ws or c['floor'] is None:
                continue
            real = 0
            if c['kind'] != 'nonspeech':
                real = sum(1 for x in ws if sp is None or s.in_spans(x, sp))
            f.update(clip=c['clip'], set=c['set'], lang=c['language'], split=c['split'], kind=c['kind'], real=real,
                     nw=len(ws), floor=c['floor'], p20=ln['p20'], p50=ln['p50'], p80=ln['p80'], a=ln['a'], b=ln['b'],
                     rng=ln['p80'] - ln['p20'], ref=c['reference'], crange=c['p90'] - c['floor'], words=ln['words'],
                     audio=c['audio_secs'])
            R.append(f)
    return R


def q(v, p):
    v = sorted(v)
    return v[min(int(len(v) * p), len(v) - 1)]


if __name__ == '__main__':
    R = rows()
    for name, sel in [('invented(nonspeech clips)', lambda r: r['kind'] == 'nonspeech'),
                      ('real-dominant lines', lambda r: r['kind'] != 'nonspeech' and r['real'] >= 0.5 * r['nw']),
                      ('gap-invented lines in speech clips', lambda r: r['kind'] != 'nonspeech' and r['real'] < 0.5 * r['nw'])]:
        S = [r for r in R if sel(r)]
        print(name, len(S), 'words', sum(r['nw'] for r in S))
        for k in ['margin', 'rng', 'minc', 'meanc', 'lp', 'wps', 'dur', 'n', 'crange']:
            v = [r[k] for r in S if r[k] is not None]
            if v:
                print('  %-7s min %.2f p10 %.2f p50 %.2f p90 %.2f max %.2f' % (k, min(v), q(v, .1), q(v, .5), q(v, .9), max(v)))
