# Maintenir StoryCraft à jour avec ScriptCraft upstream

> **Guide opératoire — 27 novembre 2026.** Source : [NoJuanNobody/scriptcraft](https://github.com/NoJuanNobody/scriptcraft). Notre dépôt StoryCraft privé a **importé le code en conservant le merge Git d'ascendance**. Il ne s'agit pas d'un fork GitHub, mais **Git peut merger les évolutions amont**.

## 1. État de départ connu

- Dépôt d'origine : `https://github.com/NoJuanNobody/scriptcraft.git`.
- SHA source importé : `fce1d3c57a1964742d989d6488df638fc97f089d`.
- Commit d'ascendance avec **deux parents** : `d6b4edcd773ab019e8462848e418da9d7523645e`.
- Source importée dans l'arbre : `crates/`, `apps/`, `Cargo.toml`, `Cargo.lock`, `docs/`.
- Original README conservé comme `UPSTREAM-SCRIPTCRAFT.md` ; README de StoryCraft conservé comme `README.md`.
- Roadmap de ScriptCraft importée puis archivée dans [`upstream/scriptcraft/ROADMAP.md`](../upstream/scriptcraft/ROADMAP.md) ; **`ROADMAP.md` à la racine pilote exclusivement StoryCraft**.
- Workflows du fournisseur initial déplacés en `upstream/scriptcraft/github/workflows/` ; les nôtres dans `.github/workflows/`.
- `AGENTS.md` et `CLAUDE.md` d'origine archivés sous `upstream/scriptcraft/`.
- Copyright/licences de ScriptCraft, `NOTICE`, `ATTRIBUTION.md`, notices de polices **à conserver**.

**Le remote upstream n'est pas configuré automatiquement** chez chaque cloneur : il faut l'ajouter localement.

## 2. Mise à jour recommandée

Toujours sur une **branche dédiée**, jamais directement sur `main`. Vérifier l'état de travail local.

```bash
git clone git@github.com:JulienCr/StoryCraft.git
cd StoryCraft

git remote add scriptcraft-upstream https://github.com/NoJuanNobody/scriptcraft.git
git fetch scriptcraft-upstream --tags

git switch main
git pull --ff-only origin main
git switch -c maintenance/scriptcraft-upstream-YYYYMMDD

# Review first: inspect changes from the last imported upstream version.
git log --oneline fce1d3c57a1964742d989d6488df638fc97f089d..scriptcraft-upstream/main

# Merge without a premature commit, inspect and resolve conflicts.
git merge --no-commit --no-ff scriptcraft-upstream/main
```

Un merge peut produire des conflits — c'est normal. Les résoudre **fichier par fichier**, sans choisir aveuglément `ours` ou `theirs` sur tout le dépôt.

### Pièges propres à notre import

1. **`README.md` upstream** ne doit pas remplacer le README StoryCraft. Reporter manuellement les nouveautés utiles dans `UPSTREAM-SCRIPTCRAFT.md` ; conserver `README.md` pour notre produit.
2. **`.github/workflows/` upstream** peut être réintroduit par un merge ! Quarantaine/revue avant commit ; ne pas activer automatiquement de nouveaux workflows ni de secrets.
3. **`AGENTS.md`, `CLAUDE.md` et `.claude/` upstream** peuvent arriver dans notre racine : inspecter et maintenir les copies de référence sous `upstream/scriptcraft/` si besoin, sans accepter des instructions non revues.
4. **`docs/`** contient nos propres docs et ceux de l'amont ; contrôler les chemins/collisions et éviter d'effacer `docs/spec/`, `docs/studies/` ou `docs/references/`.
5. **`Cargo.toml`, `Cargo.lock`** : comparer dépendances, toolchain, version egui et modifications des crates StoryCraft avant tout update.
6. **Licences et assets** : conserver les notices de chaque provenance et les attributions de polices.

### Révision technique obligatoire

```bash
git status --short
git diff --cached --name-status
git diff --cached -- .github/workflows Cargo.toml Cargo.lock README.md

# Resolve conflicts, then run:
cargo test --locked -p scriptcraft-doc -p scriptcraft-fountain -p scriptcraft-layout
cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml

# Run the wider upstream suite if toolchain and platform permit:
cargo xtask ci

git add -A
git commit
git push -u origin maintenance/scriptcraft-upstream-YYYYMMDD
```

Ouvrir une PR GitHub vers `main`, vérifier CI, licences et changements de comportements. La revue doit signaler les conflits documentaires, les changements de format, la compatibilité API et la nécessité éventuelle de migrations de projet.

**Important :** `cargo test --locked` doit être exécuté avec un `Cargo.lock` validé. Si la mise à jour impose de changer des dépendances, régénérer le lockfile **explicitement**, relire le diff, puis tester sans masquer les mises à jour.

## 3. Comment limiter les conflits dans notre architecture

- Préférer de nouvelles crates / modules `storycraft-*` pour bible, identités, agents et projets.
- Exposer des adaptateurs / événements au lieu de disperser des champs StoryCraft dans toutes les structures `scriptcraft-doc`.
- Toute modification du code upstream doit comporter test, justification, ID de besoin, éventuellement un issue ou PR amont si la correction est générique.
- Conserver les noms `scriptcraft-*` tant que la synchronisation amont est plus utile que le rebranding interne.
- Ne pas rebaser ou écraser l'historique d'import sans raison majeure ; éviter les `push --force` sur branches partagées.

## 3 bis. Écarts locaux dans le code amont

Ajouts **purement additifs**, à rejouer si un merge amont les écrase (chacun est couvert par un test) :

- `crates/fdx` : `parse_noted` et `report.rs` (SC-017b). `parse` reste la même lecture, rapport écarté (test `parse_is_the_same_read_with_the_report_dropped` et relecture figée d'un fichier étranger). Crochets dans `lib.rs` : recensement des éléments, styles de runs ignorés, types de paragraphes, notes non ancrées, entités, profondeur.
- `crates/import` : notes typées (`Note`, `Level`, `Imported::items`) en plus des phrases ; lecture PDF des dispositions de théâtre `inline` et `stacked` (`pdf/theatre.rs`, issue #97).

## 4. Automatisation de veille éventuelle

Une tâche planifiée future peut **comparer les SHAs et ouvrir une issue/PR d'audit**, mais ne doit pas merger automatiquement un upstream non revu. Les changements d'actions GitHub et d'outils agent sont particulièrement sensibles.

## 5. Compatibilité et licence

ScriptCraft est publié sous **MIT OR Apache-2.0**. L'import est une dérivation licite sous réserve de conserver les conditions de licence et notices requises. Une évolution de la politique de distribution de StoryCraft exigera une revue des licences et assets de dépendances, pas seulement de la licence du dépôt amont.

**Référence produit :** [spécification](spec/README.md) · [architecture](spec/05-ARCHITECTURE.md).
