# 04 — Théâtre, cinéma, séries, répétitions et production

> [Index](README.md) · [UX](01-PRODUCT-UX.md) · [Données](02-DOMAIN-DATA.md)

## 1. Une œuvre, plusieurs conventions et plusieurs usages

StoryCraft ne doit pas être un éditeur de cinéma américain auquel on aurait ajouté un template « théâtre ». Les **règles métier**, les rendus et les découpages diffèrent. Le domaine partagé est volontairement petit : œuvre, document, scène, bloc, personnages, événement et annotation.

**WF-001 — MUST S1.** Choisir un profil `Théâtre FR`, `Scénario cinéma`, `Série TV` à la création ; ce profil règle types de blocs, comportement clavier, hiérarchie, pages, exports et vocabulaires, sans changer de logiciel.

**WF-002 — MUST S1.** La même œuvre peut posséder **plusieurs templates de présentation** indépendants du texte : version auteur, lecteur, comédien par rôle, diffusion, répétition, production. Changer un template ne transforme pas le contenu source.

**WF-003 — MUST S1.** Les scènes et personnages sont identifiés de façon stable entre ces vues ; aucune vue ne crée un second « texte source ».

**WF-004 — SHOULD S2.** Import d'un fichier théâtre existant (Fountain, éventuellement PDF selon le pipeline disponible) avec revue des personnages détectés, didascalies et sections ambiguës.

## 2. Théâtre : première spécialité produit

### Écriture et structuration

**WF-010 — MUST S1.** Hiérarchie **acte → scène → réplique / didascalie**, y compris prologue, entracte, épilogue et scènes sans découpage traditionnel. Les actes ne doivent pas dépendre du nombre de scènes.

**WF-011 — MUST S1.** Gérer didascalies **autonomes et en incise**, nom de personnage, texte de dialogue, apartés, chœurs / distribution collective et indications de jeu sans les convertir arbitrairement en éléments cinéma.

**WF-012 — MUST S1.** Distribution avec noms de référence, alias, descriptions, apparitions et possibilité de rôles multiples. Liaison automatique « cue → personnage » proposée puis validée en cas de doute.

**WF-013 — MUST S1.** Mise en page Théâtre FR : noms typographiés, dialogues à la ligne, didascalies différenciées, sommaire et distribution optionnels, pagination A4, sauts contrôlés et options « lecture comédien ».

**WF-014 — SHOULD S2.** Analyse par personnage : nombre de répliques, volume de texte, scènes, répartition des prises de parole et temps théorique de lecture. Préciser que la durée de **jeu** diffère du temps TTS.

**WF-015 — SHOULD S2.** Support de plusieurs zones sur un même plateau (jardin / cour, avant-scène, fond, praticable…) distinctes des lieux diégétiques. Une scène peut solliciter plusieurs zones.

