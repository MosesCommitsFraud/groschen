#!/usr/bin/env python3
"""Turns the letters of the finance ministry into the tables next to this file and checks every number twice.

    pip install pdfplumber babel pycountry
    python rates.py <folder with the PDFs>

bmf2026.pdf, bmf2027.pdf  the letters (bundesfinanzministerium.de, "Steuerliche Behandlung von Reisekosten und
                          Reisekostenvergütungen bei betrieblich und beruflich veranlassten Auslandsreisen")
bay2026.pdf               BayMBl. 2025 Nr. 584: the same table set again by another ministry, and the daily
                          allowances for civil servants
arv2027.pdf               ARVVwV of 17.11.2026 (bva.bund.de): the allowances for civil servants, 2026 next to 2027

The law (§ 9 Abs. 4a EStG) makes the tax rates 120 % and 80 % of the allowance for civil servants, rounded up. So
the two tables have to confirm each other, entry by entry.
"""
import re, sys, unicodedata
from pathlib import Path
import pdfplumber, pycountry
from babel import Locale

HERE = Path(__file__).parent
TITLES = {"2026": ("bmf2026", "05.12.2025", "IV C 5 - S 2353/00094/007/012, BStBl I 2025 S. 2078"), "2027": ("bmf2027", "22.12.2026", "IV C 5 - S 2353/00094/008/010")}

# Names in the sources that are not the usual German ones.
ALIAS = {
    "Kongo, Demokratische Republik": "CD", "Kongo, Republik": "CG", "Korea, Republik": "KR", "Moldau, Republik": "MD", "Russische Föderation": "RU",
    "Slowakische Republik": "SK", "Tschechische Republik": "CZ", "Vatikanstaat": "VA", "Weißrussland": "BY", "Kap Verde": "CV", "Cabo Verde": "CV",
    "Vereinigte Staaten von Amerika (USA)": "US", "Vereinigte Staaten von Amerika": "US", "Vereinigte Staaten": "US", "Großbritannien und Nordirland": "GB", "Brunei": "BN",
    "Marshall Inseln": "MH", "Marshallinseln": "MH", "São Tomé – Príncipe": "ST", "São Tomé und Príncipe": "ST", "São Tomé – Principe": "ST", "Sao Tomé und Principe": "ST", "Bolivien, Plurinationaler Staat": "BO", "Iran, Islamische Republik": "IR",
    "Laos, Demokratische Volksrepublik": "LA", "Niederlande, Königreich der": "NL", "Tansania, Vereinigte Republik": "TZ", "Venezuela, Bolivarische Republik": "VE", "Myanmar": "MM", "Saudi Arabien": "SA",
}
CITY = { "New York City": "NEW-YORK", "Washington, D. C.": "WASHINGTON", "Palma de Mallorca": "PALMA", "Kanarische Inseln": "KANAREN", "Johannisburg": "JOHANNESBURG"}
CITY_NAME = {"Paris": "Paris und Umgebung", "New York City": "New York", "Washington, D. C.": "Washington"}
# How the app calls them, where the letter or the usual name is clumsy.
SHOWN = {"US": "USA", "GB": "Großbritannien", "CD": "Kongo, Demokratische Republik", "CG": "Kongo, Republik", "KR": "Südkorea", "KP": "Nordkorea", "MD": "Moldau", "RU": "Russland", "VA": "Vatikanstadt",
    "CV": "Kap Verde", "MM": "Myanmar", "CI": "Elfenbeinküste", "BN": "Brunei", "MO": "Macau", "PS": "Palästinensische Gebiete", "ST": "São Tomé und Príncipe"}
LIKE = {
    "PH": "FM", "TT": "AG DM GD GY KN LC VC SR",  # by name in the letters
    "GB": "AI BM VG KY FK GI MS PN SH TC GG JE IM", "US": "AS GU MP PR VI", "NL": "AW CW SX BQ", "FI": "AX", "DK": "FO GL", "NO": "SJ",
    "FR": "GF GP MQ RE YT PM BL MF NC PF WF", "AU": "CC CX NF", "NZ": "NU TK", "CN": "MO",
}
NOT_LISTED = "AQ BV HM TF EH UM GS IO HK"  # nobody lives there or nobody agrees whose it is; Hong Kong is a city of China in the letters

def read(path):
    with pdfplumber.open(path) as p:
        return [g.extract_text() or "" for g in p.pages]

def find(name):
    return ALIAS.get(name) or CODES.get(name.replace("’", "").replace("'", ""))

def key_of(name):
    return find(name) or sys.exit(f"unknown country: {name}")

def slug(city):
    city = CITY.get(city, city)
    return re.sub(r"[^A-Z]+", "-", unicodedata.normalize("NFD", city).encode("ascii", "ignore").decode().upper()).strip("-")

CODES = {n.replace("’", "").replace("'", ""): c for c, n in Locale("de").territories.items() if len(c) == 2 and c.isalpha()}
CITIES = set()

