# Installer et désinstaller sans perdre les projets (SC-018, gate S1, critère 7)

Décision du 2026-11-30 : StoryCraft pour Windows est une **archive zip portable**, sans installateur. Installer = décompresser où l'on veut ; désinstaller = supprimer le dossier. Rien n'est publié : l'archive se construit en local.

Ce que les tests automatiques prouvent : le zip contient `storycraft.exe` et ses notices sans marqueur `portable` (`xtask/src/dist.rs`), et sans ce marqueur les réglages et les données vont dans les dossiers de l'utilisateur, jamais à côté du programme (`crates/control-key/src/lib.rs`, test `an_exe_folder_without_a_marker_is_never_written_to`). Ce qui reste à voir sur une vraie machine Windows est ci-dessous.

Mode d'emploi : noter pour chaque ligne `OK`, `KO` (capture, étapes) ou `N/A`.

## Construire l'archive

| # | Étape | Résultat attendu |
| --- | --- | --- |
| I1 | Dans le dépôt, sous Windows : `cargo xtask dist-windows` | La commande se termine sans erreur et affiche le chemin `target\dist\StoryCraft-<version>-windows-x64.zip`, sa taille et la liste des fichiers |
| I2 | Ouvrir l'archive dans l'Explorateur | Un seul dossier `StoryCraft` contenant `storycraft.exe`, `LISEZMOI.txt`, `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `ATTRIBUTION.md` et `licences\` (trois fichiers `OFL`). Pas de fichier `portable` |

## Installer, travailler, désinstaller, réinstaller

| # | Étape | Résultat attendu |
| --- | --- | --- |
| I3 | Décompresser l'archive dans `C:\Temp\sc` | `C:\Temp\sc\StoryCraft\storycraft.exe` existe. Noter la liste des fichiers du dossier (`dir /s /b C:\Temp\sc`) |
| I4 | Lancer `C:\Temp\sc\StoryCraft\storycraft.exe` | La fenêtre s'ouvre sans demander de droits d'administrateur |
| I5 | Créer un projet enrichi dans `Documents` (par exemple `Documents\essai.storycraft`) : un script de quelques scènes, une fiche de personnage dans la bible, une note, une version enregistrée | Le projet s'enregistre ; l'état de la barre d'état ne signale aucune erreur |
| I6 | Changer un réglage (la langue, par exemple), puis quitter StoryCraft | La fenêtre se ferme sans message |
| I7 | Comparer `dir /s /b C:\Temp\sc` avec la liste de I3 | Aucun fichier ni dossier de plus : StoryCraft n'a rien écrit à côté du programme |
| I8 | Vérifier `%APPDATA%\storycraft\config.toml` et `%LOCALAPPDATA%\storycraft` | Le réglage changé en I6 est dans `config.toml` ; les données (récupération, dictionnaire) sont sous `%LOCALAPPDATA%\storycraft` |
| I9 | Supprimer `C:\Temp\sc` | Le dossier disparaît entièrement (aucun fichier verrouillé après la fermeture) ; `Documents\essai.storycraft` est intact |
| I10 | Décompresser la même archive ailleurs (par exemple `C:\Temp\sc2`) et lancer `storycraft.exe` | La langue changée en I6 est conservée (les réglages vivent dans le profil, pas dans le dossier supprimé) |
| I11 | Ouvrir `Documents\essai.storycraft` | Tout y est : scènes, fiche de la bible, note, version enregistrée |
| I12 | Quitter, puis relancer l'étape I7 sur `C:\Temp\sc2` | Toujours aucun fichier de plus que dans l'archive |

## Dossier non modifiable

| # | Étape | Résultat attendu |
| --- | --- | --- |
| I13 | Décompresser dans un dossier en lecture seule (propriétés du dossier, ou un lecteur monté en lecture seule) et lancer StoryCraft | StoryCraft démarre et fonctionne ; aucun message d'erreur sur le dossier du programme |
