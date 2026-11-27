//! A random external editor: the same paragraph-level edits for the calibration and the timing.

use scriptcraft_doc::{BlockId, Element, Para};

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
}

const WORDS: &[&str] = &[
    "la", "porte", "claque", "dans", "le", "couloir", "pendant", "que", "Marc", "cherche", "ses", "clés", "sans", "un", "mot", "elle", "regarde",
    "par", "la", "fenêtre", "et", "attend", "que", "la", "pluie", "cesse", "enfin", "le", "chien", "aboie", "quelque", "part", "dehors", "il",
    "fait", "nuit",
];

fn sentence(rng: &mut Rng) -> String {
    let n = 7 + rng.below(8);
    let mut words: Vec<&str> = (0..n).map(|_| *rng.pick(WORDS)).collect();
    words.push("encore");
    let mut s = words.join(" ");
    s.push('.');
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// A paragraph with the id of the saved block it descends from, if any.
#[derive(Clone)]
pub struct Item {
    pub para: Para,
    pub truth: Option<BlockId>,
    /// The saved block this one was copied from, when it is a copy: the file cannot tell which
    /// of a block and its verbatim copy is the original.
    pub origin: Vec<BlockId>,
}

impl Item {
    /// Every saved block this paragraph's text may come from.
    pub fn lineage(&self) -> Vec<BlockId> {
        self.truth.into_iter().chain(self.origin.iter().copied()).collect()
    }
}

fn scene_ranges(items: &[Item]) -> Vec<std::ops::Range<usize>> {
    let heads: Vec<usize> = (0..items.len()).filter(|&i| items[i].para.element == Element::SceneHeading).collect();
    heads.iter().enumerate().map(|(k, &h)| h..heads.get(k + 1).copied().unwrap_or(items.len())).collect()
}

fn minor_edit(text: &str, rng: &mut Rng) -> String {
    let words: Vec<&str> = text.split(' ').collect();
    let mut out: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    let k = rng.below(out.len());
    match rng.below(3) {
        0 => out[k] = format!("{}{}", out[k], "s"),
        1 => out.insert(k, rng.pick(WORDS).to_string()),
        _ => {
            out.remove(k);
        }
    }
    out.join(" ")
}

/// Apply one random external edit; `false` when the draw was not applicable.
pub fn edit(items: &mut Vec<Item>, rng: &mut Rng, copies: bool) -> bool {
    let ranges = scene_ranges(items);
    if ranges.is_empty() {
        return false;
    }
    let actions: Vec<usize> = (0..items.len()).filter(|&i| items[i].para.element == Element::Action && items[i].para.text.len() > 25).collect();
    let dialogues: Vec<usize> = (0..items.len()).filter(|&i| items[i].para.element == Element::Dialogue && items[i].para.text.len() > 25).collect();
    let prose: Vec<usize> = actions.iter().chain(&dialogues).copied().collect();
    match rng.below(11) {
        0 | 1 if !prose.is_empty() => {
            let i = *rng.pick(&prose);
            items[i].para.text = minor_edit(&items[i].para.text, rng);
        }
        2 if !prose.is_empty() => {
            let i = *rng.pick(&prose);
            items[i].para.text = sentence(rng);
            items[i].truth = None;
        }
        3 if !actions.is_empty() => {
            let i = *rng.pick(&actions);
            items.remove(i);
        }
        4 if ranges.len() > 1 => {
            let r = rng.pick(&ranges).clone();
            items.drain(r);
        }
        5 if ranges.len() > 1 => {
            let r = rng.pick(&ranges).clone();
            let moved: Vec<Item> = items.drain(r).collect();
            let at = rng.pick(&scene_ranges(items)).start;
            items.splice(at..at, moved);
        }
        6 if copies => {
            let r = rng.pick(&ranges).clone();
            let copy: Vec<Item> = items[r].iter().map(|it| Item { para: it.para.clone(), truth: None, origin: it.lineage() }).collect();
            let at = rng.pick(&scene_ranges(items)).start;
            items.splice(at..at, copy);
        }
        7 if copies && !actions.is_empty() => {
            let i = *rng.pick(&actions);
            let copy = Item { para: items[i].para.clone(), truth: None, origin: items[i].lineage() };
            let at = *rng.pick(&actions);
            items.insert(at, copy);
        }
        8 if !actions.is_empty() => {
            let at = *rng.pick(&actions);
            items.insert(at, Item { para: Para::new(Element::Action, sentence(rng)), truth: None, origin: Vec::new() });
        }
        9 if !actions.is_empty() => {
            let i = *rng.pick(&actions);
            let text = items[i].para.text.clone();
            let cut = text.match_indices(". ").map(|(k, _)| k + 1).filter(|&k| k >= 20 && text.len() - k >= 20).collect::<Vec<_>>();
            if cut.is_empty() {
                return false;
            }
            let k = *rng.pick(&cut);
            items[i].para.text = text[..k].trim().to_string();
            items.insert(i + 1, Item { para: Para::new(Element::Action, text[k..].trim()), truth: None, origin: items[i].lineage() });
        }
        10 => {
            let pairs: Vec<usize> = (0..items.len().saturating_sub(1))
                .filter(|&i| {
                    items[i].para.element == Element::Action && items[i + 1].para.element == Element::Action && items[i].para.text.len() > 20
                })
                .collect();
            if pairs.is_empty() {
                return false;
            }
            let i = *rng.pick(&pairs);
            let next = items.remove(i + 1);
            let joined = next.lineage();
            items[i].origin.extend(joined);
            items[i].para.text = format!("{} {}", items[i].para.text, next.para.text);
        }
        _ => return false,
    }
    true
}
