"""Writes Assets/places.tsv, the manager's offline city list for choosing a
location by hand (ADR 0136), from Natural Earth's populated places and
countries (public domain, version 5.1.2):

  https://raw.githubusercontent.com/nvkelso/natural-earth-vector/v5.1.2/geojson/ne_10m_populated_places.geojson
  https://raw.githubusercontent.com/nvkelso/natural-earth-vector/v5.1.2/geojson/ne_10m_admin_0_countries.geojson

usage: python ui/tools/make-places.py <populated_places.geojson> <countries.geojson>

One place per line, tab separated: English name, Hebrew name, English
country, Hebrew country, region, latitude, longitude, radius in meters (of
the urban area, at least 1 km: the accuracy a choice of the city has),
population. Sorted by population, largest first.
"""

import json
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "src", "Andruna.Manager", "Assets", "places.tsv")


def clean(s):
    # Tabs separate the fields; dashes are written as the hyphen-minus.
    s = str(s or "").replace("\t", " ").replace("–", "-").replace("—", "-")
    return " ".join(s.split())


def main():
    places = json.load(open(sys.argv[1], encoding="utf-8"))["features"]
    countries = json.load(open(sys.argv[2], encoding="utf-8"))["features"]
    hebrew_country = {}
    for c in countries:
        p = c["properties"]
        for key in ("ISO_A2", "ISO_A2_EH"):
            code = p.get(key)
            if code and code != "-99" and p.get("NAME_HE"):
                hebrew_country.setdefault(code, clean(p["NAME_HE"]))
    rows = []
    for f in places:
        p = f["properties"]
        lat, lon = float(p["LATITUDE"]), float(p["LONGITUDE"])
        area = float(p.get("MAX_AREAKM") or 0)
        radius = max(1000, round(math.sqrt(area / math.pi) * 1000)) if area > 0 else 5000
        pop = int(p.get("POP_MAX") or 0)
        rows.append((
            pop,
            "\t".join([
                clean(p.get("NAME_EN") or p["NAME"]),
                clean(p.get("NAME_HE")),
                clean(p.get("ADM0NAME")),
                hebrew_country.get(p.get("ISO_A2") or "", ""),
                clean(p.get("ADM1NAME")),
                f"{lat:.5f}",
                f"{lon:.5f}",
                str(radius),
                str(pop),
            ]),
        ))
    rows.sort(key=lambda r: -r[0])
    with open(OUT, "w", encoding="utf-8", newline="\n") as out:
        out.write("# Natural Earth 5.1.2 populated places (public domain); ui/tools/make-places.py\n")
        for _, line in rows:
            out.write(line + "\n")
    print(f"wrote {len(rows)} places to {os.path.normpath(OUT)}")


if __name__ == "__main__":
    main()
