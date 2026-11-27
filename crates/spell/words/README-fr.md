# French word lists

`fr.txt` (473,206 forms) and `fr-common.txt` (the 30,000 most frequent forms, used to rank
suggestions) are derived from the Grammalecte "lexique des formes fléchies" (Dicollecte),
licensed MPL-2.0 (`LICENSE-fr-MPL-2.0.txt`). These two files are separate data files under that
licence; the Rust code of this crate stays MIT OR Apache-2.0.

Source (official): https://www.grammalecte.net/dic/lexique-grammalecte-fr-v7.7.zip
- version 7.7, `Last-Modified: Mon, 15 Dec 2025 14:47:43 GMT`, downloaded 2026-11-28
- zip SHA-256 `bdccf2065e252010253171000a38de84581407896b6bc60aca7d4d69dab7e4d2`
- `lexique-grammalecte-fr-v7.7.txt` SHA-256 `dc1fa3740e6353bccdcb435ea8f1c8a65287726026abd53dd232d5d494548eff`

Regenerate (extract the zip into an empty scratch directory first):

    python -I crates/spell/tools/gen_fr_words.py <scratch>/lexique-grammalecte-fr-v7.7.txt crates/spell/words

The script keeps the inflected form column, NFC, lower-case, ASCII apostrophe, drops entries with
spaces, digits or symbols, then deduplicates and sorts. Elided forms (`l'`, `qu'`, ...) are not in
the lexicon; the speller strips them at check time.
