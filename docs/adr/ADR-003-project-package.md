# ADR-003 — Paquet de projet local : dossier, SQLite, migrations, sauvegarde atomique et recovery

> **Statut : Accepté (2026-11-27, orchestrateur)** · Date : 2026-11-27 · Tâche : SC-008a · Branche : `sc-008/adr-003-project-package`
> **Exigences :** DATA-010 à DATA-014, DATA-030 à DATA-034, ARCH-012, ARCH-030/031, ARCH-050, ARCH-052, QA-014, QA-017 · **Décisions :** D-003, D-004 · **Questions :** Q-003, Q-004
> **Preuve :** spike [`poc/project-spike/`](../../poc/project-spike/) (crate autonome, 36 tests, exécutés sous Windows 11 uniquement)
> **Hors périmètre :** ADR-004 (undo transversal), ADR-001 (identité), ADR-002 (Fountain lossless). Leurs contenus sont **supposés** (section 4), pas décidés ici.
> **Amendement 1 (SC-034) :** Proposé, en attente de décision humaine (H1–H3) : section 21.

## 1. Contexte

Un projet StoryCraft enrichi répartit son état sur plusieurs supports : le texte (`.fountain`), l'identité des scènes et des blocs, la bible, les notes, les médias. D-004 oriente vers « SQLite + assets + manifest » mais précise « à valider par POC ». Le problème difficile est que le texte et la base ne forment pas une transaction : un `rename` suivi d'un `COMMIT` SQLite n'est **pas** atomique globalement (DATA-031, ROADMAP §9). Un crash entre les deux laisse un texte nouveau avec des identités anciennes, donc des ancres fausses, ce que DATA-003 et le critère de sortie S0 interdisent.

Cet ADR décide le format du dossier, le rôle de chaque fichier, le choix de SQLite et de son mode, le protocole de sauvegarde, la recovery, et ce que cela impose aux ADR voisins.

## 2. État actuel de ScriptCraft

ScriptCraft ne connaît qu'**un fichier à la fois** et aucune base. Faits relevés dans le code importé (révision `fce1d3c…`) :

