#!/usr/bin/env python3
"""Writes src/zone/table.rs: the cities of the time zone database, and when their clocks change.

  ci/make-zones.py DATABASE COMPILED         DATABASE holds its zone.tab, iso3166.tab and version
  ci/make-zones.py --times COMPILED          prints every zone's time each half hour that it changes, to compare with
                                             cargo run --example zone-times

COMPILED is what the zic of any system makes of it:
  zic -b fat -d COMPILED africa antarctica asia australasia europe northamerica southamerica backward
The database is in the public domain: https://www.iana.org/time-zones
"""
import collections, os, re, struct, subprocess, sys, unicodedata

START = 1735689600  # 2025, before which the clock was never set (CLOCK_WAS_SET)
END = 4102444800  # 2100
TABLE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "src/zone/table.rs")

REGIONS = ["Africa", "Antarctica", "Asia", "Atlantic Ocean", "Australia and New Zealand",
           "Central America and Caribbean", "Europe", "Indian Ocean", "North America", "Pacific Ocean", "South America"]
NORTH = set("CA US MX GL PM BM".split())
SOUTH = set("AR BO BR CL CO EC FK GF GY PE PY SR UY VE".split())
# Cities that the database leaves out because a neighbour stands for them, and names as people write them
LABELS = {
    "America/Edmonton": "Calgary, Edmonton", "Asia/Shanghai": "Beijing, Shanghai",
    "Asia/Kolkata": "Delhi, Mumbai, Kolkata", "Asia/Kuala_Lumpur": "Kuala Lumpur",
    "America/Los_Angeles": "Los Angeles, Seattle", "America/New_York": "New York, Washington",
    "America/Toronto": "Toronto, Montreal", "America/Chicago": "Chicago, Dallas",
    "America/Argentina/ComodRivadavia": "Comodoro Rivadavia", "America/Noronha": "Fernando de Noronha",
    "America/St_Johns": "St. John’s", "America/St_Kitts": "St. Kitts", "America/St_Lucia": "St. Lucia",
    "America/St_Thomas": "St. Thomas", "America/St_Vincent": "St. Vincent", "Atlantic/St_Helena": "St. Helena",
    "America/St_Barthelemy": "St. Barthélemy", "America/Sao_Paulo": "São Paulo", "America/Bogota": "Bogotá",
    "America/Asuncion": "Asunción", "America/Belem": "Belém", "America/Cuiaba": "Cuiabá", "America/Cancun": "Cancún",
    "America/Merida": "Mérida", "America/Mazatlan": "Mazatlán", "America/Ciudad_Juarez": "Ciudad Juárez",
    "America/Bahia_Banderas": "Bahía de Banderas", "America/Argentina/Cordoba": "Córdoba",
    "America/Argentina/Tucuman": "Tucumán", "America/Argentina/Rio_Gallegos": "Río Gallegos",
    "America/Maceio": "Maceió", "America/Araguaina": "Araguaína", "America/Eirunepe": "Eirunepé",
    "America/Santarem": "Santarém", "America/Curacao": "Curaçao", "Africa/Sao_Tome": "São Tomé",
    "Africa/Lome": "Lomé", "Africa/Ndjamena": "N’Djamena", "Africa/El_Aaiun": "El Aaiún",
    "Africa/Bissau": "Bissau", "Pacific/Noumea": "Nouméa", "Indian/Reunion": "Réunion", "Indian/Mahe": "Mahé",
    "Europe/Zurich": "Zürich", "Asia/Ust-Nera": "Ust-Nera", "Antarctica/DumontDUrville": "Dumont d’Urville",
    "Antarctica/McMurdo": "McMurdo", "Pacific/Easter": "Easter Island", "Pacific/Pago_Pago": "Pago Pago",
    "America/Indiana/Indianapolis": "Indianapolis", "America/Kentucky/Louisville": "Louisville",
    "America/Port_of_Spain": "Port of Spain", "Africa/Dar_es_Salaam": "Dar es Salaam",
    "Europe/Isle_of_Man": "Isle of Man", "Europe/Lisbon": "Lisbon, Porto", "Europe/Madrid": "Madrid, Barcelona",
    "Europe/Rome": "Rome, Milan", "Europe/Berlin": "Berlin, Munich", "Australia/Brisbane": "Brisbane, Gold Coast",
    "Australia/Sydney": "Sydney, Canberra", "Asia/Tokyo": "Tokyo, Osaka", "Pacific/Auckland": "Auckland, Wellington",
    "America/Phoenix": "Phoenix, Tucson", "Asia/Karachi": "Karachi, Lahore", "Asia/Dubai": "Dubai, Abu Dhabi",
}


