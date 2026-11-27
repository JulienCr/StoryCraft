# ADR-001 — Identité stable des scènes et des blocs

- **Statut :** Accepté (2026-11-27, arbitrage humain : option A avec réserves)
- **Date :** 2026-11-27
- **Tâche :** SC-003 · **Questions :** Q-001 (à arbitrer), Q-004 (interface seulement), Q-011 (garde-fou) · **Exigences :** DATA-002, DATA-003, DATA-020 à DATA-025, DATA-031, ARCH-003, ARCH-010, ARCH-011 · **Décisions :** D-005, D-012, D-013
- **Code cité :** commit `bb4ce71` (`fichier:ligne` dérivent avec les merges upstream).
- **Preuve :** spike `poc/scriptcraft-probe/tests/identity_*.rs` (30 tests, commandes en fin de document).
- **ADR voisins :** [ADR-002](ADR-002-lossless-fountain.md) (Fountain sans perte), [ADR-003](ADR-003-project-package.md) (paquet de projet, sidecar SQLite).

## Contexte

Faits relevés dans le code importé (ScriptCraft 0.5.0) :

- Un `Para` n'a pas d'identité (`crates/doc/src/lib.rs:65`). Une position est `Pos { para, off }`. Une `Scene` est calculée à la volée à partir des paragraphes `SceneHeading` (`lib.rs:758`) : elle n'existe pas en tant qu'objet.
- Les opérations structurelles déplacent des `Para` entiers sans les recréer : `rebuild_outline` (`crates/doc/src/structure.rs:246`, appelé par `move_scene`, `lib.rs:786`) fait `drain` puis `extend`. Les « ancres » existantes de l'amont sont des champs de `Para` pour cette raison : `structure` (module `structure.rs:1-5` : « it travels with the paragraph stream through every edit »), `bookmark`, `beats`.
- Les règles `split` / `join` de ces ancres sont déjà écrites : `Script::split` déplace avec le texte les ancres quand tout le texte descend (`lib.rs:722`, cas `whole`), `delete_range` garde le premier paragraphe (`lib.rs:660`) et `inherit_anchors` lui donne le premier signet des paragraphes absorbés s'il n'en a pas (`crates/doc/src/beats.rs:270`), `paste_paras` n'applique pas à une copie un signet que le script possède déjà (`crates/engine/src/cmd/edit.rs:112`).
- Undo/redo sont des **instantanés complets de `Script`** (`crates/engine/src/session.rs:38`, 231, 240). `Session::run` clone le script avant toute commande mutante (`session.rs:282`) et connaît donc l'ancien et le nouvel état au même endroit ; il y exécute déjà deux traitements « après coup » fondés sur la comparaison ancien/nouveau : `revision::mark_changes` (`session.rs:298`, `crates/doc/src/revision.rs:297`) et `track::follow` (`session.rs:303`, qui aligne les paragraphes par `align`, `crates/doc/src/track.rs:219`). `replace_script` vide l'historique mais **pas** `Session::clip` (`session.rs:119-130`).
- La collaboration synchronise des **documents**, pas des commandes (`docs/collaboration.md`) : `Hunk { ins: Vec<Para> }` (`crates/collab/src/diff.rs`) transporte les `Para` en JSON, `merge3` rejoue des éditions caractère par caractère avec `split` / `delete_range` (`crates/collab/src/merge.rs:13`, 174), et `apply_remote` réécrit tout l'historique par `rebase_history` (`crates/engine/src/collab.rs:100-108`, `session.rs:193`).
- Il n'existe **pas de format natif `.scriptcraft`** : les formats sont `.fountain`, `.fdx` (écriture), `.pdf` (export) et des imports (`crates/engine/src/io.rs:14`). Le `Script` n'est sérialisé en JSON que pour la collaboration, la récupération après crash de l'amont (`crates/ui-egui/src/persist.rs:247`, `Recovery { script }`) et les sorties MCP/CLI. Le Fountain écrit déjà un bloc boneyard `ScriptCraft board` pour signets et beats ; il les rattache à la relecture « au paragraphe de même texte le plus proche du numéro écrit » (`crates/fountain/src/board.rs:55-66`).
- Environ 190 `CommandSpec` sont enregistrées dans `crates/engine/src/cmd/*.rs`, dont 99 marquées `.pure()` : une centaine de commandes mutantes. Une vingtaine seulement changent le nombre ou l'ordre des paragraphes (liste au § *Coût de C*). L'UI, le MCP et la CLI appellent toutes `Session::run`.
- **ADR-003 (accepté)** fixe le sidecar : `block_map(ord, block_id, fingerprint, scene_id)` et `tombstones(block_id, doc_id, retired_at_revision, merged_into)` ; un trigger interdit de réinsérer un `block_id` retiré, et `save` refuse l'id « retiré réutilisé » (X6).

## Problème

DATA-002/020/021 exigent un `SceneId` et un `BlockId` opaques, jamais réutilisés, préservés atomiquement par `insert_text`, `split_block`, `join_blocks`, `move_scene`, `duplicate_scene`, `delete_scene`, `undo`, `redo`, et jamais réassignés silencieusement (critère de sortie S0). Il faut décider **où vit l'identité**, **qui la met à jour**, et **comment on réconcilie** quand le texte change hors des commandes connues (édition externe, DATA-022).

## Contraintes

| Source | Contrainte |
| --- | --- |
| DATA-003, S0 | Aucun rattachement silencieux : une référence est mise à jour, orpheline ou ambiguë. |
| DATA-010, DATA-001 | Aucun ID dans le `.fountain`. Ouvrir un `.fountain` seul ne crée aucune métadonnée. |
| DATA-022 | Étapes : (a) correspondances explicites, (b) exact non ambigu, (c) scores à seuil conservateur, (d) revue. Jamais le seul texte d'en-tête. |
| DATA-025 | Duplication = nouveaux IDs. Suppression = tombstone récupérable. |
| DATA-031, ARCH-012 | Texte et identité forment un checkpoint corrélé ; le format du sidecar est ADR-003. |
| ARCH-003, D-012, D-013 | Diff upstream minimal ; pas de rebranding ; merges upstream sur branche dédiée. |
| ARCH-010/011 | Le domaine StoryCraft ne modifie pas `Vec<Para>` sans journal ; l'identité transforme les événements `move/split/join/insert/delete`. |
| 02-DOMAIN-DATA §2, ligne `ScriptBlock` | « Ne pas imposer UUID aux `Para` amont tant que compatibilité non prouvée. » **Cette condition n'est pas satisfaite aujourd'hui** (voir *Décision*). |
| Q-011 | Pas de collaboration StoryCraft avant identité et sidecars stables. |

## Options