**WF-016 — COULD S3.** Import de documents PDF via le pipeline de [theatre-reader](https://github.com/JulienCr/theatre-reader) ou un adaptateur équivalent, avec validation des heuristiques pour éviter les pertes de didascalies.

### Lecteur, comédiens et répétitions

**WF-020 — MUST S2.** Exporter un **texte comédien** configurable : choix des personnages, surlignage de leurs répliques, distribution, styles et pages cohérentes. Ce mode ne doit pas modifier le texte auteur.

**WF-021 — MUST S3.** Mode lecture et répétition : sélectionner son rôle ; faire lire les autres personnages via TTS ; pause sur les répliques de l'utilisateur ; suivant/précédent, reprise, recherche et marqueurs.

**WF-022 — SHOULD S3.** Gestion des voix par personnage et d'un moteur TTS local ou externe, selon disponibilité. La voix ne constitue pas une propriété dramaturgique canonique du personnage. Les fichiers audio générés sont des **caches** effaçables.

**WF-023 — SHOULD S3.** Permettre de mémoriser rythme, pauses, prises et annotations de répétition par version d'œuvre, sans les propager automatiquement aux versions suivantes.

**WF-024 — COULD S3.** Dictée et suivi des répliques pendant répétition ; reconnaissance vocale opt-in avec limitations de qualité expliquées. Pas d'enregistrement de voix à l'insu d'une personne.

**WF-025 — SHOULD S3.** Premier connecteur `theatre-reader` : **échange versionné Fountain + représentation de distribution/notes autorisées** ; ne pas imposer de réécrire l'app TS/React en Rust. Surveiller les divergences d'AST et de rendu entre les deux outils.

```mermaid
flowchart LR
    Story["StoryCraft\nœuvre et distribution"]
    Export["Contrat export\nFountain + manifeste de rôles"]
    Reader["theatre-reader\nmode lecteur et répétition"]
    Voice["Moteur TTS\nlocal / ElevenLabs"]
    Notes["Retour de notes et marques\navec SceneId"]
    Story --> Export --> Reader
    Reader --> Voice
    Reader --> Notes --> Story
```

**Interopérabilité vérifiée** : `theatre-reader` utilise un monorepo pnpm TS avec core Fountain/AST, serveur Fastify, frontend React, import PDF et mode répétition TTS ; son API n'expose pas encore un contrat StoryCraft stable. **Le protocole ci-dessus est à développer**, pas déjà intégré.

### Mise en scène : couche séparée

**WF-030 — SHOULD S3.** Créer plusieurs **mises en scène** d'une même œuvre : intentions, blocking, marques au sol, entrées/sorties, mouvements, positions, plans de plateau, notes comédiens.

**WF-031 — SHOULD S3.** Cues reliés à des scènes ou blocs : lumière, son, vidéo, changement décor, machinerie, accessoires, costume. Chaque cue a ID, ordre dans la version, déclencheur, responsable, état et dépendances.

**WF-032 — SHOULD S3.** Plans de plateau, photos, croquis, références d'accessoires stockés comme assets ; les annotations graphiques ne font pas partie du texte Fountain canonique.

**WF-033 — COULD S4.** Export / interface vers régie (p. ex. QLab via protocoles documentés, OSC/MIDI ou formats structurés) **sans piloter directement des équipements scéniques par une suggestion IA**. Tout déclenchement réel exige un système d'autorisation métier séparé.

## 3. Cinéma et séries

### Scénario cinéma

**WF-040 — MUST S1.** Reprendre les capacités scénaristiques de ScriptCraft : INT./EXT., action, personnage, parenthétique, dialogue, transition, shots, styles et dialogues doubles, pagination professionnelle, `(MORE)` / `(CONT'D)` et FDX/PDF.

**WF-041 — MUST S1.** Conserver Navigator, index cards, scène colorée, synopsis et autocomplétion ; les rapports personnage/lieu du code amont doivent rester accessibles.

**WF-042 — SHOULD S2.** Fiches par scène avec objectif, enjeu, conflit et durée estimée ; déduire les décors et personnages des scènes, sans confondre extraction automatique et décision de production.

### Série TV

**WF-050 — MUST S2.** Structure série → saison → épisode → acte → scène, avec numéros/ordre gérés au niveau de chaque épisode ; une bible peut être partagée par toutes les saisons.

**WF-051 — MUST S2.** Suivre les **arcs de personnage** par épisode et saison, les continuités temporelles et les intrigues A/B/C. Les informations sont liées aux scènes et événements précis qui les établissent.

**WF-052 — SHOULD S2.** Tableaux d'épisodes / arcs, filtres transversaux et rapports sur un personnage apparaissant dans plusieurs épisodes.

**WF-053 — SHOULD S3.** Versions de scénarios et identifiants de scènes propres au processus de production TV, verrouillage des numéros de scènes et révisions colorées.

## 4. Dépouillement et production : héritage d'Adobe Story

L'idée centrale est de passer de « texte narratif » à **données exploitables**, sans coupler irréversiblement la production au scénario.

**WF-060 — MUST S2.** **Tagging manuel** d'accessoires, décors, costumes, animaux, effets, figuration, véhicules, éléments sécurité, équipements et autres catégories personnalisées. Les tags sont reliés à une scène et éventuellement à une plage de texte.

**WF-061 — SHOULD S2.** **Suggestion IA de tags** avec lien vers la ligne source, catégorie, explication et état « à confirmer ». Les tags non confirmés n'apparaissent pas dans les rapports de production comme des faits validés.

**WF-062 — MUST S3.** **Rapports générés** par personnage, décor, scène, accessoire, costume, temps et tag ; filtres par version, couche et œuvre, export CSV/PDF.

**WF-063 — SHOULD S3.** Référentiel d'éléments de production : un **accessoire** ou un **décor construit** est une ressource distincte de ses mentions textuelles et du lieu narratif.

**WF-064 — SHOULD S3.** **Découpage technique / shot list** : plans, caméra, cadrage, mouvement, durée estimée, intention, storyboard, lien à scène et version du scénario. Un plan peut être ajouté par un humain ou proposé par IA.

**WF-065 — SHOULD S3.** **Storyboard** sous forme de vignettes illustrées ou croquis, importées localement ou générées via un fournisseur choisi. Pas de génération d'image tacite, pas de dépendance à ArtCraft.

**WF-066 — COULD S3/S4.** Planning / stripboard : ordonnancement par jour, scène, acteur, décor ; gestion de disponibilité des personnes / ressources et conflits.

**WF-067 — COULD S4.** Call sheets / feuilles de service, chronologie de tournage, exports conformes aux besoins de l'équipe, puis association éventuelle scène ↔ prise ↔ transcription/rushes. Aucun module de postproduction lourde exigé en S1/S2.

**WF-068 — MUST S3.** **Analyse d'impact des révisions** : comparer une version auteur à une version de production et identifier les fiches/éléments liés potentiellement affectés, avec état `à revoir` / `confirmé` / `sans impact`. Les décisions de production ne sont pas écrasées.

```mermaid
flowchart TB
    Script["Scénario, version V12"]
    Diff["Révision V13\nscène 12 modifiée"]
    Breakdown["Dépouillement\naccessoires / personnages"]
    Staging["Mise en scène\nblocking / lumière"]
    Schedule["Planning\ndurée / disponibilité"]
    Review["Liste d'impacts à valider"]
    Script --> Diff
    Diff --> Breakdown
    Diff --> Staging
    Diff --> Schedule
    Breakdown --> Review
    Staging --> Review
    Schedule --> Review
```

### Exigence de sécurité métier

L'analyse « effet spécial » ou « arme sur scène » ne constitue **ni une prescription de sécurité**, ni une autorisation d'exécuter un effet. Les acteurs, responsables plateau et professionnels compétents valident les fiches et opérations réelles.

## 5. Couches et rôles

| Couche | Propriétaire logique | Peut modifier le texte maître ? | Retenue par défaut |
| --- | --- | --- | --- |
| Texte de l'œuvre | Auteur / co-auteur autorisé | Oui, via commandes et versions | Oui |
| Bible narrative | Auteur / dramaturge autorisé | Non automatiquement | Oui |
| Commentaires éditoriaux | Auteur / relecteur | Non | Oui |
| Mise en scène | Metteur en scène / régie autorisée | Non | Oui |
| Production | Équipe production | Non | Oui |
| Répétitions | Comédien / responsable répétition | Non | Selon réglage |
| Suggestion IA | Proposition non canonique | Uniquement après acceptation | Selon réglage |

**WF-070 — MUST S1.** Les couches disposent d'une identité et d'une visibilité séparées. Pour un projet mono-utilisateur, cette séparation est un **modèle logique**, pas un système complexe de comptes.

**WF-071 — SHOULD S3.** Permissions collaboratives par rôle et capacité : lecture, annotation, édition, acceptation de canon, publication de version, validation du planning. Les permissions sont testées aussi sur CLI/MCP.

**WF-072 — MUST S3.** Une mise en scène ou un planning est **attaché à la version** du scénario qui l'a fondé ; un changement futur génère un état « adaptation nécessaire » plutôt qu'une synchronisation destructive.

## 6. Livrables par métier

| Usage | Livrable | Stade |
| --- | --- | --- |
| Auteur | `.fountain`, FDX, PDF, archive projet | S1 |
| Dramaturge | Rapport de lecture, questions, notes reliées aux scènes | S2 |
| Comédien | Texte ciblé, répliques surlignées, lecture/répétition | S2/S3 |
| Mise en scène | Dossier des scènes, blocking, cues, plateau | S3 |
| Production | Dépouillement, fiches de scène, rapports, shot list | S3 |
| Planification | Stripboard, disponibilités, feuilles de service | S4 |

## 7. Scénarios d'acceptation

1. **Théâtre** : une didascalie en incise et une didascalie isolée sont exportées selon le template, jamais converties en répliques par erreur.
2. **Répétition** : choisir « Clara » → seule la voix des autres rôles est lue et la lecture attend à chaque réplique de Clara.
3. **Cinéma** : un dialogue qui franchit la page utilise `(MORE)` / `(CONT'D)` à l'écran et dans le PDF de manière équivalente.
4. **Série** : un fait de la bible découvert en épisode 3 n'est pas présenté comme connu d'un personnage en épisode 1.
5. **Production** : ajouter un accessoire au texte crée une **suggestion d'impact**, pas une ligne de budget ou de planning automatiquement validée.
6. **Versions** : un cue de lumière sur la V12 reste consultable après la création de la V13, avec un avertissement si la plage de texte visée a changé.
