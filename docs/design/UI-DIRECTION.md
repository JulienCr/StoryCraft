# Direction d'interface retenue : A « Atelier trois colonnes »

## Décision

Le 2026-11-27, l'humain a retenu la **direction A « Atelier trois colonnes »** parmi trois pistes générées (A, B, C). Cela tranche la question de `docs/spec/07-DECISIONS.md` §6 : « trois colonnes ou inspecteur contextuel » devient **trois colonnes, panneaux masquables**.

Les images sont des **maquettes générées**, pas une spécification pixel-perfect (cf. `07-DECISIONS.md` §5) : elles fixent une direction, pas des marges ni des libellés.

## Principe

- Gauche : **Navigateur** (arbre actes/scènes, onglets Scènes, Personnages, Notes, Signets, recherche).
- Centre : la **page de scénario**, papier blanc à chasse fixe, élément principal de l'écran.
- Droite : **Inspecteur** à onglets Scène, Personnage, Notes, IA.
- Haut : sélecteur Écriture, Plan, Bible, Répétition ; indicateur d'enregistrement ; bascule thème clair/sombre.
- Les deux panneaux latéraux sont **masquables** (UX-001) ; les masquer donne le mode sans distraction.
- Palette froide, accent indigo, coins de 6 px, ombres légères, pas de dégradé.

## Les maquettes

### A-01 : Écriture

![Écriture](direction-a/A-01-ecriture.jpg)

Arbre des scènes à gauche (scène 1 sélectionnée, pastille de statut et pages par ligne), page de théâtre au centre avec pastille de note en marge, inspecteur « Scène » à droite (synopsis, objectif, conflit, enjeu, personnages, durée, étiquettes).

### A-02 : Bible

![Bible](direction-a/A-02-bible.jpg)

La fiche de La Comtesse remplace la page : alias, identité, arc, relations. Chaque donnée porte un badge de provenance, « Canon » (plein) ou « Hypothèse » (contour pointillé), avec lien vers sa source. L'inspecteur « Personnage » liste apparitions, répliques et notes liées.

### A-03 : Cartes (Plan)

![Cartes](direction-a/A-03-cartes.jpg)

Cartes de scènes groupées par acte, synchronisées avec le navigateur (la scène 2 est sélectionnée des deux côtés). Une carte est en cours de déplacement, avec trait d'insertion et info-bulle « identités et notes conservées ».

### A-04 : Proposition IA en diff

![Proposition IA](direction-a/A-04-ia-diff.jpg)

Onglet « IA » de l'inspecteur : trois variantes, diff suppression/ajout, bandeau « Aucune modification n'est appliquée au texte tant que vous n'acceptez pas », sources citées, contexte et coût visibles, Accepter / Refuser / Garder en note, annulation par Ctrl+Z.

### A-05 : Liens à vérifier

![Liens à vérifier](direction-a/A-05-liens-a-verifier.jpg)

Après une modification du fichier hors de StoryCraft : pastille ambre en haut, onglet « Notes » avec trois cartes (orpheline, ambiguë avec candidats et scores, à confirmer). Rien n'est supprimé sans accord.

### A-06 : Écriture, thème sombre

![Écriture, thème sombre](direction-a/A-06-ecriture-sombre.jpg)

Variante sombre de A-01 : surfaces graphite, accent indigo éclairci, page en papier adouci pour garder le meilleur contraste.

## Faisabilité egui

- `SidePanel` gauche et droit (masquables), `TopBottomPanel` pour la barre du haut et la barre d'état : très bon ajustement.
- Onglets, listes, chips, `TextEdit` : composants standards ; le sélecteur segmenté est un groupe de `selectable_label`.
- Cartes : `Frame` avec bande colorée ; glisser-déposer via le DnD natif d'egui. Ombres et coins arrondis disponibles.
- Risque principal : **densité**. Deux colonnes de 240 et 290 px mangent la page sur un écran 13 pouces ; non testé à 1280x720 ni 1366x768. L'inspecteur à quatre onglets peut devenir un fourre-tout.
- Icônes : les maquettes utilisent des icônes au trait, l'app affiche les émojis en `?` (issue #15) ; police d'icônes à prévoir (SC-011).

## Défauts des maquettes à ne pas prendre pour des décisions