Mesures : spike `identity_adversarial.rs` et `identity_hinted.rs`, 150 scripts aléatoires × 40 commandes réelles de `scriptcraft-doc` (frappe, découpage, jonction, suppression de scène, déplacement, collage de scène, changement d'élément, Entrée en début de paragraphe, suppression d'un paragraphe vide, undo). **Dénominateur : 97 414 paragraphes jugés** (chaque paragraphe du script obtenu est comparé à l'oracle après chacune des 4 870 commandes non-undo ; les 532 undo sont exclus). **Le générateur est chargé en jumeaux par construction** : 3 titres × 7 sortes de blocs, 3 à 5 scènes de 2 à 5 blocs. Deux scènes partagent un titre une fois sur trois, la plupart des blocs ont un jumeau. Un vrai scénario en aura bien moins ; la part réelle n'est pas mesurée (pas de corpus dans ce spike).

**A — Champ `id` dans `Para`.** Le porteur voyage avec le paragraphe : snapshots d'undo, `rebase_history`, patches de collaboration, récupération, presse-papiers. Il n'exige aucun code dans les opérations qui déplacent des `Para` entiers (`move_scene`, `outline.move`, undo/redo). *Coûte* : un champ dans un type upstream ; trois endroits où « l'id suit le texte » doit être écrit (`split` cas `whole`, `delete_range` quand la tête est vide, `paste_paras`) ; un contrôle central pour les chemins de clonage ou de recréation que personne n'a instrumentés.

**B — Registre parallèle aligné par index** (`Vec<BlockId>` à côté de `paras`). Chaque `paras.insert/remove/drain/take` doit le tenir à jour : une quinzaine de sites hors tests (`lib.rs`, `structure.rs`, `track.rs:688`, `cmd/text.rs:116,172,175,198`, `cmd/edit.rs:116-123`, `cmd/boards.rs:295`, `collab/diff.rs:153-168`, `merge.rs`), tous dans l'upstream. Plus invasif que A ; ou bien il se réduit à C.

**C — Registre hors `Para`, tenu par un observateur de `Session::run` qui reçoit l'ancien et le nouveau script, l'identifiant et les paramètres de la commande.** Aucun changement du type `Para`. Deux variantes mesurées :

- **C sans indices** : l'observateur compare seulement le contenu (même moteur de correspondance que pour l'édition externe).
- **C avec indices** : l'observateur dérive de `id` + `params` (+ sélection avant, + script avant) quels paragraphes ont été conservés, déplacés, créés ou supprimés, et passe cette description au moteur par l'emplacement `explicit` (`identity_proto.rs`, `match_hinted`). Une paire d'indice n'est retenue que si le contenu la confirme ; sinon elle est rejetée et comptée.

Résultats (mêmes séquences, même oracle) :

| Commande (paragraphes jugés) | C sans indices : exacts / ambigus / perdus / **échangés** | C avec indices : exacts / ambigus / perdus / **échangés** |
| --- | --- | --- |
| `move-scene` (7 907) | 7 354 / 31 / 0 / **522** (6,6 %) | 7 907 / 0 / 0 / **0** |
| `delete-scene` (8 238) | 7 767 / 327 / 103 / **41** | 8 238 / 0 / 0 / **0** |
| `remove-blank` (6 574) | 6 522 / 42 / 0 / **10** | 6 574 / 0 / 0 / **0** |
| `paste-scene` (13 437) | 9 596 / 2 340 / 0 / 0 | 10 829 / 0 / 0 / 0 |
| `split` (11 239) · `join` (9 851) · `enter-at-start` (11 239) | 10 606 / 142 / 0 / 0 · 9 825 / 26 / 0 / 0 · 10 550 / 225 / 0 / 0 | 10 690 / 0 / 0 / 0 · 9 851 / 0 / 0 / 0 · 10 683 / 0 / 0 / 0 |
| `type` (9 943) · `delete-in-paragraph` (9 538) · `set-element` (9 448) | 9 790 / 59 / 94 / 0 · 9 422 / 41 / 75 / 0 · 9 448 / 0 / 0 / 0 | 9 943 / 0 / 0 / 0 · 9 538 / 0 / 0 / 0 · 9 448 / 0 / 0 / 0 |
| **Total (97 414)** | **90 880 (93,3 %) / 3 233 (3,3 %) / 272 (0,28 %) / 573 (0,59 %)** | **93 701 / 0 / 0 / 0** (le reste : blocs neufs) |

