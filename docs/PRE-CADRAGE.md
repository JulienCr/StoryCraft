# StoryCraft — Pré-cadrage du projet

> **Document de travail — 27 novembre 2026**  
> **Statut :** exploration / hypothèses de conception. **Pas une spécification fonctionnelle ni une décision d'implémentation irréversible.**  
> **Références :** [README](../README.md) · [inventaire des fonctionnalités](FEATURES.md) · [galerie visuelle](references/README.md)

## 1. Intention

Créer un **studio d'écriture scénaristique** natif, local-first, destiné au **théâtre, au cinéma et à la série TV**. La qualité de l'éditeur doit être du niveau des outils professionnels historiques (Fade In, Adobe Story), tout en ajoutant :

- l'assistance IA contextuelle, sur sélection ou sur une scène / œuvre ;
- une **bible vivante** (personnages, lieux, relations, univers, chronologie) ;
- des notes textuelles et graphiques liées au texte ;
- une continuité entre écriture, mise en scène, répétitions et — plus tard — production.

**Promesse produit :** écrire librement, structurer son histoire et explorer des alternatives sans perdre le contrôle de son œuvre.

**Anti-promesse :** ni « chatbot avec un traitement de texte », ni générateur automatique d'œuvres standardisées. **L'auteur décide et valide.**

### Inspirations et rôles respectifs

| Source | Ce qu'on retient | À ne pas confondre avec… |
| --- | --- | --- |
| **Fade In** | Expérience d'écriture, styles automatiques, Navigator, index cards, Dialogue Tuner, révisions | Une interface à recopier pixel par pixel |
| **Adobe Story / Story Plus** | Scénario structuré en données de production : propriétés de scène, tags, rapports, planning, impact des changements | Une obligation de développer une suite de production dès la V1 |
| **WordCraft** | Exemples d'éditeur natif, de pagination et de commandes sur Rust/egui | Une bibliothèque complète d'édition déjà disponible dans craft-libs |
| **craft-libs** | Composants UI, pages, commentaires, modèles documentaires, automatisation et contrats IA | Un éditeur Fountain clé en main |
| **theatre-reader** | Import de texte, lecteur comédien, notes, TTS, répétition et reconnaissance vocale | Un dépôt à réécrire en Rust dès maintenant |
| **McKee, Save the Cat** | Méthodes d'analyse, questions dramaturgiques et structuration d'une bibliothèque de savoir-faire | Des règles universelles à imposer à chaque œuvre |

