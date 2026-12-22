"""Rebuild runs/_loc/en-us.lua from the card text recorded in our own lab rows, for when the game is out of reach.

The game's text is never committed (CLAUDE.md), and a container wipe takes runs/_loc with it. Every sim game prints
the cards it was offered, so the saved rows (docs/samples) hold nearly every card's text with its numbers filled in.
This script puts the placeholders back: SLOTS says which number, suit, rank or hand name in a card's text is which
localize() variable (engine/text.rs `joker_vars` and friends); everything else in the text is constant.

Cards no row ever showed (Spectral cards, legendary jokers, skip tags, a few vouchers) get plain descriptions of our
own (OWN). Decisions only read those of the legendary jokers. Text sent to JEV would differ from the game's there,
so use the real file (`jevbot extract-loc`) for JEV games.

    python3 scripts/lab/rebuild_loc.py            # writes runs/_loc/en-us.lua (never overwrites; --force does)
Every recorded text is checked against its rebuilt template; a mismatch stops the script.
"""
import collections, glob, gzip, json, os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "runs", "_loc", "en-us.lua")
HANDS = ["Straight Flush", "Full House", "Four of a Kind", "Three of a Kind", "Five of a Kind", "Flush House",
         "Flush Five", "Two Pair", "High Card", "Straight", "Flush", "Pair"]
SUITS = ["Spades", "Hearts", "Clubs", "Diamonds"]
RANKS = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "Jack", "Queen", "King", "Ace"]
TOKEN = re.compile("|".join(HANDS) + r"|(?:Spade|Heart|Club|Diamond)s?|\b(?:Ace|King|Queen|Jack)\b|\d+(?:,\d{3})*(?:\.\d+)?")
NUM = r"-?\d+(?:,\d{3})*(?:\.\d+)?"

# per card: the localize() variable of each token in reading order (0 or absent: constant; negative: the variable
# carries its own minus sign)
SLOTS = {k: v for ks, v in {
    "j_sly j_wily j_clever j_devious j_crafty j_jolly j_zany j_mad j_crazy j_droll j_duo j_trio j_family j_order j_tribe": [1, 2],
    "j_abstract j_blue_joker j_campfire j_constellation j_faceless j_flash j_fortune_teller j_glass j_half": [1, 2],
    "j_hallucination j_hologram j_ice_cream j_lucky_cat j_madness j_mail j_mystic_summit j_obelisk j_popcorn": [1, 2],
    "j_ramen j_red_card j_ride_the_bus j_rocket j_satellite j_space j_steel_joker j_stone j_stuntman": [1, 2],
    "j_throwback j_todo_list j_troubadour j_turtle_bean j_vampire j_business j_8_ball c_wheel_of_fortune c_temperance": [1, 2],
    "j_acrobat j_banner j_baseball j_burglar j_card_sharp j_ceremonial j_chaos j_credit_card j_delayed_grat": [1],
    "j_drunkard j_egg j_even_steven j_flower_pot j_gift j_golden j_hanging_chad j_hiker j_joker j_juggler": [1],
    "j_matador j_odd_todd j_photograph j_riff_raff j_scary_face j_seance j_seeing_double j_selzer j_smiley": [1],
    "j_swashbuckler j_ticket j_to_the_moon j_vagabond": [1],
    "j_arrowhead j_baron j_onyx_agate j_rough_gem j_shoot_the_moon j_stencil j_trading": [0, 1],
    "j_greedy_joker j_lusty_joker j_wrathful_joker j_gluttenous_joker j_ancient j_scholar": [2, 1],
    "j_blackboard j_bootstraps j_castle j_cavendish j_gros_michel j_green_joker j_trousers j_loyalty_card": [1, 2, 3],
    "j_bull j_cloud_9 j_drivers_license j_hit_the_road": [1, 0, 2],
    "j_runner j_wee j_square": [2, 0, 1],
    "j_idol j_reserved_parking": [2, 3, 1],
    "j_bloodstone": [1, 2, 0, 3], "j_erosion": [1, 3, 2], "j_fibonacci": [0, 0, 0, 0, 0, 1],
    "j_invisible": [1, 2, 1], "j_merry_andy": [1, -2], "j_walkie_talkie": [0, 0, 1, 2],
}.items() for k in ks.split()}
PLANET = [1, 2, 3, 4]

