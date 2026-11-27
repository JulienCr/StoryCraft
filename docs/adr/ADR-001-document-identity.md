# ADR-001 — Identité stable des scènes et des blocs

- **Statut :** Proposé
- **Date :** 2026-11-27
- **Tâche :** SC-003 · **Questions :** Q-001 (tranche), Q-004 (interface seulement), Q-011 (garde-fou) · **Exigences :** DATA-002, DATA-003, DATA-020 à DATA-025, DATA-031, ARCH-003, ARCH-010, ARCH-011 · **Décisions :** D-005, D-012, D-013
- **Code cité :** commit `bb4ce71` (`fichier:ligne` dérivent avec les merges upstream).
- **Preuve :** spike `poc/scriptcraft-probe/tests/identity_*.rs` (24 tests, commande en fin de document).

## Contexte

Faits relevés dans le code importé (ScriptCraft 0.5.0) :

- Un `Para` n'a pas d'identité (`crates/doc/src/lib.rs:65`). Une position est `Pos { para, off }`. Une `Scene` est calculée à la volée à partir des paragraphes `SceneHeading` (`lib.rs:758`) : elle n'existe pas en tant qu'objet.
- Les opérations structurelles déplacent des `Para` entiers sans les recréer : `rebuild_outline` (`crates/doc/src/structure.rs:246`, appelé par `move_scene`, `lib.rs:786`) fait `drain` puis `extend`. Les « ancres » existantes de l'amont sont d'ailleurs des champs de `Para` pour cette raison : `structure` (module `structure.rs:1-5` : « it travels with the paragraph stream through every edit »), `bookmark`, `beats`.
- Les règles `split` / `join` de ces ancres sont déjà écrites : `Script::split` déplace avec le texte les ancres quand tout le texte descend (`lib.rs:722`, cas `whole`), `delete_range` garde le premier paragraphe (`lib.rs:660`) et `inherit_anchors` lui donne le premier signet des paragraphes absorbés s'il n'en a pas (`crates/doc/src/beats.rs:270`), `paste_paras` n'applique pas à une copie un signet que le script possède déjà (`crates/engine/src/cmd/edit.rs:112`).
- Undo/redo sont des **instantanés complets de `Script`** (`crates/engine/src/session.rs:38`, 231, 240). `Session::run` clone le script avant toute commande mutante (`session.rs:282`) et connaît donc l'ancien et le nouvel état au même endroit ; il y exécute déjà deux traitements « après coup » fondés sur la comparaison ancien/nouveau : `revision::mark_changes` (`session.rs:298`, `crates/doc/src/revision.rs:297`) et `track::follow` (`session.rs:303`, qui aligne les paragraphes par `align`, `crates/doc/src/track.rs:219`).
- La collaboration synchronise des **documents**, pas des commandes (`docs/collaboration.md`) : `Hunk { ins: Vec<Para> }` (`crates/collab/src/diff.rs`) transporte les `Para` en JSON, `merge3` rejoue des éditions caractère par caractère avec `split` / `delete_range` (`crates/collab/src/merge.rs:13`, 174), et `apply_remote` réécrit tout l'historique par `rebase_history` (`crates/engine/src/collab.rs:100-108`, `session.rs:193`).
- Il n'existe **pas de format natif `.scriptcraft`** : les formats sont `.fountain`, `.fdx` (écriture), `.pdf` (export) et des imports (`crates/engine/src/io.rs:14`). Le `Script` n'est sérialisé en JSON que pour la collaboration, la récupération après crash (`crates/ui-egui/src/persist.rs:247`, `Recovery { script }`) et les sorties MCP/CLI. Le Fountain écrit déjà un bloc boneyard `ScriptCraft board` pour signets et beats ; il les rattache à la relecture « au paragraphe de même texte le plus proche du numéro écrit » (`crates/fountain/src/board.rs:55-66`).
- Les 130 commandes sont dans `crates/engine/src/cmd/*.rs` ; l'UI, le MCP et la CLI appellent toutes `Session::run`.

## Problème

DATA-002/020/021 exigent un `SceneId` et un `BlockId` opaques, jamais réutilisés, préservés atomiquement par `insert_text`, `split_block`, `join_blocks`, `move_scene`, `duplicate_scene`, `delete_scene`, `undo`, `redo`, et jamais réassignés silencieusement (critère de sortie S0). Il faut décider **où vit l'identité**, **qui la met à jour**, et **comment on réconcilie** quand le texte change hors des commandes connues (édition externe, DATA-022).

