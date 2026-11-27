# Checklist manuelle de qualification (Windows et macOS)

Compagnon de `docs/qualification/SC-001-windows.md`. Cette liste couvre ce que l'automatisation
(`scripts/qualify/qualify_desktop.py`, CI) ne peut pas prouver : saisie clavier réelle, IME, presse-papiers
du système avec une autre application, rendu HiDPI, boîtes de dialogue natives, impression.

Pourquoi l'automatisation ne suffit pas : le pilote injecte des événements egui (`ui.text`, `ui.key`) sans
passer par winit ni par le système. Il ne déclenche ni les touches mortes, ni l'IME, ni les événements
`Copy`/`Paste` de l'OS (`crates/ui-egui/src/canvas.rs:170-180`), ni les dialogues `rfd`.

**macOS n'a pas pu être testé sur la machine de qualification** (Windows 11 uniquement). Le job CI macOS prouve
seulement que le workspace compile et que les tests passent ; aucune ligne du tableau macOS ci-dessous n'a été
exécutée à ce jour.

Mode d'emploi : lancer l'application (`cargo run -p scriptcraft --release -- --new`), un fichier de test
vierge, et noter pour chaque ligne `OK`, `KO` (avec une note : capture, étapes) ou `N/A`.

Chaîne de test à saisir : `Élise « entre » à l’heure… œuvre — ça`, plus `ÊTRE`, `où`, `maïs`, `NOËL`.

## Windows 11