# our own wording for text no recorded game shows
OWN = {
    "Joker": {
        "j_caino": "This Joker gains X#1# Mult when a face card is destroyed (Currently X#2# Mult)",
        "j_triboulet": "Played Kings and Queens each give X#1# Mult when scored",
        "j_yorick": "This Joker gains X#1# Mult every #2# [#3#] cards discarded (Currently X#4# Mult)",
        "j_chicot": "Disables every Boss Blind", "j_perkeo": "Copies a random consumable as Negative when the shop ends",
    },
    "Spectral": {
        "c_ankh": "Copy a random Joker, destroy the others", "c_aura": "Add a random edition to 1 selected card",
        "c_black_hole": "Upgrade all poker hands by 1 level", "c_cryptid": "Make #1# copies of 1 selected card",
        "c_deja_vu": "Add a Red Seal to 1 selected card", "c_medium": "Add a Purple Seal to 1 selected card",
        "c_talisman": "Add a Gold Seal to 1 selected card", "c_trance": "Add a Blue Seal to 1 selected card",
        "c_ectoplasm": "Make a random Joker Negative, -#1# hand size", "c_hex": "Make a random Joker Polychrome, destroy the others",
        "c_familiar": "Destroy 1 random hand card, add #1# Enhanced face cards", "c_grim": "Destroy 1 random hand card, add #1# Enhanced Aces",
        "c_incantation": "Destroy 1 random hand card, add #1# Enhanced number cards", "c_immolate": "Destroy #1# random hand cards, gain $#2#",
        "c_ouija": "Turn the hand into one random rank, -1 hand size", "c_sigil": "Turn the hand into one random suit",
        "c_soul": "Create a legendary Joker (Must have room)", "c_wraith": "Create a random Rare Joker, set money to $0",
    },
    "Voucher": {"v_omen_globe": "Arcana Packs may hold Spectral cards", "v_retcon": "Reroll the Boss Blind any number of times, $#1# each"},
    "Enhanced": {
        "m_bonus": "", "m_mult": "#1# Mult", "m_wild": "Counts as every suit", "m_steel": "X#1# Mult while held in hand",
        "m_glass": "X#1# Mult #2# in #3# chance to destroy card", "m_stone": "#1# Chips, no rank or suit",
        "m_gold": "#1# if held in hand at round end", "m_lucky": "#1# in #3# chance for +#2# Mult #6# in #5# chance to win $#4#",
    },
    "Tag": {
        "tag_boss": "Reroll the Boss Blind", "tag_buffoon": "Free Mega Buffoon Pack", "tag_charm": "Free Mega Arcana Pack",
        "tag_coupon": "Next shop's cards and packs are free", "tag_d_six": "Next shop's rerolls start at $0",
        "tag_double": "Copy the next Tag", "tag_economy": "Double money (max $#1#)", "tag_ethereal": "Free Spectral Pack",
        "tag_foil": "Next shop Joker is free and Foil", "tag_garbage": "Gain $#1# per unused discard this run (now $#2#)",
        "tag_handy": "Gain $#1# per hand played this run (now $#2#)", "tag_holo": "Next shop Joker is free and Holographic",
        "tag_investment": "Gain $#1# after beating the Boss Blind", "tag_juggle": "+#1# hand size next round",
        "tag_meteor": "Free Mega Celestial Pack", "tag_negative": "Next shop Joker is free and Negative",
        "tag_orbital": "Upgrade #1# by #2# levels", "tag_polychrome": "Next shop Joker is free and Polychrome",
        "tag_rare": "Free Rare Joker in the shop", "tag_skip": "Gain $#1# per skipped Blind (now $#2#)",
        "tag_standard": "Free Mega Standard Pack", "tag_top_up": "Create up to #1# Common Jokers",
        "tag_uncommon": "Free Uncommon Joker in the shop", "tag_voucher": "Next shop has one more Voucher",
    },
    "Other": {
        "card_chips": "+#1# chips", "card_chips_minus": "#1# chips", "card_extra_chips": "#1# extra chips",
        "debuffed_default": "All abilities are disabled", "debuffed_playing_card": "Scores no chips, abilities disabled",
    },
}


def recorded():
    """{card name: {text}} and {boss name: text} from every saved lab row."""
    cards, bosses = collections.defaultdict(collections.Counter), {}
    for p in sorted(glob.glob(os.path.join(ROOT, "docs/samples/cloud-lab/**/*.jsonl.gz"), recursive=True)):
        with gzip.open(p, "rt", errors="ignore") as f:
            for line in f:
                try:
                    r = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(r, dict):
                    continue
                for b in r.get("buys") or []:
                    if isinstance(b, list) and len(b) > 2 and isinstance(b[2], str):
                        m = re.match(r"\$\d+ ([^:]+): (.*)$", b[2], re.S)
                        if m:
                            cards[m[1]][re.sub(r"( \[[^\]]*\])+$", "", m[2]).strip()] += 1
                d = r.get("death")
                if isinstance(d, dict) and d.get("blind") and d.get("effect"):
                    bosses[d["blind"]] = d["effect"]
    return cards, bosses