## Contraintes

| Source | Contrainte |
| --- | --- |
| DATA-003, S0 | Aucun rattachement silencieux : une référence est mise à jour, orpheline ou ambiguë. |
| DATA-010, DATA-001 | Aucun ID dans le `.fountain`. Ouvrir un `.fountain` seul ne crée aucune métadonnée. |
| DATA-022 | Étapes : (a) correspondances explicites, (b) exact non ambigu, (c) scores à seuil conservateur, (d) revue. Jamais le seul texte d'en-tête. |
| DATA-025 | Duplication = nouveaux IDs. Suppression = tombstone récupérable. |
| DATA-031, ARCH-012 | Texte et identité forment un checkpoint corrélé ; le format du sidecar est SC-008, hors de cet ADR. |
| ARCH-003, D-012, D-013 | Diff upstream minimal ; pas de rebranding ; merges upstream sur branche dédiée. |
| ARCH-010/011 | Le domaine StoryCraft ne modifie pas `Vec<Para>` sans journal ; l'identité transforme les événements `move/split/join/insert/delete`. |
| Q-011 | Pas de collaboration StoryCraft avant identité et sidecars stables. |

## Options

Mesures : spike `identity_adversarial.rs`, 150 scripts aléatoires × 40 commandes réelles de `scriptcraft-doc` (frappe, découpage, jonction, suppression de scène, déplacement, collage, changement d'élément, undo), avec des titres et des blocs volontairement répétés. 97 414 paragraphes jugés.

**A — Champ `id` dans `Para`.** Le porteur voyage avec le paragraphe : snapshots d'undo, `rebase_history`, patches de collaboration, récupération autosave, presse-papiers. *Coûte* : un champ dans un type upstream, trois endroits où le sens « l'id suit le texte » doit être écrit (`split` cas `whole`, `delete_range` quand la tête est vide, `paste_paras`), et un contrôle central pour les chemins de clonage que personne n'a instrumentés.

**B — Registre parallèle aligné par index** (`Vec<BlockId>` à côté de `paras`). Chaque `paras.insert/remove/drain/take` doit le tenir à jour. Je compte une quinzaine de sites hors tests (`lib.rs`, `structure.rs`, `track.rs:688`, `cmd/text.rs:116,172,175,198`, `cmd/edit.rs:116-123`, `cmd/boards.rs:295`, `collab/diff.rs:153-168`, `merge.rs`). Ils sont tous dans l'upstream : B est plus invasif que A, ou alors il se réduit à C.

**C — Registre hors `Para`, réconcilié dans `Session::run` par comparaison ancien/nouveau, avec indices de commande.** Aucun changement de type upstream. Le registre doit être snapshotté avec l'historique (pile parallèle). Mesure, **sans indices**, sur les 97 414 paragraphes : 90 880 exacts (93,3 %), 3 233 signalés ambigus (3,3 %), 272 perdus sans signalement (0,3 %), **573 réassignés silencieusement à un bloc de contenu identique ou vide (0,59 %)**. Les 522 plus gros cas sont des `move_scene` entre scènes jumelles : aucun algorithme sur le contenu seul ne peut les distinguer. Pour atteindre « aucun ID réassigné silencieusement » sur les commandes connues, C exige donc un indice par commande (déplacement, collage, suppression, duplication), c'est-à-dire réécrire côté StoryCraft la sémantique de `rebuild_outline`, `paste_paras`, `delete_range`… et la tenir synchronisée avec chaque merge upstream.

**D — Hybride événementiel** : les commandes StoryCraft émettent des événements (`Split`, `Merge`, `Move`) consommés par un registre ; le reste est observé par comparaison. C'est C avec indices ; mêmes coûts, plus un second modèle de l'édition.

**E — Réutiliser `Para::bookmark` comme porteur.** Zéro changement upstream, mais : fonction visible de l'utilisateur (`Script::bookmark_para`), exporté en FDX (`crates/fdx/src/lib.rs:748`) et dans le boneyard Fountain, nettoyé par `clean_bookmark`, et **`normalize_boards` impose l'unicité en gardant le premier par ordre du document** (`crates/doc/src/beats.rs:287`) : une copie collée avant l'original volerait l'identité. Rejetée comme porteur de production. Utilisée comme **porteur de substitution dans le spike**, parce que ses règles de déplacement, découpage et collage sont celles qu'un champ `id` hériterait.

**F — ID écrit dans le texte Fountain** (note `[[id]]`, marqueur de section). Contredit DATA-001/010 et ajoute du bruit dans un fichier ouvert hors StoryCraft. Rejetée.

## Décision

**Option A, complétée par un registre StoryCraft hors `Para` et par un audit systématique du contenu.** Autrement dit : le porteur (16 octets) est dans `Para` ; tout ce qui est *état d'identité* (tombstones, ambiguïtés, empreintes, journal) est dans le crate `storycraft-identity` et dans le sidecar ; le contenu sert de **contre-vérification** de chaque commande, pas de mécanisme principal.

Cela s'écarte de la décision provisoire de Q-001 (« registre hors `Para` »). Justification, en trois points mesurés :

1. Le contenu seul réassigne 0,59 % des blocs en silence, tous sur du contenu indiscernable (scènes jumelles déplacées, blocs vides). Le porteur décide là où le contenu ne dit rien, et ne contredit jamais le contenu là où il dit quelque chose : 0 conflit d'audit sur 4 870 commandes (+ 532 undo).
2. La quinzaine de sites qui modifient `paras`, et le déplacement de scène, existent déjà et font voyager les `Para` : le porteur en hérite sans instrumentation. Avec C, chaque commande upstream qui déplace, duplique ou supprime est une surface à réécrire dans un indice.
3. Undo, redo, récupération après crash et `rebase_history` portent les ids sans pile parallèle : la partie *vivante* du registre est dérivée du script, elle ne peut pas diverger de lui.

La décision est **réversible** : l'accès passe par `Script::block_id(i)` / `set_block_id(i, id)` (voir *Où vit le code*) ; remplacer le stockage par un registre aligné ne change pas l'API.

### Règles d'identité par commande

L'id **suit le texte**. « Jamais réutilisé » veut dire : jamais attribué à un *autre* contenu ; undo, redo et couper-coller restaurent le **même** bloc avec la même empreinte.

| Commande (DATA-021) | Règle | Mécanisme |
| --- | --- | --- |
| `insert_text`, frappe, suppression dans un bloc | Tous les ids inchangés. | porteur |
| `split_block` (`Script::split` `lib.rs:708`, `text.enter` `cmd/text.rs:101`, `text.insert` avec `\n`) | La moitié qui garde le **début du texte** garde l'id. Si la première moitié devient vide (coupure à l'offset 0, texte non vide), l'id suit le texte vers la seconde. L'autre moitié reçoit un nouvel id. Journal : `Split { from, new, at_byte }`. | `split` natif, cas `whole` (`lib.rs:722`) : +2 lignes |
| `enter` à l'offset 0 (`cmd/text.rs:116`) | Nouveau bloc vide au-dessus : nouvel id ; le bloc d'origine ne change pas. | porteur |
| `join_blocks` (`delete_range`, backspace `cmd/text.rs:154`, delete `:185`) | Survivant = bloc dont la **tête** du texte survit (le premier ; le second si le premier est vide). Le bloc absorbé est tombstoné `MergedInto(survivant, offset_byte)`. | `delete_range` (`lib.rs:660`) : l'id suit le texte survivant, +4 lignes |
| Suppression d'un bloc vide (`cmd/text.rs:172,175,198`) | Tombstone `Deleted`. | complétion |
| `move_scene` (`scene.move`, structure) | Tous les ids inchangés ; seul l'ordre change. | porteur |
| `duplicate_scene` (commande StoryCraft à créer) et copier-coller | Nouveaux ids pour tous les blocs ; les références canoniques partagées (personnages) sont conservées, pas les ancres. | `paste_paras` : l'id d'une copie est effacé quand le script le possède déjà (`cmd/edit.rs:112`, +2 lignes) |
| Couper-coller | Les mêmes ids reviennent si l'empreinte est identique (revive). Sinon id neuf, tombstone conservé. | complétion |
| `delete_scene` | Tombstone `Deleted` pour chaque bloc ; liste d'impacts calculée **avant** l'opération (DATA-025). | complétion + commande StoryCraft |
| `undo`, `redo` | Ids du snapshot restauré ; aucun mint. Les ids qui disparaissent sont tombstonés, ceux qui reviennent sont revivés. | porteur dans le snapshot |
| `set_element` (rétrograder/promouvoir un titre) | Id de bloc inchangé (voir *SceneId*). | porteur |
| Collage depuis un autre document | Copie : nouveaux ids (déplacement inter-documents = future commande dédiée). | `paste_paras` |