def table(pages, cols):
    """{key: (numbers, name of the city)}; a country without a number is the heading of its cities."""
    out, land, heading = {}, None, ""
    # the one name that is longer than a line
    text = re.sub(r"(– Paris[^\d\n]*(?:77,)?)\n(78|de)", r"\1 \2", "\n".join(pages))
    for line in text.split("\n"):
        line = line.strip()
        m = re.match(r"^(\D.*?)((?: \d+){%d})$" % cols, line)
        if not m:
            if line == "(USA)":
                heading += " (USA)"
            elif find(re.sub(r"[ \d]+$", "", line)) or line == "Vereinigte Staaten von Amerika":
                heading = re.sub(r"[ \d]+$", "", line)
            continue
        name, numbers = re.sub(r" \(\d\)$|[\d*)]+$", "", m[1]).strip(), tuple(map(int, m[2].split()))
        rest = re.match(r"^(– ?)?im Übrigen", name)
        city = re.sub(r"^Paris .*", "Paris", name.lstrip("– "))
        if name.startswith("–") and not rest:
            CITIES.add(city)
        if rest or name.startswith("–") or city in CITIES or city in CITY:
            if heading:
                land, heading = key_of(heading), ""
            assert land and land not in out, f"{line}: under which country?"
            key = land if rest else f"{land}-{slug(city)}"
            city = None if rest else city
        else:
            key, city, heading = key_of(name), None, ""
            land = key
        assert key not in out or out[key][0] == numbers, (key, out.get(key), numbers)
        out[key] = (numbers, city)
    return out

def check(year, ours, other, how):
    bad = [f"{k}: {ours[k][0]} / {other[k][0]}" for k in ours.keys() & other.keys() if not how(ours[k][0], other[k][0])]
    # Vatican City is a footnote in the tables for civil servants
    alone = (ours.keys() ^ other.keys()) - {"VA"}
    print(f"{year}: {len(ours.keys() & other.keys())} entries compared, {len(bad)} differ, {len(alone)} only on one side", *bad, *sorted(alone))
    return not bad and not alone

def up(v, percent):
    return -(-v * percent // 100)

def civil(o, t):
    return o == (up(t[0], 120), up(t[0], 80), t[1])

def main(folder):
    folder = Path(folder)
    bmf = {y: table([p for p in read(folder / f"{TITLES[y][0]}.pdf") if "Übersicht über die ab" in p], 3) for y in TITLES}
    bay = read(folder / "bay2026.pdf")
    second = next(i for i, p in enumerate(bay) if "Anlage 2" in p and i > 0)
    arv = read(folder / "arv2027.pdf")
    both = next(i for i, p in enumerate(arv) if "ab 01.01.2026 ab 01.01.2027" in p)
    side = {"2026": {}, "2027": {}}
    # entries that exist in one year only have two numbers there instead of four and are left out
    for k, ((a, b, c, d), city) in table(arv[both:], 4).items():
        side["2026"][k], side["2027"][k] = ((a, c), city), ((b, d), city)
    ok = [
        check("2026 BayMBl, same table", bmf["2026"], table(bay[second:], 3), lambda a, b: a == b),
        check("2026 BayMBl, civil servants", bmf["2026"], table(bay[:second], 2), civil),
        check("2027 ARVVwV", bmf["2027"], table(arv[2:both], 2), civil),
    ]
    for y in side:
        common = {k: v for k, v in bmf[y].items() if k in side[y]}
        # where 2027 knows a country only as a whole, the comparison repeats the cities of 2026
        common = {k: v for k, v in common.items() if k.split("-")[0] not in MERGED}
        ok.append(check(f"{y} side by side", common, {k: v for k, v in side[y].items() if k in common}, civil))
    if not all(ok):
        sys.exit("The sources do not agree, nothing written.")
    de = Locale("de").territories
    name = lambda k: SHOWN.get(k) or de[k]
    for y, (_, day, ref) in TITLES.items():
        lines = [f"# Pauschbeträge für Auslandsreisen ab 1. Januar {y} in Euro", f"# Quelle: BMF-Schreiben vom {day}, {ref}", "# Erzeugt und gegengeprüft mit rates.py", "# Ort\tName\t24 Stunden\tAn- und Abreisetag oder mehr als 8 Stunden\tÜbernachtung"]
        for k, (n, city) in bmf[y].items():
            shown = f"{name(k[:2])} – {CITY_NAME.get(city, city)}" if city else name(k)
            lines.append("\t".join([k, shown, *map(str, n)]))
        (HERE / f"rates-{y}.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8")
    like = {c: m for m, cs in LIKE.items() for c in cs.split()}
    listed = {k for y in bmf.values() for k in y}
    lines = ["# Länder und Gebiete ohne eigene Pauschbeträge und der Ort, dessen Beträge gelten (Seite 2 der BMF-Schreiben):", "# Außengebiete wie das Mutterland, einige nach Aufzählung, alle anderen Länder wie Luxemburg", "# Ort\tName\tgilt wie"]
    rest = [c.alpha_2 for c in pycountry.countries if c.alpha_2 not in listed and c.alpha_2 not in NOT_LISTED.split() and c.alpha_2 != "DE"]
    assert not listed & like.keys(), listed & like.keys()
    for k in sorted(rest, key=lambda k: unicodedata.normalize("NFD", name(k)).encode("ascii", "ignore").lower()):
        lines.append(f"{k}\t{name(k)}\t{like.get(k, 'LU')}")
    (HERE / "places.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(len(bmf["2026"]), len(bmf["2027"]), len(rest))

# Countries whose cities were dropped in 2027.
MERGED = {"FR", "GR", "SA", "GB"}

if __name__ == "__main__":
    main(sys.argv[1])
