"""Minimal librosa stub for qwen-asr on Windows/py3.14 (no numba wheel).
Only load() and resample() are referenced by qwen_asr.inference.utils."""
import math
import numpy as np
import soundfile as sf
from scipy.signal import resample_poly

def load(path, sr=None, mono=False):
    data, file_sr = sf.read(path, dtype="float32", always_2d=False)
    if mono and data.ndim > 1:
        data = data.mean(axis=1)
    if sr is not None and sr != file_sr:
        data = resample(data, orig_sr=file_sr, target_sr=sr)
        file_sr = sr
    return data, file_sr

def resample(y, orig_sr, target_sr, **kwargs):
    y = np.asarray(y, dtype=np.float32)
    g = math.gcd(int(orig_sr), int(target_sr))
    up, down = int(target_sr) // g, int(orig_sr) // g
    if y.ndim == 1:
        return resample_poly(y, up, down).astype(np.float32)
    return np.stack([resample_poly(ch, up, down) for ch in y], axis=-1).astype(np.float32)