Deux réserves sur la colonne de droite. (1) « 0 » est **vrai par construction** pour les commandes dont la règle d'identité est écrite dans la dérivation de l'indice : l'oracle et l'indice partagent ma sémantique. Ce que le test établit, c'est que cette sémantique est écrivable à partir des seuls paramètres (0 paire rejetée), pas qu'elle est conforme au vrai code de l'upstream. (2) Quand la règle d'un indice **dérive** de celle de l'upstream (test `a_hint_that_drifts…` : le survivant de `delete_range` figé sur « le premier paragraphe », comme le fait l'upstream pour ses ancres), le résultat est pire que sans indices : **272 échanges** sur `delete-scene` (3,3 % de ses paragraphes ; 95 sur contenu identique ou vide, 177 sur contenu différent que le seuil de similarité 0,30 n'a pas rejeté), 107 blocs perdus, 107 paires rejetées. La vérification par le contenu protège seulement quand le contenu diffère assez.

**D — Hybride événementiel** : les commandes StoryCraft émettent des événements (`Split`, `Merge`, `Move`) consommés par un registre ; le reste est observé par comparaison. C'est C avec indices, publiés par les commandes plutôt que dérivés ; mêmes coûts, plus un second modèle de l'édition.

**E — Réutiliser `Para::bookmark` comme porteur.** Zéro changement upstream, mais : fonction visible de l'utilisateur (`Script::bookmark_para`), exporté en FDX (`crates/fdx/src/lib.rs:748`) et dans le boneyard Fountain, nettoyé par `clean_bookmark`, et **`normalize_boards` impose l'unicité en gardant le premier par ordre du document** (`crates/doc/src/beats.rs:287`) : une copie collée avant l'original volerait l'identité. Rejetée comme porteur de production. Utilisée comme **porteur de substitution dans le spike**, parce que ses règles de déplacement, découpage et collage sont celles qu'un champ `id` hériterait.

**F — ID écrit dans le texte Fountain** (note `[[id]]`, marqueur de section). Contredit DATA-001/010 et ajoute du bruit dans un fichier ouvert hors StoryCraft. Rejetée.

### Coût de C : où il faut un indice

Points de mutation de la structure des paragraphes dans les commandes (`crates/engine/src/cmd/`, vérifiés), et si l'indice peut être dérivé **dans l'observateur** à partir de `id`, `params`, sélection et script avant, sans modifier le fichier de la commande :

| Commande · site | Dérivable sans toucher la commande ? |
| --- | --- |
| `scene.move` · `scene.rs:73` | Oui : `from`/`to` sont les paramètres ; une permutation de blocs (≈ 15 lignes). |
| `outline.move` · `structure.rs:191` → `move_outline_item` | Oui : indices d'outline ; `Script::outline()` est publique. |
| `beat.toScene` · `boards.rs:295-296` | Oui : insère 2 paragraphes à `scenes[after].end` ou en fin. |
| `edit.replace`, `edit.replaceAll` · `edit.rs:229,250` ; `smart` · `smart.rs:29` ; `element.*` · `element.rs:50` ; `text.shiftTab` ; `text.rs:34,78` | Oui : nombre de paragraphes inchangé, indices d'identité. |
| `text.insert` · `text.rs:89-92` (un `split` par `\n`, après suppression de la sélection `mod.rs:91`) | Oui, en rejouant `enter_next` pour savoir quel élément ; ≈ 20 lignes. |
| `text.enter` · `text.rs:101-127` (trois branches : vide → conversion, offset 0 → insertion `:116`, sinon `split` `:122`) | Dérivable **en recopiant les branches** (`is_blank`, règle de la parenthèse). Fragile. |
| `text.tab` · `text.rs:53` (`new_after`) | Idem. |
| `text.backspace` · `text.rs:154-181` (suppression `:166`, vide courant `:172`, vide précédent `:175`, jonction `:178`) · `text.delete` · `:185-203` | Idem : quatre branches chacune. |
| `edit.cut`, `edit.paste` · `edit.rs:88-125` (`split` `:107`, insertions `:116`, retraits des moitiés vides `:120,123`, collage en ligne d'un seul paragraphe) | Dérivable en recopiant ; exige en plus de **garder les ids du dernier couper** pour que le collage les ressuscite (état dans l'observateur). |
| `track.accept`, `track.reject`, `track.acceptAll`, `track.rejectAll` · `crates/doc/src/track.rs:639-688, 726` | **Non** : la liste des changements est calculée dans la commande ; `restore` recrée des paragraphes (`:688`). |
| `report.setFountain`, `report.setFdx` · `cmd/report.rs:121-130` | **Non** : `s.script = parse(text)`. |
| `file.new/sample/open/import/load`, `template.new`, `collab.join` · `replace_script` | Sans objet : nouveau document (pile d'historique vidée). |
| `dictation.insert` · `session.rs:266` (auto-géré, enchaîne d'autres commandes, fusionne leurs snapshots par `squash_history`) | Les commandes internes passent par `run` ; mais C doit **fusionner aussi sa pile d'identité** (`squash_history`, `rollback_history`). |

Note : la liste de relecture mentionnait `Script::reorder` ; il n'existe pas dans cette version, le déplacement d'outline est `move_outline_item`/`rebuild_outline`.

Estimation de lignes upstream pour C (hors tests) :

| Variante | Fichiers upstream | Lignes |
| --- | --- | --- |
| C, indices dérivés dans l'observateur | `session.rs` (observateur ≈ 25 ; registre dans `Snapshot`, `run`, `undo`, `redo`, `rebase_history`, `rollback_history`, `squash_history` ≈ 20) ; `collab.rs` (+2) | ≈ 47, 2 fichiers. **Plus ≈ 350 lignes côté StoryCraft** (la dérivation des indices ci-dessus ; ordre de grandeur tiré du générateur du spike : ≈ 120 lignes pour dix formes de commande) |
| C, indices publiés par les commandes | idem + `Session::hint` (≈ 10) + ≈ 25 sites d'appel dans `text.rs` (11), `edit.rs` (5), `mod.rs`, `smart.rs`, `scene.rs`, `boards.rs`, `structure.rs`, `track.rs` (3) | ≈ 120, 10 fichiers |
| A | voir *Où vit le code* | ≈ 90 dont 50 en fichier nouveau, 5 fichiers modifiés |

### Cas que les indices ne résolvent pas

| Cas | Pourquoi | Sous A | Sous C |
| --- | --- | --- | --- |
| `report.setFountain` / `report.setFdx` (`report.rs:121-130`) | Le script entier est remplacé dans une commande mutante ; aucun porteur ni indice. | Contenu seul : les blocs uniques inchangés retrouvent leur id, le bloc édité est orphelin, jamais attribué ailleurs (`replacing_the_whole_script_inside_a_command_falls_back_to_the_content_matcher`). | Identique. **Parité.** |
| Édition externe (DATA-022) | Pas de commande. | Réconciliation par contenu. | Identique. **Parité.** |
| Ouverture, import, `collab.join` (`replace_script`) | Nouveau document. | Estampillage / réconciliation avec le sidecar. | Identique. **Parité.** |
| `collab` : `apply_remote` + `rebase_history` | `merge3` rejoue des `split` et fabrique des paragraphes sans id, chez chaque pair. | Le porteur voyage dans les patches ; les ids fabriqués par le rejeu diffèrent d'un pair à l'autre. | Le registre doit être synchronisé séparément, ou chaque pair le reconstruit par contenu. **Parité : aucun des deux n'est prêt ; refusé en S1.** |
| Rejet d'un changement suivi (`track.rs:688`) | Les paragraphes supprimés sont recréés par `Para::new`. | Ids neufs ; anciens tombstonés. | Ids neufs ; l'indice n'est pas dérivable. **Parité** ; amélioration possible dans les deux cas par rapprochement avec les tombstones par empreinte. |
| Collage depuis un autre document | `Session::clip` survit à `replace_script`. | Les ids étrangers sont refusés par la complétion (`a_clipboard_from_another_document_never_brings_its_ids`). | Le presse-papiers ne porte pas d'ids ; sans objet. **Parité.** |
| Undo, redo, `rollback_history`, `squash_history` (dictée), `rebase_history` | Historique de snapshots complets. | Gratuit : les snapshots portent les ids. | Pile d'identité parallèle à tenir en phase avec cinq fonctions de `session.rs`. **A meilleur.** |
| Commande upstream **future** qui déplace ou clone des paragraphes | Aucun indice n'existe pour elle. | Le porteur suit les déplacements ; un clone produit un id dupliqué, détecté. | Retombe sur C sans indices : échanges silencieux entre jumeaux. **A meilleur.** |
| Dérive d'une règle upstream (`delete_range`, `split`…) | L'upstream change une sémantique. | Un `delete_range` brut échange les ids ; l'audit le signale quand le contenu diffère (`raw_delete_range_from_heading_to_heading_swaps_ids_and_the_audit_flags_it`). Silencieux si le contenu est identique. | Indice périmé : 272 échanges mesurés. **A meilleur**, sans être sûr. |
| Échange de deux blocs de contenu strictement identique hors de toute commande | Indiscernable par définition. | Indécidable. | Indécidable. **Parité.** |

## Arbitrage

Lecture de deux minutes pour la décision humaine sur Q-001. **Faits d'abord, recommandation ensuite.**

**Les faits**

| | A : champ `id` + audit | C avec indices (dérivés) | C sans indices |
| --- | --- | --- | --- |
| Échanges silencieux mesurés (97 414 paragraphes, générateur chargé en jumeaux) | 0 conflit d'audit sur 4 870 commandes + 532 undo (l'oracle est le porteur : cohérence, pas preuve indépendante) | 0 par construction : indices et oracle partagent la même sémantique, la conformité des règles à l'amont n'est pas mesurée ; **272** (3,3 % de `delete-scene`) si une règle dérive | **573** (0,59 %), dont 522 sur `move-scene` (6,6 %) |
| Autres résidus | — | — | 3 233 ambigus (3,3 %), 272 perdus (0,28 %) |
| Changement upstream | ≈ 90 lignes, 5 fichiers, dont `Para` | ≈ 47 lignes, 2 fichiers (`session.rs`, `collab.rs`) ; **aucun changement de `Para`** | idem ≈ 47 (pile d'historique) |
| Code StoryCraft à maintenir | moteur de correspondance + complétion | idem + ≈ 350 lignes d'indices recopiant ≈ 17 commandes | moteur seul |
| Risque de merge amont | Visible : conflits sur `Para`, `Para::new`, `split`, `delete_range`, `session.rs` ; un littéral `Para {…}` amont sans `id` ne compile pas | **Silencieux** : une règle amont qui change rend un indice périmé ; protégé seulement par la comparaison du contenu ; conflits sur `session.rs` (snapshot) | Aucun, mais l'invariant S0 n'est pas tenu |
| Undo / redo / dictée / rebase | gratuit | pile parallèle (5 fonctions) | idem |
| Commande amont future | suivie par le porteur | non couverte | non couverte |
| Cas insolubles (§ précédent, 10 cas) | parité sur 7 ; A meilleur sur 3 (historique, commande future, dérive) | | |
| Condition de la spec « compatibilité non prouvée » | **non satisfaite** : à prouver en SC-004 (liste en *Décision*) | non concernée | non concernée |

**Ce que les faits ne disent pas.** La part réelle de jumeaux dans de vrais scénarios (le générateur en est saturé) ; le comportement du vrai champ (`serde`, `merge_fields`, `normalize`, FDX) ; la dérivation des indices sur le vrai `Session` (le spike la fait sur des primitives de `Script`) ; la conformité des règles d'indice au vrai code de l'amont (le « 0 » de C avec indices vient de ce que les indices et l'oracle partagent la même sémantique) ; le coût de maintenance réel d'un miroir de ≈ 17 commandes sur plusieurs merges amont.

**Recommandation de l'ADR (jugement, pas mesure).** Option A, sous condition d'une porte d'entrée en SC-004 : si les preuves de compatibilité listées plus bas échouent, repli sur C avec indices. Raisons : (1) le porteur évite d'avoir à *connaître* chaque commande ; les indices exigent une connaissance exacte et tenue à jour de ≈ 17 commandes et d'une pile d'historique ; (2) le mode d'échec de A est visible (compilation, audit, conflit), celui de C est une règle périmée qui échange des ids ; (3) A coûte ≈ 40 lignes de plus en amont, pas un ordre de grandeur de plus, et aucune ligne de miroir côté StoryCraft. **Ce qui ferait choisir C** : refuser tout champ dans un type upstream pour préserver les merges, et accepter de maintenir les indices ; c'est un choix défendable, pas un blocage technique.

## Décision

**Retenue par arbitrage humain le 2026-11-27 (voir *Décision humaine et réserves*) : option A, complétée par un registre StoryCraft hors `Para` et par un audit systématique du contenu.** Le porteur (16 octets) est dans `Para` ; tout ce qui est *état d'identité* (tombstones, ambiguïtés, empreintes, journal) est dans le crate `storycraft-identity` et dans le sidecar ; le contenu sert de **contre-vérification** de chaque commande, pas de mécanisme principal. Cela s'écarte de la décision provisoire de Q-001 (« registre hors `Para` ») ; les chiffres et les coûts comparés sont dans *Arbitrage*.

**La condition de la spec n'est pas encore prouvée.** 02-DOMAIN-DATA demande de ne pas imposer d'UUID aux `Para` « tant que compatibilité non prouvée ». Le spike emprunte `Para::bookmark` et n'exerce ni la sérialisation, ni `merge_fields`, ni FDX, ni `normalize` pour un vrai champ. SC-004 doit donc prouver, **avant** de fusionner le champ, et sinon replier sur C avec indices :

1. un `Script` JSON sans `id` se charge à l'identique ; avec `id`, il survit à `Recovery` (`persist.rs:247`) et au patch de collaboration ;
2. la suite de tests existante (doc, fountain, layout, engine, collab) est verte avec le champ à `None`, puis **avec des ids estampillés partout** par l'observateur ;
3. les écrivains Fountain et FDX produisent des octets identiques avec et sans `id` ;
4. `normalize`, `revision::same` (`revision.rs:228`), `track::align` (`track.rs:219`) et le hash de patch de `collab/diff.rs:113` se comportent comme avant ;
5. le surcoût de clone d'un script de 200 000 paragraphes est mesuré et borné ;
6. un merge à blanc d'un second champ de `Para` (simulation d'un ajout amont) se résout sans toucher à la logique d'identité.

Cette décision est **réversible** : l'accès passe par `Script::block_id(i)` / `set_block_id(i, id)` (voir *Où vit le code*).

### Règles d'identité par commande

L'id **suit le texte**. « Jamais réutilisé » veut dire : jamais attribué à un *autre* contenu ; undo, redo et couper-coller restaurent le **même** bloc avec la même empreinte.

| Commande (DATA-021) | Règle | Mécanisme |
| --- | --- | --- |
| `insert_text`, frappe, suppression dans un bloc | Tous les ids inchangés. | porteur |
| `split_block` (`Script::split` `lib.rs:708`, `text.enter` `cmd/text.rs:101`, `text.insert` avec `\n`) | La moitié qui garde le **début du texte** garde l'id. Si la première moitié devient vide (coupure à l'offset 0, texte non vide), l'id suit le texte vers la seconde. L'autre moitié reçoit un nouvel id. Journal : `Split { from, new, at_byte }`. | `split` natif, cas `whole` (`lib.rs:722`) : +2 lignes |
| `enter` à l'offset 0 (`cmd/text.rs:116`) | Nouveau bloc vide au-dessus : nouvel id ; le bloc d'origine ne change pas. | porteur |
| `join_blocks` (`delete_range`, backspace `cmd/text.rs:154`, delete `:185`) | Survivant = bloc dont la **tête** du texte survit (le premier ; le second si le premier est vide). Le bloc absorbé est tombstoné `MergedInto(survivant, offset_byte)`. | `delete_range` (`lib.rs:660`) : l'id suit le texte survivant, +4 lignes |
| Suppression d'un bloc vide (`cmd/text.rs:172,175,198`) | Tombstone `Deleted`. | complétion |
| `move_scene` (`scene.move`, `outline.move`) | Tous les ids inchangés ; seul l'ordre change. | porteur (aucun code) |
| `duplicate_scene` (commande StoryCraft à créer) et copier-coller | Nouveaux ids pour tous les blocs ; les références canoniques partagées (personnages) sont conservées, pas les ancres. | `paste_paras` : l'id d'une copie est effacé quand le script le possède déjà (`cmd/edit.rs:112`, +2 lignes) ; la complétion refuse les ids qu'elle ne connaît pas |
| Couper-coller | Les mêmes ids reviennent si l'empreinte est identique (revive). Sinon id neuf, tombstone conservé. | complétion |
| `delete_scene` | Tombstone `Deleted` pour chaque bloc ; liste d'impacts calculée **avant** l'opération (DATA-025). | complétion + commande StoryCraft |
| `undo`, `redo` | Ids du snapshot restauré ; aucun mint. Les ids qui disparaissent sont tombstonés, ceux qui reviennent sont revivés. | porteur dans le snapshot |
| `set_element` (rétrograder/promouvoir un titre) | Id de bloc inchangé (voir *SceneId*). | porteur |
| Collage depuis un autre document | Copie : nouveaux ids (déplacement inter-documents = future commande dédiée, cf. ADR-003 question 7). | complétion |

Le porteur n'exige aucun code pour `move_scene`, `outline.move`, undo et redo. Il en exige pour `split` (cas `whole`), `delete_range` (tête vide) et `paste_paras`, soit trois points, et la complétion pour tout ce qui supprime, fusionne ou clone sans passer par eux.

### SceneId

`SceneId` est un type enveloppe sur le `BlockId` du paragraphe `SceneHeading` : une scène existe tant que ce bloc est un titre. Le spike vérifie les règles d'**existence** de la scène (aucun lien n'y est modélisé) :

- Rétrograder un titre en action : l'id du bloc ne change pas, le `SceneId` cesse d'exister ; ses blocs rejoignent la scène précédente.
- Promouvoir un bloc en titre : une scène naît avec **l'id de ce bloc** (aucun mint) ; re-promouvoir l'ancien titre ressuscite le même `SceneId`.
- Joindre un titre au bloc précédent (retour arrière) : `MergedInto(bloc survivant)` ; le `SceneId` est dissous, pas transféré.
- Les paragraphes avant le premier titre n'ont pas de scène (`scene_of` renvoie `None`, `lib.rs:781`).
- Le numéro imprimé (`scene_number`, `12A`) reste un attribut, jamais une clé (`renumbering_scenes_never_changes_scene_ids`).

Ce qui doit arriver aux **liens** vers une scène dissoute (orphelins visibles, DATA-024, jamais rattachés à la scène précédente, DATA-003) est exigé ici mais **non testé** : le modèle de liens et d'ancres est SC-015.

### Format de l'identifiant

**UUIDv7 (RFC 9562), texte canonique en minuscules avec tirets** (36 caractères, compatible avec la borne de 64 d'ADR-003). `uuid` 1.28.0 est déjà dans `Cargo.lock` (via `accesskit`) ; la feature `v7` active `rng`, donc `getrandom`, dont `0.4.3` est déjà verrouillé : **aucun nouveau crate**, une ligne de plus dans `Cargo.lock`. Licence `Apache-2.0 OR MIT`. L'ordre temporel donne des insertions SQLite groupées et un tri par création. Inconvénient accepté : l'id révèle l'instant de création (ms) ; un id étant opaque, passer à v4 plus tard ne demande aucune migration.

`Para` ne dépend pas de `uuid` : `scriptcraft_doc::BlockId(u128)` est un type valeur `Copy`, sérialisé en chaîne (un nombre JSON de 128 bits perdrait des bits côté JavaScript/MCP). `storycraft-identity` fabrique les UUIDv7 et les convertit. Un générateur injectable (`IdGen`) rend les tests déterministes.

### Tombstones et historique

- La partie **vivante** est dérivée du script : ids portés par les `Para`. Rien à synchroniser avec l'historique d'annulation.
- Le registre stocke : tombstones `{ id, dernière empreinte, raison (Deleted | MergedInto | SplitFrom), révision, horodatage }`, ambiguïtés `{ ancien id → candidats }`, correspondances explicites confirmées (DATA-022 a), et un **journal d'événements** en ajout seul (`Created`, `Split`, `Merged`, `Deleted`, `Revived`, `Reconciled`, `Confirmed`). Les événements portent des offsets en octets UTF-8 pour que les ancres (SC-015) suivent `Split` et `MergedInto` de façon déterministe, sans heuristique.
- Un tombstone **n'est jamais purgé** par l'identité : la rétention (DATA-025) appartient à la politique de sauvegarde/révisions (SC-009), qui doit vérifier qu'aucun lien ne le référence.
- Un id tombstoné **revient** seulement avec une empreinte identique (undo, redo, couper-coller). Avec un autre contenu, la complétion refuse : id neuf, tombstone conservé, conflit signalé.
- **Conflit avec ADR-003 à lever.** ADR-003 interdit de réinsérer un `block_id` retiré (trigger sur `tombstones`, refus X6). Le revive est légitime *avant* sauvegarde (le tombstone n'est alors jamais écrit), mais pas *après* : on peut annuler une suppression déjà sauvegardée. Il faut soit un événement `revived` explicite que le stockage accepte quand l'empreinte égale `last_fingerprint` du tombstone, soit renoncer au revive après sauvegarde (id neuf). Recommandation : le premier. Question ouverte 9.

### Complétion centrale et audit

Après chaque commande réussie, **dans** `Session::run`, la complétion compare l'ancien et le nouveau script :

1. Ids dupliqués (chemin de clonage non instrumenté) : le détenteur que le contexte désigne garde l'id, sinon **aucun** (ids neufs, l'ancien devient ambigu, signalé).
2. Paragraphes sans id : mint, après tentative de réparation par correspondance exacte non ambiguë.
3. Ids disparus : tombstone (`MergedInto` si la concaténation exacte le montre).
4. Ids tombstonés réapparus : revive si l'empreinte est identique ; sinon id neuf et conflit signalé.
5. **Ids inconnus du registre du document** (presse-papiers d'un autre document, JSON étranger, id d'un autre document du projet) : refusés, id neuf, journalisés comme `foreign`. Cette étape comble un trou : `Session::clip` survit à `replace_script` (`session.rs:119-130`), et la règle « effacer l'id d'une copie que le script possède déjà » (`edit.rs:112`) ne couvre pas les ids qu'un *autre* document possède (`a_clipboard_from_another_document_never_brings_its_ids`).
6. **Audit** : un paragraphe qui porte l'id X mais dont le texte est exactement celui d'un autre bloc Y, de contenu différent, est un **conflit** : rien n'est réécrit en silence, le conflit remonte et bloque le checkpoint. Les blocs de contenu identique ou vides échappent à l'audit (le porteur décide, c'est le cas où le contenu ne dit rien).

Après `undo`/`redo`, l'audit est sauté : le snapshot est exact par construction et le contenu ne sait pas qu'un saut d'historique a eu lieu.

### Réconciliation externe (DATA-022)

Le même moteur de correspondance sert aux fichiers modifiés hors de l'application. Il compare les empreintes du sidecar aux paragraphes d'un `.fountain` relu :

| Étape | Règle (valeurs du spike, à calibrer sur le corpus SC-002) |
| --- | --- |
| (a) explicite | Correspondances confirmées par l'auteur et persistées ; elles ne sont jamais défaites par la suite (`an_explicit_correspondence_resolves_the_deletion_of_a_twin_scene`). |
| (b) exact | 1. *Runs maximaux* de paragraphes identiques : liés seulement si aucun autre run au moins aussi long ne partage une position (parcimonie ; égalité = ambigu). 2. Sous-suite commune la plus longue, puis **détection du glissement** : une insertion/suppression qui peut glisser sur un voisin identique rend ce voisin ambigu. 3. Concaténation exacte pour `split` / `join`. Les runs composés uniquement de paragraphes vides ne lient jamais. |
| (c) scoré | Édition sur place entre voisins déjà liés : Dice sur bigrammes de **caractères**, seuil 0,60, marge 0,15 sur le second, meilleur mutuel. |
| (d) revue | Entre 0,50 et le seuil, ou égalité : `Ambiguous { candidates }`, rien n'est attribué. Au-dessous : bloc perdu, tombstone `Deleted`. |

Les ids ne sont jamais déduits du texte d'en-tête seul : le spike échange deux scènes de même titre et les ids suivent les corps (`a_heading_text_is_not_a_key_when_two_scenes_share_it`). Supprimer l'une de deux scènes **identiques** est refusé en bloc (`deleting_one_of_two_identical_scenes_externally_is_refused_not_guessed`).

### Fountain, sidecar et formats

- **Aucun id dans le `.fountain`** ni dans FDX/PDF. Les écrivains upstream ignorent le champ (à prouver, condition 3 ci-dessus).
- **Application sans projet** (DATA-010) : la complétion n'est pas branchée, `Para.id` reste `None`, le comportement upstream est inchangé.
- **Mapping abstrait que le sidecar doit stocker.** ADR-003 a déjà fixé `block_map(ord, block_id, fingerprint, scene_id)` et `tombstones(block_id, doc_id, retired_at_revision, merged_into)`. Ce que cet ADR demande **en plus** :

  ```text
  document_id → {
    checkpoint:  { revision, text_hash_before, text_hash_after }      // DATA-031 (ADR-003)
    blocks:      [ { block_id, element, text_sha256, text_len,
                     prev_sha256, next_sha256 } ]                      // ordre du document
    tombstones:  [ { block_id, last_fingerprint, reason,
                     merged_into?, split_from?, revision } ]           // + last_fingerprint, reason, split_from
    ambiguities: [ { old_block_id, candidate_block_ids[], status } ]   // nouveau
    confirmed:   [ { block_id, fingerprint } ]                         // nouveau, DATA-022 (a)
    events:      [ { revision, kind, ... } ]                           // nouveau, ajout seul
  }
  ```

  `scene_id` se dérive de `element` et de `block_id` ; ADR-003 le stocke dénormalisé dans `block_map`, sans contradiction. L'empreinte de production est SHA-256 sur le texte normalisé (NFC, voir questions ouvertes) ; `sha2` n'est pas dans `Cargo.lock` aujourd'hui et sera ajouté par SC-004.
- **Récupération après crash.** Hors projet, `persist.rs:247` sérialise le `Script` avec ses ids. Dans un projet, l'autosave est celle d'ADR-003 (texte + lignes d'identité) ; les lignes se dérivent de `Para.id`.
- **MCP/CLI** voient les ids (champ `id`, chaîne) : utile pour les agents, stable entre appels.

### Collaboration

Le porteur voyage dans les patches (`Hunk.ins`) et se fusionne champ par champ (`merge_fields`, `merge.rs:360`). Deux problèmes ne sont **pas** résolus ici : (i) les paragraphes créés par le rejeu de `merge3` n'ont pas d'id, et chaque pair en mintrait un différent ; (ii) `rebase_history` réécrit les snapshots et peut y laisser des paragraphes sans id, qu'un undo ferait renaître avec un id neuf. **Décision S1 :** quand un projet enrichi est attaché, `collab.host` / `collab.join` sont refusés (garde dans la couche StoryCraft, pas dans l'amont). Les `.fountain` autonomes gardent la collaboration upstream intacte. Reprise : Q-011, avec l'hôte comme seul émetteur d'ids. C n'a pas de meilleure réponse (voir *Cas que les indices ne résolvent pas*).

### Où vit le code et ce que l'amont voit

Nouveau crate **`crates/storycraft-identity`** (dépend de `scriptcraft-doc`, `uuid` v7, `sha2` ; ni UI ni réseau) : `SceneId`, `Fingerprint`, `Registry`, `IdGen`, `complete` (complétion + audit), `reconcile` (correspondance, partagée avec l'import externe), DTO du sidecar. Aucun renommage de crate amont (D-012).

Modifications **amont** proposées pour SC-004 (≈ 90 lignes, dont ≈ 50 dans un fichier nouveau) :

| Fichier | Changement | Lignes |
| --- | --- | --- |
| `crates/doc/src/ident.rs` (nouveau) | `BlockId(u128)`, `Display`/`FromStr`, serde en chaîne. | ≈ 50 |
| `crates/doc/src/lib.rs` | `mod ident; pub use ident::BlockId;` ; champ `id: Option<BlockId>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`) **juste après `text`**, pas en fin de struct ; `id: None` dans `Para::new` (`:201`). | +6 |
| `crates/doc/src/lib.rs` | `split` : `next.id = if whole { p.id.take() } else { None }` (`:722-732`). `delete_range` : l'id suit le texte survivant (`:680-700`). Accesseurs `block_id` / `set_block_id`. | +10 |
| `crates/engine/src/cmd/edit.rs` | `paste_paras` : effacer l'id d'une copie que le script possède déjà (`:112`). | +2 |
| `crates/engine/src/session.rs` | Champ `observer: Option<Box<dyn ChangeObserver>>` ; appels dans `run` (après `normalize`, avant le push du snapshot, `:300-312`), `after_change` (`:249`), `replace_script` (`:119`). | ≈ +25 |
| `crates/engine/src/collab.rs` | `apply_remote` appelle l'observateur (`:100`). | +2 |

Pourquoi un observateur dans `Session` plutôt qu'un type enveloppe : l'UI, le MCP et la CLI appellent `Session::run` directement (environ quatre-vingts appels dans `crates/ui-egui/src/chrome.rs`, `canvas.rs`, `annotations.rs`, `drafts.rs`) ; envelopper `Session` obligerait à les réécrire, un observateur coûte une seule zone de `session.rs`. Le même observateur est requis par A et par C.

## Décision humaine et réserves

**Arbitrage du 2026-11-27 : option A, avec réserves.** Le champ opaque `id: Option<BlockId>` est porté par `Para`, l'état d'identité reste dans StoryCraft. La porte SC-004a (PR #20) a passé ses 6 conditions, avec réserves mesurées. Ces réserves deviennent des **exigences de SC-004** :

- **(a) Registre obligatoire.** Le registre StoryCraft avec tombstones et revive n'est pas optionnel : `track::reject` (`crates/doc/src/track.rs`, ~L688) recrée les paragraphes avec `Para::new` et perd les ids.
- **(b) Déduplication.** La passe de complétion déduplique les ids : copier/coller les duplique, y compris en coupé-collé partiel.
- **(c) Égalité.** Le `PartialEq` dérivé de `Para` et `Script` devient sensible à l'identité. Les sites qui veulent l'égalité de contenu passent par un helper explicite d'égalité de contenu ; ceux qui ont besoin de l'identité (patchs de collaboration) gardent `==`. Sites **à revoir** (PR #20) : `engine/session.rs:296`, `engine/collab.rs:101`, `collab/diff.rs:120-121`, `collab/merge.rs:14,17,245`, `collab/sync.rs:105,241,244,253,280`.
- **(d) Mémoire.** +40 octets par paragraphe (alignement `u128`, `Para` passe de 344 à 384 octets) : accepté.
- **(e) Estampillage.** Les ids sont posés à l'ouverture ou à l'import, jamais paresseusement dans une commande qui peut échouer.
- **(f) Collaboration.** Un pair sans le champ efface les ids qu'il édite : la collaboration reste refusée sur les projets enrichis en S1. Un id mal formé ne doit pas faire rejeter tout un fichier de récupération.

**Question ouverte 9 (revive après sauvegarde vs ADR-003), tranchée.** L'ADR ne proposait aucune issue ; la décision est la suivante : un undo après sauvegarde produit un événement `revived`, accepté par le store quand l'empreinte égale `last_fingerprint`. Le trigger de ADR-003 sera amendé en conséquence dans SC-009.

## Conséquences

**Positives**

- Aucun conflit d'audit ni invariant brisé sur 4 870 commandes aléatoires (voir *Ce que le spike prouve*) ; la structure « l'id suit le texte » est celle que l'amont applique déjà à `structure`, `bookmark` et `beats`.
- Undo, redo, récupération après crash et presse-papiers portent l'identité sans mécanisme parallèle. ADR-004 (undo transversal) hérite d'une partie vivante sans état à snapshotter.
- Le moteur de correspondance est écrit **une fois** et sert à trois usages : audit des commandes, édition externe (SC-005), réparation d'ancres (SC-015).

**Négatives et risques**

- **Un champ dans `Para`.** Risque de merge : l'amont ajoute des champs à `Para` (quatre en une version : `structure`, `bookmark`, `beats`, `changes`) ; placer `id` après `text` évite les conflits de fin de struct, mais chaque merge touchera `Para::new`. Un nouveau littéral `Para { … }` amont sans `id` casse la compilation : c'est visible, pas silencieux. Un seul littéral existe aujourd'hui (`lib.rs:201`) ; `fdx/src/lib.rs:830` utilise `..Para::new(…)`.
- **Trois points de code deviennent conscients de l'identité** (`split`, `delete_range`, `paste_paras`). Le spike montre ce qui arrive sans le deuxième : couper une scène de titre à titre fait porter à l'en-tête suivant l'id de la scène supprimée (`raw_delete_range_from_heading_to_heading_swaps_ids_and_the_audit_flags_it`). L'audit le détecte quand le contenu diffère ; il ne le corrige pas.
- **Le `PartialEq` de `Para` inclut l'id** : attribuer des ids compte comme un changement de script. La complétion s'exécute donc dans `Session::run`, avant l'empilement du snapshot ; l'attribution initiale à l'ouverture d'un projet passe par `replace_script`, qui vide l'historique.
- **Mémoire** : +16 octets par `Option<BlockId>` et par paragraphe dans chaque snapshot (500 snapshots × `MAX_PARAS = 200 000` au pire) ; l'upstream clone déjà le script entier à chaque commande, le facteur reste du même ordre (à mesurer, condition 5).
- Une commande amont qui recrée des paragraphes (rejet d'un changement suivi, `crates/doc/src/track.rs:688`) leur donne de nouveaux ids, les anciens sont tombstonés. Sûr mais pas idéal (question ouverte 3).
- La collaboration est **désactivée** sur les projets enrichis pour S1.

**Risque de merge amont estimé :** modéré, localisé en 5 fichiers et visible à la compilation ; chaque merge doit exécuter la suite d'identité (voir plan) en plus de `docs/UPSTREAM.md` §2. Pour C, voir *Arbitrage* : moins de lignes, mais un échec silencieux possible.

## Plan de tests probants

Chaque test est nommé, relié à une exigence. Ceux qui existent dans le spike sont marqués ✔ ; SC-004/SC-005 les reprennent contre le vrai `Session` et le vrai champ. « Reporté » = propriétaire nommé.

**SC-004 — porteur, complétion, commandes**

| Test | Exigence | Statut |
| --- | --- | --- |
| `typing_keeps_every_id` | DATA-021 `insert_text` | ✔ |
| `split_in_the_middle_keeps_the_id_on_the_first_half`, `split_at_the_start_moves_the_id_with_the_text`, `split_at_the_end_leaves_the_id_in_place` ; à ajouter : `split_event_carries_the_byte_offset` | DATA-021 `split_block`, DATA-023 | ✔ + à écrire |
| `join_keeps_the_first_block_and_tombstones_the_second_as_merged` ; à ajouter : `join_with_empty_first_block_keeps_the_second`, `merge_event_carries_the_byte_offset` | DATA-021 `join_blocks`, DATA-023 | ✔ + à écrire |
| `move_scene_keeps_all_ids_and_content_alone_follows_it` ; à ajouter : même test avec **deux scènes de contenu identique** (le cas qui coûte 522 échanges au contenu seul) | DATA-021 `move_scene` | ✔ + à écrire |
| `copy_paste_of_a_scene_gets_new_ids_even_before_the_original`, `cut_and_paste_is_a_move_that_revives_the_same_ids` | DATA-025 duplication | ✔ |
| `a_clipboard_from_another_document_never_brings_its_ids` ; à ajouter, via le vrai `Session` : copier, `replace_script`, coller | DATA-025 | ✔ + à écrire |
| `duplicate_scene_keeps_shared_canonical_references` | DATA-025 | à écrire |
| `deleting_a_scene_tombstones_it_and_its_ids_are_never_reused` ; à ajouter : `delete_scene_returns_impact_list_before_applying` | DATA-020, DATA-025 | ✔ + à écrire |
| `raw_delete_range_from_heading_to_heading_swaps_ids_and_the_audit_flags_it` ; à ajouter, contre le vrai `Script::delete_range` corrigé : `delete_range_heading_to_heading_follows_surviving_text` | DATA-003 | ✔ + à écrire |
| `undo_and_redo_restore_exact_ids_without_minting` ; à ajouter, via `Session` : frappe coalescée, `UNDO_LIMIT`, `rollback_history`, `squash_history` (dictée) | DATA-021 `undo`, `redo` | ✔ + à écrire |
| `demoting_and_promoting_a_heading_keeps_the_block_and_revives_the_scene`, `merging_a_heading_into_the_previous_block_dissolves_its_scene` | DATA-002 SceneId | ✔ |
| `renumbering_scenes_never_changes_scene_ids` ; à ajouter, via `Session` : `scene.setNumber`, `scene.numberAll`, `scene.clearNumbers` | DATA-020 | ✔ + à écrire |
| `ids_are_stamped_once_on_open_and_import_and_never_written_to_fountain` : ouverture `.fountain`, `.fdx`, import docx ; octets du fichier inchangés ; ids uniques | DATA-020, DATA-010 | à écrire |
| `an_uninstrumented_clone_path_is_resolved_by_context_or_flagged` | DATA-003, ARCH-011 | ✔ |
| `replacing_the_whole_script_inside_a_command_falls_back_to_the_content_matcher` ; à ajouter via `report.setFountain` / `report.setFdx` réels | DATA-003 | ✔ + à écrire |
| `random_commands_never_break_registry_invariants` via `Session::run` sur **tout le catalogue** `registry()` : ids uniques, aucun vivant tombstoné, aucun mint à l'undo, 0 conflit d'audit. Chaque commande qui produit un conflit est listée et corrigée ou documentée | ARCH-011, critère S0 | spike partiel ✔ |
| `serde_roundtrip_keeps_ids_and_old_json_loads`, `fountain_and_fdx_bytes_identical_with_and_without_ids`, `existing_suites_green_with_ids_stamped_everywhere` | « compatibilité prouvée » (conditions 1 à 4) | à écrire (porte d'entrée de SC-004) |
| `apply_remote_*` : fusion distante, paragraphes sans id, `rebase_history` ; `collab_refused_on_enriched_project` | Q-011 (garde) | à écrire (refus d'abord) |
| `revive_after_save_is_accepted_by_storage_when_fingerprint_matches` | ADR-003 X6 × ADR-001 | à écrire avec SC-009 (question 9) |

**SC-005 — réconciliation externe**

| Test | Exigence | Statut |
| --- | --- | --- |
| `fountain_write_then_parse_reconciles_every_block_exactly`, `reordered_fountain_fixture_moves_the_ids_with_the_scenes` | DATA-022 (b) | ✔ |
| `an_explicit_correspondence_resolves_the_deletion_of_a_twin_scene` ; à ajouter : correspondances persistées et rechargées, jamais défaites par une réconciliation ultérieure | DATA-022 (a) | ✔ + à écrire |
| `a_heading_text_is_not_a_key_when_two_scenes_share_it` | DATA-022 | ✔ |
| `deleting_one_of_two_identical_scenes_externally_is_refused_not_guessed`, `editing_one_of_two_identical_scenes_keeps_both_identities` | 02-DOMAIN §8 (deux scènes identiques), DATA-003 | ✔ |
| `a_rewritten_block_is_flagged_or_dropped_never_attached_to_something_else`, `positional_pairing_would_attach_the_rewrite_and_the_matcher_does_not` | DATA-022 (c) | ✔ |
| `accents_and_emoji_are_matched_by_characters_not_bytes` ; à ajouter : forme NFD d'un texte NFC, fins de ligne CRLF, espaces de fin | 02-DOMAIN §8 (Unicode), DATA-023 | ✔ + à écrire |
| `content_matcher_never_silently_swaps_over_random_command_sequences` (0 échange sur contenu distinct, 0 conflit d'audit) ; `hints_from_command_parameters_remove_the_silent_swaps` ; `a_hint_that_drifts_from_upstream_semantics_still_swaps_when_content_cannot_object` | critère S0 ; mesure de C | ✔ |
| `external_edit_calibration_on_corpus` : seuils 0,60 / 0,15 / 0,50 mesurés sur le corpus SC-002 ; part d'ambigus ; **0 échange silencieux** | DATA-022 | à écrire |
| `unknown_fountain_fragments_survive_reconcile` (Boneyard, notes) | DATA-034 (liaison SC-006/007) | à écrire |
| `crash_between_fountain_write_and_sidecar_commit_is_diagnosed` | DATA-031 | à écrire (SC-009) |
| `reconcile_10k_paragraphs_under_budget` : l'implémentation du spike est O(n·m), la production doit tenir un budget fixé avec SC-002 (seaux par empreinte, LCS bornée à 4 M cellules comme `collab/diff.rs`) | perf | à écrire |

**Reportés, propriétaire nommé** (le modèle de liens et d'ancres n'existe pas avant SC-015 ; SC-004 fournit les événements et l'état d'existence qui les rendent testables)

| Test | Exigence | Propriétaire |
| --- | --- | --- |
| `anchor_follows_split_offset`, `anchor_follows_merged_into_offset` : une ancre `(block_id, start, end)` suit un `Split` ou un `MergedInto` par les offsets du journal, sans heuristique | DATA-023 | SC-015 |
| `anchor_states_resolved_ambiguous_orphaned` : transitions du diagramme de DATA-025, offsets jamais hors frontière de caractère | DATA-023 | SC-015 |
| `link_to_demoted_heading_is_orphaned_visible_not_reattached` : un lien vers un `SceneId` dissous apparaît dans « Liens à vérifier », n'est pas rattaché à la scène précédente | DATA-024, DATA-003 | SC-015 (SC-004 : `scene_exists(scene_id)` testé) |

## Ce que le spike prouve, et ce qu'il ne prouve pas

**Prouve**, sur les types et primitives réels de `scriptcraft-doc` (`insert_text`, `split`, `delete_range`, `move_scene`, `set_element`, `number_scenes`, clone de `Script` comme snapshot) :

- les règles du tableau ci-dessus tiennent pour les huit commandes de DATA-021, ainsi que les règles d'**existence** de `SceneId` (aucun modèle de lien) ;
- sur 150 × 40 commandes aléatoires avec contenu répété (4 870 commandes + 532 undo) : 0 violation d'invariant, 0 conflit d'audit, aucun id à la fois vivant et tombstoné. Le contenu seul ne réassigne jamais un bloc à un contenu *différent* non vide (0 cas), mais réassigne 573 blocs de contenu identique ou vide (0,59 %), dont 522 dans des `move_scene`. Le porteur de l'expérience applique les règles du tableau à des primitives réelles : ce sont les règles proposées par l'ADR, aucun tiers ne les valide ;
- avec des indices dérivés des seuls paramètres, C n'échange aucun bloc sur ces séquences (0 paire rejetée) ; avec une règle d'indice périmée, C échange 272 blocs ;
- le défaut de `delete_range` (titre à titre) est réel et l'audit l'attrape ;
- un presse-papiers d'un autre document n'introduit aucun id ; un script remplacé en bloc retrouve ses ids sur les blocs uniques inchangés ;
- la règle d'ancrage existante de l'amont (`board.rs:61`) rattache en silence par position quand le texte est répété (`the_upstream_boneyard_anchor_rule_reattaches_by_position_among_duplicates`) : on ne la réutilise pas.

**Ne prouve pas :**

- Le comportement d'un **vrai champ** `id` : le spike emprunte `Para::bookmark` (la sonde ne dépend que de `scriptcraft-doc`, `-fountain`, `-layout`, et son `Cargo.toml` est partagé avec SC-006). La sérialisation, `merge_fields`, FDX et `normalize` ne sont pas exercés pour `id` : c'est la condition « compatibilité non prouvée » de la spec.
- Les chemins **moteur** : `paste_paras` (le spike en recopie la règle), `Session` (undo coalescé, `UNDO_LIMIT`, `rollback_history`, dictée), `apply_remote`, et la dérivation des indices sur le vrai `Session` pour C. Il faudra `scriptcraft-engine` comme dépendance de test dans SC-004.
- La part de jumeaux dans de vrais scénarios, donc le taux réel des échanges de C sans indices.
- UUIDv7 et SHA-256 (le spike compte avec des entiers et compare les textes).
- La performance (scripts de ≈ 60 paragraphes) et la calibration des seuils (aucun corpus réel).
- Les modèles de **liens et d'ancres** (DATA-023/024) : seuls les événements et l'existence des scènes sont testés.
- Les changements suivis (`track.rs`) et la collaboration.

## Questions ouvertes

1. **Écart avec Q-001 provisoire — arbitrage humain** (voir *Arbitrage*). Si le champ est refusé, le repli est C avec indices : pile d'identité parallèle dans `session.rs`, une dérivation d'indice par commande structurante (≈ 17), et une règle périmée coûte cher et en silence. Ce n'est pas un blocage technique, c'est un choix d'exposition au risque upstream.
2. **Normalisation du texte pour l'empreinte** : NFC, espaces, casse imposée par l'élément ? À fixer avec SC-006 (ADR-002) et le corpus SC-002 avant de figer le hash persisté.
3. **Suivi de changements** : le rejet d'une suppression suivie recrée des paragraphes (`track.rs:688`). Faut-il que `Change` porte les ids supprimés (changement de type amont) ou accepte-t-on des ids neufs avec lien `RestoredFrom` ?
4. **Collaboration (Q-011)** : l'hôte seul mint ; comment les clients reçoivent les ids créés par rejeu de `merge3` sans orpheliner leurs liens ?
5. **Paragraphes vides** : leur identité est faible (le contenu ne dit rien). Politique : aucun lien automatique vers un bloc vide, ou alerte à l'utilisateur ?
6. **Déplacement entre documents** (épisodes d'une série) : commande dédiée qui conserve les ids (ADR-003 question 7 : journal multi-documents), ou toujours une copie ? Provisoire : copie.
7. **Rétention des tombstones et du journal** : à fixer avec SC-009 (politique de sauvegardes). L'identité n'en purge aucun.
8. **UUIDv7 expose l'heure de création** des blocs ; acceptable pour des exports vers `theatre-reader` ou faut-il ré-encoder à l'export ?
9. **Résolue** (voir *Décision humaine et réserves*). **Revive après sauvegarde vs ADR-003** : le trigger de `tombstones` et le refus X6 interdisent de réinsérer un id retiré. Accepter un événement `revived` (empreinte égale à `last_fingerprint`) ou perdre le revive après sauvegarde ? À trancher avec SC-009.

## Reproduire

```sh
cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml
cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml --test identity_hinted -- --nocapture --test-threads=1      # C avec et sans indices
cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml --test identity_adversarial content_matcher -- --nocapture  # C sans indices, par commande
```
