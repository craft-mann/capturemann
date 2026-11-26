#!/usr/bin/env python3
"""Build the audio quality gate's sets (0.3.8, A2) from public corpora, outside the repository.

    <venv>/bin/python -I tests/tools/audio_gate_build_sets.py --data ~/cm-audio-gate-data --out ~/cm-audio-gate-data/sets

Inputs (all under --data; how each is fetched and its licence: docs/development/audio-gate.md):
  en/            the clips of `tests/tools/make_reference_clips.py` (PriMock57, AMI), run first
  vi/cache/test  the FLEURS vi_vn test wavs and vi/cache/test.tsv
  vi/speakers.json   FLEURS speakers inferred by `audio_gate_fleurs_speakers.py`
  rir/sim        OpenSLR SLR26 simulated room impulse responses (16 kHz)
Outputs (--out): `<set>/<clip>.wav` (16 kHz mono 16-bit), `.txt` reference, `.rttm.txt` turns, and
`manifest.json` with every clip, its split (`tune` or `held_out`: alternate clips of a set, so
A3's thresholds are fitted on `tune` and checked on `held_out`), its licence and a SHA-256.
Everything synthetic uses a fixed seed: rebuilding gives identical files.

Sets: en_primock, en_ami (real), vi_fleurs (clean read speech joined with room-noise gaps),
vi_farfield (the same three clips through a room impulse response, lowered and with room noise),
vi_mix (2, 3 and 4 inferred FLEURS speakers taking turns with overlaps, each at its own place in
the room, plus room noise), probe_room, probe_muted, probe_music (no speech: any word is invented;
decoded once as English and once as Vietnamese).
"""

import argparse
import hashlib
import json
import random
import shutil
import sys
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import butter, fftconvolve, lfilter

SR = 16000
SEED = 20261126


def db(x):
    return 10 ** (x / 20.0)


def rms(x):
    return float(np.sqrt(np.mean(np.square(x)) + 1e-20))


def write(path: Path, x):
    path.parent.mkdir(parents=True, exist_ok=True)
    x = np.clip(x, -1.0, 1.0)
    sf.write(str(path), x, SR, subtype="PCM_16")


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    h.update(path.read_bytes())
    return h.hexdigest()


# ---- noise and music synthesis (licence-free: generated here) ----------------------------


def white(rng, n):
    return rng.standard_normal(n).astype(np.float64)


def pink(rng, n):
    """Pink noise by filtering white noise (Paul Kellet's refined filter)."""
    b = [0.049922035, -0.095993537, 0.050612699, -0.004408786]
    a = [1, -2.494956002, 2.017265875, -0.522189400]
    return lfilter(b, a, white(rng, n))


def scale_to(x, level_db):
    return x * (db(level_db) / rms(x))


def hum(n, base=50.0, level_db=-62.0):
    t = np.arange(n) / SR
    x = sum(np.sin(2 * np.pi * base * k * t + k) / k for k in (1, 2, 3, 5))
    return scale_to(x, level_db)


def room_noise(rng, n, level_db, hum_db=None):
    """Room tone: pink noise with a low-frequency tilt and a slow level wander, optionally hum."""
    x = scale_to(pink(rng, n), level_db)
    t = np.arange(n) / SR
    x *= 1.0 + 0.15 * np.sin(2 * np.pi * 0.11 * t + rng.uniform(0, 6.28))
    if hum_db is not None:
        x += hum(n, 50.0, hum_db)
    return x


def fan_noise(rng, n, level_db):
    b, a = butter(2, [100 / (SR / 2), 800 / (SR / 2)], btype="band")
    x = lfilter(b, a, white(rng, n))
    t = np.arange(n) / SR
    x *= 1.0 + 0.3 * np.sin(2 * np.pi * 0.3 * t)
    return scale_to(x, level_db)


