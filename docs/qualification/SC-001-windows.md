# SC-001 — Qualification desktop native, Windows

Tâche SC-001 (S0 / E01, `docs/spec/06-DELIVERY-QUALITY.md`). Périmètre : lancer l'application importée de
ScriptCraft 0.5.0 sur Windows, tester saisie française, copier-coller, annulation, sauvegarde, export, et tenir un
journal des anomalies. macOS n'est pas testable sur cette machine : voir `manual-checklist.md`.

## Environnement

| Élément | Valeur |
|---|---|
| OS | Windows 11 Professionnel, build 10.0.26300 |
| GPU | Intel UHD Graphics 770 et NVIDIA GeForce RTX 4090 (backend wgpu choisi par eframe : non journalisé, non vérifié) |
| Rust | rustc 1.100.0 (2026-11-09) |
| Binaire | `target/debug/scriptcraft.exe` (profil `dev` du workspace : `opt-level` activé, symboles de debug) |
| Commit | `185c922` (branche `sc-001/desktop-qualification`, base `bb4ce71`) |
| Fenêtre | 1440 x 900 points, zoom 100 %, thème clair puis sombre |
| Configuration | dossier temporaire isolé via `SCRIPTCRAFT_CONFIG_DIR` (une valeur vide désactiverait le fichier clé) |

## Commandes exactes

```sh
cargo build --locked -p scriptcraft                       # binaire testé
python scripts/qualify/qualify_desktop.py                 # pilote, port 7991 par défaut
python scripts/qualify/qualify_desktop.py --strict        # les anomalies connues (ANOM) font échouer
python scripts/qualify/qualify_desktop.py --profile release --out <dossier>
cargo test --locked --workspace                           # 293 tests, tous verts
```

Le pilote lance l'application avec `--new --control <port>`, lit la clé dans
`<config>/data/control-key.local-<port>`, puis la pilote par `ui.text`, `ui.key`, `engine.execute`,
`document.inspect`, `ui.screenshot`. Il quitte avec un code non nul si une vérification échoue. Les lignes `ANOM`
sont des anomalies connues et reproduites (identifiant dans le journal ci-dessous) : elles ne font échouer
l'exécution qu'avec `--strict`.

## Résultats

Sortie du pilote (abrégée, accents échappés) :

```
INFO  setup                                                           exe=scriptcraft.exe pid=68360 config=...
OK    heading: accented capital typed in a scene heading              scene heading kept verbatim
OK    action: Enter after heading, French punctuation                 Enter -> action; accents ... kept
OK    character cue: Tab flow                                         Enter, Tab -> character
OK    dialogue: Enter after cue                                       Enter -> dialogue
OK    parenthetical (element command)                                 parenthetical wrapped in ( ) automatically
OK    transition                                                      transition
OK    emoji and combining sequence typed                              emoji U+1F600 and e+U+0301 kept as typed
OK    Backspace removes one grapheme: single emoji                    one Backspace removes the whole cluster
ANOM  Backspace removes one grapheme: e + U+0301                      [A1] one Backspace left 'Acafe', expected 'Acaf'
ANOM  Backspace removes one grapheme: ZWJ family emoji                [A1] one Backspace left 'A\U0001f468‍\U0001f469‍'
ANOM  Backspace removes one grapheme: flag (two regional indicators)  [A1] one Backspace left 'A\U0001f1eb'
OK    undo / redo through the keyboard (Ctrl+Z, Ctrl+Y)
OK    undo / redo through commands (edit.undo, edit.redo)
OK    copy / paste through commands
OK    copy / paste of several paragraphs (Fountain, elements kept)    copy of 8 paragraphs pasted back
INFO  OS clipboard (Ctrl+C / Ctrl+V)                                  non verifie en automatique ...
OK    save as Fountain (accented file name, UTF-8)                    s\xe9ance-\xe9t\xe9.fountain: 263 bytes, BOM=no
OK    close and reopen: identical document                            7 paragraphs identical after file.new + file.open
OK    dirty flag
OK    export PDF                                                      11431 bytes, starts with %PDF-, ends with %%EOF
OK    export FDX                                                      4919 bytes, <FinalDraft root, UTF-8 accents present
OK    FDX re-imports identically                                      7 paragraphs, elements and text identical
OK    export Fountain
OK    PDF has an embedded font
OK    views and theme                                                 page / outline / cards views and dark theme switch
OK    screenshots are valid PNGs                                      01-session.png 1440x900 (174 KiB)
OK    ui.quit exits and removes the control key                       exit code 0; key file removed
30 rows, 0 failed, 3 known anomalies reproduced
```

