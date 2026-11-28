# storycraft-corpus : corpus de non-régression et mesures de départ

Crate de test uniquement (`publish = false`). Elle fige le comportement **actuel** du moteur ScriptCraft importé
(parsing Fountain/FDX, écriture, pagination, export PDF, édition Unicode) afin que tout changement, voulu ou non,
fasse passer un test au rouge. Les écarts connus par rapport à l'idéal sont **caractérisés**, pas corrigés : un
défaut qui disparaît fait échouer le test autant qu'un défaut qui apparaît.

## Lancer le corpus

```sh
cargo test --locked -p storycraft-corpus          # tests normaux (rapides, sans mesure de temps)
UPDATE_GOLDEN=1 cargo test -p storycraft-corpus   # régénère golden/ après un changement voulu
git diff crates/storycraft-corpus/golden          # relire le diff avant de le committer
cargo run --release -p storycraft-corpus --example perf [exécutions] [scènes]   # mesures de départ
cargo run -p storycraft-corpus --example make_fdx_fixture   # régénère fixtures/film-en.fdx
```

En cas d'échec, le test affiche un diff de lignes (`-` attendu, `+` obtenu) où les caractères invisibles
(NBSP, espaces fines, ZWJ, tabulations, accents combinants) sont rendus en `\u{XXXX}` et les espaces de fin de
ligne marqués `<EOL-SPACE>`. Les fichiers `golden/` sont en LF, sans chemin absolu ni horodatage.

## Fixtures (`fixtures/`)

Toutes en LF et sans BOM (`.gitattributes` normalise en LF) ; les variantes CRLF, BOM et sans retour final sont
générées dans le code des tests.

| Fichier | Couvre |
| --- | --- |
| `film-en.fountain` | Film anglais : page de titre, `INT./EXT.`, `CUT TO:`, `(O.S.)`, emphase `*`/`**`/`***`, `> <` |
| `film-fr.fountain` | Film français : accents, `(V.O.)`, transition française, `FIN` centré |
| `theatre-fr.fountain` | Pièce en 2 actes : `#` actes, `##`, `=` synopsis, scènes forcées `.`, `@LA COMTESSE`, didascalies, liste de personnages, note `[[ ]]` |
| `duplicates.fountain` | Trois scènes au titre identique, deux au contenu identique, répliques identiques |
| `unicode.fountain` | œ, Æ, ligatures ﬁ ﬂ, « » avec U+00A0 et U+202F, apostrophe ’, emoji (😀, drapeau, séquence ZWJ, teinte de peau), `e`+U+0301, `n`+U+0303 |
| `boneyard-notes.fountain` | Boneyard simple, inline, multi-ligne (contenant une scène), final ; notes inline et sur leur ligne ; `#`/`##`/`###` ; `=` ; `===` |
| `forced-elements.fountain` | `!`, `@` (casse mixte), `.`, `~`, `> <`, `>`, dual dialogue `NOM ^`, `===`, numéro de scène `#12A#` |
| `whitespace.fountain` | Espaces et tabulation de fin de ligne, lignes vides multiples, action indentée, lignes vides finales |
| `poc-theatre-fr.fountain`, `poc-reordered-fr.fountain` | Copies des fixtures du POC (`poc/fixtures/`) : Boneyard sentinelle, scènes réordonnées |
| `verse-fr.fountain` | Vers : répliques de plusieurs lignes (sauts de ligne durs dans un seul paragraphe), didascalie et vers entre parenthèses |
| `film-en.fdx` | Export FDX de `film-en.fountain` via `scriptcraft-fdx` (vérifié à jour par un test) |

Document long : `long_doc::fountain(220)` génère de façon déterministe 2452 paragraphes, 131 pages de script
(aucun gros fichier committé).

## Tests

- `tests/corpus.rs` : snapshots sémantiques (`golden/semantic/`), pertes Fountain connues (`golden/fidelity/*.losses.txt`),
  variantes CRLF/BOM/sans retour final (`variants.txt`), idempotence (`idempotence.txt`), nombre de pages (`golden/layout/`),
  aller-retour FDX (`golden/fdx/`), constructions non terminées, export PDF (début `%PDF`, taille minimale), plafond de
  temps très large (60 s) sur le document long.
- `tests/unicode_editing.rs` : insertion, suppression avant/arrière, Entrée et saisie multi-ligne à chaque frontière
  de caractère de chaque paragraphe via `Session::run`, avec `undo`/`redo` qui doivent restaurer le script **exact** ;
  suppression multi-paragraphes ; décalages tombant au milieu d'un caractère ; granularité de la suppression arrière.