| Sujet | Constat | Référence |
| --- | --- | --- |
| Écriture d'un fichier | Sérialise tout le script (`scriptcraft_fountain::write`, parse puis serialize, sans delta source), écrit `<nom>.<ext>.tmp` à côté, puis `rename`. **Aucun `fsync`** du fichier ni du dossier. Nom du temporaire **déterministe** (deux instances, ou un fichier utilisateur du même nom, se marchent dessus). Sur échec du `rename`, le temporaire est supprimé. | `crates/engine/src/io.rs:99-107`, `:126-146` |
| Atomicité | Visible-atomique (jamais d'original tronqué), pas durable : après une coupure de courant, le contenu peut être vide ou ancien selon le système de fichiers. | `io.rs:139-146` |
| `rename` sous Windows | `std::fs::rename` appelle `MoveFileExW(MOVEFILE_REPLACE_EXISTING)` **sans** `WRITE_THROUGH` ; sur `ERROR_ACCESS_DENIED` il retente avec une sémantique POSIX (rustc 1.100). Sous Unix : `rename(2)`. | `library/std/src/sys/fs/windows.rs:1305-1374` (toolchain locale) |
| `fsync` sous macOS | `File::sync_all` utilise `F_FULLFSYNC` sur les plateformes Apple. | `library/std/src/sys/fs/unix.rs:1266-1275` |
| Décodage | `decode` retire le BOM UTF-8 et retombe sur Latin-1 si l'UTF-8 est invalide : **ni octets ni fins de ligne ne sont préservés** (ADR-002). Taille max 128 Mio. | `io.rs:10`, `:73-80` |
| Sauvegarde commande | `file.save` appelle `io::write` puis marque la session propre. | `crates/engine/src/cmd/file.rs:90-106` |
| Copie de l'ancienne version | Avant `file.save` / `file.saveAs` depuis l'UI : `std::fs::copy` vers `<données>/backups/<nom>.<epoch>.<ext>`, `backups_kept` copies conservées (5 par défaut), échec = simple message de statut. Le chemin CLI/MCP (`io::write` seul) n'en fait pas. | `crates/ui-egui/src/lib.rs:453-465`, `persist.rs:267-304` |
| Autosave | Si le script est modifié : toutes les `autosave_seconds` (60 par défaut), `recovery.json` (JSON du `Script` entier) dans le dossier de données, via `.tmp` + `rename` sans `fsync`. **Un seul emplacement global**, pas par fichier ni par projet. Supprimé à l'enregistrement ou à la sortie « sans enregistrer ». | `persist.rs:247-265`, `lib.rs:421-492` |
| Signaux | SIGTERM/SIGINT/SIGHUP : `emergency_save` écrit la copie de récupération puis `exit(0)` ; un chien de garde de 3 s force la sortie si l'UI est figée. Rien pour SIGKILL, plantage ou coupure : la reprise repose sur le dernier autosave. | `apps/scriptcraft/src/main.rs:31-38`, `:91-111`, `lib.rs:441-451`, `docs/control-protocol.md:14` |
| Dossiers | Données (recovery, backups, dictionnaire) séparées de la config ; mode portable possible. | `crates/control-key/src/lib.rs:1-60` |
| SQLite | Absent de tout `Cargo.toml` du dépôt. | recherche `rusqlite`/`sqlite` |

Conclusion : le mécanisme d'écriture amont est correct pour un fichier unique (pas de troncature) mais ne suffit ni pour DATA-030 (pas de `fsync`), ni pour DATA-031 (un seul support), ni pour DATA-033 (autosave global à un emplacement).

## 3. Contraintes retenues

| ID | Contrainte | Conséquence sur la conception |
| --- | --- | --- |
| DATA-001/010 | Le `.fountain` reste lisible hors StoryCraft ; l'ouvrir ne crée aucune métadonnée cachée | Fichier texte canonique **dans** le paquet, jamais encapsulé |
| DATA-011 | Dossier copiable sans app ni cloud, chemins relatifs | Aucun chemin absolu persisté ; règles de nommage portables |
| DATA-012 | Assets avec SHA-256, taille, MIME | Adressage par contenu |
| DATA-013 | Migrations transactionnelles, précédées d'une sauvegarde ; pas d'écriture sur schéma plus récent sans avertissement | `user_version`, `VACUUM INTO`, refus |
| DATA-030 | Temporaire + validation + `fsync` + remplacement atomique ; jamais d'original tronqué | Primitive unique `atomic_write` / `replace_durable` |
| DATA-031 | Checkpoint corrélé (révision, hash avant/après, transaction SQLite), diagnostic et réparation via journal et sauvegarde | Journal de sauvegarde (section 10) |
| DATA-032 | Changement externe détecté par hash + mtime, jamais de « dernier écrivain gagne » | Point d'accroche `external_state` (section 12) |
| DATA-033 | Autosave, versions, rotation, recovery après arrêt brutal **et base corrompue** | Section 13 |
| ARCH-050/052 | Chemins non autorisés, traversée ; contrôle d'intégrité base et assets | `validate_rel_path`, `quick_check`, vérification des hash |
| QA-014/017 | Reprise cohérente sans corruption de l'original ; portable macOS/Windows | Matrice de crash, noms portables |
| ARCH-001 | Natif, hors ligne, pas de service | Aucune dépendance réseau ; SQLite embarqué |

## 4. Hypothèses sur les ADR parallèles (non décidées ici)

- **ADR-001 (identité).** Le sidecar persiste, par document, une **liste ordonnée** `[(BlockId, empreinte)]`, des **tombstones** (`BlockId` retiré, `merged_into` optionnel) et des identifiants de scène. Le type exact des identifiants est ouvert (UUIDv7, ULID ou chaîne opaque) : le schéma les stocke comme `TEXT` opaque.
- **ADR-002 (Fountain lossless), accepté (PR #8).** Le `.fountain` reste le texte canonique ; l'enregistrement est un **patch minimal** du source d'origine (caisse `storycraft-fountain-src`, §6) ; le repli est l'écriture complète `write`, **précédée d'une copie pristine** hors rotation (§7.3) ; un document sans modification exprimable en Fountain n'est **pas réécrit** (§7.1) ; un fichier non UTF-8 s'ouvre après un choix d'encodage explicite (§7.5).
- **ADR-004 (undo).** Hors périmètre ; les exigences que cet ADR lui impose sont en section 16.

## 5. Options étudiées

| | A. Dossier + manifeste + SQLite (spec §3) | B. Un seul fichier SQLite | C. Archive ZIP | D. Fountain + sidecar JSON |
| --- | --- | --- | --- | --- |
| Texte lisible et modifiable par un autre éditeur (DATA-001/032) | **Oui**, fichier natif | **Non** : texte en BLOB, export à chaque sauvegarde | Non (à extraire) | **Oui** |
| Atomicité texte + identité | Non gratuite : **journal requis** | **Oui**, une transaction | Réécriture complète de l'archive par sauvegarde ; crash = archive tronquée sans journal | Non gratuite, comme A, sans transaction SQL |
| Requêtes bible/notes/faits (Q-005) | SQL indexé | SQL indexé | Il faut décompresser et charger | Charger tout le JSON, pas d'index |
| Sauvegarde incrémentale d'un gros projet | Un fichier texte + quelques pages SQLite | Écriture dans un gros fichier unique | Réécrit tout | Réécrit tout le JSON |
| Portabilité / sync cloud (DATA-011) | Dossier : bien pour le texte, **la base vivante reste un risque** | Un fichier, mais corruption si capturé en cours d'écriture | Bien (un fichier immuable) | Dossier, texte et JSON indépendants |
| Édition externe du texte réconciliée (DATA-022) | Naturelle (hash du fichier) | Impossible sans export/import | Impossible | Naturelle |
| Rôle retenu | **Format de travail** | Rejeté : contredit DATA-001/010 | **Format de transfert** (DATA-014, S2) | Rejeté : pas de requêtes, JSON réécrit à chaque sauvegarde |

**B est le seul à offrir l'atomicité sans effort**, et c'est son seul avantage ; il sacrifie la propriété qui fait de Fountain un format ouvert (D-003). Le coût d'atomicité de A est mesuré dans le spike : **50 à 70 ms** médian par sauvegarde d'un document de 5 000 blocs et 264 Kio (trois séries : 53, 61 et 72 ms ; p95 jusqu'à 89 ms), dont environ 18 ms de SQLite brut (section 20). Il est acceptable pour une action déclenchée par l'auteur ou un autosave à 60 s.

## 6. Décision

1. **Format de travail : un dossier `<Nom>.storycraft/`** contenant `project.json` (carte d'identité), `scripts/*.fountain` (**texte canonique**), `storycraft.sqlite` (identité, bible, annotations, index de révisions), `assets/` (adressage par contenu), `backups/`, `exports/`. D-004 est **confirmée** par le spike ; aucun élément ne justifie un arbitrage humain contre SQLite.
2. **SQLite via `rusqlite` avec la feature `bundled`**, `journal_mode=DELETE`, `synchronous=FULL`, `foreign_keys=ON`, versions de schéma par `PRAGMA user_version`.
3. **Sauvegarde multi-supports par journal de réécriture (redo log) stocké dans SQLite**, contenant le **texte complet** et les lignes d'identité à appliquer. Le `COMMIT` du journal est le **point de validation** ; tout ce qui suit (remplacement du fichier, application des identités, effacement du journal) est rejouable.
4. **Recovery à chaque ouverture**, avant toute autre opération : trois issues seulement, *terminé*, *rejoué*, ou *divergent* (le fichier ne correspond à aucun des deux états : rien n'est écrasé, l'auteur arbitre).
5. **Manifeste = carte d'identité**, pas source de vérité : le hash autoritatif d'un document est en base ; les hash du manifeste sont des indications rafraîchies aux points propres.
6. **Autosave hors du paquet** (dossier de données de l'application, clé `project_id`), **sauvegardes dans le paquet** (`backups/`).
7. **Migrations** : copie `VACUUM INTO` fsyncée, puis une transaction par version ; refus d'écrire un schéma plus récent ; ouverture en lecture seule possible.
8. **Ouvrir un `.fountain` seul ne crée rien** à côté ; la conversion en projet enrichi est une action explicite qui **copie** le fichier.

## 7. Disposition exacte du dossier

```text
MonProjet.storycraft/
├── project.json                      # manifeste (section 8), réécrit par atomic_write
├── storycraft.sqlite                 # un seul fichier au repos (journal_mode=DELETE)
├── scripts/
│   ├── piece.fountain                # texte canonique, octets exacts
│   └── saison-1/episode-01.fountain  # sous-dossiers autorisés
├── assets/
│   └── ab/ab34…(64 hex)              # voir section 14, sans extension
├── backups/
│   ├── texts/<doc_id>/<revision>-<save_id>.fountain
│   └── db/storycraft.v<N>.<epoch>.sqlite
└── exports/                          # générés, non canoniques, jamais lus pour reconstruire
```

Règles : chemins relatifs avec `/`, préfixe `scripts/` pour les documents ; refus de `..`, `\`, `:`, composants absolus, noms réservés Windows (`CON`, `NUL`, `COM1`…), composants se terminant par `.` ou espace, chemin de plus de 200 caractères ; unicité insensible à la casse (macOS et Windows ne distinguent pas `A` de `a`). Le spike applique ces règles ([`validate_rel_path`](../../poc/project-spike/src/project.rs), tests `document_paths_are_package_relative_and_portable`, `two_paths_differing_only_by_case_collide`). Normalisation Unicode des noms (NFC) et limite `MAX_PATH` Windows : voir questions ouvertes.

Fichiers temporaires : `<fichier>.<save_id>.sc-tmp`, **dans le même dossier que la cible** (même volume garanti, mêmes droits hérités). Tout `*.sc-tmp` rencontré à la recovery est supprimé. `exports/` et `backups/` peuvent être effacés sans perdre l'œuvre ; `storycraft.sqlite` ne peut pas l'être (les identités n'y sont pas reconstructibles depuis le texte).

Le nom de dossier se terminant par `.storycraft` ne fait pas de lui un « bundle » macOS ; l'option est laissée ouverte (section 18).

## 8. Manifeste `project.json`

```json
{
  "format": "storycraft-project",
  "format_version": 1,
  "project_id": "<identifiant opaque, texte>",
  "name": "MonProjet",
  "created_by":      { "app": "storycraft", "app_version": "0.6.0", "db_user_version": 2 },
  "last_written_by": { "app": "storycraft", "app_version": "0.6.1", "db_user_version": 2 },
  "documents": [
    { "doc_id": "<opaque>", "path": "scripts/piece.fountain", "sha256": "<hex|null>", "size": 264192 }
  ]
}
```

- `format_version` concerne la **disposition du dossier** ; `db_user_version` le **schéma SQLite**. Deux compteurs distincts : une nouvelle colonne n'invalide pas la disposition.
- Une version de disposition **plus récente** est refusée à l'ouverture, sans écriture (`NewerFormat`, test `a_newer_package_layout_is_refused`). Les champs inconnus d'une version mineure plus récente sont **conservés** à la réécriture (`#[serde(flatten)]`, test `manifest_checkpoint_mirrors_the_database_and_keeps_unknown_fields`).
- **`sha256` et `size` sont des indications** rafraîchies à la création d'un document, à la fermeture propre et par `write_manifest_checkpoint`. Elles servent aux outils tiers et à la reconstruction de la liste des documents si la base est perdue ; **la recovery ne s'y fie jamais**. Les écrire à chaque sauvegarde ajouterait un troisième support à rendre atomique avec les deux autres, sans gain.
- Aucun chemin absolu, aucun secret, aucun nom d'utilisateur (DATA-011, ARCH-053).

## 9. SQLite

### 9.1 Crate et licences

`rusqlite 0.43` + `libsqlite3-sys 0.40` avec `bundled` (SQLite **3.54.1** compilé depuis l'amalgamation). Alternatives écartées : `sqlx` (asynchrone et macros, lourd pour un accès local mono-processus), `libsql`/`turso` (jeunes, hors orientation D-004), `redb`/`sled` (clé-valeur, pas de SQL ni de `user_version`), SQLite système (version et options de compilation différentes sur macOS, absente sous Windows : migrations et `STRICT`/`VACUUM INTO` non garantis).

Licences (graphe complet du spike, 50 paquets) : `rusqlite` et `libsqlite3-sys` **MIT**, SQLite **domaine public**, le reste MIT et/ou Apache-2.0, avec `foldhash` (Zlib), `unicode-ident` (MIT/Apache + Unicode-3.0), `memchr` (Unlicense ou MIT), `r-efi` (MIT en option). Aucune licence copyleft imposée. `sha2` est nouveau dans l'arbre du dépôt (absent de `Cargo.lock`) : vérification ARCH §9 à refaire à l'intégration.

### 9.2 Coût mesuré (Windows 11, MSVC, rustc 1.100, une seule machine)

| Mesure | Crate vide | Avec `rusqlite` bundled | Écart |
| --- | --- | --- | --- |
| Build propre, profil dev | 0,4 s | **4,3 s** | +3,9 s |
| Build propre, profil release | 0,4 s | **12,5 s** | +12,1 s |
| Exécutable release | 137 216 o | **1 816 064 o** | **+1,68 Mo** |
| Spike complet (rusqlite, sha2, serde, serde_json, windows-sys), release propre | | 15,5 s, `spike-save.exe` 2 182 656 o | |

Le build C exige un compilateur : `cl.exe` (déjà présent avec la chaîne MSVC de Rust), `cc` sous Linux, Xcode CLT sous macOS. **Non mesuré** : macOS, Linux, CI. Le build incrémental n'est pas concerné (la bibliothèque C n'est recompilée qu'après `cargo clean` ou changement de version). Le crate doit être exclu des cibles `wasm32` (`apps/scriptcraft-web` n'a pas de projet local).

### 9.3 Mode de journal : `DELETE`, pas `WAL`

- **WAL** crée `-wal` et `-shm`. `-shm` suppose la mémoire partagée d'un seul hôte (WAL est déconseillé sur système de fichiers réseau) ; un client Dropbox, iCloud ou OneDrive qui synchronise le `.sqlite` sans son `-wal` publie une base **sans les transactions récentes**. Cela viole directement DATA-011 (« copiable sans cloud »).
- **DELETE** laisse **un seul fichier**, y compris connexion ouverte (test `rollback_journal_mode_leaves_one_database_file_even_while_open` : `PRAGMA journal_mode` vaut `delete` à la création et à chaque réouverture, et le dossier ne contient ni `-wal`, ni `-shm`, ni `-journal` **pendant que la connexion est ouverte après des transactions d'écriture**). Lister le dossier après fermeture ne prouverait rien : SQLite supprime `-wal` et `-shm` à la fermeture propre. Le test a été vérifié rouge sous WAL, par chacune de ses deux assertions séparément (`-shm` et `-wal` présents). Un `-journal` existe quelques millisecondes pendant un commit.
- **Coût mesuré** (même forme de commits, 5 000 lignes) : **18 à 19 ms** en DELETE contre **10 ms** en WAL. 8 à 9 ms par sauvegarde sont sans conséquence pour une action manuelle ou un autosave à 60 s.
- **Limite honnête** : DELETE ne rend pas sûre la synchronisation d'une base *vivante* ; il réduit la fenêtre à la durée d'un commit. Mesures anti-risque : `quick_check` à chaque ouverture (test `a_garbled_database_is_reported_as_corrupt_not_opened`), sauvegardes de la base (section 13), avertissement à l'ouverture d'un projet situé dans un dossier synchronisé (question ouverte 5). `synchronous=FULL` est fixé explicitement. Sous Apple, `File::sync_all` utilise `F_FULLFSYNC` ; SQLite a son propre réglage `PRAGMA fullfsync` pour macOS, **non vérifié dans le spike**.

### 9.4 Schéma et `user_version`

Spike : schéma v1 puis v2 ([`schema.rs`](../../poc/project-spike/src/schema.rs)). Identifiants en `TEXT` opaque, tables `STRICT`.

| Table | Rôle | Clé |
| --- | --- | --- |
| `documents` | `doc_id`, `rel_path`, `revision`, `text_sha256`, `text_size`, `text_mtime_ns` (cache de `stat`, v2) | `doc_id` ; `rel_path` unique sans casse |
| `block_map` | Liste **ordonnée** `(ord, block_id, fingerprint, scene_id)` par document | `(doc_id, ord)` ; `block_id` unique |
| `tombstones` | `block_id`, `doc_id`, `retired_at_revision`, `merged_into` | `block_id` ; un trigger interdit d'insérer dans `block_map` un identifiant retiré |
| `save_journal` | Une ligne par document en cours de sauvegarde (section 10) | `doc_id` |

À ajouter par les epics suivants, hors de cet ADR : scènes, bible, annotations, `assets`, index de révisions. Chaque ajout est une migration.

### 9.5 Migrations (DATA-013)

1. À l'ouverture en écriture : lire `user_version`. **Supérieur** à la version du binaire : refus (`NewerSchema`), fichier non modifié (test `a_newer_schema_is_refused_for_writing_and_left_untouched`) ; ouverture **lecture seule** possible. **Inférieur** : migration, impossible en lecture seule (`NeedsMigration`).
2. **Sauvegarde préalable** `VACUUM INTO backups/db/storycraft.v<N>.<epoch>.sqlite`, puis `fsync` du fichier et du dossier. Test `v1_to_v2_keeps_data_and_leaves_a_v1_backup` : la copie s'ouvre en v1 avec les mêmes lignes.
3. **Une transaction `IMMEDIATE` par version**, `user_version` écrit dans la même transaction (il est dans l'en-tête de la base et suit le rollback). Test `failure_in_the_middle_of_a_migration_rolls_back` : un échec injecté après 1, 2 ou 3 instructions laisse version et colonnes inchangées, la sauvegarde existe, la tentative suivante réussit. *Limite : l'échec est injecté par erreur, pas par arrêt du processus.*
4. Règle de compatibilité : à l'intérieur d'une version de disposition, les migrations sont **additives** (colonne ou table nouvelle, jamais de suppression ni de changement de sens), si bien qu'un ancien binaire peut lire en lecture seule un schéma plus récent (spec §8, « revenir à l'ancien binaire en lecture seule »). Un changement destructif incrémente `format_version`.
5. Restauration : copier la sauvegarde `db/` à la place de la base, puis laisser l'identité se réconcilier avec le texte courant (ADR-001, étapes b à d). La commande n'est **pas** implémentée par le spike.

## 10. Protocole de sauvegarde atomique

### 10.1 Pourquoi un journal de réécriture contenant le texte

La lecture littérale de DATA-031 (journal de hash avant/après, fichier temporaire, rename, commit) laisse la recovery dépendre du **fichier temporaire** : s'il est tronqué par une coupure alors que le journal est validé, il n'existe plus de source pour le nouveau texte et il faut annuler, donc perdre la sauvegarde. En mettant le **texte complet** dans la ligne de journal, la recovery ne fait jamais confiance au temporaire : elle réécrit le fichier depuis la base (test `torn_temp_after_journal_is_rewritten_from_journal`). Le prix est une copie transitoire du texte en base (au plus la taille du fichier, effacée au commit) ; la question de la taille maximale est ouverte (section 18).

### 10.2 Étapes

| # | Étape | Primitive | Point d'injection du spike |
| --- | --- | --- | --- |
| 0 | Préconditions : pas de journal en attente, `base_revision` égale à celle de la base, fichier = ce que la base a vu (`external_state`), garde-fous d'identité | lecture | `validated` |
| 1 | *Optionnel* : copie de l'ancien texte dans `backups/texts/` (obligatoire si ADR-002 déclare une normalisation avec perte) | `atomic_write` | `backup-written` |
| 2 | **Transaction A** : `INSERT save_journal(save_id, base_revision, new_revision, before_sha256, after_sha256, after_text, rows_json)` | SQLite `IMMEDIATE` | `journal-before-commit` |
| | `COMMIT` de A (**point de validation**, `synchronous=FULL`) | | `journal-committed` |
| 3 | Écrire `<cible>.<save_id>.sc-tmp` ; puis `fsync` du temporaire | `File::sync_all` | `temp-written`, `temp-synced` |
| 4 | Revérifier que la cible est toujours `before` ; **remplacer** la cible (section 10.3) ; `fsync` du dossier parent | rename + dir sync | `renamed`, `dir-synced` |
| 5 | **Transaction B** : `UPDATE documents … WHERE revision = base` (garde), remplacement de `block_map`, insertion des tombstones, `DELETE save_journal` | SQLite `IMMEDIATE` | `before-commit` |
| | `COMMIT` de B, puis acquittement à l'UI | | `committed` |

L'effacement du journal est **dans la transaction B** : il n'existe pas de fenêtre « identités appliquées, journal pas encore effacé », ni l'inverse.

L'ordre `rename → fsync du dossier → transaction B` est essentiel : si B était validée avant que le `rename` soit durable, une coupure laisserait *base nouvelle, fichier ancien*, et le journal qui aurait permis de réparer serait déjà effacé. Cet état, s'il survient quand même (système de fichiers qui ment), est détecté à l'ouverture comme un changement externe (cas X5) et **jamais réparé en silence**.

### 10.3 Remplacement atomique selon le système

**Primitive recommandée et testée : `std::fs::rename`, puis `fsync` du fichier (avant) et du dossier parent (après).** Aucun appel direct à `MoveFileExW`, donc aucun code `unsafe` : le lint `unsafe_code = "forbid"` (`Cargo.toml:49-50`) l'interdit dans l'espace de travail, et le spike teste ce que l'ADR recommande (`replace_durable` = `std::fs::rename` avec 4 nouvelles tentatives de 20 à 80 ms sur les erreurs « cible occupée »).

| Système | Ce que fait la primitive | Constat |
| --- | --- | --- |
| Linux, macOS | `rename(2)` puis `fsync` du dossier parent ; `File::sync_all` = `F_FULLFSYNC` sous Apple | Standard POSIX ; **non exécuté** dans le spike (Windows seul). |
| Windows | `std::fs::rename` = `MoveFileExW(MOVEFILE_REPLACE_EXISTING)` **sans** `WRITE_THROUGH`, puis, sur `ACCESS_DENIED`, renommage à sémantique POSIX (`FileRenameInfoEx`) | Atomique pour les lecteurs. Remplace une cible tenue ouverte par un autre handle **avec partage de suppression** (mode par défaut de `std::fs::File`). Échoue avec `ACCESS_DENIED` si un handle sans partage de suppression la tient (cas d'un traitement de texte, d'un antivirus, d'un client de sync). |
| Windows, durabilité | `FlushFileBuffers` sur un handle de **dossier** (`FILE_FLAG_BACKUP_SEMANTICS`, accès écriture), code sûr | L'appel réussit sur NTFS local (1 à 3 ms selon la série). Qu'il rende le `rename` durable après coupure **n'est pas démontré** (11.3). |

Comparaison reproductible (`cargo run --release --example replace_variants`, seul endroit où `MoveFileExW` est appelé, à titre d'exemple) : avec une cible tenue en partage par défaut, `std::fs::rename` réussit alors que `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)` échoue (code 5) ; avec une cible tenue sans partage de suppression, les deux échouent (code 5). C'est pourquoi une première version du spike, qui appelait `MoveFileExW` directement, échouait par intermittence (2 exécutions sur 7) quand un lecteur tenait le fichier : elle a été abandonnée. Si un test de coupure simulée (section 17) montre que `WRITE_THROUGH` est nécessaire, le FFI ira dans un micro-crate dédié.

**Cible occupée sans partage de suppression** (test `replace_over_a_target_locked_without_share_delete_fails_cleanly_and_is_recoverable`, Windows) : après les nouvelles tentatives, `save` renvoie l'erreur typée `TargetBusy { path }`, réessayable ; l'original est intact octet pour octet ; le temporaire est supprimé ; le journal reste (la sauvegarde est validée mais non appliquée) ; une nouvelle `save` répond `PendingRecovery` ; `recover` renvoie encore `TargetBusy` tant que l'autre programme tient le fichier ; une fois le handle fermé, `recover` rejoue la sauvegarde (`Redone`), le fichier devient le nouveau texte, les identités suivent et la sauvegarde suivante réussit. L'interface propose « Réessayer » (appel de `recover`) ou « Enregistrer sous ». **Cible tenue avec le partage par défaut** (test `replace_succeeds_while_a_reader_holds_the_target_open`) : le remplacement réussit, le lecteur déjà ouvert continue de lire l'ancienne version, une nouvelle ouverture lit la nouvelle.

`ReplaceFileW` n'a **pas** été évalué. Points à traiter en SC-009 : cible en lecture seule, lien symbolique (le `rename` le remplace par un fichier ordinaire), perte des ACL et des droits d'exécution sur le nouveau fichier.

## 11. Points de crash et décision de recovery

La recovery lit le journal d'un document, hache le fichier cible et compare : `== after` → **terminé** (le fichier est déjà nouveau : vidage du dossier, puis transaction B) ; `== before` (ou absent si le document n'avait pas de fichier) → **rejoué** (étapes 3 à 5 depuis le journal) ; sinon → **divergent**. Elle est idempotente (le second passage ne fait rien : vérifié dans chaque cas).

### 11.1 Table principale

| Id | Crash après | État du disque et de la base | Décision de `recover` | État final | Test du spike |
| --- | --- | --- | --- | --- | --- |
| C0 | `validated` | Rien d'écrit | Rien | **ancien / ancien** | `crash_c0_validated_keeps_old` |
| C1 | `backup-written` | Copie rotative et copie pristine écrites, pas de journal | Rien (la copie rotative est surnuméraire et sera purgée ; la copie pristine reste jusqu'à confirmation, section 13) | **ancien / ancien** | `crash_c1_backup_written_keeps_old` |
| C2 | `journal-before-commit` | Transaction A ouverte, non validée | SQLite annule à la réouverture | **ancien / ancien** | `crash_c2_journal_before_commit_keeps_old` |
| C3 | `journal-committed` | Journal validé, fichier ancien, pas de temporaire | `== before` → **rejoué** depuis le journal | **nouveau / nouveau** | `crash_c3_journal_committed_rolls_forward` |
| C4 | `temp-written` | Temporaire écrit non flushé (peut être tronqué) | Idem, temporaire ignoré puis supprimé | **nouveau / nouveau** | `crash_c4_temp_written_rolls_forward`, `torn_temp_after_journal_is_rewritten_from_journal` |
| C5 | `temp-synced` | Temporaire complet, fichier ancien | Idem | **nouveau / nouveau** | `crash_c5_temp_synced_rolls_forward` |
| C6 | `renamed` | **Fichier nouveau**, base ancienne, journal présent | `== after` → **terminé** | **nouveau / nouveau** | `crash_c6_renamed_rolls_forward` |
| C7 | `dir-synced` | Idem, rename durable | Idem | **nouveau / nouveau** | `crash_c7_dir_synced_rolls_forward` |
| C8 | `before-commit` | Transaction B ouverte, annulée par SQLite | Idem C6 | **nouveau / nouveau** | `crash_c8_before_commit_rolls_forward` |
| C9 | `committed` | Tout validé, journal effacé avec B | Rien | **nouveau / nouveau** | `crash_c9_committed_is_clean` |

Chaque test s'exécute trois fois : **erreur injectée** dans le processus (puis abandon du projet), **`abort()` dans un processus fils** (`spike-save`, code de sortie `0xC0000409` vérifié), et sur un document **neuf sans fichier** (cas `before = absent`). Après chaque crash, avant toute réparation, le fichier vaut exactement l'ancien ou le nouveau contenu (jamais un mélange, jamais tronqué) ; après la recovery : octets du fichier, révision, hash et lignes d'identité correspondent tous au même côté ; `external_state` est `Unchanged` ; aucun `*.sc-tmp` ne reste ; un second `recover` est un no-op ; la sauvegarde suivante réussit. Seules les sauvegardes avant C3 sont perdues, et l'auteur n'a pas reçu d'acquittement. Quand `keep_pristine` est actif, le test vérifie aussi que la copie pristine contient l'ancien texte (jamais le nouveau) dès que l'étape de copie a eu lieu.

Les contrôles discriminent : remplacer le rejeu par une annulation (supprimer le journal quand le fichier est encore l'ancien) fait échouer C3, C4, C5 et le test du temporaire tronqué.

### 11.2 États anormaux

| Id | Situation | Décision | Test |
| --- | --- | --- | --- |
| X1 | Journal en attente et fichier ni `before` ni `after` (édition externe pendant la panne) | **Divergent** : rien n'est écrasé, toute sauvegarde ultérieure est refusée (`PendingRecovery`) jusqu'à arbitrage. Le test vérifie que la ligne de journal reste (état `diverged`, révision 2) et contient encore **exactement le nouveau texte** | `diverged_file_is_never_overwritten` |
| X2 | Fichier modifié ailleurs **avant** une sauvegarde | `ExternalChange`, rien écrit : le test vérifie qu'**aucune ligne de journal** n'existe et que `recover` n'a rien à faire ; un fichier seulement « touché » (mtime différent, contenu identique) n'est pas un conflit | `external_edit_before_save_is_refused`, `touched_but_identical_file_is_not_a_conflict` |
| X3 | Sans journal, fichier ≠ hash en base à l'ouverture | Signalé dans `external_changes`, jamais corrigé | `recover_reports_a_file_changed_behind_our_back` |
| X4 | Base illisible ou corrompue | `Corrupt` à l'ouverture (`quick_check`), le texte canonique reste intact ; restauration depuis `backups/db/` puis réconciliation | `a_garbled_database_is_reported_as_corrupt_not_opened` ; **restauration non implémentée** |
| X5 | Base nouvelle, fichier ancien (rename perdu malgré l'ordre) | Détecté comme X3, **mais le nouveau texte est perdu** (journal effacé, temporaire renommé). L'ordre de l'étape 4 existe pour l'empêcher ; conserver la dernière ligne de journal jusqu'à la sauvegarde suivante le réparerait (question 1) | Non testable par arrêt de processus, voir 11.3 |
| X6 | Identité invalide (id dupliqué, id retiré réutilisé, id disparu sans tombstone, id d'un autre document, tombstone sur un id qui n'est pas vivant, par exemple retiré deux fois) | Refus **avant** tout écrit, donc aucun journal empoisonné | `identity_guards_reject_silent_loss_and_reuse` |
| X8 | Cible tenue ouverte sans partage de suppression (Windows) | `TargetBusy`, original intact, journal conservé, rejeu par `recover` après libération (10.3) | `replace_over_a_target_locked_without_share_delete_fails_cleanly_and_is_recoverable` |
| X9 | Texte identique à l'octet près (aucune modification exprimable en Fountain, ADR-002 §7.1) | **Le fichier n'est pas réécrit** : ni temporaire ni `rename`, mtime et octets inchangés ; la révision et les identités avancent | `identical_text_is_not_rewritten` |
| X7 | Révision de base périmée | `StaleBase`, rien écrit | `stale_base_revision_is_refused` |

### 11.3 Ce que le spike ne prouve pas

- **Pas de coupure de courant.** Un `abort()` tue le processus, le cache du système d'exploitation survit. Les `fsync` ne sont donc pas vérifiés : l'ordre de l'ADR est une conception, pas une mesure. SC-009 doit ajouter une couche d'accès fichier simulée qui jette les écritures non synchronisées.
- Windows seulement. Les chemins `fsync` de dossier Unix, `F_FULLFSYNC` et `rename(2)` n'ont pas été exécutés.
- Un seul processus, une seule instance : pas de verrou multi-instance.
- Disque local : ni HDD, ni réseau, ni dossier synchronisé.

## 12. Détection de changement externe (DATA-032)

`external_state(doc)` compare le fichier à ce que la base a enregistré, en deux temps : si `size` et `mtime_ns` sont égaux au cache et le cache non nul, **inchangé** sans lire le fichier ; sinon on hache et l'on distingue *touché seulement* de *modifié*. Le `mtime` du cache est celui du **temporaire avant le rename** (le rename le conserve), pour ne pas enregistrer le mtime d'une édition externe survenue juste après.

Points d'appel : étape 0 de chaque sauvegarde (obligatoire), recovery, ouverture, regain de focus de la fenêtre. Un observateur de fichiers n'est pas décidé. La fenêtre entre la revérification de l'étape 4 et le `rename` ne peut pas être fermée sans verrou du système d'exploitation ; elle est de l'ordre de la milliseconde et documentée.

La résolution à trois choix (importer, conserver le local avec copie de sécurité, comparer) est une exigence de l'UI de SC-009 : le spike fournit l'erreur typée et l'état « divergent » qui la déclenchent, pas les commandes de résolution.

## 13. Sauvegardes, rotation et autosave (DATA-033)

- **Copies du texte** : `backups/texts/<doc_id>/<revision>-<save_id>.fountain`, écrites par `atomic_write`. Prises : à la première sauvegarde de la session puis au plus toutes les 10 minutes. Rotation proposée : les 20 dernières plus une par jour sur 14 jours, configurable (valeur actuelle de ScriptCraft : `backups_kept = 5`). Valeurs **non mesurées**, à confirmer par SC-009.
- **Copie pristine** (ADR-002 §7.3), **hors rotation** : `backups/pristine/<doc_id>/original.fountain`, nom **stable**, jamais dans `backups/texts/`. Règles : (a) elle est écrite (`atomic_write`) à l'étape 1, **avant** la validation du journal, chaque fois que ADR-002 déclenche le repli par écriture complète (bloc non aligné, patch non vérifié, région non fermée dans un bloc édité, page de titre modifiée) ; (b) si elle existe déjà, elle n'est **pas remplacée** : une seconde écriture avec perte capturerait un fichier déjà normalisé (test `pristine_copy_is_never_overwritten_and_removed_only_on_request`) ; (c) aucune rotation ne la supprime ; (d) elle n'est supprimée (`discard_pristine`) qu'après **confirmation de l'auteur** ou en **fin de session propre** ; après un crash elle subsiste, et sa présence à l'ouverture signale qu'un enregistrement avec perte n'a pas été confirmé ; (e) l'avertissement de pertes d'ADR-002 §7.3 s'affiche avant l'écriture et l'auteur peut annuler. La recovery de la section 11 ne la touche jamais.
- **Copies de la base** : avant chaque migration (jamais supprimées avant 90 jours ou trois migrations réussies) ; un instantané `VACUUM INTO` à la fermeture propre, au plus un par jour, sept conservés.
- **Autosave** : **hors du paquet**, dans le dossier de données de l'application, `recovery/<project_id>/<doc_id>.autosave`, écrit par `atomic_write`. Raisons : le paquet peut être synchronisé (bruit toutes les 60 s), en lecture seule, ou partagé. Contenu : exactement la charge utile de `save` (octets du texte, lignes d'identité) plus `base_revision` et `base_sha256`. Après un crash, elle est proposée **avec un diff** ; si la révision de base a changé, la proposition est signalée périmée. Elle est effacée après un `save` réussi du même document. L'autosave n'écrit **jamais** dans le `.fountain` ni dans la base du projet.
- **Fichier standalone** (sans projet) : comportement ScriptCraft conservé en S0 (`recovery.json` global), avec ses limites (un seul emplacement) listées en section 2.
- `SIGTERM`/`SIGINT`/`SIGHUP` : `emergency_save` reste l'écriture de l'autosave. SIGKILL et coupure : la recovery de la section 11 couvre le paquet ; l'autosave couvre les modifications non enregistrées (au plus un intervalle).

## 14. Assets : adressage par contenu (DATA-012), disposition seulement

- Chemin : `assets/<2 premiers hex>/<sha256 complet en minuscules>`, **sans extension** (le MIME est en base, un nom de fichier fourni par l'utilisateur n'est jamais un chemin).
- Écriture : `atomic_write` vers le chemin final. Deux imports du même contenu produisent le même chemin : idempotent, pas de journal nécessaire. La ligne `assets(sha256, size, mime, original_name, imported_at, provenance)` n'est insérée qu'**après** le fichier durable : un crash laisse au pire un fichier orphelin (inoffensif), jamais une ligne sans fichier.
- Vérification d'intégrité (ARCH-052) à la demande : re-hacher et comparer au nom. Collecte des orphelins explicite, jamais automatique.
- Limites de taille et types acceptés (ARCH-050) : à fixer avec la bible (E07). Aucun code d'assets dans le spike.

## 15. Ouverture d'un `.fountain` seul, sans métadonnée cachée (DATA-010)

1. L'ouverture lit le fichier en mémoire ; **rien n'est créé** à côté (ni dossier, ni fichier). La liste des fichiers récents et l'autosave vivent dans le dossier de données de l'application.
2. Enregistrer un fichier standalone crée un temporaire frère `<nom>.<save_id>.sc-tmp` quelques millisecondes puis le remplace ; ce n'est pas une métadonnée et il est supprimé au prochain enregistrement ou ouverture s'il a survécu à un crash.
3. « **Créer un projet enrichi** » est une action explicite qui crée `<Nom>.storycraft/` à l'emplacement choisi, **copie** le fichier dans `scripts/` (l'original n'est ni modifié ni déplacé sauf choix contraire), calcule les identités et affiche un récapitulatif. La provenance ne stocke que le nom et le hash, jamais un chemin absolu.

## 16. Exigences placées sur les autres ADR

**ADR-001 (identité)**
- Fournir à `save` l'état **complet** de la liste ordonnée `[(BlockId, empreinte, scene_id)]` plus les tombstones **nouveaux** de la révision ; la couche de stockage ne réconcilie pas, elle refuse l'incohérent (X6).
- `BlockId`, `SceneId`, `DocId` : chaînes **opaques, comparables par octets**, sans séparateur de chemin (`/ \ : ..`) ni contrôle, longueur bornée (64 dans le spike), car `doc_id` sert de nom de dossier dans `backups/`. Tout type (UUIDv7, ULID) qui respecte cela convient.
- L'empreinte est un `TEXT` avec **préfixe de version d'algorithme** (`v1:…`) pour pouvoir migrer sans tout réécrire.
- Un identifiant retiré n'est **jamais réutilisable** : garanti par le trigger de `tombstones` et la validation avant écriture ; le déplacement d'un bloc entre documents n'est pas pris en charge par ce schéma (question 7).
- Les états `ambiguous`/`orphaned` des ancres (DATA-023/024) doivent aussi être appliqués par la transaction B, donc exprimés comme données sérialisables.

**ADR-002 (Fountain lossless)**
- `save` prend des **octets**, pas une `String`. Le chemin du projet utilise le **chemin d'ouverture d'ADR-002 sur les octets bruts** (BOM, fins de ligne et encodage conservés, choix explicite pour un fichier non UTF-8, §7.5), quelle que soit la fonction qui l'héberge. L'actuel `io::decode` (section 2) ne remplit pas ce contrat.
- Le patch minimal est produit **avant** `save` par l'écrivain de patch d'ADR-002 (`storycraft-fountain-src`) ; le protocole stocke le résultat, pas la méthode. L'écriture complète `write` n'est que le repli d'ADR-002.
- Repli avec perte : `SaveOptions.keep_pristine` doit être forcé et l'étape 1 ne peut pas être sautée (copie pristine hors rotation, section 13 ; test `pristine_copy_is_never_overwritten_and_removed_only_on_request` et matrice de crash). `backup_before` reste la copie rotative ordinaire (`previous_text_is_kept_when_a_backup_is_requested`).
- **Document inchangé = fichier non réécrit** (ADR-002 §7.1). La décision « rien d'exprimable n'a changé » appartient à ADR-002 ; la couche de stockage garantit de son côté que des octets identiques à ceux du fichier ne produisent ni temporaire ni `rename` : mtime et octets restent intacts, seules la révision et les identités avancent (test `identical_text_is_not_rewritten`).
- Les caractéristiques du fichier remplacé (droits, attributs, lien symbolique) sont à préserver (section 10.3).

**ADR-004 (undo transversal)**
- L'unité de durabilité est **le checkpoint de sauvegarde** (une révision par document), pas chaque commande. L'historique d'undo n'est **pas** persisté par ce protocole.
- Tout effet d'une commande sur la base qui doit être cohérent avec une version du texte doit être exprimé comme un **patch sérialisable et idempotent**, appliqué dans la transaction B (gardé par `revision = base`). Les effets purement base (édition d'une fiche de bible) peuvent être validés seuls, dans leur propre transaction SQLite.
- Défaire au-delà d'une sauvegarde produit une **nouvelle révision** (jamais de réécriture de l'historique ni de réutilisation d'un numéro).
- Une commande qui touche **deux documents** (déplacer une scène entre épisodes) n'est pas atomique avec ce protocole (un journal par document). Il faut soit étendre le journal à plusieurs documents (une ligne `save_id` partagée, recovery tout-ou-rien), soit l'interdire en S1.
- La recovery est la seule voie d'écriture au démarrage : l'application ne doit exécuter aucune commande avant que `recover` ait rendu la main.

## 17. Plan de tests probants pour SC-009

À porter dans le vrai crate de projet, en conservant les noms.

1. **Matrice de crash** `crash_c0` à `crash_c9`, trois variantes chacune (erreur, `abort()` en processus fils, document neuf), exécutée sous **Windows, macOS et Linux** en CI (ajout au workflow de SC-001). Critère : fichier entier avant réparation, un seul côté après, second `recover` sans effet.
2. **Coupure simulée** : une couche `FsOps` qui journalise les écritures et les `fsync` puis, à chaque point, **jette ce qui n'a pas été synchronisé** (y compris le `rename` sans `fsync` du dossier). C'est le seul test qui valide l'ordre `rename → vidage du dossier → B`.
3. `torn_temp_after_journal_is_rewritten_from_journal`, `diverged_file_is_never_overwritten`, `external_edit_before_save_is_refused`, `touched_but_identical_file_is_not_a_conflict`, `recover_reports_a_file_changed_behind_our_back`, `stale_base_revision_is_refused`, `identity_guards_reject_silent_loss_and_reuse`.
4. **Migrations** : `v1_to_v2_keeps_data_and_leaves_a_v1_backup`, `failure_in_the_middle_of_a_migration_rolls_back` **avec arrêt de processus** (pas seulement une erreur injectée), `a_newer_schema_is_refused_for_writing_and_left_untouched`, `read_only_open_does_not_migrate`, et un test « restaurer la sauvegarde puis rouvrir avec l'ancien binaire en lecture seule » (spec §8).
5. **Base corrompue** : `a_garbled_database_is_reported_as_corrupt_not_opened` plus la commande de restauration et la réconciliation (DATA-033), tronquer la base à plusieurs offsets.
6. **Lecteur concurrent et cible occupée** : `concurrent_reader_never_sees_a_partial_file`, `replace_succeeds_while_a_reader_holds_the_target_open` (partage par défaut : succès), `replace_over_a_target_locked_without_share_delete_fails_cleanly_and_is_recoverable` (Windows, partage sans suppression : erreur typée `TargetBusy`, original intact, pas de temporaire, rejeu par `recover` après libération). À ajouter : le cas « cible verrouillée » avec un vrai traitement de texte sous Windows (manuel), et sous macOS/Linux la vérification que le remplacement réussit malgré un lecteur ouvert.
7. **Cas de plateforme** : cible en lecture seule, lien symbolique, chemin Unicode NFD/NFC, chemin proche de `MAX_PATH`, dossier sous Dropbox/OneDrive/iCloud (manuel).
8. **Taille** : texte de 128 Mio (`MAX_FILE`) dans la ligne de journal, mémoire et temps ; fixer un plafond.
9. **Budgets** : sauvegarde de référence (5 000 blocs, 264 Kio) sous 100 ms médian sur la machine de référence ; ouverture d'un projet de pièce complète sous 3 s (QA-013).
10. **Contrats de format** : refus d'une disposition plus récente, conservation des champs inconnus du manifeste, chemins hostiles (`../`, `C:`, noms réservés).

## 18. Questions ouvertes

1. **Coupure de courant** : la durabilité du `rename` sous Windows (vidage du dossier, `WRITE_THROUGH`) et sous macOS n'est pas démontrée (11.3). Si elle ne l'est pas, garder la dernière ligne de journal (état `applied`) jusqu'à la sauvegarde suivante permet de réparer X5, au prix d'une copie du texte de plus en base.
2. **Verrou d'instance** : deux instances sur le même paquet. Piste : verrou consultatif `File::try_lock` (std 1.89+, MSRV de l'espace de travail 1.95) sur `.lock`, que SQLite ne remplace pas pour le fichier texte.
3. **Plafond de taille du journal** : texte de 128 Mio dans une ligne SQLite, copie transitoire. Repli possible : au-delà d'un seuil, journaliser seulement les hash et exiger que le temporaire survive (retour à la lecture littérale de DATA-031, avec annulation quand il est tronqué).
4. **Paquet macOS** : déclarer `.storycraft` comme bundle (UTI) simplifie la distribution mais masque le contenu dans le Finder.
5. **Dossiers synchronisés** : détecter Dropbox/OneDrive/iCloud à l'ouverture et avertir ; détecter les fichiers « conflicted copy » à côté de `storycraft.sqlite`.
6. **Normalisation des noms** (NFC, repli de casse Unicode complet) et `MAX_PATH`.
7. **Un identifiant de bloc qui change de document** : interdit par `UNIQUE(block_id)` et la validation actuelle ; déplacer une scène entre épisodes demande un journal multi-documents (lié à ADR-004).
8. **Politique de rotation** (valeurs de la section 13) et plafonds d'assets : à calibrer sur des projets réels.
9. **Observateur de fichiers** pour DATA-032 (sinon seulement aux points listés en section 12).
10. **Épisodes (Q-010)** : un projet = une série avec un document par épisode est compatible avec `documents` ; non vérifié au-delà du schéma.
11. **`PRAGMA fullfsync`** et comportement de SQLite sur macOS : non testé.
12. **CI du spike** : non rattaché aux workflows (appartenant à SC-001) ; commande à ajouter : `cargo test --locked --manifest-path poc/project-spike/Cargo.toml`.

## 19. Conséquences

- **Amont ScriptCraft** : aucune modification. Le futur crate (`storycraft-project`, nom à confirmer en ADR) s'appuie sur l'écrivain de patch d'ADR-002 (`storycraft-fountain-src`), l'écriture complète `write` n'étant que le repli d'ADR-002, et lit les fichiers par le chemin d'ouverture d'ADR-002 sur octets bruts. Les points de plomberie amont à toucher sont ceux qu'ADR-002 §11 énumère ; cet ADR n'en ajoute pas. `io::write` reste le chemin du fichier standalone tant qu'ADR-002 n'est pas intégré.
- **Dépendances nouvelles** : `rusqlite` (bundled), `sha2`, `serde_json` (déjà dans l'espace de travail), `tempfile` en test. Build C requis pour `libsqlite3-sys`.
- **Compatibilité** : `format_version = 1` et `user_version` sont des contrats ; tout changement incompatible suit la règle de 07-DECISIONS §4.
- **Coût** : la sauvegarde d'un projet enrichi passe de « un `rename` » à deux transactions SQLite et deux `fsync` (50 à 70 ms mesurés pour 5 000 blocs) ; le texte est temporairement dupliqué en base pendant une sauvegarde.
- **Annulation de la décision** : si la durabilité du `rename` sous Windows se révèle non garantissable, ou si la copie du texte en base pose problème sur de très gros fichiers, le repli est documenté (question 3) sans changer le format du dossier.

## 20. Annexe : exécuter le spike

```sh
cargo test --locked --manifest-path poc/project-spike/Cargo.toml        # 36 tests
cargo run --release --manifest-path poc/project-spike/Cargo.toml --example bench   # latence de sauvegarde
cargo run --release --manifest-path poc/project-spike/Cargo.toml --example prim    # coût des primitives
```

Fichiers : `src/save.rs` (protocole, recovery, garde-fous), `src/fsutil.rs` (écriture durable), `src/schema.rs` (migrations), `src/project.rs` (ouverture, chemins), `src/manifest.rs`, `src/bin/spike-save.rs` (processus fils des tests de crash), `tests/crash_matrix.rs`, `tests/migration.rs`, `tests/package.rs`, `tests/atomic_write.rs`.

Mesures de latence (Windows 11, disque système, 30 sauvegardes par série, 5 000 blocs, 264 Kio ; machine bruitée, trois séries) : sauvegarde complète **53, 61 et 72 ms médian** (p95 79 à 89 ms) ; avec copie de l'ancien texte 57 à 65 ms ; SQLite seul avec les mêmes commits 18 à 19 ms (DELETE) et 10 ms (WAL). Coût des primitives (`--example prim`, médianes de 30) : écriture 0,4 à 0,5 ms, `fsync` du temporaire 1,8 à 3,0 ms, `std::fs::rename` 0,5 ms, vidage du dossier 1,2 à 2,9 ms. Une première version qui validait les identités hors transaction de lecture coûtait 351 ms : chaque requête en autocommit reprend le verrou du fichier (environ 30 µs sous Windows), ce qui est à retenir pour toute boucle de lectures dans le futur crate. `--example replace_variants` reproduit la comparaison de la section 10.3.

## 21. Amendement 1 (SC-034) : conservation des anciens textes du script

> **Statut : Proposé — en attente de décision humaine (H1–H3).** Date : 2026-11-29 · Tâche : SC-034 (première PR, SC-034a) · Exigences : UX-032, DATA-033, DATA-040, DATA-025 · Décision : D-017.
> **Additif :** `PRAGMA user_version` 2 → 3, `format_version` inchangé (1). Les sections 1 à 20 restent en vigueur et ne sont pas réécrites. Le code de la PR SC-034a implémente l'option A de H1 pour qu'elle soit relue ; il ne doit pas être fusionné avant la réponse de l'humain.

### 21.1 Constat

Le paquet conserve le **hash** des textes passés (`revisions.text_sha256`), jamais les textes. Seules existent les copies de `backups/texts/` : une au plus toutes les 10 minutes, non compressées, sans index ni étiquette, effaçables par contrat (section 7) et supprimées en silence par la rotation (section 13). UX-032 et DATA-033 exigent de comparer des versions et de restaurer : il faut un endroit où garder les anciens textes qui ne soit ni jetable ni partagé avec les médias.

### 21.2 Disposition

- Nouveau dossier **`versions/<2 premiers hex>/<sha256 complet>`**, sans extension, créé avec le paquet (et à la première écriture pour un paquet migré). Il n'est **ni sous `backups/`** (effaçable sans perte de l'oeuvre, section 7) **ni dans `assets/`** (même table et même sémantique que les médias des notes : un nettoyage « médias inutilisés » y supprimerait des versions).
- Contenu : les **octets exacts** du fichier enregistré (BOM, fins de ligne, encodage), compressés. En-tête de 4 octets : `SCV` puis un octet de méthode (`1` = deflate brut, niveau 6), puis le flux. Une autre méthode (delta, zstd) est un nouvel octet de méthode, pas un nouveau format.
- Nom = SHA-256 des octets **non compressés**, donc égal à `revisions.text_sha256` : une révision rejoint son texte sans clé supplémentaire, et deux textes identiques partagent un fichier.
- Écriture par la primitive des assets (`atomic_write`, dossiers créés durablement), extraite dans un module commun : le fichier est durable **avant** la ligne qui le nomme, donc un crash laisse au pire un fichier orphelin. La lecture vérifie l'en-tête, la taille inflatée (plafond du texte du journal, 128 Mio) et le hash : un fichier endommagé est une erreur, jamais d'autres octets.

### 21.3 Index

Migration v3, additive, une transaction, après la copie `VACUUM INTO` de la section 9.5. Table `script_versions` (`STRICT`) : `version_id` (jamais réutilisé), `doc_id`, `revision` (NULL pour un texte de session jamais enregistré), `kind` (`checkpoint`, `manual`, `before_ai`, `before_restore`, `external`), `label`, `pinned`, `text_sha256`, `text_size`, `codec` (`full-deflate`), `taken_at_ms`, `origin_json` (identifiants seulement, jamais de contenu), `text_kept`.

- Un index unique partiel garantit **un seul `checkpoint` par révision** : l'écriture dans la transaction B et la reconstruction sont rejouables sans doublon.
- Trois déclencheurs : toute colonne autre que `label`, `pinned` et `text_kept` est figée (modifier `text_sha256` est refusé, même avec la valeur d'origine) ; `DELETE` est refusé ; un insert qui entre en collision avec un `version_id` ou avec le `checkpoint` d'une révision existants est ignoré (`REPLACE` supprime la ligne en collision sans passer par le déclencheur de suppression). **Aucune ligne ne peut être supprimée dans cette version** ; la rétention est la décision H2, encore ouverte (21.5).
- Un hash lu dans une ligne n'atteint jamais un chemin sans être un SHA-256 hexadécimal minuscule, et un fichier plus gros que ce qu'un texte peut produire n'est pas lu en entier.
- `text_kept = 0` dit « texte retiré » : la ligne, sa révision, ses patchs et sa trace IA restent. Aucun code de cette PR ne passe `text_kept` à 0 ni ne supprime un fichier de `versions/`.
- Pas de colonne `encoding` : les octets exacts suffisent, et le décodage suit la règle du fichier vivant (ADR-002 section 7.5). Un ajout futur est une colonne additive.

### 21.4 Quand une version est prise

- **`checkpoint`** : à chaque sauvegarde qui **change le hash du texte**. Dans `complete()`, après le remplacement du fichier et **avant** la transaction B : le blob est écrit depuis le texte du journal ; la ligne est insérée **dans** la transaction B, avec la ligne `revisions`. La recovery rejoue donc l'écriture du blob (il est réécrit s'il manque ou s'il est abîmé) et ne peut ni oublier la ligne ni la doubler. Une sauvegarde qui ne change que des notes (X9, texte identique) avance la révision sans nouvelle version.
- **`manual`, `before_ai`, `before_restore`, `external`** : sur action, par `record_version`. Un `checkpoint` ne s'enregistre pas à la main.
- Jamais depuis l'autosave (hors du paquet, section 13), ni depuis un fichier lu sur le disque derrière notre dos : le texte vient du journal, que StoryCraft a écrit.
- Si l'écriture du blob échoue (disque plein, dossier occupé), la sauvegarde est déjà validée : l'erreur remonte, le journal reste et `recover` termine après réparation. Aucune version n'est perdue en silence.
- Les révisions saisies avant la migration n'ont pas de texte conservé : l'historique les liste sans pouvoir les comparer (« texte non conservé »).

### 21.5 Rétention : question ouverte (H2)

**Rien n'est supprimé, ni éclairci, ni plafonné par cette PR.** La décision revient à l'humain :

| Option | Effet | Mesure (200 versions, 120 pages) |
| --- | --- | --- |
| A. Jamais automatiquement ; l'auteur élague à la main ; avertissement vers 200 Mo | tout est gardé | 90 à 115 Mo par an à 3 sauvegardes par jour |
| B. Éclaircir les versions automatiques (20 dernières, une par jour pendant 30 jours, une par semaine) ; `manual` et `before_restore` épinglées ; plan montré avant exécution ; interrupteur « tout conserver » | l'historique de ce qui a compté reste, le bruit part | environ 50 versions gardées sur 200 : 4,4 Mo ; 9 à 11 Mo par an |
| C. Plafond de taille, plus anciennes automatiques d'abord | disque prévisible | le plafond peut manger une version voulue |

L'étude recommande B ; aucune option n'est retenue ici. Contraintes valables pour toute option : le plan est calculé par une fonction pure et montré avant exécution ; un fichier partagé par plusieurs lignes ne s'efface que si aucune autre ligne ne le désigne ; les lignes `revisions` ne sont jamais supprimées.

### 21.6 Compatibilité et réparation

- Un binaire de schéma 2 reçoit `NewerSchema` : il ne peut pas écrire, ouvre en lecture seule, ne peut ni supprimer une ligne ou un fichier, ni créer un trou dans l'historique puisqu'il ne peut pas sauvegarder (test `a_build_that_only_knows_schema_2_keeps_a_v3_package_read_only`). Refuser l'écriture est la seule voie : une migration sans incrément laisserait un ancien binaire enregistrer des textes sans version.
- Restaurer une copie `backups/db` d'avant la migration restaure aussi `revisions` d'avant : les blobs plus récents deviennent des orphelins inoffensifs. `rebuild_versions_index` recrée les `checkpoint` depuis `revisions` et les noms de fichiers quand l'index seul a disparu ; étiquettes, épingles et versions non `checkpoint` ne sont pas récupérables.
- `verify_versions` relit chaque texte gardé et signale un fichier manquant, illisible ou dont le hash ne correspond pas à son nom (comme `verify_assets`). Les orphelins ne sont jamais supprimés automatiquement.

### 21.7 Confidentialité : question ouverte (H3)

`versions/` contient des passages supprimés et des notes `[[ ]]`. Cette PR n'exporte rien et ne lit `versions/` pour aucun autre module ; les garde-fous des PR suivantes (commandes `version.*` réservées à l'humain, aucune entrée du contexte IA, exports Fountain, PDF et FDX limités au script vivant) restent à prouver. Reste à décider si les anciens textes quittent le projet : **A** (proposée par l'étude) exclus de « Exporter projet complet » sauf case cochée, toujours présents dans une copie de dossier ; **B** toujours inclus ; **C** jamais exportés. Pas urgent (archive en S2, DATA-014) mais la phrase est écrite ici pour que l'humain la confirme.

### 21.8 Reconnaissance

`Snapshot` (DATA-040) = version `manual` ; `Draft` = texte courant du paquet ; `ReleasedVersion` reste S3.

### 21.9 Coûts mesurés et alternatives (H1)

Windows 11, un disque local, une machine ; corpus synthétique de 120 pages (47 scènes, 5 219 paragraphes, 266 Ko), 200 versions ; codec `flate2` (Rust).

| | Léger (12 paragraphes modifiés par version) | Lourd (80) |
| --- | --- | --- |
| Texte brut, 200 versions | 54,4 Mo | 67,1 Mo |
| Deflate niveau 6 (retenu) | **18,5 Mo** (92 Ko en moyenne) | **23,4 Mo** (117 Ko) |
| Deflate niveau 1 | 28,6 Mo (143 Ko) | 36,0 Mo (180 Ko) |

Écriture d'une version (hash, deflate, `fsync`, ligne) : 17,6 ms médian au niveau 6, 11,7 ms au niveau 1. **Sauvegarde du document de référence** (5 000 blocs, 336 Ko, peu compressible) : de 20 ms à 27 ms médian en release, sous le budget de 100 ms de la section 17.9 ; le niveau 6 est donc gardé.

Alternatives, retenues ou écartées **sous réserve de la réponse à H1** : **B**, deltas par paragraphe, environ 70 fois plus petit (0,25 à 0,91 Mo), mais magasin de paragraphes à compter et collecter, manifestes, points de reprise et reconstruction à chaque restauration (la colonne `codec` laisse la porte ouverte) ; **C**, blobs dans SQLite, même taille dans la base mais copiés sept fois par les instantanés quotidiens (124 à 158 Mo) et plus lents à `quick_check`, seul avantage l'atomicité avec la transaction B.

### 21.10 Tests probants

`a_saved_text_can_be_read_back_byte_for_byte_after_the_file_changed`, `identical_text_saves_share_one_blob_and_two_rows`, les dix points de la matrice de crash (`crash_matrix`) étendus à la présence du blob et de la ligne, `recovery_writes_the_blob_a_crash_took_and_is_idempotent`, `recovery_rewrites_a_missing_or_damaged_blob_it_finds_on_replay`, `a_failed_blob_write_leaves_a_save_that_recovery_completes_without_losing_the_version`, `packages_from_schema_1_and_2_migrate_to_3_and_keep_their_data_and_a_backup`, `a_migration_to_schema_3_that_fails_after_any_statement_rolls_back_completely`, `a_build_that_only_knows_schema_2_keeps_a_v3_package_read_only`, `a_version_row_cannot_be_deleted_or_re_pointed`, `verify_versions_reports_missing_corrupt_and_swapped_blobs`, `restoring_a_v2_snapshot_rebuilds_the_index_from_blob_names`. La fonction de plan d'éclaircissement et son test (`thinning_keeps_pinned_the_newest_and_one_per_day`) attendent la réponse à H2.

### 21.11 Questions ouvertes

1. **H1** : accepter cet amendement, et avec quelle option de stockage (A implémentée, B ou C section 21.9).
2. **H2** : le logiciel peut-il un jour supprimer un ancien texte, et selon quelle option (21.5).
3. **H3** : les anciens textes quittent-ils le projet à l'export (21.7).
4. Retirer `backups/texts/` quand les versions existent (ils en dupliquent les points de reprise, 9,9 Mo par document au plus) : à instruire après acceptation.
5. Inscrire dans l'historique les copies `backups/external/`, `diverged/` et `pristine/` (type `external`) : hors de cette PR.
