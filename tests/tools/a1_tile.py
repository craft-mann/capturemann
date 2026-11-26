#!/usr/bin/env python3
"""Tile short reference clips end to end into one long file with a matching reference (A1, 0.3.8).

    python3 -I tests/tools/a1_tile.py --out <dir> --name tile1h --secs 3600 clip1.wav clip2.wav ...

Each clip `<c>.wav` has `<c>.txt` (reference words) and `<c>.rttm.txt` (`start duration speaker`)
beside it. The clips are repeated in order until `--secs` is reached (the last tile is cut at a
clip end, so the length is a little over `--secs` at most one clip). Writes `<name>.wav` (16 kHz
mono 16-bit), `<name>.txt` and `<name>.rttm.txt` with the shifted times. **A tiled file is a
stand-in: the same few minutes of speech repeat, so it says how memory and the stitching of
pieces and windows behave over a long file, not how a real long meeting reads.** Speaker names
repeat as in the clips, so the clips should come from one meeting group (same people).
"""

import argparse
import subprocess
import sys
import wave
from pathlib import Path


def duration(path: Path) -> float:
    with wave.open(str(path)) as w:
        return w.getnframes() / w.getframerate()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--name", required=True)
    ap.add_argument("--secs", type=float, required=True)
    ap.add_argument("clips", nargs="+")
    a = ap.parse_args()
    clips = [Path(c) for c in a.clips]
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    order, total = [], 0.0
    while total < a.secs:
        for c in clips:
            order.append((c, total))
            total += duration(c)
            if total >= a.secs:
                break
    wav = out / f"{a.name}.wav"
    listing = out / f"{a.name}.concat.txt"
    listing.write_text("".join(f"file '{c.resolve()}'\n" for c, _ in order))
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "concat", "-safe", "0", "-i", str(listing),
         "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le", str(wav)],
        check=True,
    )
    listing.unlink()
    text, rttm = [], []
    for c, at in order:
        text.append(c.with_suffix(".txt").read_text().strip())
        for line in c.with_suffix("").with_suffix(".rttm.txt").read_text().splitlines():
            s, d, who = line.split()[:3]
            rttm.append(f"{float(s) + at:.3f} {d} {who}")
    (out / f"{a.name}.txt").write_text("\n".join(text) + "\n")
    (out / f"{a.name}.rttm.txt").write_text("\n".join(rttm) + "\n")
    print(f"{wav}: {total:.1f} s from {len(order)} clips", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
