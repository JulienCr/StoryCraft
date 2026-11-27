"""Build words/fr.txt and words/fr-common.txt from the Grammalecte "lexique des formes flechies".

Usage: python -I gen_fr_words.py <lexique-grammalecte-fr-vX.Y.txt> <output-dir>

Forms are NFC, lower-case, with the ASCII apostrophe, deduplicated and sorted by code point.
Entries with spaces, digits or symbols are dropped. The common list is the most frequent forms.
"""

import sys
import unicodedata

COMMON_SIZE = 30000
FORM, TOTAL = 2, 15


def keep(form: str) -> bool:
    if form[0] in "'-" or form[-1] in "'-":
        return False
    return all(c.isalpha() or c in "'-" for c in form)


def main(src: str, out_dir: str) -> None:
    freq: dict[str, int] = {}
    with open(src, encoding="utf-8") as f:
        for line in f:
            cols = line.rstrip("\n").split("\t")
            if line.startswith("#") or len(cols) <= TOTAL or not cols[0].isdigit():
                continue
            form = unicodedata.normalize("NFC", cols[FORM].replace("’", "'")).lower()
            if not form or not keep(form):
                continue
            n = int(cols[TOTAL]) if cols[TOTAL].isdigit() else 0
            freq[form] = max(freq.get(form, 0), n)
    common = sorted(sorted(freq, key=lambda w: (-freq[w], w))[:COMMON_SIZE])
    for name, words in (("fr.txt", sorted(freq)), ("fr-common.txt", common)):
        with open(f"{out_dir}/{name}", "w", encoding="utf-8", newline="\n") as out:
            out.write("\n".join(words) + "\n")
        print(name, len(words))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