def read(path):
    """The changes after 2025 (when, seconds ahead), what counted before them, and the rule for later years."""
    data = open(path, "rb").read()
    head = lambda at: struct.unpack(">6l", data[at + 20:at + 44])
    utc, std, leap, changes, kinds, chars = head(0)
    at = 44 + changes * 5 + kinds * 6 + chars + leap * 8 + std + utc
    utc, std, leap, changes, kinds, chars = head(at)
    at += 44
    times = struct.unpack(f">{changes}q", data[at:at + 8 * changes])
    at += 8 * changes
    which = data[at:at + changes]
    at += changes
    ahead = [struct.unpack(">l", data[at + 6 * i:at + 6 * i + 4])[0] for i in range(kinds)]
    at += 6 * kinds + chars + leap * 12 + std + utc
    before, later = ahead[0], []
    for time, kind in zip(times, which):
        if time < START:
            before = ahead[kind]
        elif time < END and ahead[kind] != (later[-1][1] if later else before):
            later.append((time, ahead[kind]))
    return before, later, data[at:].strip(b"\n").decode()


def seconds(text):
    sign = -1 if text.startswith("-") else 1
    parts = [int(part) for part in text.lstrip("+-").split(":")] + [0, 0]
    return sign * (parts[0] * 3600 + parts[1] * 60 + parts[2])


def rule(footer):
    """The rule of a POSIX TZ string: seconds ahead in winter, and (summer, start, end), a date being
    (month, week, weekday, seconds of local time)."""
    name = r"(?:<[^>]+>|[A-Za-z]+)"
    offset = r"([-+]?[0-9:]+)"
    winter, summer, start, end = re.fullmatch(rf"{name}{offset}(?:{name}{offset}?,([^,]+),([^,]+))?", footer).groups()
    winter = -seconds(winter)
    if not start:
        return winter, None
    summer = -seconds(summer) if summer else winter + 3600
    def date(text):
        month, week, day, time = re.fullmatch(r"M(\d+)\.(\d)\.(\d)(?:/(.+))?", text).groups()
        return int(month), int(week), int(day), seconds(time) if time else 7200
    return winter, (summer, date(start), date(end))


def day(year, month, week, weekday):
    """Days since 1970 of a rule's day."""
    import datetime
    first = datetime.date(year, month, 1)
    found = first + datetime.timedelta((weekday - first.isoweekday()) % 7 + 7 * (week - 1))
    while found.month != month:
        found -= datetime.timedelta(7)
    return (found - datetime.date(1970, 1, 1)).days


def by_rule(footer):
    winter, summer = rule(footer)
    if not summer:
        return []
    ahead, start, end = summer
    found = []
    for year in range(2025, 2100):
        found.append((day(year, *start[:3]) * 86400 + start[3] - winter, ahead))
        found.append((day(year, *end[:3]) * 86400 + end[3] - ahead, winter))
    return sorted(found)


def behaviour(path):
    """The changes that the rule does not know, as (until, what counted), and the rule."""
    before, later, footer = read(path)
    ruled, winter = by_rule(footer), rule(footer)[0]
    known = max((time for time, _ in later), default=0)  # after this, only the rule counts
    keep = len(later)
    # From this change on, is it all as the rule has it?
    def follows(place):
        rest = later[place:]
        if not rest:
            state = later[-1][1] if later else before
            at = later[-1][0] if later else START
            past = [ahead for time, ahead in ruled if time <= at]
            now = past[-1] if past else (ruled[-1][1] if ruled else winter)
            return state == now and not [t for t, _ in ruled if at < t <= known]
        was = later[place - 1] if place else (START, before)
        past = [ahead for time, ahead in ruled if time <= was[0]]
        now = past[-1] if past else (ruled[-1][1] if ruled else winter)
        return was[1] == now and rest == [c for c in ruled if was[0] < c[0] <= known]
    while keep and follows(keep - 1):
        keep -= 1
    assert follows(keep), path
    early, counted = [], before
    for time, ahead in later[:keep]:
        early.append((time, counted))
        counted = ahead
    return tuple(early), rule(footer)


def label(name):
    if name in LABELS:
        return LABELS[name]
    parts = name.replace("_", " ").split("/")
    return ", ".join([parts[2], parts[1]]) if parts[1] in ("Indiana", "Kentucky", "North Dakota") else parts[-1]


