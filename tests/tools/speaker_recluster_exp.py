import json, glob, os, sys
import numpy as np
from scipy.optimize import linear_sum_assignment
from scipy.cluster.hierarchy import linkage, fcluster
from scipy.cluster.vq import kmeans2

SETS = os.path.expanduser(os.environ.get('SETS_DIR', '~/cm-audio-gate-data/sets'))
PR = os.path.expanduser(os.environ.get('PRINTS_DIR', '~/cm-audio-gate-data/prints-0.3.9'))
DUMPS = os.path.expanduser(os.environ.get('DUMPS_DIR', '~/cm-audio-gate-data/dumps-0.3.9'))
FR = 0.01

def ref_turns(clip_id):
    for f in glob.glob(f'{SETS}/*/{clip_id}.rttm.txt') + glob.glob(f'{SETS}/{clip_id}.rttm.txt'):
        out = []
        for l in open(f):
            p = l.split()
            if len(p) >= 3 and not l.startswith('#'):
                out.append((float(p[0]), float(p[0]) + float(p[1]), p[2]))
        return out
    raise SystemExit('no rttm ' + clip_id)

def frames(turns, n, key):
    """label matrix: list per frame of speakers (as set) -> use arrays: first speaker and count."""
    first = np.full(n, -1, int); cnt = np.zeros(n, int)
    for t in turns:
        a, b = int(t[0]/FR), min(n, int(t[1]/FR))
        k = key(t)
        sl = slice(a, b)
        newc = cnt[sl] + 1
        first[sl] = np.where(cnt[sl] == 0, k, first[sl])
        cnt[sl] = newc
    return first, cnt

def der_lite(ref, hyp, dur):
    """Share of single-speaker reference speech frames (0.25 s collar around ref boundaries removed)
    that carry the wrong hyp speaker or none, after the best one-to-one mapping; plus hyp count."""
    n = int(dur/FR) + 1
    names = sorted({r[2] for r in ref}); ri = {s: i for i, s in enumerate(names)}
    rf, rc = frames([(a, b, s) for a, b, s in ref], n, lambda t: ri[t[2]])
    hnames = sorted({h[2] for h in hyp}, key=str); hi = {s: i for i, s in enumerate(hnames)}
    hf, hc = frames(hyp, n, lambda t: hi[t[2]])
    mask = rc == 1
    for a, b, _ in ref:   # collar
        for x in (a, b):
            i0, i1 = max(0, int((x-0.25)/FR)), min(n, int((x+0.25)/FR))
            mask[i0:i1] = False
    m = np.zeros((len(names), max(1, len(hnames))))
    sel = mask & (hc >= 1)
    for r, h in zip(rf[sel], hf[sel]):
        m[r, h] += 1
    ri_, ci_ = linear_sum_assignment(-m)
    right = m[ri_, ci_].sum()
    scored = mask.sum()
    return (scored - right) / max(1, scored), len(hnames)

def unit(x): return x / np.maximum(np.linalg.norm(x, axis=1, keepdims=True), 1e-9)

def relabel_turns(fine, labels, base_turns):
    return [(t['start'], t['end'], int(l)) for t, l in zip(fine, labels)]

def agglo(E, thr):
    Z = linkage(E, method='average', metric='cosine')
    return fcluster(Z, t=thr, criterion='distance') - 1

def spectral(E, kmax=8, kfix=None, p=0.2):
    S = E @ E.T
    S = np.clip(S, 0, None)
    n = len(S)
    A = S.copy()
    k_keep = max(2, int(n*p))
    for i in range(n):          # keep the largest p share of each row
        idx = np.argsort(A[i])[:-k_keep]
        A[i, idx] = 0
    A = (A + A.T) / 2
    np.fill_diagonal(A, 0)
    d = A.sum(1) + 1e-9
    L = np.eye(n) - A / np.sqrt(np.outer(d, d))
    w, v = np.linalg.eigh(L)
    if kfix is None:
        gaps = np.diff(w[:kmax+1])
        k = int(np.argmax(gaps[1:]) + 2) if n > 3 else 1   # at least 2 clusters
        k = max(1, min(k, kmax))
    else:
        k = kfix
    V = v[:, :k]; V = V / np.maximum(np.linalg.norm(V, axis=1, keepdims=True), 1e-9)
    np.random.seed(0)
    _, lab = kmeans2(V, k, minit='++', seed=0)
    return lab

