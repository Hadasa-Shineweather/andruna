"""Generates com.android.modules.expresslog.MetricIds from the express
metric catalog (frameworks/proto_logging/stats/express/catalog/*.cfg), as
Soong's expresslog-catalog-gen genrule does with expresscatalog-codegen:
each metric id mapped to its farmhash Fingerprint64 (farmhashna::Hash64, the
copy in libtextclassifier that the tool links) and its type.

The catalog files are protobuf text format (ExpressMetricConfigFile,
express_config.proto); only each express_metric's id and type are read.

Usage: gen_expresslog.py <out_dir> <catalog_dir>
"""

import os
import re
import struct
import sys

MASK = (1 << 64) - 1
K0 = 0xC3A5C85C97CB3127
K1 = 0xB492B66FBE98F273
K2 = 0x9AE16A3B2F90404F

TYPES = {
    "COUNTER": "METRIC_TYPE_COUNTER",
    "HISTOGRAM": "METRIC_TYPE_HISTOGRAM",
    "COUNTER_WITH_UID": "METRIC_TYPE_COUNTER_WITH_UID",
    "HISTOGRAM_WITH_UID": "METRIC_TYPE_HISTOGRAM_WITH_UID",
}
ID_PATTERN = re.compile(r"[a-z]+[a-z_0-9]*[.]value_[a-z]+[a-z_0-9]*")


def _f64(s, i):
    return struct.unpack_from("<Q", s, i)[0]


def _f32(s, i):
    return struct.unpack_from("<I", s, i)[0]


def _rot(v, n):
    return v if n == 0 else ((v >> n) | (v << (64 - n))) & MASK


def _shift_mix(v):
    return v ^ (v >> 47)


def _len16(u, v, mul):
    a = ((u ^ v) * mul) & MASK
    a ^= a >> 47
    b = ((v ^ a) * mul) & MASK
    b ^= b >> 47
    return (b * mul) & MASK


def _len0to16(s):
    n = len(s)
    if n >= 8:
        mul = (K2 + n * 2) & MASK
        a = (_f64(s, 0) + K2) & MASK
        b = _f64(s, n - 8)
        c = (_rot(b, 37) * mul + a) & MASK
        d = ((_rot(a, 25) + b) * mul) & MASK
        return _len16(c, d, mul)
    if n >= 4:
        mul = (K2 + n * 2) & MASK
        a = _f32(s, 0)
        return _len16((n + (a << 3)) & MASK, _f32(s, n - 4), mul)
    if n > 0:
        y = s[0] + (s[n >> 1] << 8)
        z = n + (s[n - 1] << 2)
        return (_shift_mix(((y * K2) ^ (z * K0)) & MASK) * K2) & MASK
    return K2


def _len17to32(s):
    n = len(s)
    mul = (K2 + n * 2) & MASK
    a = (_f64(s, 0) * K1) & MASK
    b = _f64(s, 8)
    c = (_f64(s, n - 8) * mul) & MASK
    d = (_f64(s, n - 16) * K2) & MASK
    return _len16((_rot((a + b) & MASK, 43) + _rot(c, 30) + d) & MASK,
                  (a + _rot((b + K2) & MASK, 18) + c) & MASK, mul)


def _len33to64(s):
    n = len(s)
    mul = (K2 + n * 2) & MASK
    a = (_f64(s, 0) * K2) & MASK
    b = _f64(s, 8)
    c = (_f64(s, n - 8) * mul) & MASK
    d = (_f64(s, n - 16) * K2) & MASK
    y = (_rot((a + b) & MASK, 43) + _rot(c, 30) + d) & MASK
    z = _len16(y, (a + _rot((b + K2) & MASK, 18) + c) & MASK, mul)
    e = (_f64(s, 16) * mul) & MASK
    f = _f64(s, 24)
    g = ((y + _f64(s, n - 32)) * mul) & MASK
    h = ((z + _f64(s, n - 24)) * mul) & MASK
    return _len16((_rot((e + f) & MASK, 43) + _rot(g, 30) + h) & MASK,
                  (e + _rot((f + a) & MASK, 18) + g) & MASK, mul)


def _weak32(s, i, a, b):
    w, x, y, z = _f64(s, i), _f64(s, i + 8), _f64(s, i + 16), _f64(s, i + 24)
    a = (a + w) & MASK
    b = _rot((b + a + z) & MASK, 21)
    c = a
    a = (a + x + y) & MASK
    b = (b + _rot(a, 44)) & MASK
    return (a + z) & MASK, (b + c) & MASK