Exemple de détection : retirer l'écriture des notes dans `crates/fountain/src/lib.rs` (`note_lines`) fait échouer
`fountain_write_keeps_notes` et `source_fidelity_known_losses`.

## Mesures de départ

Machine : Intel Core i9-14900K (32 threads logiques), 64 Go de RAM, Windows 11 ; rustc 1.100.0, profil `release`
du workspace (`opt-level = 3`, LTO thin). Document long : 153 538 octets, 2452 paragraphes, 131 pages de script.
Médiane de 9 exécutions (deux séries consécutives).

| Opération | Médiane (ms), série 1 | Série 2 |
| --- | ---: | ---: |
| Parse Fountain | 5,7 | 3,9 |
| Pagination (`layout`) | 1,6 | 2,0 |
| Écriture Fountain | 0,5 | 0,8 |
| Écriture FDX | 1,1 | 2,1 |
| Export PDF | 49,6 | 54,1 |

Ces chiffres sont indicatifs (variation de l'ordre de 2x sur les opérations de quelques millisecondes) ; aucun test
ne les vérifie.

## Pertes et anomalies découvertes (entrée pour l'ADR-002)

Références : `crates/fountain/src/lib.rs` (`parse` l. 60, `write` l. 499). Le détail exact est dans `golden/fidelity/`.

1. **Le Boneyard est supprimé sans avertissement** (simple, inline, multi-ligne, final) : parse puis write perd le
   texte (`BONEYARD_SENTINEL`). Contraire à DATA-034. Une scène entière commentée disparaît.
2. **Un `/*` non fermé supprime tout le reste du document** (de même pour un `[[` non fermé, qui coupe la ligne et
   la suite) : voir `golden/fidelity/unterminated.txt`, parse l. 282.
3. **Un BOM UTF-8 cassait le parsing (corrigé, #10)** : `parse` retire désormais un `U+FEFF` initial ; les variantes `bom`
   et `crlf+bom` sont sémantiquement identiques à la source dans `variants.txt`. Le BOM reste conservé à l'écriture par
   `storycraft-fountain-src`.
4. **Texte non préservé octet pour octet** : parse puis write n'est identique à la source que pour `duplicates`,
   `unicode` et `poc-reordered-fr`. Pas de patch minimal (cf. §5 « Exigence de fidélité »).
5. **Éléments reformatés** : `> TEXTE <` (centré) devient `!TEXTE` (centrage perdu, parse l. 193) ; `FADE OUT.`
   devient `!FADE OUT.` ; `~` (paroles) est fusionné en une ligne d'action sans les `~` (l. 230) ; `===` est
   supprimé ; `@mcCLANE` devient `MCCLANE` (casse perdue, l. 183) ; `@LA COMTESSE` devient `LA COMTESSE`.
6. **Notes déplacées** : une note inline `Léa lit [[n]] la lettre.` est écrite sur sa propre ligne avant le
   paragraphe ; l'ancre reste à 9..9 mais la mise en page du texte change. Le boneyard inline laisse une double espace.
7. **Espaces** : espaces et tabulations de fin de ligne supprimés, indentation d'une action supprimée, lignes vides
   multiples réduites à une, lignes vides finales supprimées.
8. **Page de titre réordonnée** : `Credit` est écrit avant `Author`.
9. **Suppression arrière par graphème** (corrigé par l'issue #14, ex-anomalie A1 : la suppression opérait par
   point de code et laissait un ZWJ orphelin, un indicateur régional isolé ou retirait seulement la teinte de
   peau). Le golden `golden/unicode/backspace-granularity.txt` épingle désormais le comportement par graphème.
10. **Décalage au milieu d'un caractère** : les positions invalides sont ramenées silencieusement à la frontière
    précédente (`Script::clamp`, `crates/doc/src/lib.rs` l. 575) ; aucune erreur n'est remontée. Un identifiant ou
    une ancre calculés en octets doivent donc être validés avant usage.
11. **Pas d'identité de scène** : trois scènes du même titre et deux au contenu identique (`duplicates`) ne sont
    distinguables que par leur position ; tout rapprochement par titre ou par contenu est ambigu.

Points vérifiés **sans défaut** : le contenu sémantique survit à l'aller-retour FDX pour toutes les fixtures ;
CRLF et l'absence de retour final donnent le même script ; `write` est idempotent sur toutes les fixtures ;
l'édition autour des emoji, ligatures et accents combinants ne panique pas et `undo`/`redo` restaurent le script exact.
