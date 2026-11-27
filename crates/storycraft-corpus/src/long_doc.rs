//! Deterministic long Fountain document (no randomness, no clock).

/// Build a Fountain source of `scenes` scenes of mixed content (about 1 page per 1.2 scenes).
pub fn fountain(scenes: usize) -> String {
    let mut s = String::from("Title: Le long métrage\nAuthor: Corpus\n\n");
    for i in 0..scenes {
        if i % 20 == 0 {
            s.push_str(&format!("# ACTE {}\n\n", i / 20 + 1));
        }
        let place = ["CUISINE", "SALON", "JARDIN", "CAVE", "PHARE"][i % 5];
        let time = if i % 2 == 0 { "JOUR" } else { "NUIT" };
        s.push_str(&format!("INT. {place} {i} - {time}\n\n"));
        s.push_str("Un long paragraphe d'action décrit la lumière qui change, les ombres sur le mur, et le bruit lointain d'une porte qui claque dans l'escalier.\n\n");
        for k in 0..4 {
            let who = if k % 2 == 0 { "CLARA" } else { "MARC" };
            s.push_str(&format!("{who}\n"));
            if k == 1 {
                s.push_str("(à voix basse)\n");
            }
            s.push_str(&format!(
                "Réplique numéro {i}.{k} : « l'œuvre n'est jamais finie, tu le sais bien, il faut continuer à écrire jusqu'au bout ».\n\n"
            ));
        }
        if i % 7 == 0 {
            s.push_str("CUT TO:\n\n");
        }
    }
    s
}
