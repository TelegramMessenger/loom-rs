import json
import math
import random
import sys
from pathlib import Path

LATIN = """about after again all also always and any are around as ask at back be because before been best better
bring build but by call can check come could day did do does done down early else email end enough even ever every
fine first fix for found from get give go going good got great had half has have he hear help her here him his home
hope how idea if in into is it its just keep know last late later leave let like list little live long look lot made
make many maybe me meet might mind more morning most move much must my need never new next nice no not nothing now of
off okay old on once one only open or order other our out over own page part people pick place plan please point put
question quick quite read ready really right room run said same saw say see send set she should show side since small
so some something soon start still stop sure take talk tell than thank that the their them then there these they thing
think this those though time to today together tomorrow tonight too train try two under until up update us use very
wait walk want was way we week well went were what when where which while who why will with work would write yes yet
you your""".split()
CYRILLIC = """а будет был быть в вам во вот все где да давай день для до ещё если есть же завтра за и из или как
когда кто ли мне может можно мы на надо не нет но о он она они от по потом почему привет просто с сегодня сейчас так
там то тоже ты у уже хорошо что это я""".split()
ARABIC = """أن أنا أو إلى اليوم الآن بعد بين جدا حتى شكرا على عن غدا في قبل كان كل كيف لا لكن لم ما متى مع من نحن
نعم هذا هذه هل هنا هو هي""".split()
CHINESE = "我们今天明天可以一起去看看这个地方因为时间还早所以不用着急你觉得怎么样如果有问题就告诉我好的没关系晚上见"
EMOJI = ["😀", "😂", "👍", "❤️", "🔥", "🎉", "🤔", "😢", "🙏", "👀", "💯", "😅"]
PEOPLE = [("Anna Ivanova", "#d45246"), ("Boris Lopez", "#f68136"), ("Carla Chen", "#6c61df"),
          ("Dmitri Weber", "#46ba43"), ("Elena Rossi", "#5caffa"), ("Farid Haddad", "#408acf"), ("Gita Rao", "#d95574")]
KINDS = [("text", 70), ("photo", 9), ("album", 3), ("link", 5), ("voice", 4), ("file", 2), ("sticker", 4),
         ("poll", 1), ("service", 2)]
WIDTH = 320


def sentence(chance, words, length):
    out = ""
    start = True
    while len(out) < length:
        word = chance.choice(words)
        out += (" " if out else "") + (word.capitalize() if start else word)
        start = chance.random() < 0.11
        if start:
            out += chance.choice([".", ".", "?", "!"])
    return out