Sources de travail : [Fade In](https://www.fadeinpro.com/page.pl?content=features) · [Adobe Story — guide archivé](https://www.basearts.com/curriculum/ADOBE/~VideoProductionSyllabus/4_Public_service_announcements/1_Research_and_screenwriting/ST_howto_adobe_story.pdf) · [craft-libs](https://github.com/storytold/craft-libs) · [WordCraft](https://github.com/storytold/wordcraft) · [theatre-reader](https://github.com/JulienCr/theatre-reader).

## 2. Les grands usages

### Écrire

- Écrire en **mode visuel** avec une vraie page de scénario, sans devoir maîtriser la syntaxe Fountain.
- Pouvoir passer à une **vue source Fountain** ; le texte reste importable et exportable.
- Autocompléter les personnages et décors ; gérer les éléments scénaristiques au clavier.
- Naviguer par actes, séquences, scènes ; déplacer les scènes depuis un Navigator ou des index cards.
- Afficher une pagination et produire des PDF professionnels adaptés au théâtre, au cinéma ou à la télévision.
- Garder un mode sans distraction et un historique fiable.

### Construire une histoire

- Définir le synopsis, les arcs narratifs, les événements et les relations.
- Gérer une bible avec personnages, lieux, décors, contexte, références visuelles et chronologie.
- Associer une fiche à chaque scène : objectif, obstacle, enjeu, progression, retournement, personnages, lieu, temps diégétique.
- Distinguer explicitement les **faits canoniques**, les **hypothèses** et les **suggestions**.

### Être accompagné par l'IA

- Demander des idées pour la suite, des variantes ou des façons de résoudre une scène.
- Sélectionner un passage et demander une critique (dialogue, conflit, sous-texte, rythme, cohérence).
- Recevoir une proposition sous forme de **diff** ; accepter/rejeter sans écriture silencieuse.
- Détecter des contradictions avec la bible ou la chronologie.
- Choisir un **angle d'analyse** (McKee, Save the Cat, dramaturgie théâtrale, grille personnalisée).
- Éventuellement écouter une scène ou un personnage grâce à `theatre-reader`.

### Enrichir, commenter, préparer

- Annoter du texte et des scènes avec notes textuelles, photos, croquis et références.
- Séparer **texte d'auteur**, **notes éditoriales**, **mise en scène** et **production**.
- Identifier personnages, costumes, accessoires, lieux et autres éléments de dépouillement.
- Plus tard : storyboard, découpage, blocking, plan de travail, call sheets et rapports.

## 3. Parcours principaux

```mermaid
flowchart LR
    P["Créer / ouvrir un projet"]
    E["Écrire la scène"]
    S["Structurer : Navigator / cartes"]
    B["Enrichir la bible"]
    A["Demander une analyse / des pistes IA"]
    D{"Proposition utile ?"}
    V["Visualiser le diff"]
    C["Accepter dans le scénario"]
    R["Ignorer / garder en note"]
    L["Lire / répéter via theatre-reader"]

    P --> E
    E <--> S
    E <--> B
    E --> A
    A --> D
    D -->|Oui| V
    V --> C
    C --> E
    D -->|Non| R
    R --> E
    E --> L
    L --> E
```

**Contrainte UX :** le chemin « ouvrir → écrire → enregistrer » doit être irréprochable **sans IA, sans compte et sans connexion**.

## 4. Modèle conceptuel : un texte, plusieurs couches

La distinction structurante héritée d'Adobe Story est la **séparation des responsabilités**. Le scénario reste l'œuvre ; une production n'est qu'une interprétation et une organisation concrète de cette œuvre.

```mermaid
flowchart TB
    Work["Œuvre / projet"]
    Script["Scénario : scènes et répliques"]
    Bible["Bible : personnages, lieux, univers"]
    Editorial["Notes et analyses éditoriales"]
    Direction["Mise en scène / réalisation"]
    Production["Dépouillement / planning"]
    Rehearsal["Lecture / répétitions"]

    Work --> Script
    Work --> Bible
    Script <--> Bible
    Script --> Editorial
    Script --> Direction
    Script --> Production
    Script --> Rehearsal
    Direction -. "plusieurs mises en scène possibles" .-> Work
    Production -. "plusieurs productions possibles" .-> Work
```

### Entités pressenties

- `Project` : titre, type d'œuvre, réglages de format, langues, versions.
- `Script` / `Scene` / `ScriptBlock` : source et structure scénaristiques, identifiants stables.
- `Character`, `Location`, `WorldFact`, `Relation`, `TimelineEvent` : bible.
- `Annotation` : note ancrée à une scène ou à une plage de texte, avec média éventuel.
- `Draft` / `Revision` / `Suggestion` : versions et changements proposés.
- `Production` / `StageDirection` / `BreakdownItem` : couches distinctes de préparation de l'œuvre.
- `KnowledgeCard` : méthode dramaturgique structurée et source bibliographique.

**Invariant fondamental :** un déplacement ou une correction de scène ne doit pas rompre les liens avec la bible, les notes et les métadonnées. Pour cela, prévoir des **ID stables** et des mécanismes de réassociation après édition directe du Fountain.

## 5. Architecture technique envisagée

Le souhait actuel est une application **Rust native**, sans Electron, utilisant l'écosystème `craft-libs`. Il faut garder les frontières nettes entre le document scénaristique et le modèle de traitement de texte généraliste.

```mermaid
flowchart TB
    subgraph App["Application desktop — Rust / egui"]
      UI["Shell / panneaux / Navigator / cartes"]
      Editor["Éditeur de scénarios"]
      Commands["Commandes typées et actions"]
    end
    subgraph Domain["Domaine StoryCraft"]
      AST["script-core : AST, scènes, blocs, identités"]
      Fountain["script-fountain : parse / sérialise"]
      Bible["Bible, notes, structure et historique"]
      AI["Script Doctor : contexte, outils, diff"]
    end
    subgraph Craft["Briques de l'écosystème Craft"]
      CraftUI["craft-ui / craft-pages"]
      CraftReview["craft-review / craft-atomic"]
      CraftAI["craft-ai-core / craft-automation"]
      Wordcraft["WordCraft : référence moteur d'édition"]
    end
    subgraph Storage["Projet local"]
      Files["*.fountain + assets"]
      SQLite["SQLite / sidecars"]
    end
    Models["Fournisseurs LLM cloud / locaux"]
    Reader["Adaptateur theatre-reader"]

    UI --> CraftUI
    UI --> Editor
    UI --> Commands
    Editor --> AST
    Commands --> AST
    AST <--> Fountain
    AST <--> Bible
    Fountain <--> Files
    Bible <--> SQLite
    Editor --> CraftReview
    AI --> AST
    AI --> Bible
    AI --> CraftAI
    AI --> Models
    AST <--> Reader
    Wordcraft -. "étudier extraction / adaptation" .-> Editor
```

### Hypothèses de stockage

- **Fountain** est le format pivot ouvert du *texte* ; les outils tiers doivent pouvoir l'éditer.
- **SQLite et/ou sidecars** stockent les informations non représentables sans ambiguïté dans Fountain : bible, médias, notes, identités persistantes, historique, index et état des propositions.
- Ne pas considérer le rendu `craft-wordmodel` comme la source canonique de l'histoire ; il peut servir de représentation intermédiaire si utile.
- **Sauvegarde atomique et récupération**, versionnement et politique explicite de conflit quand un fichier est modifié à l'extérieur.
- Choisir soigneusement la relation entre AST en mémoire et texte Fountain pour éviter un round-trip destructeur (espaces, commentaires, extensions, éléments non pris en charge).

### Briques craft-libs pertinentes à investiguer

| Domaine | Bibliothèques candidates | Limite identifiée |
| --- | --- | --- |
| UI native | `craft-ui`, `craft-pages`, `craft-keymap` | N'apportent pas un éditeur scénaristique complet |
| Document / export | `craft-wordmodel`, `craft-flow`, `craft-pdf` | Intermédiaires facultatifs, pas source de vérité |
| Notes et versions | `craft-review`, `craft-shared-vec` | Adaptation d'ancrage aux IDs StoryCraft |
| Fiabilité | `craft-atomic`, `craft-settings` | Besoin d'une politique projet / conflits propre |
| Orthographe | `craft-proof` | Packs de langues à tester (français) |
| IA / agents | `craft-ai-core`, `craft-automation` | Contrats et contrôle, pas moteur complet d'écriture IA |

**État vérifié au cadrage :** `craft-libs v0.1.0` (12 octobre 2026) ne couvre qu'un sous-ensemble de crates ; des briques utiles sont sur `main`. Leur compatibilité doit être testée sur des révisions figées. Le moteur d'édition de WordCraft est **dans WordCraft**, et non fourni tel quel par `craft-libs`.

## 6. IA : assistance structurée, source et contrôle

```mermaid
sequenceDiagram
    actor Auteur
    participant UI as StoryCraft
    participant Engine as Moteur IA
    participant Source as Scénario + Bible
    participant Model as LLM

    Auteur->>UI: Sélectionne une réplique et demande des variantes
    UI->>Engine: Action typée + ancre stable + consigne
    Engine->>Source: Lit le passage et le contexte autorisé
    Engine->>Model: Envoie le contexte minimal utile
    Model-->>Engine: Analyse + propositions
    Engine-->>UI: Réponse structurée + diff
    UI-->>Auteur: Prévisualisation des variantes
    alt Proposition acceptée
        Auteur->>UI: Accepter
        UI->>Source: Transaction d'édition historisée
    else Refus ou abandon
        Auteur->>UI: Ignorer / garder en note
    end
```

### Posture IA

1. **Assistant créatif** : rebondissements, options de scènes, continuation.
2. **Script doctor** : critique ciblée de dialogues, enjeux, rythme et sous-texte.
3. **Dramaturge** : diagnostics à l'aide de méthodes identifiées, sans transformation de ces méthodes en dogmes.
4. **Gardien de continuité** : recherche de contradictions dans l'univers et la chronologie.

Le contenu des livres de **Robert McKee** et **Blake Snyder** ne sera pas redistribué mécaniquement : privilégier des **fiches de méthode originales**, questions d'analyse, exemples inventés et références vérifiables. Examiner séparément les droits d'éventuelles copies privées, de l'indexation et de l'envoi d'extraits à des fournisseurs distants.

**Garanties visées :** aucune modification silencieuse ; source et portée du contexte visibles ; secret API hors fichiers projets ; option local/cloud explicitée ; outils à permissions minimales ; journal et annulation des opérations.

## 7. Lien avec theatre-reader

Le dépôt existant [theatre-reader](https://github.com/JulienCr/theatre-reader) propose déjà un AST limité au théâtre, parsing Fountain, extraction PDF, mise en page, annotations, TTS multi-rôles, répétition et application mobile.

**Direction retenue :** conserver `theatre-reader` comme application distincte, et prototyper une **interopérabilité**. Ne pas engager sa réécriture Rust pour démarrer StoryCraft.

Possibilités à étudier : import/export Fountain et métadonnées, lecture d'une scène depuis StoryCraft, partage des IDs/alias, écoute de dialogues et retour de notes. Les détails du protocole restent ouverts.

## 8. Découpage de l'effort

| Étape | Résultat attendu | Priorité |
| --- | --- | --- |
| **POC technique** | Éditeur Rust/egui : deux scènes, deux personnages, saisie fluide, round-trip Fountain, Navigator et annotations qui survivent à un déplacement | Immédiate |
| **V1 : outil d'écriture** | Éditeur professionnel utilisable hors ligne, cartes de scènes, premières fiches de bible, notes/images, PDF, autosave et historique | Première version utilisable |
| **V2 : écriture augmentée** | Analyse sur sélection, brainstorming, variantes avec diff, cohérence, méthodes dramaturgiques et rapports | Après validation de V1 |
| **V3 : préparation de production** | Storyboard, découpage, blocking/mise en scène, dépouillement, planning et collaboration ciblée | Plus tard |

Ces jalons sont des **regroupements de capacités**, pas des échéances ni des engagements.

### Décisions de conception prises à ce stade

- Application desktop native **Rust / egui**, `craft-libs` comme boîte à outils.
- **Fountain** pour l'écriture, avec formatage automatique en mode visuel.
- **AST spécifique au scénario**, indépendant du modèle Word généraliste.
- **Données de bible / notes / production liées au texte**, mais non écrasantes.
- **IA opt-in, contextuelle, non prescriptive**, avec validation avant édition.
- **Fade In** comme repère UX ; **Adobe Story** comme repère de continuité œuvre-production.
- **theatre-reader** reste une application distincte et interopérable.

### Points **non tranchés** (à éprouver au POC)

- Réutilisation, extraction ou adaptation du moteur d'édition WordCraft : coût et compatibilité réels.
- Niveau de fidélité Fountain (incluant notes, sections, mises en forme, dialogues simultanés et dialectes théâtre).
- Stratégie d'identifiants persistants et de réassociation après modification externe.
- Format de paquet projet (répertoire, archive, sidecars) et migration de schéma.
- Architecture du moteur de pagination ; templates professionnels FR/EN par support.
- Modalités des multiples œuvres dans un projet TV (saison, épisode, arcs, révisions).
- Bibliothèque de connaissances dramaturgiques : fiches d'abord, RAG seulement si l'apport est réel et juridiquement clair.
- Exposition éventuelle de commandes d'écriture via CLI/MCP et politique d'autorisations.
- Politique de collaboration/synchronisation : **hors V1**, sans bloquer une future évolution.

## 9. Risques et tests de validation

| Risque | Test précoce |
| --- | --- |
| Expérience de saisie native moins bonne qu'un éditeur spécialisé | Prototyper saisie, sélection, undo/redo, IME, formatage et clavier |
| Perte d'informations au round-trip Fountain | Fichiers corpus, tests property-based, cas d'extensions et d'édition externe |
| Notes cassées quand une scène change ou se déplace | IDs persistants, ancres tolérantes, tests de réassociation |
| Pagination incohérente entre écran et PDF | Jeux de scènes/dialogues longs, interruptions et révisions |
| Dépendance excessive à `craft-libs main` | Commit pins, adaptateurs internes et CI de compatibilité |
| Suggestions IA peu pertinentes ou destructrices | Contextes ciblés, propositions structurées, preview/diff, validation explicite |
| Décalage entre texte / mise en scène / production | Couches indépendantes, comparaison des versions et suivi des impacts |

## 10. Ce que ce document n'est pas

Il **ne définit pas encore** les écrans exacts, les structures Rust définitives, les schémas SQLite, les API de commande, les prompts, les contrats de données, les critères d'acceptation exhaustifs ou les conventions de licence de distribution.

La prochaine étape naturelle est un **POC de l'éditeur et du modèle Fountain**, puis une spécification détaillée informée par les contraintes observées — et non une spec théorique complète avant les premiers essais.

---

_À enrichir au fil des découvertes. Toute évolution notable doit indiquer la décision, sa raison et ce qui reste incertain._


## Addendum — 27/11/2026 : découverte de ScriptCraft

**Modification notable à l'hypothèse d'architecture** : pendant l'étude des crates Craft et du moteur WordCraft, nous avons identifié [`NoJuanNobody/scriptcraft`](https://github.com/NoJuanNobody/scriptcraft), une application **spécialisée scénarisation, native Rust/egui, open source**. Elle couvre déjà Fountain, FDX, PDF, mise en page scénaristique, Navigator, index cards, tags/révisions, CLI/MCP.

**Orientation recommandée désormais :** évaluer **prioritairement un fork/import de ScriptCraft comme moteur d'édition**, avant d'envisager d'extraire WordCraft ou de développer le nôtre. `craft-libs` reste utile, mais son adoption doit être **sélective** à cause du décalage actuel des versions egui (`ScriptCraft 0.36` contre `craft-libs/WordCraft 0.37`).

```mermaid
flowchart LR
   Core["ScriptCraft\néditeur & commandes"] --> ID["StoryCraft\nIDs et ancres stables"]
   ID --> Bible["Bible, notes, faits"]
   Bible --> AI["IA dramaturgique"]
   AI --> Reader["theatre-reader\nlecture & répétitions"]
   Craft["craft-libs\nservices à intégrer au besoin"] -.-> Core
```

**Limitations importantes relevées dans le code :**

- Les scènes de ScriptCraft référencent des **indices de paragraphes**, pas des UUID persistants : une couche d'identités / ancres durables est nécessaire pour la bible, les notes et l'IA.
- Le parseur Fountain ne préserve **pas** tout le texte source à l'identique (Boneyard générique retiré, certains marqueurs ignorés, métadonnées de production non exportées). Un sidecar et des tests lossless/sémantiques s'imposent. [`fountain-syntax`](https://docs.rs/fountain-syntax/latest/fountain_syntax/) est une piste complémentaire pour conserver le source.
- La qualité de l'implémentation et des releases **n'a pas été testée dans notre environnement**.
- Le dépôt StoryCraft est actuellement **privé** ; un import Git avec conservation de l'historique et remote `upstream` paraît mieux adapté qu'un fork public GitHub. **Aucune copie du code amont n'a encore été effectuée.**

**Livrables de l'étude :** [01 — craft-libs](studies/01-CRAFT-LIBS.md), [02 — WordCraft](studies/02-WORDCRAFT.md), [03 — ScriptCraft](studies/03-SCRIPTCRAFT.md) et [04 — protocole du POC](studies/04-STRATEGIE-POC.md).

**Impact sur la suite :** le premier prototype devra d'abord éprouver ScriptCraft (build, édition française, pagination et export), puis ajouter **ID stables + une fiche de personnage + une proposition IA en diff**. Les autres hypothèses du pré-cadrage restent utiles, mais sont subordonnées à cet essai.


## Addendum — spécification de référence après fusion de l'import

Depuis le 27 novembre 2026, la PR #2 a été fusionnée dans `main`, et la [spécification complète StoryCraft v1.0](spec/README.md) décrit la cible produit, les données, les workflows, l'IA et les exigences de livraison. Les hypothèses initiales de ce pré-cadrage sont **conservées pour la traçabilité**, mais les arbitrages du dossier `docs/spec/` prévalent en cas d'écart.
