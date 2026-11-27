# 01 — Produit, parcours et expérience d'écriture

> [Index de la spec](README.md) · Référence UX : [Fade In](https://www.fadeinpro.com/page.pl?content=features) · [captures](../references/README.md)

## 1. Publics et jobs-to-be-done

| Profil | Travail à accomplir | Priorité |
| --- | --- | --- |
| **Auteur / autrice de théâtre** | Écrire des actes et scènes, organiser distribution et didascalies, envoyer des textes lisibles, préparer les répétitions | Principale |
| **Scénariste cinéma** | Écrire au format professionnel, découper, consulter personnages, exporter FDX/PDF | Principale |
| **Auteur / showrunner de série** | Gérer épisodes, arcs de saison, continuité et bible commune | Importante |
| **Dramaturge / script doctor** | Commenter, diagnostiquer, proposer des alternatives sans écraser l'auteur | Importante |
| **Metteur en scène / réalisateur** | Interpréter une version, annoter blocking, intentions, cues et découpages | Secondaire puis S3 |
| **Régisseur / production / comédien** | Lire des versions figées, répéter, extraire rapports, préparer feuilles de service | S3/S4 |

L'application doit d'abord être excellente pour un **auteur seul**. Les rôles d'équipe sont des **vues/permissions différentes d'une œuvre**, pas des produits séparés.

## 2. Navigation et écrans

```mermaid
flowchart TD
    Home["Bibliothèque de projets"]
    Workspace["Atelier de l'œuvre"]
    Writing["Écriture"]
    Outline["Plan, cartes, structure"]
    Bible["Bible & chronologie"]
    Review["Notes & révisions"]
    Assistant["Dramaturge IA"]
    Read["Lecture & répétition"]
    Production["Mise en scène & production"]
    Export["Exporter / partager"]
    Home --> Workspace
    Workspace --> Writing
    Workspace --> Outline
    Workspace --> Bible
    Workspace --> Review
    Workspace --> Assistant
    Workspace --> Read
    Workspace --> Production
    Workspace --> Export
```

### Écran d'écriture cible

```text
┌──────────────────────────────────────────────────────────────────────┐
│ Projet · Œuvre · Version           Écriture / Plan / Bible / Répétition│
├────────────────┬─────────────────────────────────┬───────────────────┤
│ Navigator      │                                 │ Inspecteur        │
│ Actes / Scènes │   Page de scénario              │ Scène             │
│ Cartes / Rech. │   Frappe, caret, sélection       │ Personnage        │
│ Notes / Filtres│   Pagination, mise en forme      │ Bible / IA / Notes│
│                │                                 │                   │
├────────────────┴─────────────────────────────────┴───────────────────┤
│ Suggestions / Diff / Révisions (panneau inférieur repliable)          │
└──────────────────────────────────────────────────────────────────────┘
```

**UX-001 — MUST S1.** Deux panneaux latéraux indépendamment masquables, mise en page mémorisée par projet, espace central privilégiant l'édition. Les panneaux sont des aides ; ils ne volent pas le focus clavier à l'éditeur.

**UX-002 — MUST S1.** Mode distraction zéro : texte + pagination, pas de panneau IA ni notification intrusive ; aucun service LLM requis pour ouvrir une œuvre.

**UX-003 — MUST S1.** Navigation clavier et palette de commandes ; raccourcis compatibles macOS (⌘) et Windows/Linux (Ctrl), configurables à terme.

**UX-004 — MUST S1.** Thème clair/sombre, zoom de texte indépendant de la taille papier, état visuel explicite de sauvegarde et de modifications externes.

**UX-005 — SHOULD S1.** Français natif pour l'interface, messages d'erreur et typographie ; anglais disponible. L'import ScriptCraft est principalement anglais/russe : **traduction française réellement à construire** et dictionnaires FR à valider.

## 3. Écriture professionnelle

**UX-010 — MUST S1.** Élément scénaristique typé : en-tête de scène, action/didascalie, personnage, parenthétique, dialogue, transition et plan. Les conventions s'adaptent aux profils théâtre / film / TV.

**UX-011 — MUST S1.** Parcours intelligent Enter/Tab/Shift+Tab ; auto-majuscules pertinentes, autocomplétion des noms et lieux, commandes explicites quand l'heuristique se trompe. Ne pas imposer des conventions de cinéma américaines aux textes de théâtre français.

**UX-012 — MUST S1.** Éditeur visuel paginé, vue continue rapide, vue source Fountain **avec indicateur de transformations possibles**. Les deux vues s'appuient sur la même œuvre ; pas de conflit silencieux.

**UX-013 — MUST S1.** Copier/coller conserve types de paragraphes et styles depuis StoryCraft ; insertion depuis du texte extérieur ne doit jamais supprimer les annotations voisines.

**UX-014 — MUST S1.** Undo/redo cohérent pour frappe, mise en forme, déplacement de scènes, changements de bible et acceptation d'une proposition IA. Au minimum un journal logique des transactions d'édition ; l'undo inter-domaines est décrit dans [02 — Données](02-DOMAIN-DATA.md).

**UX-015 — MUST S1.** Pagination professionnelle et exports PDF; profils français/A4 et américain/Letter selon type de document. Déclinaisons théâtre (distribution, didascalies, noms en gras, page pour comédien) distinctes des conventions film.

**UX-016 — SHOULD S1.** Correction orthographique FR/EN avec dictionnaires et exceptions propres à l'œuvre, sans autocorrection destructrice. Les erreurs ne bloquent jamais une frappe.

**UX-017 — SHOULD S2.** Dialogue Tuner : extraire dans l'ordre les répliques d'un personnage, naviguer entre les occurrences, repérer répétitions et évolution de sa voix ; passage ultérieur au diagnostic IA depuis ce panneau.

## 4. Organisation narrative

**UX-020 — MUST S1.** Navigator hiérarchique (œuvre → actes/séquences → scènes), avec recherche, filtres et accès rapide. Pour une série : série → saison → épisode → acte → scène.

**UX-021 — MUST S1.** Cartes de scènes synchronisées avec l'éditeur : titre, résumé, personnages, longueur, couleur, état ; déplacer une carte déplace réellement la scène. Le déplacement conserve identités et notes.

**UX-022 — MUST S1.** Fiche de scène avec champs **dramaturgiques** (objectif, conflit, enjeu, tournant, résultat, sous-texte), **narratifs** (jour diégétique, lieu, personnages, synopsis) et **production** (durée estimée, tags) sans les mélanger.

**UX-023 — SHOULD S2.** Timeline chronologique / arc de personnages / story map / beat board : représenter séparément **ordre de narration** et **ordre des événements**. Les événements peuvent survenir hors scène et être marqués « hypothèse ».

**UX-024 — SHOULD S2.** Recherche structurée : « scènes avec Claire sans Marc », « dialogues du personnage avant la révélation », « scènes sans conflit défini ». Les résultats proviennent du modèle canonique, pas d'inférences non approuvées.

## 5. Notes et revue

**UX-030 — MUST S1.** Notes attachées à œuvre/scène/bloc/plage de texte. Catégories : personnelle, éditoriale, mise en scène, production. Une annotation peut avoir statut ouvert/résolu et auteur/source.

**UX-031 — MUST S1.** Notes enrichies par médias (images, scans, croquis et liens), affichées en panneau contextuel. Les assets locaux ne sont pas automatiquement envoyés aux modèles IA.

**UX-032 — MUST S1.** Comparaison des versions et historique des changements, avec restauration et trace de l'origine d'une modification IA.

**UX-033 — SHOULD S2.** Alternatives de dialogues, brouillons et branches exploratoires ; une variante refusée n'est pas effacée par défaut si l'auteur choisit de la conserver.

**UX-034 — SHOULD S3.** Révisions de production (couleur, verrouillage de scènes/pages, pages A/B, rapports de révisions), reprise/validation de l'implémentation ScriptCraft existante.

## 6. Parcours de référence et critères d'acceptation

### Parcours A — écrire et remettre un texte de théâtre

1. Créer `Une pièce` → profil Théâtre FR / A4.
2. Ajouter un acte, deux scènes, deux personnages et une didascalie.
3. Réordonner les scènes depuis Navigator.
4. Exporter PDF « lecture comédien », avec distribution, pagination et surlignage d'un rôle.

**Acceptation :** recharger le projet redonne le texte, l'ordre, les personnages et les notes. Le PDF est lisible et correspond au template choisi. Réalisation possible sans réseau.

### Parcours B — retravailler un dialogue

1. Cliquer une réplique → voir son personnage, sa fiche et les notes de contexte.
2. Demander « Trois variantes plus tendues, sans changer les faits ».
3. Lire le diff de chaque proposition, afficher le coût/contexte si un modèle distant est impliqué.
4. Accepter une seule proposition, puis annuler si besoin.

**Acceptation :** aucun caractère n'est modifié avant acceptation ; l'undo restaure exactement le dialogue et ses ancres.

### Parcours C — préparer une adaptation

1. Depuis une version publiée, créer une « Mise en scène » indépendante.
2. Ajouter des indications de déplacements, de lumière et des accessoires à des scènes.
3. Modifier ensuite le texte de travail ; consulter une liste d'impacts sur les indications de production.

**Acceptation :** les notes de production restent attachées à leur version de référence ; aucun remplacement automatique d'une décision de mise en scène.

## 7. Références à reprendre, sans cloner

- **Fade In** : transition de styles au clavier, Navigator, index cards, dialogue tuner et révisions.
- **Adobe Story** : scénario riche en métadonnées, dépouillement, rapports, synchronisation avec production.
- **ScriptCraft** : moteur existant spécialisé pour la majeure partie de l'édition.
- **StoryCraft** : bible vivante, contrôle de continuité, assistance IA explicable et commandes orientées œuvre.

**Hors S1 :** édition simultanée multi-utilisateurs via cloud, création automatique complète d'un film, génération vidéo intégrée, gestion de paie/casting et suite ERP de production.
