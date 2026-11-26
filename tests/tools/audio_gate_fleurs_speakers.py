#!/usr/bin/env python3
"""Group the FLEURS vi_vn test recordings by speaker (audio gate, 0.3.8 A2).

FLEURS publishes no speaker id, but the gate's overlapped mixes need to know which recordings are
one person. This script infers it from the voices, with an embedding model that is NOT the one the
product uses (the English VoxCeleb CAM++ of the S7 spike, the product ships the zh-en one), so the
product's own speaker engine is not graded on a grouping it made itself.

    <py312 venv>/bin/python tests/tools/audio_gate_fleurs_speakers.py \
        --wavs <dir with the FLEURS test wavs> --tsv <test.tsv> --model <embedding .onnx> \
        --out <speakers.json> [--threshold 0.55]

Needs onnxruntime, kaldi-native-fbank, numpy, scipy. Each recording is embedded; recordings of
different genders are never merged; complete-linkage clustering (every pair in a group is similar, so groups are pure but may be split) on cosine distance. A speaker is
kept only if it has at least `--min-recordings` recordings. The output maps each kept speaker
(`spk01`, ...) to its gender and recordings. The grouping is an inference: its purity is not known
(FLEURS has no ground truth), so the gate states that DER on the mixes is relative to inferred
labels. `--audit` prints the within-speaker and between-speaker similarity so a reader can judge.
"""

import argparse
import json
import sys
from pathlib import Path


def embed(session, wav: Path, fbank_opts):
    import kaldi_native_fbank as knf
    import numpy as np
    import soundfile as sf

    x, sr = sf.read(str(wav), dtype="float32")
    if x.ndim > 1:
        x = x.mean(axis=1)
    if sr != 16000:
        raise SystemExit(f"{wav}: expected 16 kHz, got {sr}")
    fb = knf.OnlineFbank(fbank_opts)
    fb.accept_waveform(16000, x.tolist())
    fb.input_finished()
    frames = np.stack([fb.get_frame(i) for i in range(fb.num_frames_ready)])
    frames = frames - frames.mean(axis=0, keepdims=True)  # feature_normalize_type: global-mean
    out = session.run(None, {"x": frames[None].astype("float32")})[0][0]
    return out / (np.linalg.norm(out) + 1e-9)


def main():
    import kaldi_native_fbank as knf
    import numpy as np
    import onnxruntime as ort
    from scipy.cluster.hierarchy import fcluster, linkage

    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--wavs", required=True, type=Path)
    ap.add_argument("--tsv", required=True, type=Path)
    ap.add_argument("--model", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--threshold", type=float, default=0.55, help="cosine distance at which clusters are cut")
    ap.add_argument("--min-recordings", type=int, default=10)
    ap.add_argument("--core", type=float, default=0.65, help="keep recordings whose cosine to the group centre is at least this")
    ap.add_argument("--method", default="complete", choices=["average", "complete"])
    ap.add_argument("--audit", action="store_true")
    a = ap.parse_args()

    opts = knf.FbankOptions()
    opts.frame_opts.dither = 0
    opts.frame_opts.snip_edges = True
    opts.mel_opts.num_bins = 80
    sess = ort.InferenceSession(str(a.model), providers=["CPUExecutionProvider"])

    rows = {}
    for line in a.tsv.read_text(encoding="utf-8").splitlines():
        f = line.split("\t")
        if len(f) >= 7:
            rows[f[1]] = {"gender": f[6], "sentence": f[0]}
    names = sorted(n for n in rows if (a.wavs / n).is_file())
    print(f"embedding {len(names)} recordings", file=sys.stderr)
    cache = a.out.parent / "fleurs_embeddings.npz"
    if cache.is_file() and list(np.load(cache)["names"]) == names:
        embs = np.load(cache)["embs"]
    else:
        embs = np.stack([embed(sess, a.wavs / n, opts) for n in names])
        np.savez(cache, names=np.array(names), embs=embs)

    speakers = []
    for gender in ("MALE", "FEMALE"):
        idx = [i for i, n in enumerate(names) if rows[n]["gender"] == gender]
        if len(idx) < 2:
            continue
        z = linkage(embs[idx], method=a.method, metric="cosine")
        labels = fcluster(z, t=a.threshold, criterion="distance")
        for lab in sorted(set(labels)):
            members = [idx[k] for k in range(len(idx)) if labels[k] == lab]
            centroid = embs[members].mean(axis=0)
            centroid /= np.linalg.norm(centroid)
            # Keep the core of the group only: recordings close to its centre.
            core = [names[m] for m in members if float(embs[m] @ centroid) >= a.core]
            if len(core) >= a.min_recordings:
                speakers.append({"gender": gender, "recordings": sorted(core), "centroid": centroid.tolist()})
    speakers.sort(key=lambda s: -len(s["recordings"]))
    for n, s in enumerate(speakers, 1):
        s["id"] = f"spk{n:02d}"
        s["sentences"] = len({rows[r]["sentence"] for r in s["recordings"]})
    # Cosine between group centres: the builder only mixes groups that are far apart.
    cen = np.array([s["centroid"] for s in speakers]) if speakers else np.zeros((0, 1))
    sim = cen @ cen.T if len(speakers) else cen
    for i, s in enumerate(speakers):
        s["centre_cosine"] = {t["id"]: round(float(sim[i, j]), 3) for j, t in enumerate(speakers) if j != i}
        del s["centroid"]

    if a.audit:
        by = {n: i for i, n in enumerate(names)}
        within, between = [], []
        for i, s in enumerate(speakers):
            e = embs[[by[r] for r in s["recordings"]]]
            sim = e @ e.T
            within.append(float((sim.sum() - len(e)) / (len(e) * (len(e) - 1))))
            for t in speakers[i + 1 :]:
                e2 = embs[[by[r] for r in t["recordings"]]]
                between.append(float((e @ e2.T).mean()))
        print(
            f"speakers kept {len(speakers)}; mean within-speaker cosine {np.mean(within):.3f}, "
            f"mean between-speaker cosine {np.mean(between):.3f} (max {np.max(between):.3f})",
            file=sys.stderr,
        )
    a.out.write_text(json.dumps({"threshold": a.threshold, "speakers": speakers}, indent=1), encoding="utf-8")
    print(f"{len(speakers)} speakers with at least {a.min_recordings} recordings -> {a.out}")


if __name__ == "__main__":
    main()