Tableau de synthèse :

| Vérification | Résultat | Preuve |
|---|---|---|
| Saisie FR : titre de scène avec `É`, action avec é è ê à ç œ É « » ’ … — | OK | document relu par `document.inspect`, identique à la saisie ; capture 01 |
| Flux d'éléments : Entrée (titre vers action), Tab (action vide vers personnage), Entrée (personnage vers dialogue), parenthèse (parenthèses ajoutées seules), transition | OK | éléments relus un par un |
| Émoji U+1F600 et séquence `e` + U+0301 saisis par `ui.text` | OK | conservés tels quels (aucune normalisation NFC) |
| Rendu de l'émoji à l'écran | KO | un `?` s'affiche à la place (anomalie A2, capture 01) |
| Retour arrière sur un groupe de caractères (combinant, ZWJ, drapeau) | ANOM | supprime un point de code, pas un graphème (A1) |
| Annuler / rétablir au clavier (Ctrl+Z, Ctrl+Y) et par commandes | OK | chaque étape comparée à l'état attendu : Ctrl+Z restaure l'état initial, Ctrl+Y l'édition ; edit.undo, edit.redo idem |
| Copier / coller par commandes (un paragraphe, plusieurs paragraphes) | OK | texte copié exact ; collage multi-paragraphes relit les 8 paragraphes collés, éléments et texte identiques |
| Ctrl+C / Ctrl+V vers le presse-papiers du système | non vérifié | l'injection `ui.key` n'émet pas les événements `Copy` / `Paste` d'egui (`canvas.rs:170-180`) ; voir la checklist manuelle |
| Enregistrer sous Fountain, nom de fichier accentué | OK | UTF-8 sans BOM, séquence combinante conservée |
| Fermer / rouvrir (`file.new` puis `file.open`) et comparer | OK | 7 paragraphes identiques (élément et texte) ; drapeau `dirty` correct |
| Export PDF | OK | commence par `%PDF-`, finit par `%%EOF`, 11 Ko, police embarquée |
| Contenu textuel du PDF (accents extractibles) | non vérifié | pas d'extracteur PDF dans la bibliothèque standard Python |
| Export FDX puis réimport | OK | 7 paragraphes, éléments et texte identiques |
| Vues (page, plan, fiches), thème sombre | OK | `ui.inspect` ; capture 04 |
| Sortie propre par `ui.quit`, fichier clé retiré | OK | code de sortie 0 |
| Touches mortes réelles, IME, presse-papiers inter-applications, dialogues natifs, HiDPI, impression | non vérifié | hors de portée de l'injection ; checklist manuelle |

Captures : `docs/qualification/img/sc-001/01-session.png` (session de saisie), `03-reopened.png` (document
rouvert depuis le Fountain), `04-dark.png` (thème sombre). Elles sont en 1440 x 900, 175 à 275 Ko.

## CI multi-OS

Workflow `.github/workflows/storycraft-poc.yml` : un job `build-test` en matrice `ubuntu-latest`,
`windows-latest`, `macos-latest`, qui exécute `cargo build --locked --workspace --all-targets`,
`cargo test --locked --workspace`, puis le test de la sonde `poc/scriptcraft-probe`. Les bibliothèques système
Linux (`libxkbcommon`, `libwayland`, `libudev`, `libxcb-*`) viennent de la CI amont. `--workspace` fait que tout crate
ajouté plus tard (par exemple `crates/storycraft-corpus`, SC-002) est construit et testé sans toucher au
workflow.