### SceneId

`SceneId` est un type enveloppe sur le `BlockId` du paragraphe `SceneHeading` : une scène existe tant que ce bloc est un titre. Conséquences, toutes vérifiées par le spike :

- Rétrograder un titre en action : l'id du bloc ne change pas, le `SceneId` cesse d'exister ; ses blocs rejoignent la scène précédente. Les liens vers cette scène deviennent **orphelins visibles** (DATA-024), pas rattachés à la scène précédente (DATA-003).
- Promouvoir un bloc en titre : une scène naît avec **l'id de ce bloc** (aucun mint) ; re-promouvoir l'ancien titre ressuscite le même `SceneId`.
- Joindre un titre au bloc précédent (retour arrière) : `MergedInto(bloc survivant)` ; le `SceneId` est dissous, pas transféré.
- Les paragraphes avant le premier titre n'ont pas de scène (`scene_of` renvoie `None`, `lib.rs:781`).
- Le numéro imprimé (`scene_number`, `12A`) reste un attribut, jamais une clé.

### Format de l'identifiant

**UUIDv7 (RFC 9562), texte canonique en minuscules avec tirets.** `uuid` 1.28.0 est déjà dans `Cargo.lock` (via `accesskit`) ; la feature `v7` active `rng`, donc `getrandom`, dont `0.4.3` est déjà verrouillé : **aucun nouveau crate**, une ligne de plus dans `Cargo.lock`. Licence `Apache-2.0 OR MIT`. L'ordre temporel donne des insertions SQLite groupées et un tri par création. Inconvénient accepté : l'id révèle l'instant de création (ms) ; un id étant opaque, passer à v4 plus tard ne demande aucune migration.

