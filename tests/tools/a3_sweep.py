#!/usr/bin/env python3
"""A3 offline sweep: reads the JSON lines of `a3_features` (one file per set) and evaluates
candidate rules for the hallucination guard. Not shipped. Usage: a3_sweep.py <dir with *.jsonl>"""
import glob, json, sys, itertools

def load(d):
    clips = []
    for f in sorted(glob.glob(d + "/*.jsonl")):
        for l in open(f):
            l = l.strip()
            if l.startswith("{"):
                clips.append(json.loads(l))
    return clips

def seg_stats(clip, a, b):
    """no_speech max, avg_logprob min over the non-careful segments overlapping a..b (fallback: all)."""
    over = [s for s in clip["segments"] if s[0] < b and s[1] > a]
    if not over:
        return None, None
    return max(s[2] for s in over), min(s[3] for s in over)

def feats(clip, ln):
    w = [x for x in ln["words"] if x[3]]
    n = len(w)
    dur = max(ln["b"] - ln["a"], 1e-3)
    conf = [x[2] for x in w] or [1.0]
    ns, lp = seg_stats(clip, ln["a"], ln["b"])
    return dict(n=n, dur=dur, wps=n / dur, minc=min(conf), meanc=sum(conf) / len(conf),
                margin=ln["p80"] - clip["floor"], ns=ns, lp=lp, over10=ln["over10"],
                silent=ln["silent_frac"], range=clip["p90"] - clip["floor"])

def in_spans(x, spans):
    m = (x[0] + x[1]) / 2
    return any(a <= m <= b for a, b in spans)

def clip_spans(clip):
    s = clip.get("speech_spans")
    return [(a - 0.5, b + 0.5) for a, b in s] if s else None

def evaluate(clips, rule):
    """-> dict per clip id: (invented_words_removed, invented_words_total, real_removed, real_total)."""
    out = {}
    for c in clips:
        spans = [] if c["kind"] == "nonspeech" else clip_spans(c)
        inv = invt = real = realt = 0
        for ln in c["lines"]:
            f = feats(c, ln)
            drop = rule(c, ln, f)
            for x in ln["words"]:
                if not x[3]:
                    continue
                isreal = spans is not None and (c["kind"] != "nonspeech") and in_spans(x, spans)
                if spans is None and c["kind"] != "nonspeech":
                    isreal = True  # speech clip with no known spans: all words counted as real
                if isreal:
                    realt += 1; real += drop
                else:
                    invt += 1; inv += drop
        out[c["clip"]] = (inv, invt, real, realt)
    return out

if __name__ == "__main__":
    clips = load(sys.argv[1])
    for c in clips:
        print(c["clip"], c["kind"], c["split"], "lines", len(c["lines"]), "floor %.1f p90 %.1f ref %s" % (c["floor"], c["p90"], c["reference"]))
