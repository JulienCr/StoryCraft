# storycraft-fs : écriture durable et copies pristine

Deux primitives de fichier, sans dépendance vers le modèle de script.

- `atomic_write(path, bytes)` : fichier temporaire frère (`<nom>.<pid>-<n>.sc-tmp`), `sync_all`, `std::fs::rename`
  (quatre nouvelles tentatives si la cible est occupée), puis synchronisation du dossier (Unix : `fsync` du dossier ;
  Windows : `FlushFileBuffers` sur un handle de dossier ; un refus du système de fichiers n'invalide pas un remplacement déjà fait). L'original n'est jamais tronqué : une coupure laisse l'ancien
  ou le nouveau contenu. Erreurs typées : `TargetBusy` (Windows, cible tenue sans partage de suppression), `ReadOnly`,
  `Io`. Conception de l'ADR-003 section 10.3 ; les `fsync` ne sont pas vérifiés par une coupure de courant (ADR-003 11.3).
- `PristineStore` : copie de l'original d'un fichier avant un enregistrement avec perte (ADR-002 7.3), sous
  `<racine>/<sha256 du chemin canonique>/original.fountain` avec `origin.json` (chemin d'origine). Nom stable, jamais
  remplacé : une seconde écriture avec perte capturerait un fichier déjà normalisé. `keep_external` garde la version d'un
  tiers avant de l'écraser (`external-<hash>.fountain`). `list` et `discard` pour la retrouver et la supprimer.

La fonctionnalité `fault-injection` ajoute `fault::crash_after(Stage)` : la prochaine écriture du fil s'arrête après
l'étape choisie en laissant son temporaire, comme un processus tué. Elle sert aux tests de coupure du moteur.

```sh
cargo test --locked -p storycraft-fs
```

Limites : un `.sc-tmp` laissé par un crash n'est pas encore nettoyé à l'enregistrement suivant ; lien symbolique, ACL et
droits d'exécution : voir ADR-003 section 10.3 (SC-009).