`Para` ne dépend pas de `uuid` : `scriptcraft_doc::BlockId(u128)` est un type valeur `Copy`, sérialisé en chaîne (un nombre JSON de 128 bits perdrait des bits côté JavaScript/MCP). `storycraft-identity` fabrique les UUIDv7 et les convertit. Un générateur injectable (`IdGen`) rend les tests déterministes.

### Tombstones et historique

- La partie **vivante** est dérivée du script : ids portés par les `Para`. Rien à synchroniser avec l'historique d'annulation.
- Le registre stocke : tombstones `{ id, dernière empreinte, raison (Deleted | MergedInto | SplitFrom), révision, horodatage }`, ambiguïtés `{ ancien id → candidats }`, correspondances explicites confirmées (DATA-022 a), et un **journal d'événements** en ajout seul (`Created`, `Split`, `Merged`, `Deleted`, `Revived`, `Reconciled`, `Confirmed`). Les événements portent des offsets en octets UTF-8 pour que les ancres (SC-015) suivent `Split` et `MergedInto` de façon déterministe, sans heuristique.
- Un tombstone **n'est jamais purgé** par l'identité : la rétention (DATA-025) appartient à la politique de sauvegarde/révisions (SC-008/009), qui doit vérifier qu'aucun lien ne le référence.
- Un id tombstoné **revient** seulement avec une empreinte identique (undo, redo, couper-coller). Avec un autre contenu, la complétion refuse : id neuf, tombstone conservé, conflit signalé.

### Complétion centrale et audit

Après chaque commande réussie, **dans** `Session::run`, la complétion compare l'ancien et le nouveau script :