- `A-02` : les chips d'alias et d'apparitions portent des croix de suppression, ajoutées par le modèle.
- Quelques libellés (par exemple « Durcit le ton… ») sont de l'auteur des prompts, pas des chaînes de la spec.
- Notes, sources et scores sont fictifs ; « Le Bal des masques » est un contenu de démonstration.
- Textes parfois approximatifs, alignements non garantis, aucun comportement : rien ne vaut contrat d'implémentation.

## Greffes retenues (arbitrage du 2026-11-27)

Quatre greffes sur la direction A. Les maquettes B et C restent hors dépôt (`D:\StoryCraft-captures\ui-pistes-2026-11-27\`).
- **Diff IA dans la page** (greffe de B, maquette `D:\StoryCraft-captures\ui-pistes-2026-11-27\B-04-ia-diff.png`) : la proposition s'affiche sous la réplique concernée avec Accepter / Refuser / Variante suivante. Les sources restent citées dans l'inspecteur ; l'onglet IA garde l'historique. Pour SC-020.
- **Palette de commandes Ctrl+K dès SC-011** (maquette B-06) : recherche floue sur le catalogue de commandes existant (`engine.commands`), libellés français.
- **Vues théâtre de C, profil Théâtre uniquement, masquables** : ruban actes/scènes avec rôles présents, colonne Distribution, matrice « Qui est en scène ? ». Pour SC-012.
- **Panneau « Liens à vérifier »** : n'afficher que les ambiguïtés qui portent un lien (notes, ancres, fiches liées), avec un compteur des autres blocs ambigus qui reçoivent simplement un nouvel identifiant. Pour SC-005b.

## Provenance

- Images générées avec fal.ai, endpoint `openai/gpt-image-2.6/sunburst/edit`, à partir de captures de StoryCraft ; 1536x960, JPEG qualité 85. Pas de seed : rendus non reproductibles.
- Les trois directions, tous les prompts et les rejets sont hors dépôt : `D:/StoryCraft-captures/ui-pistes-2026-11-27/README.md`.
- Licence des images : `ATTRIBUTION.md`, section « StoryCraft design mock-ups ».

<details>
<summary>Prompts de la direction A (verbatim)</summary>

**A-01**
```text
Redesign this screenshot of a native desktop screenwriting app into a polished, high-fidelity UI mock-up of a product renamed 'StoryCraft'. Direction A, 'Atelier trois colonnes' (Navigator | page | Inspector). Output: a full 16:10 desktop application window, flat, crisp, pixel-sharp, no browser chrome, no device frame, no people, no emoji. ALL UI text in French.

Top bar: at left the wordmark 'StoryCraft' set in a sober semi-bold serif (just the word, with a tiny ink-drop dot, no logo of any other company), then breadcrumb 'Le Bal des masques  ·  Théâtre FR · A4'; centre a segmented switcher 'Écriture | Plan | Bible | Répétition' with 'Écriture' active; right a discreet 'Enregistré' indicator and a moon icon for dark mode.

Left column (about 240 px) titled 'NAVIGATEUR': a search field 'Rechercher…', tabs 'Scènes · Personnages · Notes · Signets' with 'Scènes' active, then a tree: 'ACTE I' > 'Prologue' > '1  Le jardin' (selected, highlighted in soft indigo) and '2  Le salon'; 'ACTE II' > '3  Le jardin' and '4  La cave'. Each scene row has a small coloured status dot and a tiny page count at the right edge.

Centre: a white A4 play page with a soft drop shadow on a light grey canvas, typewriter-style monospaced (Courier-like) text, professional formatting, containing exactly this text: small tag 'ACTE I › PROLOGUE'; heading 'SCÈNE 1 – LE JARDIN'; stage direction 'Un jardin à la française. Au fond, un banc de pierre. Un lampadaire éteint.'; centred cue 'LA COMTESSE', parenthetical '(s'éventant)', dialogue 'Quelle chaleur, mon cher Armand !'; cue 'ARMAND', '(entrant par la gauche)', 'Madame la Comtesse, vous êtes en avance.'; cue 'LA COMTESSE', 'Je suis toujours en avance sur mes regrets.'; then heading 'SCÈNE 2 – LE SALON' with a small yellow note marker in the left margin. A blinking text caret is visible after 'regrets.'.

Right column (about 290 px) titled 'INSPECTEUR' with tabs 'Scène · Personnage · Notes · IA' and 'Scène' active, showing labelled fields: 'Synopsis' (two lines of text), 'Objectif', 'Conflit', 'Enjeu' (each one short line), 'Personnages présents' as chips 'La Comtesse' and 'Armand', 'Durée estimée  4 min', tags 'jardin' 'été'. Bottom status bar: 'Scène 1 sur 4  ·  Page 3 sur 12  ·  138 mots'.