Résultat sur la PR, run `45984473390` (https://github.com/JulienCr/StoryCraft/actions/runs/45984473390),
commit `8e97c64`, cache chaud :

| OS | Build `--all-targets` + tests `--workspace` + sonde | Durée |
|---|---|---|
| ubuntu-latest | succès | 4 min 40 s |
| windows-latest | succès | 9 min 56 s |
| macos-latest | succès | 1 min 37 s |

Premier run (`45980319553`, commit `185c922`, cache froid) : trois succès aussi, 298 tests passés par OS ;
durées 19 min (Linux), 28 min (Windows), 1 min 16 s (macOS).

Les 298 tests sont les 293 du workspace plus ceux de la sonde `poc/scriptcraft-probe`. Aucun échec d'origine
environnementale ni de code. Les runs froids Linux et Windows sont lents (build debug de tout le stack wgpu) ;
le `timeout-minutes: 45` laisse de la marge, et `rust-cache` ramène les runs suivants à quelques minutes.

## Journal des anomalies

Aucune de ces anomalies n'est corrigée ici (le code amont est hors périmètre de SC-001).

| ID | Gravité | Anomalie | Reproduction | Suspicion (fichier:ligne) |
|---|---|---|---|---|
| A1 | Moyenne | Retour arrière, Suppr et flèches avancent d'un point de code, pas d'un graphème. Un `é` décomposé (`e` + U+0301), une famille d'émojis (ZWJ) ou un drapeau se suppriment en plusieurs frappes, et le curseur peut s'arrêter au milieu d'un cluster | Taper `A` + `cafe` + U+0301, appuyer une fois sur Retour arrière : il reste `cafe` au lieu de `caf` (pilote, lignes `ANOM`) | `crates/doc/src/text.rs:4-27` (`prev_boundary` / `next_boundary` s'arrêtent sur les bornes de `char`), appelées par `crates/engine/src/cmd/text.rs` (retour arrière, suppression) et `crates/engine/src/cmd/caret.rs:53` (flèches) |
| A2 | Moyenne | Les émojis ne s'affichent pas : un `?` remplace U+1F600 dans la page. Le texte est bien conservé (relu par `document.inspect`, écrit dans les fichiers) | Taper U+1F600 ; voir `docs/qualification/img/sc-001/01-session.png`, ligne `Fin ? café` | `crates/ui-egui/src/lib.rs:851` (`install_fonts` : Courier Badi seule, sans police de repli couvrant les émojis) ; non confirmé, la cause n'est pas isolée |
| A3 | Moyenne pour un produit francophone | Le correcteur orthographique est un dictionnaire anglais : les mots français (`entre`, `l’heure`, `ça`, `brûlé`, `voix`, `vraiment`) sont soulignés en rouge | Saisir la session du pilote, voir capture 01 | `crates/spell/src/lib.rs:5` (« this is an English dictionary ») ; `ui.toggleSpelling` permet de le couper |
| A4 | Faible | Les offsets de `document.inspect` / `select.range` sont des octets UTF-8, pas des caractères : après `INT. CAFÉ - NUIT` (16 caractères) la sélection indique `off: 17`. Piège pour tout client du protocole de contrôle (MCP, SC-0xx) | `document.inspect` après la saisie du titre | `crates/engine/src/cmd/mod.rs` (`pos_json`) ; convention interne cohérente (`Pos.off` en octets), non documentée dans `docs/control-protocol.md` |
| A5 | Faible | Sur Windows, l'arrêt par `terminate()` (kill) laisse le fichier `control-key.local-<port>` ; seul `ui.quit` (ou la fermeture de la fenêtre) le retire. Le protocole annonce le nettoyage sur SIGTERM / SIGINT / SIGHUP, ce qui n'existe pas sous Windows | Lancer l'app, tuer le processus, observer le fichier ; un client le détecte « périmé » par le PID | `docs/control-protocol.md` (section Keys) : la formulation ne précise pas la limite Windows ; code non inspecté |
| A6 | Information | La confirmation de remplacement (`file.new`, `file.open`) sur document modifié renvoie `{"pending": "unsaved changes"}` sans rien faire dans une fenêtre interactive : un client automatisé doit enregistrer d'abord ou lire la réponse | `file.open` après une frappe, sans enregistrer | `crates/ui-egui/src/lib.rs:514-523` ; comportement voulu, signalé car le pilote l'évite |

Les gravités sont des estimations : A1 touche les textes décomposés (macOS produit du NFD pour les noms de
fichiers, certains collages aussi) et les émojis ; A2 et A3 sont visibles dès la première minute d'un texte français.

## Ce qui n'a pas été vérifié

- Touches mortes réelles (AZERTY), IME Windows, appui long macOS : le pilote injecte du texte, pas des touches.
- Presse-papiers du système avec une autre application, y compris Ctrl+C / Ctrl+V réels.
- Dialogues de fichiers natifs (`rfd`), glisser-déposer, impression.
- Rendu HiDPI et multi-écrans (une seule machine, échelle 100 %).
- Backend GPU effectivement utilisé par wgpu (non journalisé par l'application).
- Texte extrait du PDF (accents) : seul l'en-tête, la fin et la présence d'une police embarquée sont vérifiés.
- macOS : aucune exécution de l'application ; la CI prouve uniquement la compilation et les tests.
- Profil `release` : le pilote l'accepte (`--profile release`) mais seule la compilation `dev` a été exercée.

La checklist `docs/qualification/manual-checklist.md` couvre ces points, un tableau par OS.