1. Ids dupliqués (chemin de clonage non instrumenté) : le détenteur que le contexte désigne garde l'id, sinon **aucun** (ids neufs, l'ancien devient ambigu, signalé).
2. Paragraphes sans id : mint, après tentative de réparation par correspondance exacte non ambiguë.
3. Ids disparus : tombstone (`MergedInto` si la concaténation exacte le montre).
4. Ids tombstonés réapparus : revive si l'empreinte est identique.
5. **Audit** : un paragraphe qui porte l'id X mais dont le texte est exactement celui d'un autre bloc Y, de contenu différent, est un **conflit** : rien n'est réécrit en silence, le conflit remonte et bloque le checkpoint. Les blocs de contenu identique ou vides échappent à l'audit (le porteur décide, c'est le cas où le contenu ne dit rien).

Après `undo`/`redo`, l'audit est sauté : le snapshot est exact par construction et le contenu ne sait pas qu'un saut d'historique a eu lieu.

### Réconciliation externe (DATA-022)

Le même moteur de correspondance sert aux fichiers modifiés hors de l'application. Il compare les empreintes du sidecar aux paragraphes d'un `.fountain` relu :

| Étape | Règle (valeurs du spike, à calibrer sur le corpus SC-002) |
| --- | --- |
| (a) explicite | Correspondances confirmées par l'auteur et persistées ; ids portés par l'instantané de récupération. |
| (b) exact | 1. *Runs maximaux* de paragraphes identiques : liés seulement si aucun autre run au moins aussi long ne partage une position (parcimonie ; égalité = ambigu). 2. Sous-suite commune la plus longue, puis **détection du glissement** : une insertion/suppression qui peut glisser sur un voisin identique rend ce voisin ambigu. 3. Concaténation exacte pour `split` / `join`. Les runs composés uniquement de paragraphes vides ne lient jamais. |
| (c) scoré | Édition sur place entre voisins déjà liés : Dice sur bigrammes de **caractères**, seuil 0,60, marge 0,15 sur le second, meilleur mutuel. |
| (d) revue | Entre 0,50 et le seuil, ou égalité : `Ambiguous { candidates }`, rien n'est attribué. Au-dessous : bloc perdu, tombstone `Deleted`. |

Les ids ne sont jamais déduits du texte d'en-tête seul : le spike échange deux scènes de même titre et les ids suivent les corps (`a_heading_text_is_not_a_key_when_two_scenes_share_it`). Supprimer l'une de deux scènes **identiques** est refusé en bloc (`deleting_one_of_two_identical_scenes_externally_is_refused_not_guessed`).

### Fountain, sidecar et formats

- **Aucun id dans le `.fountain`** ni dans FDX/PDF. Les écrivains upstream ignorent le champ.
- **Application sans projet** (DATA-010) : la complétion n'est pas branchée, `Para.id` reste `None`, le comportement upstream est inchangé.
- **Mapping abstrait que le sidecar doit stocker** (le format, la table SQLite et la transaction sont SC-008) :

  ```text
  document_id → {
    checkpoint:  { revision, text_hash_before, text_hash_after }      // DATA-031
    blocks:      [ { block_id, element, text_sha256, text_len,
                     prev_sha256, next_sha256 } ]                      // dans l'ordre du document
    tombstones:  [ { block_id, last_fingerprint, reason, merged_into?, split_from?, revision } ]
    ambiguities: [ { old_block_id, candidate_block_ids[], status } ]
    confirmed:   [ { block_id, fingerprint } ]                         // DATA-022 (a)
    events:      [ { revision, kind, ... } ]                           // ajout seul
  }
  ```

  `scene_id` n'est pas stocké : il se dérive de `element` et de `block_id`. L'empreinte de production est SHA-256 sur le texte normalisé (NFC, voir questions ouvertes) ; `sha2` n'est pas dans `Cargo.lock` aujourd'hui et sera ajouté par SC-004, en même temps que le besoin SHA-256 de DATA-012.
- **Récupération après crash** (`persist.rs:247`) : le `Script` est sérialisé avec ses ids, donc le texte récupéré garde son identité sans réconciliation.
- **MCP/CLI** voient les ids (champ `id`, chaîne) : utile pour les agents, stable entre appels.

### Collaboration

Le porteur voyage dans les patches (`Hunk.ins`) et se fusionne champ par champ (`merge_fields`, `merge.rs:360`). Deux problèmes ne sont **pas** résolus ici : (i) les paragraphes créés par le rejeu de `merge3` n'ont pas d'id, et chaque pair en mintrait un différent ; (ii) `rebase_history` réécrit les snapshots et peut y laisser des paragraphes sans id, qu'un undo ferait renaître avec un id neuf. **Décision S1 :** quand un projet enrichi est attaché, `collab.host` / `collab.join` sont refusés (garde dans la couche StoryCraft, pas dans l'amont). Les `.fountain` autonomes gardent la collaboration upstream intacte. Reprise : Q-011, avec l'hôte comme seul émetteur d'ids.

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