def fold(E, lab, durs, min_secs=8.0, frac=0.04):
    lab = lab.copy()
    while True:
        ks = sorted(set(lab))
        tot = sum(durs)
        small = [k for k in ks if len(ks) > 1 and (durs[lab == k].sum() < min_secs or durs[lab == k].sum() < frac*tot)]
        if not small: return lab
        k = min(small, key=lambda k: durs[lab == k].sum())
        c = {j: unit(E[lab == j].mean(0, keepdims=True))[0] for j in ks if j != k}
        ck = unit(E[lab == k].mean(0, keepdims=True))[0]
        lab[lab == k] = max(c, key=lambda j: c[j] @ ck)

def run(files):
    rows = []
    for f in files:
        d = json.load(open(f)); cid = d['id']; ref = ref_turns(cid); dur = d['audio_secs']
        nref = len({r[2] for r in ref})
        fine = d['fine']; E = unit(np.array([t['emb'] for t in fine], float)); durs = np.array([t['end']-t['start'] for t in fine])
        res = {}
        base = [(t['start'], t['end'], t['speaker']) for t in d['base']]
        res['sherpa'] = der_lite(ref, base, dur)
        ap = '%s/%s.segments.json' % (DUMPS, cid)
        if os.path.exists(ap):
            res['app'] = der_lite(ref, [(t['start'], t['end'], t['speaker']) for t in json.load(open(ap))], dur)
        # base with the same fold rule on turn level (sherpa labels as they are, folded by talk time)
        for thr in (0.5, 0.7, 0.9, 1.1):
            lab = fold(E, agglo(E, thr), durs)
            res[f'agg{thr}'] = der_lite(ref, relabel_turns(fine, lab, None), dur)
        lab = fold(E, spectral(E), durs); res['spec'] = der_lite(ref, relabel_turns(fine, lab, None), dur)
        res['spec_true'] = der_lite(ref, relabel_turns(fine, spectral(E, kfix=nref), None), dur)
        rows.append((cid, nref, res))
    return rows

if __name__ == '__main__':
    files = sorted(glob.glob(PR + '/*.prints.json'))
    rows = run(files)
    keys = list(rows[0][2].keys())
    print('clip'.ljust(34), 'ref', ' '.join(k.rjust(11) for k in keys))
    tot = {k: [0.0, 0.0, 0] for k in keys}
    for cid, nref, res in rows:
        print(cid[-32:].ljust(34), str(nref).rjust(3), ' '.join(('%4.1f%%/%d' % (100*res[k][0], res[k][1])).rjust(11) for k in keys))
        for k in keys:
            tot[k][0] += res[k][0]; tot[k][1] += abs(res[k][1]-nref); tot[k][2] += 1
    print('MEAN error / mean |count error|:')
    for k in keys:
        print(' ', k.ljust(9), '%.1f%%' % (100*tot[k][0]/tot[k][2]), '%.2f' % (tot[k][1]/tot[k][2]))

def by_split():
    m = json.load(open(SETS + '/manifest.json'))
    sp = {c['id']: c['split'] for c in m['clips']}
    rows = run(sorted(glob.glob(PR + '/*.prints.json')))
    for part in ('tune', 'held_out'):
        sel = [r for r in rows if sp.get(r[0]) == part]
        print(part, len(sel), 'clips:', ', '.join(r[0][-16:] for r in sel))
        for k in sel[0][2]:
            e = np.mean([r[2][k][0] for r in sel]); c = np.mean([abs(r[2][k][1]-r[1]) for r in sel])
            print('  ', k.ljust(9), '%.1f%%' % (100*e), '%.2f' % c)