Visual style: calm, light, cool neutral greys with one indigo accent, 1 px dividers, 6 px rounded corners, only simple soft drop shadows, modern humanist sans-serif UI font. No gradients, no blur, no glassmorphism. The writing page is the hero; panels are quiet. Must look implementable in a native immediate-mode toolkit like egui.
```
**A-02**
```text
Same application and same visual language as this first image (StoryCraft, direction A 'Atelier trois colonnes': identical top bar, wordmark, left and right column styling, indigo accent, fonts, spacing, 6 px corners). Now show the BIBLE screen. Top switcher: 'Bible' active. Left column 'NAVIGATEUR' with tab 'Personnages' active: search field 'Rechercher…', list 'La Comtesse' (selected), 'Armand', 'Juliette', then a group 'LIEUX' with 'Le jardin', 'Le salon', 'La cave'. Centre (replaces the page): a white card on the light grey canvas, a character sheet titled 'La Comtesse', subtitle 'Personnage principal'. Sections: 'Alias' as chips 'Madame de Valmont', 'Hélène', 'la Comtesse'; 'Identité' rows 'Âge : 54 ans' with a solid green badge 'Canon', 'Fonction : Maîtresse de maison' with a green badge 'Canon'; 'Arc' as a horizontal two-step timeline 'Acte I · Le masque — elle maîtrise les apparences' then 'Acte II · La fissure — trois ans plus tard, elle perd le contrôle'; 'Relations' as a small table: 'Armand — ancien amant' badge 'Canon' source link 'Acte I, sc. 1'; 'Juliette — servante et confidente' badge 'Canon' source 'Acte I, sc. 2'; 'Le Comte — mari disparu' amber dashed-outline badge 'Hypothèse' source 'Note n° 3'. A small legend at the bottom: 'Canon = validé par l'auteur · Hypothèse = à confirmer'. Right column 'INSPECTEUR' with tab 'Personnage' active: 'Apparitions' scene chips 'Sc.1 Sc.2 Sc.3 Sc.4', 'Répliques  42', 'Notes liées  2', and a button 'Ouvrir dans la page'. Status bar: 'Bible · 3 personnages · 3 lieux'. Flat, crisp, pixel-sharp 16:10 desktop window, no browser chrome, no people, no emoji, no gradients, no blur. All UI text in French exactly as quoted. Implementable in egui.
```
**A-03**
```text
Same application and same visual language as this first image (StoryCraft, direction A 'Atelier trois colonnes': identical top bar, wordmark, left and right column styling, indigo accent, fonts, spacing). Now show the SCENE CARDS board synced with the navigator. Top switcher: 'Plan' active. Left column 'NAVIGATEUR' (tab 'Scènes') shows the same tree, with '2  Le salon' selected. Centre: a board on the light grey canvas with two group headings 'ACTE I' and 'ACTE II'. Under 'ACTE I' two cards: card '1  Le jardin' (coloured top band green, small status 'Rédigée', summary 'La Comtesse s'impatiente dans le jardin et accueille Armand.', character chips 'La Comtesse' 'Armand', footer 'p. 3 · 4 min'); card '2  Le salon' (selected, indigo outline, band blue, status 'En cours', summary 'Armand sort. Juliette apporte un plateau.', chips 'La Comtesse' 'Juliette', footer 'p. 4 · 3 min'). Under 'ACTE II' two cards: '3  Le jardin' (band orange, 'À réécrire', summary 'Trois ans plus tard. Les masques sont tombés.', chips 'La Comtesse' 'Armand', 'p. 8 · 5 min') and '4  La cave' (band grey, status 'Idée', summary 'Juliette découvre la cave.', chip 'Juliette', 'p. 10 · 2 min'). Card '3' is being dragged: slightly lifted with a soft shadow, with a thick indigo insertion line between cards 1 and 2 and a small tooltip 'Déplacer la scène 3 avant la scène 2 — identités et notes conservées'. Each card has a drag handle. A toolbar above the board: 'Filtrer…', 'Couleur', 'Statut', '+ Scène'. Right column 'INSPECTEUR' tab 'Scène' showing the fields of the selected scene 2 (Synopsis, Objectif, Conflit, Enjeu, Personnages présents, Durée estimée). Status bar 'Plan · 4 scènes · 14 min'. Flat, crisp, pixel-sharp 16:10 desktop window, no browser chrome, no people, no emoji, no gradients, no blur. All UI text in French exactly as quoted. Implementable in egui.
```
**A-04**
```text
Same application and same visual language as the FIRST image (StoryCraft, direction A 'Atelier trois colonnes'). The second image is only a rough reference of the old app's card layout; restyle everything in the first image's language. Now show an AI PROPOSAL reviewed as a diff, never auto-applied. Top switcher: 'Écriture' active. Left column: same Navigator. Centre: the same white play page; the last speech 'Je suis toujours en avance sur mes regrets.' is selected with a soft indigo highlight and the text is unchanged. Right column 'INSPECTEUR' with tab 'IA' active, showing a proposal card: header 'Dramaturge · Proposition 1 sur 3' with small tabs 'Variante 1 | Variante 2 | Variante 3'; request line 'Plus tendue, sans changer les faits'; a notice strip 'Aucune modification n'est appliquée au texte tant que vous n'acceptez pas.'; a diff block: 'Je suis toujours en avance' unchanged, then 'sur mes regrets.' in red with strikethrough on a pale red background, then 'sur mes regrets, Armand. Jamais sur mes remords.' in green on a pale green background; a short explanation 'Durcit le ton et nomme Armand ; aucun fait modifié.'; a 'Sources citées' list with three small linked rows 'Sc. 1 · réplique 4', 'Fiche La Comtesse (canon)', 'Note « ton »'; three buttons 'Accepter' (primary indigo), 'Refuser', 'Garder en note'; footer 'Contexte envoyé : scène 1 (1 240 jetons) · Modèle local · Coût : 0 €' and a link 'Annuler après acceptation : Ctrl+Z'. Flat, crisp, pixel-sharp 16:10 desktop window, no browser chrome, no people, no emoji, no gradients, no blur. All UI text in French exactly as quoted. Implementable in egui.
```
**A-05**
```text
Same application and same visual language as the FIRST image (StoryCraft, direction A 'Atelier trois colonnes': identical top bar, columns, indigo accent, fonts). The second image is only a rough reference of how script notes look in the old app; restyle in the first image's language. Now show the panel 'Liens à vérifier' after the file was edited outside StoryCraft. Top bar shows a small amber pill 'Modifié hors de StoryCraft'. Left column 'NAVIGATEUR' with tab 'Notes' active and a small badge '3'. Centre: the white play page (same scene text) where two passages are marked with coloured underline and a small numbered marker. Right column 'INSPECTEUR' with tab 'Notes' active and a sub-header 'Liens à vérifier  (3)', a summary row 'Orpheline 1 · Ambiguë 1 · À confirmer 1', then three cards: (1) red label 'Note orpheline' — « Ajouter un bruit de cigales » — 'Ancre perdue : la réplique a été supprimée.' with buttons 'Rattacher…' 'En note de scène' 'Supprimer'; (2) amber label 'Ancre ambiguë' — « Vérifier le ton d'Armand » — two candidate passages with radio buttons: 'Sc.1 · « Madame la Comtesse, vous êtes en avance. »  82 %' and 'Sc.4 · « Madame la Comtesse, vous êtes en avance… »  74 %', button 'Valider le passage'; (3) blue label 'À confirmer' — « Éventail : accessoire à prévoir » — 'Réattachée automatiquement à Sc.1 · réplique 2 (confiance élevée).' with buttons 'Confirmer' 'Choisir un autre passage'. Footer text 'Rien n'est supprimé sans votre accord.' Flat, crisp, pixel-sharp 16:10 desktop window, no browser chrome, no people, no emoji, no gradients, no blur. All UI text in French exactly as quoted. Implementable in egui.
```
**A-06**
```text
Dark-theme variant of this exact screen (StoryCraft, direction A 'Atelier trois colonnes'). Keep the layout, text, labels, fonts, spacing and French content strictly identical; only change the theme. Dark theme: charcoal graphite surfaces (slightly blue-tinted), panels a step lighter than the canvas, 1 px subtle dividers, the indigo accent lightened for contrast, light grey UI text. The screenplay page itself stays a paper page but dimmed to a soft warm off-white with dark Courier-style text, so the writing remains the brightest and most readable element. The selected scene row, active tabs and note marker keep their meaning with adapted colours. Add a small sun icon at the top right (instead of the moon) to switch back to the light theme. Flat, crisp, pixel-sharp 16:10 desktop window, no gradients, no blur, no emoji. Implementable in egui.
```
</details>
