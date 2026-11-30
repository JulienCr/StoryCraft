# 07 — Décisions, hypothèses ouvertes et gestion de la spec

> [Index](README.md) · [Architecture](05-ARCHITECTURE.md) · [Jalons](06-DELIVERY-QUALITY.md)

## 1. Décisions déjà prises

| ID | Décision | Justification | État |
| --- | --- | --- | --- |
| **D-001** | StoryCraft = studio auteur natif Rust/egui, **sans Electron** | Performance, faible empreinte, contrôle local | Retenue |
| **D-002** | Partir du **code ScriptCraft importé dans `main` avec historique Git** | L'éditeur/pagination existent déjà et sont testés en CI | **Implémentée pour le socle** |
| **D-003** | Fountain = format ouvert du **texte** ; métadonnées riches séparées | Interopérabilité, pas de verrou propriétaire | Retenue |
| **D-004** | SQLite + assets + manifest pour le **projet enrichi** | Liens durables, recherche, notes, versions | Orientation à valider par POC |
| **D-005** | Identité persistante de scènes et blocs séparée de leur position | Réordonnancement, bible, notes et IA fiables | Invariant retenu |
| **D-006** | IA **facultative** et toujours revue via diff | Confiance auteur, confidentialité et undo | Retenue |
| **D-007** | **Bibliothèque dramaturgique originale** inspirée de différentes écoles | Souplesse d'analyse et respect des droits | Retenue |
| **D-008** | Théâtre, cinéma, séries = profils sur cœur commun | Éviter des produits et modèles incohérents | Retenue |
| **D-009** | Distinction texte / éditorial / mise en scène / production | Plusieurs interprétations de la même œuvre | Retenue |
| **D-010** | `theatre-reader` reste indépendant et interopérable | Réutiliser son moteur TTS et son lecteur | Retenue |
| **D-011** | `craft-libs` s'intègre de façon **sélective** | Décalage egui, risques de duplication | Retenue |
| **D-012** | Pas de rebranding massif des crates `scriptcraft-*` pour l'instant | Simplifier les mises à jour upstream | Retenue |
| **D-013** | Synchronisation amont via Git merge sur branche dédiée | Historique préservé, revue et tests | Retenue |
| **D-014** | Identité portée par un champ opaque `id` sur `Para` amont, état d'identité (tombstones, ambiguïtés, journal) dans StoryCraft | Porteur stable sans pile d'indices parallèle ; porte SC-004a passée (PR #20), réserves reprises par SC-004 | Retenue (ADR-001) |
| **D-015** | **IA : décisions humaines du 2026-11-28 (ADR-005 accepté, ferme Q-008).** `claude -p` implémenté en premier, présélectionné quand il est détecté, sinon suggestion OpenAI-compatible (Ollama) ; activation toujours manuelle ; aucun binaire diffusé n'embarque `claude -p` tant que ses conditions d'utilisation ne sont pas vérifiées (★1) ; `ANTHROPIC_API_KEY` jamais transmise. Le projet ne porte que le plafond (`off` / `local_only` / `allowed`), tous les réglages IA et le consentement sont au niveau de l'application. Notes privées incluses dans le contexte, en section étiquetée. Texte exact envoyé conservé tant que le projet existe (purge des N derniers jours, option manifeste seul). Plusieurs demandes en vol sur des scènes différentes, une nouvelle tentative sur 429 et 5xx. Caractères invisibles du manuscrit retirés de la copie envoyée avec avertissement, jamais du manuscrit. Vue de provenance à la demande, `.fountain` non marqué. Un agent MCP peut proposer, retirer ses propositions en attente et défaire ses propres actions acceptées par une action compensatoire (réponse à la question 5 d'ADR-004) | Confiance de l'auteur, confidentialité, undo unique ; ★1 (conditions d'utilisation) et ★2 (premier appel réel) restent des actions humaines | Retenue (ADR-005, 2026-11-28) |
| **D-016** | **Théâtre, correcteur et fusions (arbitrage humain du 2026-11-28).** Vers : une réplique reste un seul bloc et porte des **sauts de ligne durs** (ferme ADR-002 Q2, à implémenter en SC-012). Mise en page d'une pièce au choix **par document**, trois styles : nom centré en capitales avec réplique dessous ; nom en capitales à gauche suivi de la réplique (« NOM. — … ») ; nom à gauche en gras puis, à la ligne, la réplique alignée à gauche. Langue du correcteur **par document**, avec un défaut d'application (français). L'orchestrateur peut fusionner seul les écrans conformes aux maquettes de la direction A, captures jointes à la PR. Purge du texte envoyé à l'IA : ce qui a plus de N jours ; l'annulation d'un agent referme la pile « Rétablir » comme toute action | Fidélité aux conventions théâtrales françaises, autonomie de l'exécution | Retenue (2026-11-28) |
| **D-017** | **Notes, médias, versions du script et ★1 (arbitrage humain du 2026-11-28, feuille de décision v6).** **Notes (SC-015)** : deux sortes coexistent, nommées à part et listées ensemble — la « note dans le texte » (`[[ ]]` Fountain, inchangée, portable) et la « note du projet » (table auteur `annotation`, privée par défaut, catégorie, ouverte/résolue, historique, médias ; projet seulement). Les `[[ ]]` ne sont pas migrées (ADR-002). **Révisions** : celles de SC-015 sont l'historique du texte de chaque note, avec restauration. Comparer/restaurer des versions du script avec trace d'origine IA (UX-032) devient une tâche à part, **SC-034**, qui exigera un amendement d'ADR-003 (conservation des anciens textes) soumis à l'humain. **Médias S1** : images PNG et JPEG (20 Mio, 8 par note, contrôles d'en-tête avant décodage, type reconnu par les octets) et liens http(s) mémorisés, jamais ouverts sans confirmation ; jamais envoyés à l'IA. **Écrans** : les écrans de notes absents des maquettes A (liste, éditeur, « Passages modifiés », bande d'images) sont construits dans le style A, fusionnés avec captures, tâche en `REVIEW` jusqu'à la validation visuelle humaine. **Rappel de décisions déjà actées** : une note n'est jamais rattachée en silence (ADR-001), réparation dans « Liens à vérifier » ; `annotation.*` et `project.confirmBlock` sont `human_only` (aucun agent ne crée ni ne lit ces notes par MCP pour l'instant) ; ancres bloc/sélection sans `scene_id` (amendement DATA-023). **ADR-005** : l'humain valide les décisions `claude -p` (★1) ; le développement continue sur `claude -p` comme fournisseur par défaut ; le premier appel réel (★2) reste fait par l'humain | Séparer ce qui voyage (texte) de ce qui reste au projet, borner les médias, ne pas promettre de versions du script sans amendement d'ADR-003 | Retenue (2026-11-28) |
| **D-018** | **Validations accordées, périmètre de ★1 et décisions de SC-016 (arbitrage humain du 2026-11-29).** **(a) Validations** : l'humain a écrit « N'attends pas les validations pour continuer. Considère que c'est bon. » Les validations humaines en attente sont tenues pour acceptées : SC-005, SC-009 et SC-010 (gate S0, recette `docs/qa/S0-GATE.md`) et les validations visuelles de SC-011, SC-012, SC-013, SC-014 et SC-015. Elles sont accordées **sans dérouler la recette de 55 étapes ni la revue visuelle** ; la recette reste disponible. **(b) Périmètre de ★1** : `claude -p` reste le fournisseur par défaut pour un usage personnel ; l'application n'est pas diffusée en l'état pour l'instant. Avant toute diffusion, la question est rouverte. **(c) Décisions de l'orchestrateur pour SC-016, réversibles par l'humain** : les blocs libres (commentaires Boneyard, sauts de page) gardent leur relocalisation actuelle lors du déplacement d'une scène en S1, rendue visible par un rapport dans la barre d'état (ADR-002 A5) ; un champ optionnel `status` sur la fiche de scène (idée / en cours / écrite / à réécrire), ajout sans rupture ignoré par les versions plus anciennes ; la vue chronologique simple est reportée en S2 (UX-023 SHOULD S2) | Ne pas bloquer l'exécution sur des validations manuelles, sans laisser croire que la recette a été jouée ; garder la question de la diffusion ouverte | Retenue (2026-11-29) |
| **D-019** | **Versions du script et exports (arbitrage humain du 2026-11-29, feuille v7).** **(a) Stockage (H1)** : textes complets compressés (deflate), un fichier par texte dans `versions/`, adressé par son SHA-256 ; amendement 1 de l'ADR-003 accepté. **(b) Rétention (H2)** : StoryCraft ne supprime jamais seul un ancien texte ; l'auteur élague à la main, avec un plan affiché avant exécution, et un avertissement s'affiche au-delà de 200 Mo ; les lignes d'historique et la trace IA restent toujours (l'éclaircissement automatique recommandé par l'étude n'est pas retenu). **(c) Export des versions (H3)** : exclues de « Exporter le projet complet » sauf case cochée ; toujours présentes dans une copie du dossier. **(d) Notes `[[ ]]` dans les exports** : conservées en Fountain ; en FDX derrière une case visible, cochée par défaut, la fenêtre affichant le nombre de notes ; jamais en PDF. Les notes du projet ne sortent jamais. **(e) Page de distribution du PDF théâtre** : seules les descriptions canon s'impriment, avec un interrupteur ; le compte rendu d'export compte les descriptions écartées. **(f) Archive du projet** : « Exporter le projet complet » (ZIP) reste en S2 (DATA-014) ; en S1, un bouton « Afficher le dossier du projet », et le compte rendu d'export liste ce qui ne part pas (bible, notes, versions) | Garder tout l'historique sans perte silencieuse ; ne rien faire sortir du projet que l'auteur n'a pas vu partir | Retenue (2026-11-29) |
| **D-020** | **Pièces de théâtre dont les scènes sont des sections `##` (sans en-tête de scène).** Le modèle reste inchangé (une scène commence à un en-tête de scène). StoryCraft propose, à l'ouverture et depuis le Plan, de transformer les sections `##` en en-têtes de scène forcés (`.SCÈNE I.`), en une seule action annulable, jamais sans clic (option A). Le tableau du Plan affiche les actes et sections même sans scène (option D). Rejetées : traiter `##` directement comme des scènes (B), convertir silencieusement à l'import (C). Hors champ : fichiers mixtes | Ne jamais réécrire le script de l'auteur sans son clic ; garder le modèle de scène simple | Retenue (2026-11-30) |
| **D-021** | **Distribution Windows : une archive zip portable, sans installateur (arbitrage humain du 2026-11-30).** Installer = décompresser où l'on veut ; désinstaller = supprimer le dossier. Les réglages vont dans `%APPDATA%\storycraft`, les données dans `%LOCALAPPDATA%\storycraft`, les projets là où l'auteur les enregistre (jamais dans le dossier du programme). Pas de signature, pas de publication pour l'instant. Rejetés : MSI (`cargo-wix`), Inno Setup. Réalisée par [#172](https://github.com/JulienCr/StoryCraft/pull/172) (`cargo xtask dist-windows`) | Un projet d'auteur ne doit jamais dépendre d'un désinstalleur ; le moyen le plus simple à prouver et à défaire | Retenue (2026-11-30) |

Aucune des décisions ci-dessus ne signifie que chaque fonction mentionnée est déjà implémentée. **« Retenue » est une décision d'architecture/produit**, pas un statut de livraison.

## 2. Hypothèses à valider avant leur réalisation

| Question | Options raisonnables | Décision provisoire / expérience requise | Deadline logique |
| --- | --- | --- | --- |
| **Q-001 Identifiants** | Champs `Para`, registre annexe, hybride événementiel | Tranché 2026-11-27 : champ `id: Option<BlockId>` sur `Para` + registre StoryCraft (ADR-001, PR #6/#20) | Avant E02 |
| **Q-002 Édition source lossless** | CST lossless, patch minimal, double représentation | Tester patch minimal et parser lossless auxiliaire sans casser ScriptCraft | Avant E03 |
| **Q-003 Projet** | Dossier `.storycraft/`, archive, document + sidecar | Dossier lisible et portable avec manifest + SQLite ; tester migrations | Avant E04 |
| **Q-004 Undo transversal** | Snapshot entier, événements, transaction composite | Commandes avec patch compensatoire; tester scénario + bible dans même action | Avant E04 |
| **Q-005 Bibliothèque de faits** | SQL relationnel strict, JSON structuré, graphe | Noyau SQL relations + JSON extensible, requêtes indexées | Avant E06 |
| **Q-006 UI FR** | Catalogue i18n ScriptCraft, framework externe | Étendre le registre i18n amont, conserver architecture existante | Avant E05 |
| **Q-007 Méthodes IA** | Fiches statiques, RAG, plugins | Fiches structurées originales en local ; RAG seulement si besoin réel | Avant E11 |
| **Q-008 Providers IA** | OpenAI-compatible, `craft-ai`, API directes, local | Couche `AiProvider` isolée ; comparer latence/tool calling/coûts | Avant E09 |
| **Q-009 Contrat theatre-reader** | Fichiers, CLI, service HTTP local, MCP | Export versionné Fountain + rôles ; choisir transport après POC | Avant E13 |
| **Q-010 Séries** | Un dossier par épisode, base commune ou sous-projets | Projet = série et épisodes comme documents distincts | Avant E12 |
| **Q-011 Collaboration** | Sync ScriptCraft existante, CRDT, serveur, révisions manuelles | Hors S1 ; attendre identité/sidecars stables | Avant E15 |
| **Q-012 Dépendances Craft** | Eg ui 0.36, migration 0.37, widgets intégrés | Rester 0.36 à court terme ; comparaison après moteur stable | Après E04 |
| **Q-013 Licence StoryCraft** | MIT/Apache comme amont, distribution propriétaire, autre | Conserver notices tierces ; choisir licence du code nouveau séparément | Avant publication |
| **Q-014 Compatibilité théâtre** | Extensions Fountain, syntaxe spécifique, sidecars | Préserver Fountain standard autant que possible ; extensions documentées (D-020 ne répond qu'au cas des sections `##`) | Avant E05 |

## 3. ADR à créer à l'implémentation

Un ADR doit identifier le **problème**, les **options**, le **choix**, les **compromis**, les **tests probants** et les conséquences sur la compatibilité upstream. Liste initiale :

- `ADR-001-document-identity.md` : IDs stables, historique et réparation d'ancres.
- `ADR-002-lossless-fountain.md` : garanties de préservation du source et politique d'export.
- `ADR-003-project-package.md` : structure locale, SQLite, assets et migrations.
- `ADR-004-command-undo.md` : transaction entre texte et métadonnées.
- `ADR-005-ai-providers-permissions.md` : consentement, clés et séparation des actions IA.
- `ADR-006-theatre-reader-contract.md` : échanges de scènes/voix/notes.
- `ADR-007-scriptcraft-upstream-policy.md` : modifications amont, merge et compatibilité.
- `ADR-008-egui-craft-libs.md` : stratégie de migration et bénéfices mesurés.

Ces fichiers sont des **travaux futurs** : ils ne sont pas prétendus présents.

## 4. Règle de changement d'une exigence

1. Proposer un changement avec IDs concernés (`UX-...`, `DATA-...` etc.).
2. Vérifier impacts sur stockage, export, undo, sécurité, couches, compatibilité upstream et jalons.
3. Renseigner tests et migrations exigés par le changement.
4. Modifier la spec et, si architecture significative, produire un ADR.
5. Lier PR GitHub, issue et test. **Ne pas modifier un contrat non compatible sans migration ou version de schéma**.

## 5. Arbitrages explicitement exclus de cette spec

- Un choix définitif de modèle IA, de fournisseur et de tarification : ces données sont volatiles et parfois contractuelles.
- Un design UI pixel-perfect et ses assets ; les inspirations Fade In/Adobe Story ne sont pas des licences de reproduction d'interface.
- Un algorithme définitif d'ancre/réassociation avant test du comportement ScriptCraft réel.
- Une implémentation de serveur collaboratif ou de planification de production dès S1.
- Des engagements commerciaux, calendaires ou budgétaires fictifs.
- Une garantie de compatibilité bidirectionnelle FDX sur toutes les fonctions de Final Draft non vérifiées.

## 6. Questions produit à confirmer ultérieurement

- Tranché le 2026-11-27 : direction A « Atelier trois colonnes », panneaux masquables — voir [UI-DIRECTION](../design/UI-DIRECTION.md). Reste à confirmer : déclinaisons petits écrans.
- Niveau exact de priorité entre analyse des dialogues, construction dramaturgique, répétition et storyboard après S1.
- Si une série doit gérer plusieurs auteurs dès S2 (vs auteur solo d'abord).
- Templates français officiels de théâtre à viser (lecture, édition, dépôt) et leurs modèles de droits.
- Niveau d'intégration souhaitable avec ArtCraft, outils de storyboarding ou logiciels de régie externes.

L'absence de réponse à ces questions **ne bloque pas** le développement S0/S1.

## 7. Gouvernance de la version de référence

La **spec v1.0** est la cible initiale de développement. Tout ajout non trivial doit créer une révision (v1.1, v2.0...) via PR. La validité technique d'une hypothèse est indiquée par une preuve de code/test/mesure, et non par la seule formulation d'une recommandation.

**État factuel au 27/11/2026 :** PR #2 fusionnée, socle Rust intégré et CI de base positive. Les modules IA, bible et production restent des exigences futures.