def fingerprint64(s):
    """farmhashna::Hash64 of the bytes s (an unsigned 64-bit value)."""
    n = len(s)
    if n <= 16:
        return _len0to16(s)
    if n <= 32:
        return _len17to32(s)
    if n <= 64:
        return _len33to64(s)
    seed = 81
    x = seed
    y = (seed * K1 + 113) & MASK
    z = (_shift_mix((y * K2 + 113) & MASK) * K2) & MASK
    v = (0, 0)
    w = (0, 0)
    x = (x * K2 + _f64(s, 0)) & MASK
    end = ((n - 1) // 64) * 64
    last64 = end + ((n - 1) & 63) - 63
    p = 0
    while True:
        x = (_rot((x + y + v[0] + _f64(s, p + 8)) & MASK, 37) * K1) & MASK
        y = (_rot((y + v[1] + _f64(s, p + 48)) & MASK, 42) * K1) & MASK
        x ^= w[1]
        y = (y + v[0] + _f64(s, p + 40)) & MASK
        z = (_rot((z + w[0]) & MASK, 33) * K1) & MASK
        v = _weak32(s, p, (v[1] * K1) & MASK, (x + w[0]) & MASK)
        w = _weak32(s, p + 32, (z + w[1]) & MASK, (y + _f64(s, p + 16)) & MASK)
        z, x = x, z
        p += 64
        if p == end:
            break
    mul = (K1 + ((z & 0xFF) << 1)) & MASK
    p = last64
    w = ((w[0] + ((n - 1) & 63)) & MASK, w[1])
    v = ((v[0] + w[0]) & MASK, v[1])
    w = ((w[0] + v[0]) & MASK, w[1])
    x = (_rot((x + y + v[0] + _f64(s, p + 8)) & MASK, 37) * mul) & MASK
    y = (_rot((y + v[1] + _f64(s, p + 48)) & MASK, 42) * mul) & MASK
    x ^= (w[1] * 9) & MASK
    y = (y + v[0] * 9 + _f64(s, p + 40)) & MASK
    z = (_rot((z + w[0]) & MASK, 33) * mul) & MASK
    v = _weak32(s, p, (v[1] * mul) & MASK, (x + w[0]) & MASK)
    w = _weak32(s, p + 32, (z + w[1]) & MASK, (y + _f64(s, p + 16)) & MASK)
    z, x = x, z
    return _len16((_len16(v[0], w[0], mul) + _shift_mix(y) * K0 + z) & MASK,
                  (_len16(v[1], w[1], mul) + x) & MASK, mul)


TOKEN = re.compile(r'\s+|#[^\n]*|"((?:\\.|[^"\\])*)"|([{}:])|([^\s{}:"#]+)')


def read_metrics(path, metrics):
    """(id, type) of each top-level express_metric of a text-format file."""
    text = open(path, encoding="utf-8").read()
    depth, field, cur, pending = 0, None, None, None
    pos = 0
    while pos < len(text):
        m = TOKEN.match(text, pos)
        if not m:
            raise SystemExit(f"{path}: cannot parse at offset {pos}")
        pos = m.end()
        string, punct, word = m.group(1), m.group(2), m.group(3)
        if string is None and punct is None and word is None:
            continue
        if punct == "{":
            if depth == 0:
                if pending != "express_metric":
                    raise SystemExit(f"{path}: unexpected message {pending}")
                cur = {}
            depth += 1
            pending = field = None
        elif punct == "}":
            depth -= 1
            if depth == 0:
                mid = cur.get("id")
                if mid is None or not ID_PATTERN.fullmatch(mid):
                    raise SystemExit(f"{path}: metric id {mid!r} is missing or malformed")
                if mid in metrics:
                    raise SystemExit(f"{path}: metric id {mid} redefined")
                metrics[mid] = cur.get("type", "METRIC_TYPE_UNKNOWN")
        elif punct == ":":
            field = pending
        else:
            value = word if word is not None else string
            if field is not None:
                if depth == 1 and field in ("id", "type"):
                    cur[field] = value
                field = pending = None
            else:
                pending = value


def generate(out_dir, catalog):
    metrics = {}
    for name in sorted(os.listdir(catalog)):
        p = os.path.join(catalog, name)
        if name.endswith(".cfg") and os.path.isfile(p):
            read_metrics(p, metrics)
    seen = set()
    lines = [
        "// DO NOT EDIT THIS FILE\n",
        "// This is auto-generated file by expresscatalog-codegen\n\n",
        "package com.android.modules.expresslog;\n\n",
        "import android.util.ArrayMap;\n\n",
        "import java.util.InputMismatchException;\n\n",
        "public final class MetricIds {\n\n",
        "public static final long INVALID_METRIC_ID = 0;\n",
        "public static final int METRIC_TYPE_UNKNOWN = 0;\n",
        "public static final int METRIC_TYPE_COUNTER = 1;\n",
        "public static final int METRIC_TYPE_HISTOGRAM = 2;\n",
        "public static final int METRIC_TYPE_COUNTER_WITH_UID = 3;\n",
        "public static final int METRIC_TYPE_HISTOGRAM_WITH_UID = 4;\n\n",
        "private static final class MetricInfo {\n",
        "   MetricInfo(long hash, int type) {\n",
        "       mHash = hash;\n",
        "       mType = type;\n",
        "   }\n",
        "   public long mHash;\n",
        "   public int mType;\n",
        "}\n\n",
        "private static ArrayMap<String, MetricInfo> metricIds;\n",
        "static {\n",
        "    metricIds = new ArrayMap<String, MetricInfo>();\n",
    ]
    for mid in sorted(metrics, key=lambda k: k.encode("utf-8")):
        h = fingerprint64(mid.encode("utf-8"))
        if h in seen:
            raise SystemExit(f"hash collision for metric {mid}")
        seen.add(h)
        t = TYPES.get(metrics[mid])
        if t is None:
            raise SystemExit(f"metric type is undefined for {mid}")
        signed = h - (1 << 64) if h >= 1 << 63 else h
        lines.append(f'    metricIds.put("{mid}", new MetricInfo({signed}l, {t}));\n')
    lines += [
        "}\n\n",
        "static long getMetricIdHash(String metricId, int type) {\n",
        "    MetricInfo info = metricIds.get(metricId);\n",
        "    if(info == null || info.mType != type) {\n",
        "        return INVALID_METRIC_ID;\n",
        "    }\n",
        "    return info.mHash;\n",
        "}\n\n",
        "}\n\n",
    ]
    d = os.path.join(out_dir, "com", "android", "modules", "expresslog")
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "MetricIds.java"), "w", encoding="utf-8", newline="\n") as f:
        f.write("".join(lines))
    return len(metrics)


def main(argv):
    if len(argv) != 3:
        raise SystemExit(__doc__)
    n = generate(argv[1], argv[2])
    print(f"expresslog: {n} metrics")


if __name__ == "__main__":
    main(sys.argv)
