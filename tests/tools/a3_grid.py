import sys, itertools
sys.path.insert(0, 'tests/tools')
from a3_table import rows

R = rows()


def score(rule, split):
    inv = invt = real = realt = 0
    per = {}
    for r in R:
        if r['split'] != split:
            continue
        # words in line: invented = nw - real (nonspeech clips: real=0)
        invw, realw = r['nw'] - r['real'], r['real']
        invt += invw
        realt += realw
        if rule(r):
            inv += invw
            real += realw
            k = r['lang'] + '/' + r['set']
            per.setdefault(k, [0, 0])
            per[k][0] += invw
            per[k][1] += realw
    return inv, invt, real, realt, per


def mk(Y, N, S):
    return lambda r: r['n'] >= N and r['margin'] < Y and r['minc'] >= S


if __name__ == '__main__':
    print('rule  | tune: inv removed/total, real removed/total | held_out')
    for N in (1, 2, 3, 5):
        for S in (0.0, 0.5, 0.9, 0.97):
            for Y in (2, 4, 6, 8, 10, 12, 14):
                t = score(mk(Y, N, S), 'tune')
                h = score(mk(Y, N, S), 'held_out')
                print('N%d S%.2f Y%2d | tune inv %d/%d real %d/%d (%.2f%%) | held inv %d/%d real %d/%d (%.2f%%)' % (
                    N, S, Y, t[0], t[1], t[2], t[3], 100 * t[2] / t[3], h[0], h[1], h[2], h[3], 100 * h[2] / h[3]))
