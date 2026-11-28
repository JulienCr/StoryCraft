# 02 — Domaine, persistance et intégrité des œuvres

> [Index](README.md) · Dépendance : [architecture](05-ARCHITECTURE.md) · [critères de tests](06-DELIVERY-QUALITY.md)

## 1. Principes de modélisation

**DATA-001 — MUST S0.** Le **texte** et la **structure narrative** sont distingués des métadonnées : Fountain porte le texte ouvert, les informations durables enrichies sont dans un projet StoryCraft local. Aucune exportation d'un simple `.fountain` ne doit prétendre embarquer une bible complète.

**DATA-002 — MUST S0.** Chaque scène, bloc, personnage, lieu, note, fait canonique, version, couche de production et proposition dispose d'un **identifiant persistant** non lié à l'indice du paragraphe. Un index `usize` ou un numéro imprimé de scène est un localisateur de session, pas une identité.

**DATA-003 — MUST S0.** Toute opération métier (édition, split, merge, suppression, déplacement, changement d'alias) met à jour les références, ou laisse une référence **explicitement orpheline ou ambiguë**. Jamais de rattachement silencieux à une autre scène.

**DATA-004 — MUST S1.** L'œuvre et ses données auxiliaires restent utilisables sans serveur, sans compte ni fournisseur IA. Les données locales sont sous contrôle de l'utilisateur.

**DATA-005 — MUST S1.** Différencier **fait confirmé**, **hypothèse**, **information extraite mais à vérifier**, **proposition IA** et **information obsolète**. Aucune hypothèse ne passe dans le canon sur simple suggestion du modèle.

## 2. Hiérarchie du projet

```mermaid
erDiagram
    PROJECT ||--o{ WORK : contains
    WORK ||--o{ SCRIPT_DOCUMENT : owns
    WORK ||--o{ STORY_BIBLE : owns
    SCRIPT_DOCUMENT ||--o{ SCENE : contains
    SCENE ||--o{ SCRIPT_BLOCK : contains
    STORY_BIBLE ||--o{ CHARACTER : contains
    STORY_BIBLE ||--o{ LOCATION : contains
    STORY_BIBLE ||--o{ FACT : contains
    CHARACTER ||--o{ CHARACTER_ALIAS : has
    SCENE ||--o{ SCENE_PARTICIPATION : involves
    CHARACTER ||--o{ SCENE_PARTICIPATION : appears_in
    SCENE ||--o{ ANNOTATION : references
    SCRIPT_DOCUMENT ||--o{ DRAFT : versions
    DRAFT ||--o{ REVISION : records
    WORK ||--o{ STAGING : interpreted_by
    STAGING ||--o{ PRODUCTION_NOTE : contains
    WORK ||--o{ AI_PROPOSAL : suggests
```

### Entités fonctionnelles

| Entité | Champs métier clés | Contraintes |
| --- | --- | --- |
| `Project` | `id`, nom, propriétaire local, schéma, langue, actifs, œuvres | Conteneur local portable |
| `Work` | `id`, type `play\|film\|series`, titre, logline, synopsis, statut | Une série référence saisons et épisodes |
| `ScriptDocument` | `id`, `work_id`, chemin Fountain, hash du contenu, format, profil de page | Un fichier texte par document/épisode |
| `Scene` | `id`, `document_id`, position actuelle, en-tête, synopsis, ordre narratif | ID stable malgré renumérotation et déplacements |
| `ScriptBlock` | `id`, `scene_id`, type, texte, ordre, plage, empreintes | Identifiant opaque porté par `Para` (D-014) ; compatibilité prouvée par SC-004a (PR #20) |
| `Character` | `id`, nom de référence, alias, description, objectifs, voix, arcs, statut | Les fusions sont explicites et réversibles |
| `Location` | `id`, type, intérieur/extérieur, nom, alias, carte, décor | Lieu narratif ≠ décor de production |
| `Fact` | sujet, prédicat, valeur, temporalité, source, confiance, statut canonique | Trace de provenance obligatoire |
| `TimelineEvent` | temps diégétique, ordre connu/incertain, participants, scène source | Ordre de récit ≠ chronologie |
| `Relation` | source/target, nature, fenêtre temporelle, état, provenance | Peut changer au cours de l'œuvre |
| `Annotation` | `id`, `target`, couche, texte, médias, auteur, état, ancre | Contrôle d'orphelins et ambiguïtés |
| `Staging` / `Production` | version d'œuvre de référence, équipe, notes, ressources, plans | Plusieurs mises en scène par œuvre |
| `AIProposal` | type, contexte, modèle, snapshot base, patch suggéré, décision | Ne modifie jamais directement le canon |
| `Revision` | base/version cible, auteur, opération, horodatage, diff, origine | Undo, audit, impacts et récupération |

**DATA-006 — MUST S1.** Une `Series` peut contenir des saisons/épisodes et une bible partagée ; des fiches propres à un épisode peuvent **surcharger** sans effacer l'état de la bible de série. Profil de série approfondi à S2.

**DATA-007 — MUST S1.** Les personnages possèdent des alias indépendants de leur nom affiché ; renommer un personnage demande un aperçu des occurrences, y compris faux positifs. Fusionner deux personnages ne doit pas perdre les références ou notes.

## 3. Format du projet local

**Format cible proposé (à éprouver S0) : dossier versionné**, portable et ouvrable depuis le Finder/Explorer. Le nom de l'extension du répertoire et les choix de sérialisation sont définis par StoryCraft, sans modifier la grammaire Fountain publique.

```text
MonProjet.storycraft/
├── project.json                  # schema version, project/work IDs, profile
├── scripts/
│   ├── piece.fountain            # readable, portable canonical script
│   └── episode-s01e01.fountain   # optional additional script
├── storycraft.sqlite             # identity, bible, annotations, revisions index
├── assets/
│   ├── ab/ab34...                # content-addressed imported media
│   └── ...
├── exports/                      # optional generated outputs, not canonical
└── backups/                      # recovery snapshots, managed with retention
```

**DATA-010 — MUST S1.** Tout fichier Fountain est également ouvrable en standalone : **ouvrir un `.fountain` ne crée pas de métadonnées invisibles dans un dossier tiers sans en informer l'utilisateur**. L'action « Créer un projet enrichi » propose un dossier `.storycraft` et migration explicite.

**DATA-011 — MUST S1.** Le dossier est copiable sans application ni cloud : les références internes utilisent des chemins relatifs ou des identifiants de média, jamais une dépendance à un chemin absolu de la machine de l'auteur.

**DATA-012 — MUST S1.** Les assets importés sont copiés avec checksum (SHA-256), taille, MIME détecté, provenance facultative et limites ; aucune URI externe n'est requise pour afficher les médias locaux.

**DATA-013 — MUST S1.** SQLite indexe les métadonnées, avec versions de schéma et migrations testées. Une migration est **transactionnelle**, précédée d'une sauvegarde récupérable ; ne pas ouvrir une version plus récente en écriture sans avertissement.

**DATA-014 — SHOULD S2.** Un export d'archive StoryCraft portable (ZIP avec manifeste / checksums / version de schéma) permet le transfert intégral. La simple commande « Exporter Fountain » n'exporte **que** le scénario ; cette distinction est visible dans l'UI.

### Frontières du canon

- **Texte** : `scripts/*.fountain` = texte éditable hors StoryCraft ; importer/écrire n'implique jamais « reformatage total » sans consentement.
- **Faits, notes, couches, IDs** : `storycraft.sqlite` = modèle enrichi canonique, exportable en JSON versionné, indépendant d'un fournisseur.
- **Scènes** : vue dérivée du texte avec **identité** maintenue dans la base et liée au document, pas « unique propriété de l'AST amont ».
- **Cache de rendu, embeddings ou index de recherche** : reconstructibles, non canoniques et effaçables sans perdre l'œuvre.

## 4. Identités, ancres et édition externe

Le code ScriptCraft importé emploie des positions `Pos { para, off }` et des scènes `Scene { para, end, index, ... }`. Ces valeurs **changent** après réorganisation. Les IDs StoryCraft doivent être persistés séparément et réconciliés lors des changements.

**DATA-020 — MUST S0.** `SceneId` et `BlockId` sont opaques, stables, générés au moment de l'import ou de la création, et jamais réutilisés après suppression. Un `scene_number = 12A` imprimé n'est pas un identifiant.

**DATA-021 — MUST S0.** Les commandes **connues de l'éditeur** préservent et transforment les identités atomiquement : `insert_text`, `split_block`, `join_blocks`, `move_scene`, `duplicate_scene`, `delete_scene`, `undo`, `redo`.

**DATA-022 — MUST S0.** En édition externe, réconcilier par étapes : (a) correspondances explicites persistées, (b) correspondance exacte non ambiguë, (c) signatures/contextes voisins avec **score et seuil conservateurs** sur contenu et structure, (d) ambiguïté soumise à revue. Ne pas faire une correspondance uniquement sur le texte de l'en-tête, potentiellement répété.

**DATA-023 — MUST S1.** Une ancre de sélection stocke au minimum : `document_id`, `block_id`, `start/end` en unités UTF-8, la citation, son hash, préfixe/suffixe de contexte ; l'état `resolved\|ambiguous\|orphaned` est **calculé**, jamais stocké (ADR-004). Les décalages ne sont jamais manipulés hors frontières de caractères Unicode.

**DATA-023a — MUST S1 (amendement SC-015a).** Une ancre de bloc ou de sélection **ne stocke pas** `scene_id` : la scène se lit dans le bloc au moment d'afficher. Raison : le panneau « Liens à vérifier » liste les lignes qui portent l'identifiant de scène d'un bloc ambigu ; un `scene_id` sur chaque note de bloc ferait « porter un lien » à tout bloc voisin ambigu. Seule une ancre de scène stocke `scene_id`. Les offsets ne sont qu'un indice : un passage se retrouve par sa citation **dans son propre bloc** (jamais dans un autre), le contexte départage les copies, une égalité reste `ambiguous`, une citation absente laisse la note sur son bloc, signalée « passage perdu ». Le transport par une commande connue (renommage) est un patch de l'action ; celui de la frappe est dérivé.

**DATA-024 — MUST S1.** Une note orpheline reste **visible et réparable** dans un panneau « Liens à vérifier » ; elle n'est pas détruite et n'est pas affectée automatiquement à un autre personnage/scène.

**DATA-025 — MUST S1.** La suppression d'une scène est une opération destructive confirmable avec liste d'impacts ; un historique permet récupération selon politique de rétention. Une duplication produit de **nouveaux IDs**, sauf références explicites à des objets canoniques partagés (personnages).

```mermaid
stateDiagram-v2
    [*] --> Resolved: création / import
    Resolved --> Resolved: edit suivi par commande
    Resolved --> Ambiguous: édition externe non résolue
    Resolved --> Orphaned: cible supprimée
    Ambiguous --> Resolved: rapprochement confirmé
    Ambiguous --> Orphaned: aucune cible retrouvée
    Orphaned --> Resolved: réparation manuelle
```

## 5. Sauvegarde, recovery et cohérence multi-fichiers

**DATA-030 — MUST S0.** Les écritures Fountain utilisent fichier temporaire, validation de contenu, `fsync` approprié et remplacement atomique sur le système de fichiers lorsque possible. Ne jamais tronquer l'original avant succès du remplacement.

**DATA-031 — MUST S0.** Une modification du texte + de l'identité produit un **checkpoint logique corrélé** (révision, hash de texte avant/après et transaction SQLite). Une interruption entre l'écriture Fountain et la transaction SQLite doit pouvoir être diagnostiquée et réparée via journal et sauvegarde. Un simple `rename` du fichier + un `COMMIT` SQLite ne sont **pas** une transaction atomique globale.

**DATA-032 — MUST S1.** Changement externe du fichier détecté par hash et mtime ; avant tout écrasement, afficher un diff / trois choix : importer, conserver local avec copie de sécurité, ou comparer/fusionner. **Jamais « last writer wins » silencieux.**

**DATA-033 — MUST S1.** Autosave local, historique de versions et sauvegardes avec rotation configurable ; crash recovery au prochain lancement ; restauration testée sur arrêt brutal et base corrompue.

**DATA-034 — MUST S1.** Import/export FDX/PDF et Fountain indiquent **ce qui est converti ou perdu**. Un `Boneyard` non pris en charge, un tag de production ou une variante ne doivent pas disparaître d'un projet sans avertissement et copie récupérable. Une écriture totale « parse puis serialize » sans delta source n'est pas un sauvegardeur lossless.

### Exigence de fidélité

Deux tests distincts : **fidélité sémantique** (scènes/types/styling) et **fidélité textuelle** (source préservée lorsque non modifiée). Nous privilégions des **patchs minimaux** sur le texte d'origine pour éviter de régénérer les segments non touchés ; étudier un CST lossless si pertinent, sans le supposer résolu.

## 6. Versions et cohérence dramaturgique

**DATA-040 — MUST S1.** Brouillons `Draft` (travail), `Snapshot` (état figé), `ReleasedVersion` (remise aux partenaires) distincts. Les notes de production référencent la version de l'œuvre concernée.

**DATA-041 — MUST S2.** Le modèle de canon contient la provenance `manual\|extracted\|ai_suggested\|imported`, la source et sa version, la confiance le cas échéant et le statut. Lors d'une contradiction, afficher les **deux sources** et demander arbitrage.

**DATA-042 — SHOULD S3.** La couche production détecte changements pouvant affecter casting, accessoires, lumière, décor, durée, lieux ou répétitions, sans remplacer automatiquement les données validées en production.

## 7. Exemples de schémas contractuels

Les noms exacts des colonnes Rust/SQLite sont **proposés**, à confirmer par ADR. La sémantique et les invariants ci-dessus sont normatifs.

```json
{
  "sceneId": "01JEXAMPLE_SCENE_ID",
  "documentId": "01JEXAMPLE_DOCUMENT_ID",
  "anchor": {
    "blockId": "01JEXAMPLE_BLOCK_ID",
    "startByte": 12,
    "endByte": 27,
    "textHash": "sha256:...",
    "prefix": "CLARA\n",
    "suffix": "\nMARC",
    "status": "resolved"
  },
  "linkedCharacterIds": ["01JEXAMPLE_CHARACTER_ID"],
  "layer": "editorial"
}
```

Les identifiants d'exemple ne sont pas des valeurs réelles. Limites de taille, champs obligatoires et format UUID/ULID seront arrêtés en ADR après essais des migrations et du moteur de diff.

## 8. Tests d'intégrité indispensables

- Déplacer, scinder, fusionner et dupliquer des scènes **sans perdre les liens** de bible/notes.
- Modifier du texte accentué et emoji, comparer les décalages byte vs grapheme.
- Importer deux scènes de même titre / même dialogue, forcer une ambiguïté et vérifier le refus de réassignation.
- Modifier Fountain avec un éditeur tiers puis recharger ; conserver les fragments non interprétés.
- Simuler crash entre sauvegarde du texte et commit SQLite ; récupérer sans altérer l'original.
- Réimporter un vieux projet après migration, puis restaurer la sauvegarde et revenir à l'ancien binaire en lecture seule.
- Exporter seulement Fountain : présenter un inventaire clair des couches non incluses ; offrir « Exporter projet complet ».

**Critère de sortie S0 :** aucun ID silencieusement réassigné, aucune perte silencieuse de commentaire/annotation et aucune corruption de fichier dans les tests de panne ciblés.
