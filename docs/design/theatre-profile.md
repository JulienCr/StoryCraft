# Profil Théâtre FR

Note de conception de SC-012b (décision D-016). Elle fixe ce que le profil change dans les données, la page et le PDF.

## Dans les données

- Un document est une pièce quand `Settings.theatre` porte un style. Sans style, c'est un scénario : rien ne change pour le film ni la télévision.
- Le gabarit « Théâtre français (A4) » (`theatre-fr`) crée une pièce : A4, retraits du profil, un acte, une scène. Le style se change ensuite par document (Document › Mise en page des répliques).
- Persistance : FDX (attribut `TheatreStyle`), ligne `doc_settings` du projet (`"theatre"`), perte signalée pour un `.fountain`. À l'ouverture d'un projet, le papier et les retraits sont redérivés du profil et du style ; les réglages d'éléments personnalisés d'un projet ne sont pas conservés (issue #95).

## Les trois mises en page

| Style | Nom | Réplique |
|---|---|---|
| `centered` | centré, en capitales | dessous, alignée à gauche |
| `inline` | en capitales, ouvre la première ligne (`NOM. — texte`) | suite alignée à gauche, vers compris |
| `stacked` | à gauche, en gras | à la ligne, alignée à gauche |

Bloc de texte A4 de 1,2 à 7,07 pouces (58 colonnes, centré sur la page), Courier Badi 12 points. En `inline`, une didascalie placée juste après le nom se range sur la même ligne (`NOM. — (didascalie) texte`). Si le nom et elle prennent plus de la moitié de la ligne, ils occupent une ou plusieurs lignes à eux (`NOM. — (didascalie)`, le nom n'est pas mis en gras) et la réplique commence à la ligne suivante, alignée à gauche. Le style choisi pour le document ne change jamais d'une réplique à l'autre.

## Actes, scènes, didascalies

- Un acte est un point de structure de type Acte, imprimé comme titre centré en capitales sur une page neuve. Un entracte ou un prologue est un acte portant ce titre.
- Une scène est un en-tête de scène centré, saisi tel quel.
- Une pièce Fountain qui marque ses scènes par des sections `##` n'a aucune scène pour StoryCraft (D-020). Un bandeau à l'ouverture, le menu Document et le Plan proposent `structure.sectionsToScenes` : chaque section `##` devient un en-tête de scène écrit en forme forcée (`.SCÈNE I.`), les actes restent, le tout en une action annulable, jamais sans clic. La commande refuse un fichier qui a déjà un en-tête de scène et n'est pas offerte aux agents (MCP).
- Les didascalies (action et indications de jeu) sont affichées en italique ; le texte stocké ne change pas.
- Pas de (MORE) ni de (CONT'D) : une réplique coupée par une page continue sans répéter le nom.

## PDF

- La distribution suit la page de titre : rôles parlants dans l'ordre de première réplique, avec nom de référence et description de la bible quand un projet est ouvert (un rôle cité sous plusieurs noms ou alias n'est listé qu'une fois). Par défaut, seules les descriptions des personnages canon sont imprimées (D-019 e) ; une case de la fenêtre d'impression et de la fenêtre d'export PDF (`castDescriptions: "all"`) imprime aussi les autres, et le compte rendu d'export compte les descriptions écartées. Elle continue sur autant de pages que nécessaire, titrées « DISTRIBUTION (SUITE) ». L'impression, l'export PDF et `document.export` impriment la même distribution.
- Texte comédien : l'impression accepte un rôle (alias de la bible compris) dont les répliques sont surlignées.
- Import : un PDF de pièce relu par l'importeur ignore les pages de distribution et reconnaît les trois styles (`centered`, `inline`, `stacked` : test `every_theatre_style_round_trips_through_pdf`, issue #97 traitée par SC-017b). Un PDF qui ressemble à du théâtre sans que la mise en page se reconnaisse reçoit un avertissement `pdfLayoutGuess` dans la fenêtre « Ouvert avec conversion ».

## Vues théâtre (SC-012c)

Trois vues en lecture seule, présentes seulement dans une pièce (un style de théâtre est choisi) ; un autre document n'a ni les vues ni leurs entrées de menu et de palette. Chacune se montre ou se masque seule (Affichage, ou Ctrl+K) ; le choix est gardé dans les réglages de l'application (`[layout]`), jamais dans le projet.

- **Ruban des actes et des scènes** (au-dessus de la page, défilement horizontal) : les actes en groupes, une cellule par scène avec les rôles qui y parlent ; un clic va à la scène (même chemin que le Navigateur : `scene.goto`), un clic sur un acte à son point de structure. Affiché par défaut.
- **Colonne de distribution** (à droite de la page) : chaque rôle parlant dans l'ordre de sa première réplique, avec son nombre de répliques et ses scènes. Un clic choisit le rôle : ses scènes sont mises en relief dans le ruban et la matrice, et ses scènes deviennent cliquables. Affichée par défaut.
- **« Qui est en scène ? »** (sous la page) : rôles en lignes, scènes en colonnes, une case pleine quand le rôle parle dans la scène ; un clic sur une colonne va à la scène. Masquée par défaut (elle prend de la hauteur).

Dérivation (`scriptcraft_engine::theatre_views`) : un rôle est un nom de réplique sans ses extensions `(V.O.)`, comparé comme la clé des voix mise en NFC (comme la clé d'alias de la bible) : la casse et les accents décomposés ne séparent pas un rôle. Avec un projet ouvert, la bible réunit les alias d'un même personnage. Une scène compte les rôles ayant une réplique dedans ; la présence muette dans une didascalie n'est pas détectée. Le résultat est calculé une fois par révision du document (et par copie de la bible), pas à chaque image.
