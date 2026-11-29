# storycraft-project : le paquet de projet `.storycraft`

Couche de stockage du dossier `<Nom>.storycraft/` (ADR-003) et moitié « stockage » d'ADR-004. Aucune dépendance vers
le moteur, le modèle de script ou l'interface : les lignes d'identité et les patchs sont des données (ids opaques,
empreintes préfixées par l'algorithme). Le branchement sur `storycraft-identity` et sur `Session` est le travail de SC-009c.

```text
MonProjet.storycraft/
  project.json            manifeste (version de disposition, project_id, documents + hash indicatifs)
  scripts/*.fountain      texte canonique, octets exacts
  storycraft.sqlite       identité, journal de sauvegarde, révisions, side store, assets (journal_mode=DELETE)
  assets/<2 hex>/<sha256> contenu adressé, sans extension
  versions/<2 hex>/<sha256> chaque texte enregistré, compressé (schéma v3, jamais sous backups/)
  backups/{texts,db,pristine}/   rotation sauf `pristine/` et les copies d'avant migration
  exports/
```

## Cycle d'utilisation

1. `Project::create` ou `Project::open` (refuse un schéma plus récent ; migre avec copie `VACUUM INTO` préalable).
2. **`Project::recover`** avant toute écriture : `save`, `register_document`, `import_asset`… renvoient
   `RecoveryRequired` tant qu'il n'a pas rendu la main. Issues : terminé, rejoué, divergent.
3. `Project::save(doc, base_revision, &SaveRequest, &SaveOptions)` : journal (texte complet, lignes d'identité,
   `side_json = { patches, derived }`) validé, écriture durable via `storycraft-fs`, puis transaction B (garde
   `revision = base`) qui applique identité, patchs compare-and-set et valeurs dérivées, écrit la révision et efface le journal.

## Règles que le stockage fait respecter

- Ids opaques, comparables par octets, 64 caractères au plus, sûrs comme nom de dossier.
- Un id retiré ne revient que par un événement `Revived` dont l'empreinte égale `last_fingerprint` du tombstone, et
  le bloc revient dans la même sauvegarde avec cette empreinte. Un bloc ne change jamais de document.
- Un patch ne vise qu'une table `Author`, une valeur dérivée qu'une table `Derived`. Un patch dont la ligne n'est ni
  l'avant ni l'après est un conflit : rien ne bouge.
- Plafonds (`Limits`) vérifiés avant d'écrire le journal. Valeurs initiales non mesurées.

## Schéma v2 (SC-013a, SC-005b)

Migration additive : `block_map.signature` (texte opaque, `NULL` pour les lignes d'avant), cinq tables de bible
déclarées `Author` (`bible_*`, lignes JSON dans `side_rows`, voir le crate `storycraft-bible`) et quatre index
d'expression sur les champs JSON relationnels. `Project::side_rows_by` lit par ces index. Un binaire qui ne connaît
que v1 ouvre un paquet v2 en lecture seule.

## Schéma v3 (SC-034a, amendement 1 d'ADR-003, en attente de décision humaine)

Migration additive : la table `script_versions` indexe les textes gardés dans `versions/`. Chaque sauvegarde qui change
le texte écrit son blob avant la transaction B (donc rejouable par `recover`) et sa ligne `checkpoint` dans B ;
`record_version`, `set_version_label`, `read_version_text`, `verify_versions` et `rebuild_versions_index` complètent
l'API. Aucune ligne ni aucun fichier n'est supprimé automatiquement (D-019) : seul l'élagage manuel de SC-034c retirera des textes. Un binaire qui ne connaît
que v2 ouvre un paquet v3 en lecture seule.

## Tests

```sh
cargo test --locked -p storycraft-project
```

La fonctionnalité `fault-injection` (activée par la dev-dependency du crate lui-même) ajoute `Project::inject_fault`
et le binaire `storycraft-project-crash`, processus fils des tests de crash (`abort()` réel).