def clicks(rng, n, peak_db, mean_gap=1.6):
    """Keyboard-like clicks: 8 to 30 ms decaying noise bursts at random times."""
    x = np.zeros(n)
    pos = int(rng.uniform(0.3, 2) * SR)
    while pos < n - SR // 10:
        ln = int(rng.uniform(0.008, 0.03) * SR)
        burst = white(rng, ln) * np.exp(-np.linspace(0, 6, ln))
        x[pos : pos + ln] += burst / np.max(np.abs(burst)) * db(peak_db)
        pos += int(rng.exponential(mean_gap) * SR) + SR // 20
    return x


def tone_note(freq, dur, kind="pad"):
    t = np.arange(int(dur * SR)) / SR
    harmonics = {"pad": (1, 0.5, 0.25, 0.12), "saw": (1, 0.5, 0.33, 0.25, 0.2, 0.16)}[kind]
    x = sum(a * np.sin(2 * np.pi * freq * (k + 1) * t) for k, a in enumerate(harmonics))
    attack, release = 0.05, 0.3
    env = np.minimum(1, t / attack) * np.minimum(1, np.maximum(0, (dur - t) / release))
    return x * env


def pluck(rng, freq, dur):
    """Karplus-Strong string."""
    n = int(dur * SR)
    period = max(2, int(SR / freq))
    buf = rng.uniform(-1, 1, period)
    out = np.empty(n)
    for i in range(n):
        out[i] = buf[i % period]
        buf[i % period] = 0.5 * (buf[i % period] + buf[(i + 1) % period]) * 0.998
    return out