Pourquoi un observateur dans `Session` plutôt qu'un type enveloppe : l'UI, le MCP et la CLI appellent `Session::run` directement (environ quatre-vingts appels dans `crates/ui-egui/src/chrome.rs`, `canvas.rs`, `annotations.rs`, `drafts.rs`) ; envelopper `Session` obligerait à les réécrire, un observateur coûte une seule zone de `session.rs`.

## Conséquences

**Positives**

- Aucun conflit d'audit ni invariant brisé sur 4 870 commandes aléatoires (voir la section *Ce que le spike prouve*) ; la structure « l'id suit le texte » est celle que l'amont applique déjà à `structure`, `bookmark` et `beats`.
- Undo, redo, récupération après crash et presse-papiers portent l'identité sans mécanisme parallèle. ADR-004 (undo transversal) hérite d'une partie vivante sans état à snapshotter.
- Le moteur de correspondance est écrit **une fois** et sert à trois usages : audit des commandes, édition externe (SC-005), réparation d'ancres (SC-015).

**Négatives et risques**

- **Un champ dans `Para`.** Risque de merge : l'amont ajoute des champs à `Para` (quatre en une version : `structure`, `bookmark`, `beats`, `changes`) ; placer `id` après `text` évite les conflits de fin de struct, mais chaque merge touchera `Para::new`. Un nouveau littéral `Para { … }` amont sans `id` casse la compilation : c'est visible, pas silencieux. Un seul littéral existe aujourd'hui (`lib.rs:201`) ; `fdx/src/lib.rs:830` utilise `..Para::new(…)`.
- **Deux primitives deviennent « consciente de l'identité »** (`split`, `delete_range`) plus `paste_paras`. Le spike montre ce qui arrive sans la deuxième : couper une scène de titre à titre fait porter à l'en-tête suivant l'id de la scène supprimée (`raw_delete_range_from_heading_to_heading_swaps_ids_and_the_audit_flags_it`). L'audit le détecte ; il ne le corrige pas.
- **Le `PartialEq` de `Para` inclut l'id** : attribuer des ids compte comme un changement de script. La complétion s'exécute donc dans `Session::run`, avant l'empilement du snapshot ; l'attribution initiale à l'ouverture d'un projet passe par `replace_script`, qui vide l'historique.
- **Mémoire** : +16 octets par `Option<BlockId>` et par paragraphe dans chaque snapshot (500 snapshots × `MAX_PARAS = 200 000` au pire) ; l'upstream clone déjà le script entier à chaque commande, le facteur reste du même ordre.
- Le registre peut déraper si une commande amont recrée des paragraphes (ex. rejet d'une suppression suivie, `crates/doc/src/track.rs:688`) : ils reçoivent de nouveaux ids, les anciens sont tombstonés. Sûr mais pas idéal (question ouverte).
- La collaboration est **désactivée** sur les projets enrichis pour S1.

**Risque de merge amont estimé :** faible à modéré, localisé en 5 fichiers ; chaque merge doit exécuter la suite d'identité (voir plan) en plus de `docs/UPSTREAM.md` §2.

## Plan de tests probants

Chaque test est nommé, relié à une exigence. Ceux qui existent déjà dans le spike sont marqués ✔ ; SC-004/SC-005 les reprennent contre le vrai `Session` et le vrai champ.

**SC-004 — porteur, complétion, commandes**

| Test | Exigence | Statut |
| --- | --- | --- |
| `typing_keeps_every_id` | DATA-021 `insert_text` | ✔ |
| `split_in_the_middle_keeps_the_id_on_the_first_half`, `split_at_the_start_moves_the_id_with_the_text`, `split_at_the_end_leaves_the_id_in_place` | DATA-021 `split_block` | ✔ |
| `join_keeps_the_first_block_and_tombstones_the_second_as_merged` ; à ajouter : `join_with_empty_first_block_keeps_the_second` | DATA-021 `join_blocks` | ✔ + à écrire |
| `move_scene_keeps_all_ids_and_content_alone_follows_it` ; à ajouter : même test avec **deux scènes de contenu identique** (le cas qui coûte 522 réassignations au contenu seul) | DATA-021 `move_scene` | ✔ + à écrire |
| `copy_paste_of_a_scene_gets_new_ids_even_before_the_original`, `cut_and_paste_is_a_move_that_revives_the_same_ids` | DATA-025 duplication | ✔ |
| `duplicate_scene_keeps_shared_canonical_references` | DATA-025 | à écrire |
| `deleting_a_scene_tombstones_it_and_its_ids_are_never_reused` ; à ajouter : `delete_scene_returns_impact_list_before_applying` | DATA-020, DATA-025 | ✔ + à écrire |
| `raw_delete_range_from_heading_to_heading_swaps_ids_and_the_audit_flags_it` ; à ajouter, contre le vrai `Script::delete_range` corrigé : `delete_range_heading_to_heading_follows_surviving_text` | DATA-003 | ✔ + à écrire |
| `undo_and_redo_restore_exact_ids_without_minting` ; à ajouter, via `Session` : frappe coalescée, `UNDO_LIMIT`, `rollback_history`, `squash_history` (dictée) | DATA-021 `undo`, `redo` | ✔ + à écrire |
| `demoting_and_promoting_a_heading_keeps_the_block_and_revives_the_scene`, `merging_a_heading_into_the_previous_block_dissolves_its_scene` | DATA-002 SceneId | ✔ |
| `an_uninstrumented_clone_path_is_resolved_by_context_or_flagged` | DATA-003, ARCH-011 | ✔ |
| `random_commands_never_break_registry_invariants` via `Session::run` sur **tout le catalogue** `registry()` : ids uniques, aucun vivant tombstoné, aucun mint à l'undo, 0 conflit d'audit. Chaque commande qui produit un conflit est listée et corrigée ou documentée | ARCH-011, critère S0 | spike partiel ✔ |
| `serde_roundtrip_keeps_ids_and_old_json_loads` : un `Script` sans `id` se charge ; un `Script` avec `id` survit à `Recovery` | DATA-033 | à écrire |
| `apply_remote_*` : fusion distante, paragraphes sans id, `rebase_history` | Q-011 (garde) | à écrire (refus d'abord) |

**SC-005 — réconciliation externe**

| Test | Exigence | Statut |
| --- | --- | --- |
| `fountain_write_then_parse_reconciles_every_block_exactly`, `reordered_fountain_fixture_moves_the_ids_with_the_scenes` | DATA-022 (b) | ✔ |
| `a_heading_text_is_not_a_key_when_two_scenes_share_it` | DATA-022 | ✔ |
| `deleting_one_of_two_identical_scenes_externally_is_refused_not_guessed`, `editing_one_of_two_identical_scenes_keeps_both_identities` | 02-DOMAIN §8 (deux scènes identiques), DATA-003 | ✔ |
| `a_rewritten_block_is_flagged_or_dropped_never_attached_to_something_else`, `positional_pairing_would_attach_the_rewrite_and_the_matcher_does_not` | DATA-022 (c) | ✔ |
| `accents_and_emoji_are_matched_by_characters_not_bytes` ; à ajouter : forme NFD d'un texte NFC, fins de ligne CRLF, espaces de fin | 02-DOMAIN §8 (Unicode), DATA-023 | ✔ + à écrire |
| `content_matcher_never_silently_swaps_over_random_command_sequences` (0 échange sur contenu distinct, 0 conflit d'audit) | critère S0 | ✔ |
| `external_edit_calibration_on_corpus` : seuils 0,60 / 0,15 / 0,50 mesurés sur le corpus SC-002 ; rapport de la part d'ambigus ; **0 échange silencieux** | DATA-022 | à écrire |
| `unknown_fountain_fragments_survive_reconcile` (Boneyard, notes) | DATA-034 (liaison SC-006/007) | à écrire |
| `crash_between_fountain_write_and_sidecar_commit_is_diagnosed` | DATA-031 | à écrire (SC-009) |
| `reconcile_10k_paragraphs_under_budget` : l'implémentation du spike est O(n·m), la production doit tenir un budget fixé avec SC-002 (seaux par empreinte, LCS bornée à 4 M cellules comme `collab/diff.rs`) | perf | à écrire |

## Ce que le spike prouve, et ce qu'il ne prouve pas

**Prouve**, sur les types et primitives réels de `scriptcraft-doc` (`insert_text`, `split`, `delete_range`, `move_scene`, `set_element`, clone de `Script` comme snapshot) :

- les règles du tableau ci-dessus tiennent pour les huit commandes de DATA-021 ;
- sur 150 × 40 commandes aléatoires avec contenu répété (4 870 commandes + 532 undo) : 0 violation d'invariant, 0 conflit d'audit, aucun id à la fois vivant et tombstoné. Le contenu seul ne réassigne jamais un bloc à un contenu *différent* non vide (0 cas), mais réassigne 573 blocs de contenu identique ou vide (0,59 %), dont 522 dans des `move_scene` : c'est l'argument chiffré contre C sans indices. Le porteur de l'expérience applique les règles du tableau à des primitives réelles : ce sont les règles proposées par l'ADR, aucun tiers ne les valide ;
- le défaut de `delete_range` (titre à titre) est réel et l'audit l'attrape ;
- la règle d'ancrage existante de l'amont (`board.rs:61`) rattache en silence par position quand le texte est répété (`the_upstream_boneyard_anchor_rule_reattaches_by_position_among_duplicates`) : on ne la réutilise pas.

**Ne prouve pas :**

- Le comportement d'un **vrai champ** `id` : le spike emprunte `Para::bookmark` (la sonde ne dépend que de `scriptcraft-doc`, `-fountain`, `-layout`, et son `Cargo.toml` est partagé avec SC-006). La sérialisation, `merge_fields`, FDX et `normalize` ne sont pas exercés pour `id`.
- Les chemins **moteur** : `paste_paras` (le spike en recopie la règle), `Session` (undo coalescé, `UNDO_LIMIT`, `rollback_history`, dictée), `apply_remote`. Il faudra `scriptcraft-engine` comme dépendance de test dans SC-004.
- UUIDv7 et SHA-256 (le spike compte avec des entiers et compare les textes).
- La performance (scripts de ≈ 60 paragraphes) et la calibration des seuils (aucun corpus réel).
- Les modifications en suivi de changements (`track.rs`) et la collaboration.

## Questions ouvertes

1. **Écart avec Q-001 provisoire — arbitrage humain.** L'ADR recommande un champ `id` dans `Para` contre « registre hors `Para` ». Si le champ est refusé, le repli est C avec indices : pile d'identité parallèle dans `session.rs` (≈ +25 lignes), un indice par commande de déplacement/collage/suppression/duplication, et 0,59 % d'échanges silencieux tant que les indices ne couvrent pas tout. Ce n'est pas un blocage technique, c'est un choix d'exposition au risque upstream.
2. **Normalisation du texte pour l'empreinte** : NFC, espaces, casse imposée par l'élément ? À fixer avec SC-006 (fidélité Fountain) et le corpus SC-002 avant de figer le hash persisté.
3. **Suivi de changements** : le rejet d'une suppression suivie recrée des paragraphes (`track.rs:688`). Faut-il que `Change` porte les ids supprimés (changement de type amont) ou accepte-t-on des ids neufs avec lien `RestoredFrom` ?
4. **Collaboration (Q-011)** : l'hôte seul mint ; comment les clients reçoivent les ids créés par rejeu de `merge3` sans orpheliner leurs liens ?
5. **Paragraphes vides** : leur identité est faible (le contenu ne dit rien). Politique : aucun lien automatique vers un bloc vide, ou alerte à l'utilisateur ?
6. **Déplacement entre documents** (épisodes d'une série) : commande dédiée qui conserve les ids, ou toujours une copie ? Provisoire : copie.
7. **Rétention des tombstones et du journal** : à fixer avec SC-008/009 (politique de sauvegardes). L'identité n'en purge aucun.
8. **UUIDv7 expose l'heure de création** des blocs ; acceptable pour des exports vers `theatre-reader` ou faut-il ré-encoder à l'export ?

## Reproduire

```sh
cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml
cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml --test identity_adversarial -- --nocapture   # tableau de mesures
```
