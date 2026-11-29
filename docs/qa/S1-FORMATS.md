# Vérifications manuelles des formats (SC-017, gate S1)

Ce que les tests automatiques ne peuvent pas prouver sur les imports, les exports et leurs fenêtres : un vrai fichier Final Draft, un vrai lecteur de PDF, l'aspect des trois mises en page de répliques, le gestionnaire de fichiers du système. Les preuves automatiques sont dans `crates/engine/src/tests_conversion.rs`, `tests_import.rs`, `crates/storycraft-corpus/tests/conversion.rs` et `imports.rs`, `crates/ui-egui/tests/ui_export.rs` et `ui_import.rs`.

Mode d'emploi : une machine, un fichier de test, noter pour chaque ligne `OK`, `KO` (capture, étapes) ou `N/A`. Rien de cette liste n'est publié ni envoyé.

## Final Draft (nécessite un exemplaire de Final Draft ou un fichier `.fdx` d'un autre auteur)

| # | Vérification | Résultat attendu |
| --- | --- | --- |
| F1 | Exporter une pièce (`theatre-fr`) en FDX, l'ouvrir dans Final Draft | Le texte, les actes et les scènes sont là. Le style de réplique, le papier A4 et les étiquettes de production sont ignorés ou approchés, comme la fenêtre d'export l'annonçait (blocs « Gardé, mais ignoré par les autres logiciels ») |
| F2 | Exporter avec la case « Garder les notes dans le texte » cochée, puis décochée | Cochée : les notes arrivent comme notes de scénario de Final Draft. Décochée : aucune note, et le compte rendu disait « laissée hors du fichier » |
| F3 | Ouvrir dans StoryCraft un `.fdx` enregistré par Final Draft (étiquettes, notes libres, texte supprimé) | La fenêtre « Ouvert avec conversion » liste ce qui n'est pas gardé tel quel ; Annuler laisse le script ouvert intact |
| F4 | Sur ce fichier, modifier puis enregistrer | StoryCraft demande d'abord (« L'enregistrement ferait perdre des données ») et garde l'original octet pour octet dans le dossier `pristine` |
| F5 | Les paragraphes de vers : exporter une réplique en vers en FDX, l'ouvrir dans Final Draft | Noter si le saut de ligne littéral est rendu (forme non confirmée, `docs/fdx-format.md`) |

## PDF (un vrai lecteur : Acrobat, Aperçu, un navigateur)

| # | Vérification | Résultat attendu |
| --- | --- | --- |
| P1 | Exporter un scénario de film (Letter) | Toutes les pages en Letter ; `(MORE)` et `(CONT'D)` aux sauts de réplique |
| P2 | Exporter une pièce (A4) avec chacune des trois mises en page : centré, en ligne, en gras | A4 ; la mise en page correspond au style choisi ; pas de `(MORE)` |
| P3 | Une pièce avec un projet et une bible : exporter une première fois sans cocher « Imprimer aussi les descriptions de la bible qui ne sont pas canon », une seconde fois en la cochant | Première fois : seules les descriptions canon sont sur la page de distribution. Seconde : toutes. Le compte rendu écartait/imprimait le même nombre |
| P4 | Un texte avec un drapeau (U+1F1EB U+1F1F7) ou une espace fine | Le compte rendu annonce les caractères sans glyphe ; le PDF montre un glyphe manquant |
| P5 | Choisir un rôle à surligner (texte comédien) | Les répliques du rôle sont surlignées, la distribution aussi |

## Fenêtres

| # | Vérification | Résultat attendu |
| --- | --- | --- |
| W1 | Dans un projet, « Afficher le dossier du projet » (fenêtre d'export) sur Windows, macOS, Linux | Le gestionnaire de fichiers s'ouvre sur le dossier `.storycraft` ; le bouton n'existe pas hors projet ni dans le navigateur |
| W2 | Dans un projet, le sélecteur de fichier d'export | Il s'ouvre sur `<projet>/exports` avec `<titre>.<extension>` |
| W3 | Clavier seul : Tab jusqu'à « Exporter », Entrée ; Échap ferme la fenêtre sans écrire | Fichier écrit dans le premier cas, rien dans le second |
| W4 | Les trois langues (français, anglais, russe) | Aucune ligne de compte rendu en anglais dans la fenêtre française ou russe |
| W5 | Glisser un `.fdx` ou un `.docx` sur la fenêtre | La même fenêtre « Ouvert avec conversion » apparaît avant le remplacement du script |

## Après un export avec pertes

Vérifier que la barre d'état commence par « Laissé hors de l'export : N » quand l'export a laissé des éléments de côté, et qu'elle ne le dit pas quand il n'a rien perdu.