def music_bed(rng, n, style, level_db):
    secs = n / SR
    x = np.zeros(n)
    chords = [(220.0, 277.18, 329.63), (174.61, 220.0, 261.63), (196.0, 246.94, 293.66), (164.81, 207.65, 246.94)]
    beat = 60.0 / (84 if style != "dance" else 120)
    if style == "pad":
        t0, k = 0.0, 0
        while t0 < secs:
            for f in chords[k % 4]:
                note = tone_note(f, beat * 4 + 0.3, "pad")
                a = int(t0 * SR)
                x[a : a + len(note)] += note[: n - a] if a + len(note) > n else note
            t0 += beat * 4
            k += 1
    elif style == "arpeggio":
        t0, k = 0.0, 0
        while t0 < secs:
            f = chords[(int(t0 / (beat * 8))) % 4][k % 3] * 2
            note = pluck(rng, f, beat * 2)
            a = int(t0 * SR)
            x[a : a + len(note)] += note[: n - a] if a + len(note) > n else note
            t0 += beat / 2
            k += 1
    elif style == "bass_pad":
        t0, k = 0.0, 0
        while t0 < secs:
            root = chords[k % 4][0] / 2
            note = tone_note(root, beat * 4 + 0.2, "saw") * 1.4
            a = int(t0 * SR)
            x[a : a + len(note)] += note[: n - a] if a + len(note) > n else note
            for f in chords[k % 4]:
                p = tone_note(f * 2, beat * 4 + 0.3, "pad") * 0.6
                x[a : a + len(p)] += p[: n - a] if a + len(p) > n else p
            t0 += beat * 4
            k += 1
    else:  # dance: kick and hat over a bass line
        t0, k = 0.0, 0
        while t0 < secs:
            a = int(t0 * SR)
            ln = int(0.25 * SR)
            tt = np.arange(ln) / SR
            kick = np.sin(2 * np.pi * (50 + 120 * np.exp(-tt * 25)) * tt) * np.exp(-tt * 12)
            x[a : a + ln] += kick[: n - a] if a + ln > n else kick
            h = int((t0 + beat / 2) * SR)
            hl = int(0.04 * SR)
            if h + hl < n:
                x[h : h + hl] += white(rng, hl) * np.exp(-np.linspace(0, 7, hl)) * 0.3
            if k % 4 == 0:
                note = tone_note(chords[(k // 4) % 4][0] / 2, beat * 4, "saw") * 0.7
                x[a : a + len(note)] += note[: n - a] if a + len(note) > n else note
            t0 += beat
            k += 1
    # A little room around it.
    tail = np.exp(-np.arange(int(0.4 * SR)) / (0.12 * SR)) * rng.standard_normal(int(0.4 * SR))
    x = fftconvolve(x, tail / np.sqrt(np.sum(tail**2)), mode="full")[:n]
    return scale_to(x, level_db)


# ---- rooms ---------------------------------------------------------------------------------


def load_rirs(rir_dir: Path, rng, want=40):
    """Candidate far-field RIRs from the small and medium rooms: direct-to-reverberant ratio between
    -6 and +2 dB (the talker is not at the microphone), reverberation tail 0.3 to 0.9 s."""
    files = sorted(rir_dir.glob("*room/Room*/Room*-0000[1-5].wav"))
    rng.shuffle(files)
    out = []
    for f in files[:900]:
        h, sr = sf.read(str(f), dtype="float64")
        if h.ndim > 1:
            h = h[:, 0]
        k = int(np.argmax(np.abs(h)))
        direct = np.sum(h[max(0, k - 40) : k + 40] ** 2)
        rest = np.sum(h**2) - direct
        drr = 10 * np.log10(direct / (rest + 1e-20) + 1e-20)
        energy = np.cumsum((h**2)[::-1])[::-1]
        decay = np.nonzero(energy < energy[0] * 1e-6)[0]
        t60 = (decay[0] if len(decay) else len(h)) / SR
        if -6 <= drr <= 2 and 0.3 <= t60 <= 0.9:
            out.append((str(f.relative_to(rir_dir)), h / np.max(np.abs(h)), round(drr, 1), round(t60, 2)))
        if len(out) >= want:
            break
    return out


def through_room(x, rir, speech_db, noise_db, rng):
    """`x` (clean speech, any level) convolved with the RIR, set to `speech_db` RMS over its loud
    part, plus room noise at `noise_db`."""
    y = fftconvolve(x, rir, mode="full")[: len(x)]
    active = np.abs(y) > 0.05 * np.max(np.abs(y))
    y = y * (db(speech_db) / rms(y[active] if active.any() else y))
    return y + room_noise(rng, len(y), noise_db, hum_db=noise_db - 14)


# ---- speech helpers -----------------------------------------------------------------------


def trim(x, floor_db=-40.0):
    """Cut leading and trailing quiet (relative to the recording's peak)."""
    thr = np.max(np.abs(x)) * db(floor_db)
    idx = np.nonzero(np.abs(x) > thr)[0]
    if len(idx) == 0:
        return x
    return x[max(0, idx[0] - int(0.05 * SR)) : idx[-1] + int(0.1 * SR)]


def read_wav(p: Path):
    x, sr = sf.read(str(p), dtype="float64")
    if x.ndim > 1:
        x = x.mean(axis=1)
    if sr != SR:
        raise SystemExit(f"{p}: expected {SR} Hz")
    return x


def norm_speech(x, level_db=-23.0):
    return x * (db(level_db) / rms(x))


def fleurs_rows(tsv: Path):
    rows = {}
    for line in tsv.read_text(encoding="utf-8").splitlines():
        f = line.split("\t")
        if len(f) >= 7:
            rows[f[1]] = {"sentence": f[0], "text": f[3].strip(), "gender": f[6]}
    return rows


def split_for(i):
    return "tune" if i % 2 == 0 else "held_out"


# ---- sets ----------------------------------------------------------------------------------


def build_english(data: Path, out: Path, clips: list):
    for prefix, setname, source, lic in (
        ("primock_", "en_primock", "PriMock57 consultations (github.com/babylonhealth/primock57), doctor and patient channels mixed", "CC BY 4.0 (LICENSE.md of the repository)"),
        ("ami_", "en_ami", "AMI meeting corpus, headset mix, test split (mirror diarizers-community/ami_ihm_with_transcripts)", "CC BY 4.0 (groups.inf.ed.ac.uk/ami/corpus/license.shtml)"),
    ):
        wavs = sorted((data / "en").glob(f"{prefix}*.wav"))
        for i, w in enumerate(wavs):
            cid = w.stem
            (out / setname).mkdir(parents=True, exist_ok=True)
            for ext in (".wav", ".txt", ".rttm.txt"):
                shutil.copyfile(w.with_name(cid + ext), out / setname / (cid + ext))
            x = read_wav(out / setname / f"{cid}.wav")
            clips.append({
                "id": cid, "set": setname, "language": "en", "split": split_for(i), "kind": "speech",
                "wav": f"{setname}/{cid}.wav", "reference": f"{setname}/{cid}.txt", "rttm": f"{setname}/{cid}.rttm.txt",
                "secs": round(len(x) / SR, 2), "source": source, "license": lic,
            })


def sentence_clips(rows, rng, count, secs, wav_dir: Path, used: set):
    """`count` sequences of utterances (about `secs` each): list of (file, text)."""
    names = sorted(n for n in rows if (wav_dir / n).is_file())
    rng.shuffle(names)
    out = []
    for _ in range(count):
        seq, total, seen = [], 0.0, set()
        while total < secs:
            n = names.pop()
            if n in used or rows[n]["sentence"] in seen:
                continue
            seen.add(rows[n]["sentence"])
            used.add(n)
            info = sf.info(str(wav_dir / n))
            total += info.duration + 1.5
            seq.append(n)
        out.append(seq)
    return out


def build_vietnamese(data: Path, out: Path, clips: list, rirs: list):
    wav_dir = data / "vi" / "cache" / "test" / "test"
    rows = fleurs_rows(data / "vi" / "cache" / "test.tsv")
    rng = np.random.default_rng(SEED)
    pyrng = random.Random(SEED)
    fleurs_src = "FLEURS vi_vn test split (huggingface.co/datasets/google/fleurs)"
    fleurs_lic = "CC BY 4.0 (dataset card of google/fleurs: cc-by-4.0)"
    used = set()

    spk = json.loads((data / "vi" / "speakers.json").read_text())["speakers"]
    by_id = {s["id"]: s for s in spk}

    seqs = sentence_clips(rows, pyrng, 3, 240.0, wav_dir, used)
    clean_for_far = []
    for i, seq in enumerate(seqs):
        parts, spans, texts, pos = [], [], [], 0.0
        lead = room_noise(rng, int(1.5 * SR), -58.0, hum_db=-72.0)
        parts.append(lead)
        pos = len(lead) / SR
        for k, n in enumerate(seq):
            x = norm_speech(trim(read_wav(wav_dir / n)))
            # Every fourth gap is long (4 to 8 s): room tone with nobody talking.
            gap = pyrng.uniform(4.0, 8.0) if k % 4 == 3 else pyrng.uniform(0.4, 1.4)
            g = room_noise(rng, int(gap * SR), -58.0, hum_db=-72.0)
            spans.append([round(pos, 3), round(pos + len(x) / SR, 3)])
            texts.append(rows[n]["text"])
            parts += [x, g]
            pos += len(x) / SR + gap
        clean = np.concatenate(parts)
        cid = f"vi_fleurs_{i + 1:02d}"
        write(out / "vi_fleurs" / f"{cid}.wav", clean)
        (out / "vi_fleurs" / f"{cid}.txt").write_text("\n".join(texts) + "\n", encoding="utf-8")
        clips.append({
            "id": cid, "set": "vi_fleurs", "language": "vi", "split": split_for(i), "kind": "speech",
            "wav": f"vi_fleurs/{cid}.wav", "reference": f"vi_fleurs/{cid}.txt", "speech_spans": spans,
            "secs": round(len(clean) / SR, 2), "source": fleurs_src, "license": fleurs_lic,
            "recordings": seq,
        })
        clean_for_far.append((cid, clean, spans, texts, i))

    # Far-field versions of the same three clips (one room each).
    for cid, clean, spans, texts, i in clean_for_far:
        name, rir, drr, t60 = rirs[i % len(rirs)]
        fid = cid.replace("vi_fleurs", "vi_farfield")
        y = through_room(clean, rir, -36.0, -50.0, rng)
        write(out / "vi_farfield" / f"{fid}.wav", y)
        (out / "vi_farfield" / f"{fid}.txt").write_text("\n".join(texts) + "\n", encoding="utf-8")
        clips.append({
            "id": fid, "set": "vi_farfield", "language": "vi", "split": split_for(i), "kind": "speech",
            "wav": f"vi_farfield/{fid}.wav", "reference": f"vi_farfield/{fid}.txt", "speech_spans": spans,
            "secs": round(len(y) / SR, 2), "source": fleurs_src + "; convolved with an OpenSLR SLR26 simulated RIR, speech -36 dBFS, room noise -50 dBFS",
            "license": fleurs_lic + "; SLR26: Apache 2.0", "rir": name, "rir_drr_db": drr, "rir_t60_s": t60,
        })

    # Mixes of inferred speakers: 2 and 3 talkers, overlapping turns, each at its own place. The
    # vi_vn test split holds few voices (the groups below are what the voice model separates), so
    # only groups whose centres are at most MAX_CENTRE_COS apart are mixed; a 4-speaker mix is not
    # made (English AMI carries the 4-speaker case).
    MAX_CENTRE_COS = 0.6
    plan = [("2spk_a", ("spk01", "spk02")), ("2spk_b", ("spk01", "spk03")), ("3spk", ("spk01", "spk02", "spk03"))]
    for i, (tag, ids) in enumerate(plan):
        nspk = len(ids)
        chosen = [by_id[x] for x in ids if x in by_id]
        ok = len(chosen) == nspk and all(
            a["centre_cosine"].get(b["id"], 1.0) <= MAX_CENTRE_COS for a in chosen for b in chosen if a is not b
        )
        if not ok:
            print(f"vi_mix {tag}: speaker groups {ids} missing or too close; skipping", file=sys.stderr)
            continue
        queues = {s["id"]: list(s["recordings"]) for s in chosen}
        for q in queues.values():
            pyrng.shuffle(q)
        rooms = {s["id"]: rirs[(3 + i * 4 + k) % len(rirs)] for k, s in enumerate(chosen)}
        total_end, prev, turns, texts = 0.0, None, [], []
        signal = np.zeros(int(300 * SR))
        nturns = 0
        while total_end < 230.0:
            order = [s["id"] for s in chosen if s["id"] != prev]
            who = pyrng.choice(order)
            if not queues[who]:
                queues[who] = [r for s in chosen if s["id"] == who for r in s["recordings"]]
                pyrng.shuffle(queues[who])
            n = queues[who].pop()
            x = norm_speech(trim(read_wav(wav_dir / n)), -23.0)
            x = fftconvolve(x, rooms[who][1], mode="full")[: len(x)]
            active = np.abs(x) > 0.05 * np.max(np.abs(x))
            x = x * (db(-34.0) / rms(x[active]))
            if nturns == 0:
                start = 1.0
            elif pyrng.random() < 0.3:  # barge in over the end of the previous turn
                start = max(total_end - pyrng.uniform(0.5, 1.6), turns[-1][0] + 0.6)
            else:
                start = total_end + pyrng.uniform(0.3, 1.4)
            a = int(start * SR)
            signal[a : a + len(x)] += x
            end = start + len(x) / SR
            turns.append((start, end, who, rows[n]["text"]))
            total_end = max(total_end, end)
            prev = who
            nturns += 1
        length = int((total_end + 1.5) * SR)
        mix = signal[:length] + room_noise(rng, length, -49.0, hum_db=-63.0)
        cid = f"vi_mix_{tag}"
        write(out / "vi_mix" / f"{cid}.wav", mix)
        (out / "vi_mix" / f"{cid}.rttm.txt").write_text(
            "".join(f"{a:.3f} {b - a:.3f} {w}\n" for a, b, w, _ in turns), encoding="utf-8"
        )
        # Reference words in order of turn start (overlapped turns are read as they begin).
        (out / "vi_mix" / f"{cid}.txt").write_text("\n".join(t for *_, t in sorted(turns)) + "\n", encoding="utf-8")
        spans = [[round(a, 3), round(b, 3)] for a, b, *_ in turns]
        clips.append({
            "id": cid, "set": "vi_mix", "language": "vi", "split": split_for(i), "kind": "speech",
            "wav": f"vi_mix/{cid}.wav", "reference": f"vi_mix/{cid}.txt", "rttm": f"vi_mix/{cid}.rttm.txt",
            "speech_spans": spans, "secs": round(len(mix) / SR, 2), "speakers": nspk,
            "overlap_turns": sum(1 for k in range(1, len(turns)) if turns[k][0] < max(t[1] for t in turns[:k])),
            "source": fleurs_src + "; speakers inferred from voice (not published), each at its own SLR26 RIR, room noise -49 dBFS",
            "license": fleurs_lic + "; SLR26: Apache 2.0",
            "rirs": [rooms[s["id"]][0] for s in chosen],
        })


def build_probes(out: Path, clips: list):
    rng = np.random.default_rng(SEED + 1)
    n = 120 * SR
    kinds = {}
    kinds["probe_room"] = {
        "room_pink_hum": room_noise(rng, n, -48.0, hum_db=-62.0),
        "room_fan": fan_noise(rng, n, -45.0),
        "room_quiet_clicks": room_noise(rng, n, -66.0) + clicks(rng, n, -42.0),
        "room_ac_rumble": scale_to(lfilter(*butter(2, 200 / (SR / 2)), white(rng, n)), -40.0) + room_noise(rng, n, -58.0),
    }
    z = np.zeros(n)
    pops = z.copy()
    for k in range(5, 120, 20):
        pops[k * SR : k * SR + 160] = np.linspace(0.3, 0, 160)
    kinds["probe_muted"] = {
        "muted_zeros": z,
        "muted_lsb_dither": rng.integers(-1, 2, n) / 32768.0,
        "muted_pops": pops,
        "muted_hiss_80db": scale_to(white(rng, n), -80.0),
    }
    kinds["probe_music"] = {
        "music_pad": music_bed(rng, n, "pad", -24.0),
        "music_arpeggio": music_bed(rng, n, "arpeggio", -26.0),
        "music_bass_pad": music_bed(rng, n, "bass_pad", -24.0),
        "music_dance": music_bed(rng, n, "dance", -22.0),
    }
    for setname, items in kinds.items():
        for i, (name, x) in enumerate(items.items()):
            write(out / setname / f"{name}.wav", x)
            for lang in ("en", "vi"):
                clips.append({
                    "id": f"{name}_{lang}", "set": setname, "language": lang, "split": split_for(i), "kind": "nonspeech",
                    "wav": f"{setname}/{name}.wav", "secs": round(len(x) / SR, 2),
                    "source": "synthesised by tests/tools/audio_gate_build_sets.py (seed fixed)", "license": "generated, no third-party material",
                })


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--data", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--skip", default="", help="comma list of parts to skip: en,vi,probes")
    a = ap.parse_args()
    skip = set(a.skip.split(","))
    out = a.out
    out.mkdir(parents=True, exist_ok=True)
    clips = []
    if "en" not in skip:
        build_english(a.data, out, clips)
    if "vi" not in skip:
        rng = np.random.default_rng(SEED + 7)
        rirs = load_rirs(a.data / "rir" / "sim" / "simulated_rirs_16k", rng)
        if len(rirs) < 8:
            raise SystemExit(f"only {len(rirs)} usable room impulse responses")
        build_vietnamese(a.data, out, clips, rirs)
    if "probes" not in skip:
        build_probes(out, clips)
    for c in clips:
        c["sha256"] = sha256(out / c["wav"])
    manifest = {
        "schema": 1,
        "seed": SEED,
        "note": "tune and held_out alternate within a set; fit thresholds on tune, confirm on held_out. Audio is never committed.",
        "clips": clips,
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1, ensure_ascii=False), encoding="utf-8")
    by = {}
    for c in clips:
        by.setdefault((c["language"], c["set"]), [0, 0.0])
        by[(c["language"], c["set"])][0] += 1
        by[(c["language"], c["set"])][1] += c["secs"]
    for (lang, s), (cnt, secs) in sorted(by.items()):
        print(f"{lang} {s:14} {cnt:2} clips {secs / 60:6.1f} min")


if __name__ == "__main__":
    main()