| # | Vérification | Résultat attendu | Résultat | Testeur |
|---|---|---|---|---|
| W1 | Clavier AZERTY FR : `^` puis `e` | `ê` inséré (touche morte) | | |
| W2 | Clavier AZERTY FR : `^` puis espace, `¨` puis `e`, `` ` `` puis `a` | `^`, `ë`, `à` | | |
| W3 | Clavier AZERTY FR : `AltGr+É`, `AltGr+0`, `Maj+é` selon la disposition | Caractères corrects, pas de doublon | | |
| W4 | Dans un élément Parenthèse : taper `^` puis `e` | `(ê)` sans parenthèse en trop | | |
| W5 | Majuscules accentuées : `Verr. Maj.` puis `é` | `É` (le clavier FR le donne ; vérifier qu'il n'y a pas de `?`) | | |
| W6 | Séquence Unicode : `Alt+0156` (œ), `Alt+0171` («), `Alt+0187` (») | Caractères corrects | | |
| W7 | IME : ajouter le clavier japonais (Microsoft IME), saisir `nihongo`, `Espace`, `Entrée` | Texte composé inséré une fois, pas de doublon ni de lettres latines résiduelles | | |
| W8 | IME : fenêtre de candidats | S'affiche à côté du curseur (pas en coin d'écran) | | |
| W9 | Émojis : `Win+.`, insérer 😀 puis 👨‍👩‍👧 | Insérés ; noter le rendu (l'automatisation montre un `?` : voir anomalie A2) | | |
| W10 | `Ctrl+C` d'un passage accentué, coller dans Word et dans le Bloc-notes | Accents intacts | | |
| W11 | Copier un passage depuis Word (guillemets typographiques, tiret cadratin), `Ctrl+V` dans l'app | Caractères intacts, pas de style Word importé | | |
| W12 | Copier plusieurs paragraphes dans l'app, coller dans l'app | Éléments conservés (scène, personnage, dialogue) | | |
| W13 | Copier plusieurs paragraphes dans l'app, coller dans le Bloc-notes | Texte Fountain lisible | | |
| W14 | `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Maj+Z` après une frappe longue | Annulation par groupe cohérent, pas de perte | | |
| W15 | Fichier > Enregistrer sous : dialogue natif, nom accentué `séance-été.fountain` | Fichier créé, nom exact dans l'Explorateur | | |
| W16 | Fichier > Ouvrir : choisir ce fichier, aussi par glisser-déposer sur la fenêtre | Document identique | | |
| W17 | Ouvrir un fichier `.fdx` produit par Final Draft | Éléments et accents corrects | | |
| W18 | Écran 150 % et 200 % (Paramètres > Affichage) : texte de la page et de l'interface | Net, proportions de la page stables, curseur aligné avec le texte | | |
| W19 | Deux écrans avec échelles différentes : déplacer la fenêtre de l'un à l'autre | Pas de flou persistant ni de fenêtre mal dimensionnée | | |
| W20 | Impression : Fichier > Imprimer vers « Microsoft Print to PDF » | PDF correct, polices et accents ; pagination identique à l'export PDF | | |
| W21 | Imprimante réelle (si disponible) | Marges et nombre de pages identiques à l'export PDF | | |
| W22 | Export PDF : ouvrir dans un lecteur, rechercher `œuvre` | Texte sélectionnable et recherchable avec les accents | | |
| W23 | Fermer avec modifications non enregistrées | Invite de confirmation ; la fenêtre se ferme sans blocage | | |
| W24 | Thème sombre : bascule et relance | Préférence conservée | | |

## macOS (non testé : à faire sur une machine macOS)

| # | Vérification | Résultat attendu | Résultat | Testeur |
|---|---|---|---|---|
| M1 | Clavier Français - AZERTY : `⌥ ^` puis `e` (touche morte) | `ê` | | |
| M2 | Clavier Français : `⌥` + touches pour `œ`, `«`, `»`, `…`, `—`, `’` | Caractères corrects | | |
| M3 | Appui long sur `e` (accents contextuels) : choisir `é`, `è`, `ê`, `ë` | Caractère inséré une fois, pas de `e` résiduel | | |
| M4 | Appui long : le menu d'accents s'affiche près du curseur | Position correcte | | |
| M5 | Clavier japonais (Hiragana), saisir `nihongo`, `Espace`, `Entrée` | Texte composé inséré une fois | | |
| M6 | Palette de caractères `Ctrl+Cmd+Espace` : émojis | Insérés ; noter le rendu | | |
| M7 | `Cmd+C` d'un passage accentué, coller dans Notes et Pages | Accents intacts | | |
| M8 | Copier depuis Notes / Pages (guillemets typographiques), `Cmd+V` | Caractères intacts | | |
| M9 | `Cmd+Z`, `Cmd+Maj+Z` | Annuler / rétablir cohérents | | |
| M10 | Raccourcis macOS : `Cmd+S`, `Cmd+O`, `Cmd+N`, `Cmd+Q`, `Cmd+,` | Fonctionnent ; pas de conflit avec la barre de menus système | | |
| M11 | Barre de menus : l'app utilise-t-elle la barre de menus native ou une barre dans la fenêtre ? | Noter (la capture Windows montre une barre dans la fenêtre) | | |
| M12 | Enregistrer sous / Ouvrir : dialogue natif, nom accentué | Nom exact. Noter la normalisation NFD du nom par macOS (HFS+/APFS) | | |
| M13 | Ouvrir un `.fountain` dont le contenu est en NFD (`e` + U+0301) | Affichage correct ; noter le comportement de `Retour arrière` (anomalie A1) | | |
| M14 | Écran Retina (2x) et écran externe 1x : netteté, taille de la page | Net, curseur aligné | | |
| M15 | Plein écran natif (bouton vert), Mission Control, plusieurs Spaces | Pas d'artefact | | |
| M16 | Impression : Fichier > Imprimer > PDF > Enregistrer au format PDF | PDF correct, accents | | |
| M17 | Export PDF : Aperçu, recherche de `œuvre` | Texte sélectionnable | | |
| M18 | Premier lancement d'un binaire non signé (Gatekeeper) | Noter la procédure pour l'ouvrir | | |
| M19 | Mode sombre système et bascule de thème de l'app | Cohérent | | |
| M20 | Fermer avec modifications non enregistrées ; `Cmd+Q` | Invite de confirmation, pas de perte | | |

## Ce que cette liste ne couvre pas

Collaboration réseau, dictée vocale et lecture à voix haute (hors périmètre S0), et accessibilité (lecteurs
d'écran). À ouvrir comme chantier séparé si le périmètre les inclut.