def template(key, text, slots):
    n = iter(slots)

    def sub(m):
        i = next(n, 0)
        return m[0] if i == 0 else f"#{i}#" if i > 0 else f"\0#{-i}#"

    if key == "j_loyalty_card":
        text = re.sub(r"\d+ remaining$|Active!$", "0", text)
    return TOKEN.sub(sub, text).replace("-\0", "")


def matches(key, tpl, text):
    any_ = "(?:" + "|".join(HANDS + [s + "?" for s in SUITS] + RANKS[9:] + [NUM]) + ")"
    rx = "".join(any_ if re.fullmatch(r"#\d#", x) else re.escape(x) for x in re.split(r"(#\d#)", tpl))
    if key == "j_loyalty_card":
        rx = rx[: rx.rindex(any_)] + r"(?:\d+ remaining|Active!)"
    return re.fullmatch(rx, text) is not None


def lua(v, ind=0):
    pad = "  " * (ind + 1)
    if isinstance(v, dict):
        return "{\n" + "".join(f"{pad}[{json.dumps(k)}]={lua(x, ind + 1)},\n" for k, x in v.items()) + "  " * ind + "}"
    if isinstance(v, list):
        return "{" + ",".join(lua(x) for x in v) + "}"
    return json.dumps(v, ensure_ascii=False)


def main():
    if os.path.exists(OUT) and "--force" not in sys.argv:
        sys.exit(f"{OUT} exists (--force overwrites it)")
    tables = json.load(open(os.path.join(ROOT, "native/bot/src/engine/tables.json")))
    cards, bosses = recorded()
    desc = collections.defaultdict(dict)
    # Invisible Joker's text ends with a note while a Negative joker is held: its own string in the game
    invisible, note = cards["Invisible Joker"], None
    for t in list(invisible):
        m = re.fullmatch(r"(.*\(Currently \d+/\d+\)) (\(.+\))", t)
        if m:
            note = m[2]
            invisible[m[1]] += invisible.pop(t)
    desc["Other"]["remove_negative"] = {"name": "", "text": [note or ""]}
    bad, own, checked = [], [], 0
    planet = None
    for key, c in tables["centers"].items():
        set_, name = c["set"], c["name"]
        seen = {t: n for t, n in cards.get(name, {}).items() if "abilities are disabled" not in t}
        if set_ in ("Default", "Enhanced"):
            continue
        if not seen or key in OWN.get(set_, {}):
            own.append(key)
            continue
        text = max(seen, key=seen.get)
        tpl = template(key, text, PLANET if set_ == "Planet" else SLOTS.get(key, []))
        planet = tpl if set_ == "Planet" else planet
        if key == "j_misprint":
            tpl = ""  # its text is drawn at random; the code prints the "+"
        else:
            checked += sum(seen.values())
            bad += [(key, tpl, t) for t in seen if not matches(key, tpl, t)]
        if set_ == "Booster":
            desc["Other"][re.sub(r"_\d+$", "", key)] = {"name": name, "text": [tpl]}
        else:
            desc[set_][key] = {"name": name, "text": [tpl]}
    names = {k: c["name"] for k, c in tables["centers"].items()}
    names.update({k: t["name"] for k, t in tables["tag_config"].items()})
    names.update({k: k[2:].capitalize() + " Card" for k in OWN["Enhanced"]})
    for set_, d in OWN.items():
        for key, text in d.items():
            desc[set_][key] = {"name": names.get(key, key), "text": [text]}
    desc["Planet"].setdefault("c_eris", {"name": "Eris", "text": [planet]})
    desc["Voucher"].setdefault("v_planet_tycoon", {"name": "Planet Tycoon", "text": [
        desc["Voucher"]["v_planet_merchant"]["text"][0].replace("2X", "4X")]})
    for key, name in tables["blinds"].items():
        if key not in ("bl_small", "bl_big"):
            text = bosses.get(name)
            if text is None:
                bad.append((key, "no recorded boss text", name))
            desc["Blind"][key] = {"name": name, "text": [text or ""]}
    left = [k for k in own if not any(k in d for d in desc.values())]
    if bad or left:
        for b in bad[:20]:
            print("MISMATCH", *b, sep="\n   ")
        sys.exit(f"{len(bad)} recorded texts do not match their template; no text for {left}")
    word = lambda s: s[:-1]
    misc = {
        "poker_hands": {h: h for h in HANDS}, "suits_plural": {s: s for s in SUITS}, "suits_singular": {s: word(s) for s in SUITS},
        "ranks": {r: r for r in RANKS}, "dictionary": {"k_none": "None"},
        "v_dictionary": {"loyalty_active": "Active!", "loyalty_inactive": "#1# remaining"},
    }
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    open(OUT, "w").write("return " + lua({"descriptions": desc, "misc": misc}) + "\n")
    print(f"wrote {OUT}: {checked} recorded texts match; our own wording for {len(own)} cards never recorded")


main()
