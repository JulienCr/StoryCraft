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
- Les didascalies (action et indications de jeu) sont affichées en italique ; le texte stocké ne change pas.
- Pas de (MORE) ni de (CONT'D) : une réplique coupée par une page continue sans répéter le nom.

## PDF

- La distribution suit la page de titre : rôles parlants dans l'ordre de première réplique, avec nom de référence et description de la bible quand un projet est ouvert (un rôle cité sous plusieurs noms ou alias n'est listé qu'une fois). Elle continue sur autant de pages que nécessaire, titrées « DISTRIBUTION (SUITE) ». L'impression, l'export PDF et `document.export` impriment la même distribution.
- Texte comédien : l'impression accepte un rôle (alias de la bible compris) dont les répliques sont surlignées.
- Import : un PDF de pièce relu par l'importeur ignore les pages de distribution. Seul le style `centered` est relu correctement ; `inline` et `stacked` ne le sont pas encore (issue #97).