def prose(chance, length):
    share = chance.random()
    if share < 0.02:
        return "".join(chance.choice(CHINESE) for _ in range(max(2, length // 2)))
    words = ARABIC if share < 0.05 else CYRILLIC if share < 0.13 else LATIN
    text = sentence(chance, words, length)
    if chance.random() < 0.12:
        text += " " + chance.choice(EMOJI) * chance.choice([1, 1, 1, 2, 3])
    return text


def length(chance):
    return min(4096, max(2, round(chance.lognormvariate(math.log(45), 1.0))))


def part(text, weight="", link="", color=""):
    return {"text": text, "weight": weight, "link": link, "color": color}


def parts(chance, text, room):
    out = []
    if chance.random() < 0.08 and " " in text:
        words = text.split(" ")
        at = chance.randrange(len(words))
        before, after = " ".join(words[:at]), " ".join(words[at + 1:])
        marked = part(words[at], weight="bold") if chance.random() < 0.5 else part(
            words[at], link="https://example.com/" + str(at))
        out = [part(before + " ")] if before else []
        out += [marked] + ([part(" " + after)] if after else [])
    else:
        out = [part(text)]
    return out + [part("\u00a0" * room + ".", color="clear")]


def message(chance, number, kind, mine, person, first, last):
    minute = 540 + number * 3
    stamp = f"{minute // 60 % 24:02}:{minute % 60:02}"
    name, color = PEOPLE[person]
    edited = chance.random() < 0.05
    out = {
        "id": number, "kind": kind, "mine": mine, "first": first, "last": last,
        "name": name if first and not mine else "", "color": color, "avatar": f"avatar-{person}",
        "time": ("edited " if edited else "") + stamp, "read": mine and chance.random() < 0.9,
        "reply": None, "parts": [], "rows": [], "title": "", "detail": "", "image": "", "options": [],
        "blocks": [], "reactions": [],
    }
    if kind == "service":
        out["title"] = f"{name} pinned a message"
        return out
    if chance.random() < 0.18:
        out["reply"] = {"name": chance.choice(PEOPLE)[0], "text": prose(chance, 40)[:60]}
    if chance.random() < 0.15:
        count = chance.choice([1, 1, 2, 2, 3, 5])
        out["reactions"] = [{"emoji": e, "count": str(chance.randint(1, 40)), "chosen": i == 0 and mine}
                            for i, e in enumerate(chance.sample(EMOJI, count))]
    room = (22 if edited else 12) + (5 if mine else 0)
    caption = kind == "text" or kind in ("photo", "album", "link") and chance.random() < 0.5
    if caption:
        out["parts"] = parts(chance, prose(chance, length(chance)), room)
    if kind == "photo":
        ratio = chance.choice([0.75, 1.0, 1.33, 1.5, 1.78])
        out["rows"] = [[photo(number, 0, WIDTH, round(min(400, WIDTH / ratio)))]]
    if kind == "album":
        out["rows"] = album(chance, number)
    if kind == "link":
        out |= {"title": sentence(chance, LATIN, 40), "detail": sentence(chance, LATIN, 140), "image": f"link-{number}"}
    if kind == "voice":
        out |= {"title": f"{chance.randint(0, 2)}:{chance.randint(10, 59)}"}
    if kind == "file":
        out |= {"title": f"Report {number}.pdf", "detail": f"{chance.randint(1, 90)}.{chance.randint(0, 9)} MB"}
    if kind == "poll":
        shares = [chance.randint(0, 60) for _ in range(chance.randint(3, 6))]
        out |= {"title": sentence(chance, LATIN, 50) + "?", "detail": f"{sum(shares)} votes",
                "options": [{"text": sentence(chance, LATIN, 18), "share": s} for s in shares]}
    return out


def photo(number, index, width, height):
    return {"id": f"photo-{number}-{index}", "width": width, "height": height}


def album(chance, number):
    count = chance.randint(2, 10)
    rows, index = [], 0
    while index < count:
        here = min(count - index, chance.choice([2, 3, 3]))
        width = (WIDTH - 2 * (here - 1)) // here
        rows.append([photo(number, index + i, width, 110 if here == 3 else 150) for i in range(here)])
        index += here
    return rows


def article(chance, number, characters):
    out = message(chance, number, "text", False, 0, True, True)
    out |= {"kind": "article", "parts": [], "reply": None, "reactions": []}
    written = 0
    while written < characters:
        if len(out["blocks"]) % 8 == 0:
            text = sentence(chance, LATIN, 35)
            out["blocks"].append({"kind": "heading", "text": text})
        else:
            text = sentence(chance, LATIN, 300)
            out["blocks"].append({"kind": "paragraph", "text": text})
        written += len(text)
    return out


def chat(seed, count, long=None):
    chance = random.Random(seed)
    kinds, weights = zip(*KINDS)
    out, left, mine, person = [], 0, False, 0
    for number in range(count):
        first = left == 0
        if first:
            left = chance.choice([1, 1, 2, 2, 3, 4])
            mine = chance.random() < 0.35
            person = chance.randrange(len(PEOPLE))
        left -= 1
        if long and number == long[0]:
            out.append(article(chance, number, long[1]))
            continue
        kind = chance.choices(kinds, weights)[0]
        out.append(message(chance, number, kind, mine, person, first, left == 0))
    return out


def write(name, messages):
    lines = ",\n".join(json.dumps(m, ensure_ascii=False, separators=(",", ":")) for m in messages)
    Path(sys.argv[1], name).write_text(f"[\n{lines}\n]\n", encoding="utf-8", newline="\n")


write("messages.json", chat(13, 400))
write("article.json", chat(17, 60, (30, 14_000)))
