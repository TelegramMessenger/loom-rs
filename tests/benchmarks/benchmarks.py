import math
import struct
import sys
import time


def esc(s):
    out = '"'
    for c in s:
        u = ord(c)
        if 0x20 <= u < 0x7F and c not in '"\\':
            out += c
        else:
            out += "\\u{%x}" % u
    return out + '"'


def val(v):
    if v is None:
        return "null"
    if v is True:
        return "true"
    if v is False:
        return "false"
    if isinstance(v, int):
        return str(v)
    if isinstance(v, float):
        return "d%x" % struct.unpack("<Q", struct.pack("<d", v))[0]
    if isinstance(v, str):
        return esc(v)
    if isinstance(v, list):
        return "[" + " ".join(val(x) for x in v) + "]"
    return "{" + " ".join("%s: %s" % (esc(k), val(v[k])) for k in sorted(v)) + "}"


def fnv(s):
    h = 0xCBF29CE484222325
    for b in s.encode():
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return "%x" % h


def search_start():
    messages = []
    for part in range(20):
        for i in range(part * 250, part * 250 + 250):
            text = "Photo" if i % 5 == 0 else "See you at %d, and Bring the %s please" % (i % 12 + 1, "slides" if i % 4 == 0 else "notes")
            messages.append({"id": i, "date": 1765540800 - i * 61, "author": "Anna" if i % 3 == 0 else "Boris" if i % 3 == 1 else "Carla", "text": text})
    return [messages, "bring", [], 0]


def search_work(slots):
    for n in range(20):
        messages = slots[0]
        query = "bring the slides" if n % 2 == 0 else "notes"
        slots[1] = query
        slots[2] = sorted([m for m in messages if query in m["text"].lower()], key=lambda m: -m["date"])[0:50]
        slots[3] = len([m for m in messages if m["author"] == "Anna" and m["id"] % 7 == n % 7])


def game_start():
    ents = [{"x": i % 10 * 9.5, "y": i / 10 * 11.0, "vx": i % 3 - 1.0, "vy": i % 5 * 0.5 - 1.0} for i in range(50)]
    rocks = [{"x": i * 8.0, "y": i % 4 * 13.0} for i in range(12)]
    return [ents, rocks, 0, 0.0]


def game_work(slots):
    for n in range(1000):
        slots[0] = [{
            "x": e["x"] - e["vx"] if e["x"] + e["vx"] < 0 or e["x"] + e["vx"] > 100 else e["x"] + e["vx"],
            "y": e["y"] - e["vy"] if e["y"] + e["vy"] < 0 or e["y"] + e["vy"] > 60 else e["y"] + e["vy"],
            "vx": -e["vx"] if e["x"] + e["vx"] < 0 or e["x"] + e["vx"] > 100 else e["vx"],
            "vy": -e["vy"] if e["y"] + e["vy"] < 0 or e["y"] + e["vy"] > 60 else e["vy"] * 0.999 + 0.01,
        } for e in slots[0]]
        rocks = slots[1]
        slots[2] = sum(1 for e in slots[0] if any((e["x"] - r["x"]) * (e["x"] - r["x"]) + (e["y"] - r["y"]) * (e["y"] - r["y"]) < 16 for r in rocks))
        slots[3] = sum(e["vx"] * e["vx"] + e["vy"] * e["vy"] for e in slots[0]) / 2


def sq(x):
    return x * x


def hyp(a, b):
    s = sq(a) + sq(b)
    return math.sqrt(s)


def fact(n):
    return 1 if n <= 1 else n * fact(n - 1)


def gcd(a, b):
    return a if b == 0 else gcd(b, a % b)


def pick(e):
    return [e["x"], e["y"]] if e["x"] > 3 else [0, e["y"]]


def shaped(e, k):
    q = {"u": e["x"], "w": k} if k > 1 else {"u": 0, "w": e["y"]}
    return q["u"] * 2 + q["w"]


def functions_start():
    return [[], 0]


def functions_work(slots):
    for n in range(300):
        s = [0, 0]
        for i in range(60):
            s = [s[0] + i, s[1] + shaped({"x": i, "y": n}, i % 3)]
        out = {
            "facts": [fact(i) for i in range(1, 15)],
            "hyps": [hyp(i, n % 9) for i in range(40)],
            "gcds": [gcd(i * 7 + n, 360) for i in range(40)],
            "picks": [pick({"x": i % 6, "y": i}) for i in range(40)],
            "sums": s,
        }
        slots[0] = out
        slots[1] = sum(out["facts"]) % 1000 + sum(out["gcds"]) + out["sums"][1]


BENCHMARKS = [("search", search_start, search_work), ("game", game_start, game_work), ("functions", functions_start, functions_work)]


def main():
    rounds = int(sys.argv[sys.argv.index("--rounds") + 1]) if "--rounds" in sys.argv else 10
    for name, start, work in BENCHMARKS:
        slots = start()
        work(slots)
        check = fnv("".join(val(s) + "\n" for s in slots))
        times = []
        for _ in range(rounds):
            slots = start()
            t0 = time.perf_counter_ns()
            work(slots)
            times.append(time.perf_counter_ns() - t0)
        times.sort()
        print("%s\tpython\t%d\t%s" % (name, times[len(times) // 2] if times else 0, check))


main()