def region(name, countries):
    country, area = countries[0], name.split("/")[0]
    if area == "America" or country == "BM":
        return "North America" if country in NORTH else "South America" if country in SOUTH else "Central America and Caribbean"
    if country == "NZ" and name == "Pacific/Auckland":
        return "Australia and New Zealand"
    return {"Arctic": "Europe", "Australia": "Australia and New Zealand", "Atlantic": "Atlantic Ocean",
            "Indian": "Indian Ocean", "Pacific": "Pacific Ocean"}.get(area, area)


def plain(text):
    return "".join(c for c in unicodedata.normalize("NFD", text) if not unicodedata.combining(c)).lower()


def minutes(value):
    assert value % 60 == 0, value
    return value // 60


def write(database, compiled):
    cities = collections.defaultdict(list)
    for line in open(os.path.join(database, "zone.tab"), encoding="utf-8"):
        if not line.startswith("#"):
            country, _, name = line.rstrip("\n").split("\t")[:3]
            cities[region(name, country.split(","))].append((label(name), name))
    names, found = {}, {}
    def constant(name):
        kind = behaviour(os.path.join(compiled, name))
        if kind not in found:
            found[kind] = re.sub(r"\W+", "_", name).upper()
        return found[kind]
    # The best known city names the behaviour
    for famous in ("Europe/Paris Europe/London Europe/Athens America/New_York America/Chicago America/Denver Europe/Moscow "
                   "America/Los_Angeles America/Halifax America/Anchorage Australia/Sydney Pacific/Auckland Asia/Tokyo "
                   "Asia/Shanghai Asia/Dubai Asia/Bangkok Asia/Karachi Asia/Dhaka Africa/Cairo Africa/Lagos Etc/UTC").split():
        constant(famous)
    version = open(os.path.join(database, "version")).read().strip()
    lists = []
    for place in REGIONS:
        rows = sorted(cities.pop(place), key=lambda row: (plain(row[0]), row[1]))
        assert len({row[0] for row in rows}) == len(rows), place
        lists.append((place, [(name, text, constant(name)) for text, name in rows]))
    lists.append(("Greenwich Mean Time", [("Etc/UTC", "Greenwich Mean Time", constant("Etc/UTC"))]))
    assert not cities, list(cities)
    out = [f"//! The cities of the time zone database {version}, by region. Made by `ci/make-zones.py`: change that, not this.",
           "", "use super::{City, Clock, Day, Region, Summer, city, day};", ""]
    for (early, (winter, summer)), name in sorted(found.items(), key=lambda row: row[1]):
        text = ", ".join(f"({time}, {minutes(ahead)})" for time, ahead in early)
        if summer:
            ahead, start, end = summer
            date = lambda d: f"day({d[0]}, {d[1]}, {d[2]}, {minutes(d[3])})"
            rest = f"Some(Summer {{ ahead: {minutes(ahead)}, start: {date(start)}, end: {date(end)} }})"
        else:
            rest = "None"
        out.append(f"static {name}: Clock = Clock {{ early: &[{text}], winter: {minutes(winter)}, summer: {rest} }};")
    out += ["", f"pub(super) static REGIONS: [Region; {len(lists)}] = ["]
    for place, rows in lists:
        out.append(f'Region {{ name: "{place}", cities: &[')
        out += [f'city("{name}", "{text}", &{kind}),' for name, text, kind in rows]
        out.append("] },")
    out += ["];", ""]
    os.makedirs(os.path.dirname(TABLE), exist_ok=True)
    open(TABLE, "w", encoding="utf-8").write("\n".join(out).replace("City, ", "").replace(", Day, ", ", "))
    subprocess.run(["rustfmt", "--edition", "2024", TABLE], check=True)
    print(sum(len(rows) for _, rows in lists), "cities,", len(found), "behaviours")


def times(compiled):
    """What the database itself says, through Python's own reader of it."""
    import datetime, zoneinfo
    zoneinfo.reset_tzpath([os.path.abspath(compiled)])
    greenwich = datetime.timezone.utc
    for name in sorted(set(re.findall(r'city\(\s*"([^"]+)"', open(TABLE, encoding="utf-8").read()))):
        zone, last = zoneinfo.ZoneInfo(name), None
        ahead = lambda time: int(datetime.datetime.fromtimestamp(time, greenwich).astimezone(zone).utcoffset().total_seconds())
        # Every zone keeps one time for more than ten days, but for a few that end a pause for Ramadan
        for start in range(START, END, 864000):
            if ahead(min(start + 864000, END - 1800)) == ahead(start) == last:
                continue
            for time in range(start, min(start + 864000, END), 1800):
                if ahead(time) != last:
                    last = ahead(time)
                    print(name, time, last)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    if sys.argv[1] == "--times":
        times(sys.argv[2])
    else:
        write(*sys.argv[1:])
