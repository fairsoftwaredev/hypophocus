//! The "Seedlings and groups" fields: which seedlings to analyse, which to
//! leave out, and named groups, as typed [comma-separated numbers], read
//! into what goes into settings.toml [`select`, `exclude`, `[groups]`,
//! `[group_colours]`].

use std::collections::BTreeMap;

/// Colour-blind-safe colours offered for groups [the graphs' defaults,
/// in their order], with names.
pub const PALETTE: [([u8; 3], &str); 7] = [
    (hypophocus::plot::SERIES_COLOURS[0], "blue"),
    (hypophocus::plot::SERIES_COLOURS[1], "orange"),
    (hypophocus::plot::SERIES_COLOURS[2], "bluish green"),
    (hypophocus::plot::SERIES_COLOURS[3], "vermillion"),
    (hypophocus::plot::SERIES_COLOURS[4], "reddish purple"),
    (hypophocus::plot::SERIES_COLOURS[5], "sky blue"),
    (hypophocus::plot::SERIES_COLOURS[6], "black"),
];

/// The fields as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields {
    /// Only these seedlings [empty: all]
    pub include: String,
    /// Leave these out
    pub exclude: String,
    pub groups: Vec<GroupField>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroupField {
    pub name: String,
    pub numbers: String,
    /// Picked colour [None: by its place, as in the graphs]
    pub colour: Option<[u8; 3]>,
}

/// What the fields mean, as settings.toml holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picked {
    pub include: Vec<usize>,
    pub exclude: Vec<usize>,
    pub groups: Vec<(String, Vec<usize>)>,
    /// Picked colours of groups [`[group_colours]`]
    pub colours: BTreeMap<String, [u8; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Taken care of [e.g. a number typed twice, counted once]
    Info,
    /// Part of what was typed is not used
    Warn,
    /// Not saved, and the analysis can't run until it is fixed
    Block,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub level: Level,
    pub text: String,
}

/// How a seedling is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// In group number `i` [the order in the sidebar and the graphs]
    Group(usize),
    /// Analysed, in no group
    Plain,
    /// Left out [leave out, or not among "only these"]
    LeftOut,
}

impl Picked {
    /// Colour of group `i`: as picked, else by its place [as the graphs].
    pub fn colour(&self, i: usize) -> [u8; 3] {
        self.groups
            .get(i)
            .and_then(|(name, _)| self.colours.get(name))
            .copied()
            .unwrap_or_else(|| hypophocus::plot::default_colour(i))
    }

    pub fn kind(&self, n: usize) -> Kind {
        if self.exclude.contains(&n) {
            return Kind::LeftOut;
        }
        if let Some(i) = self.groups.iter().position(|(_, v)| v.contains(&n)) {
            return Kind::Group(i);
        }
        if !self.include.is_empty() && !self.include.contains(&n) {
            return Kind::LeftOut;
        }
        Kind::Plain
    }
}

impl Fields {
    /// Colour of group row `i`: as picked, else by its place.
    pub fn colour(&self, i: usize) -> [u8; 3] {
        self.groups[i]
            .colour
            .unwrap_or_else(|| hypophocus::plot::default_colour(i))
    }

    /// A new, empty group, in the first offered colour no other group has.
    pub fn add_group(&mut self) {
        let used: Vec<[u8; 3]> = (0..self.groups.len()).map(|i| self.colour(i)).collect();
        let colour = PALETTE
            .iter()
            .map(|(c, _)| *c)
            .find(|c| !used.contains(c))
            .unwrap_or_else(|| hypophocus::plot::default_colour(self.groups.len()));
        self.groups.push(GroupField {
            colour: Some(colour),
            ..Default::default()
        });
    }
}

/// Numbers separated by commas [spaces around them ignored]: the numbers
/// [each once, in the order typed], those typed more than once, and the
/// parts that are no seedling number.
pub fn parse_numbers(s: &str) -> (Vec<usize>, Vec<usize>, Vec<String>) {
    let (mut v, mut twice, mut bad) = (Vec::new(), Vec::new(), Vec::new());
    for part in s.split(',') {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        match t.parse::<usize>() {
            Ok(n) if n >= 1 => {
                if v.contains(&n) {
                    if !twice.contains(&n) {
                        twice.push(n);
                    }
                } else {
                    v.push(n);
                }
            }
            _ => bad.push(t.to_string()),
        }
    }
    (v, twice, bad)
}

fn list(v: &[usize]) -> String {
    v.iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The fields as typed, back from what settings.toml holds.
pub fn fields(p: &Picked) -> Fields {
    Fields {
        include: list(&p.include),
        exclude: list(&p.exclude),
        groups: p
            .groups
            .iter()
            .map(|(name, v)| GroupField {
                name: name.clone(),
                numbers: list(v),
                colour: p.colours.get(name).copied(),
            })
            .collect(),
    }
}

/// What the fields mean, and what the user should know about them.
/// `max`: the highest seedling number, once known [after an analysis].
pub fn resolve(f: &Fields, max: Option<usize>) -> (Picked, Vec<Notice>) {
    let mut notes = Vec::new();
    let mut note = |level, text: String| notes.push(Notice { level, text });
    let field = |label: &str, s: &str, note: &mut dyn FnMut(Level, String)| {
        let (v, twice, bad) = parse_numbers(s);
        if !twice.is_empty() {
            note(
                Level::Info,
                format!("{label}: {} typed twice, counted once.", list(&twice)),
            );
        }
        for b in bad {
            let hint = if b.contains(char::is_whitespace) {
                " [put commas between the numbers]"
            } else {
                ""
            };
            note(
                Level::Warn,
                format!("{label}: '{b}' is not a seedling number and is ignored{hint}."),
            );
        }
        if let Some(max) = max {
            let unknown: Vec<usize> = v.iter().copied().filter(|&n| n > max).collect();
            if !unknown.is_empty() {
                note(
                    Level::Block,
                    format!(
                        "{label}: there is no seedling {} [1 to {max}].",
                        list(&unknown)
                    ),
                );
            }
        }
        v
    };
    let include = field("Only these", &f.include, &mut note);
    let exclude = field("Leave out", &f.exclude, &mut note);
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    let mut colours = BTreeMap::new();
    for (i, g) in f.groups.iter().enumerate() {
        let name = g.name.trim().to_string();
        let label = if name.is_empty() {
            format!("Group {}", i + 1)
        } else {
            format!("Group '{name}'")
        };
        let v = field(&label, &g.numbers, &mut note);
        if name.is_empty() {
            if !v.is_empty() {
                note(
                    Level::Warn,
                    format!("{label} has no name: it is not used until it has one."),
                );
            }
            continue;
        }
        if groups.iter().any(|(n, _)| *n == name) {
            note(
                Level::Warn,
                format!("{label}: there is a group of that name already; only the first is used."),
            );
            continue;
        }
        if let Some((other, _)) =
            groups.iter().find(|(n, _)| hypophocus::plate::same_files(n, &name))
        {
            note(
                Level::Block,
                format!("{label}: its result files would have the same names as those of '{other}'. Rename one of them."),
            );
        }
        // A seedling belongs to one group only
        for (other, w) in &groups {
            let both: Vec<usize> = v.iter().copied().filter(|n| w.contains(n)).collect();
            if !both.is_empty() {
                note(
                    Level::Block,
                    format!(
                        "{label}: seedling {} is also in group '{other}'. Take it out of one of them.",
                        list(&both)
                    ),
                );
            }
        }
        let keep = v;
        if keep.is_empty() {
            continue;
        }
        let out: Vec<usize> = keep
            .iter()
            .copied()
            .filter(|n| exclude.contains(n))
            .collect();
        if !out.is_empty() {
            note(
                Level::Block,
                format!(
                    "{label}: seedling {} is also in Leave out. Take it out of one of them.",
                    list(&out)
                ),
            );
        }
        if let Some(c) = g.colour {
            colours.insert(name.clone(), c);
        }
        groups.push((name, keep));
    }
    notes.sort_by(|a, b| b.level.cmp(&a.level));
    (
        Picked {
            include,
            exclude,
            groups,
            colours,
        },
        notes,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: &str, numbers: &str) -> GroupField {
        GroupField {
            name: name.into(),
            numbers: numbers.into(),
            colour: None,
        }
    }

    #[test]
    fn numbers_with_spaces_and_duplicates() {
        assert_eq!(
            parse_numbers("1,4,5,23 ,26, 4,,"),
            (vec![1, 4, 5, 23, 26], vec![4], vec![])
        );
        assert_eq!(
            parse_numbers("3, 4 5, x, 0"),
            (vec![3], vec![], vec!["4 5".into(), "x".into(), "0".into()])
        );
    }

    #[test]
    fn resolve_follows_the_rules() {
        let f = Fields {
            include: String::new(),
            exclude: "9".into(),
            groups: vec![
                group("Col-0", "3, 4, 4"),
                group("phot1", "4, 15"),
                group("", "20"),
                group("empty", ""),
            ],
        };
        let (p, notes) = resolve(&f, Some(56));
        assert_eq!(
            p.groups,
            vec![("Col-0".into(), vec![3, 4]), ("phot1".into(), vec![4, 15])],
            "no name or no numbers: not used"
        );
        assert!(notes.iter().any(|n| n.text.contains("typed twice")));
        assert!(notes.iter().any(|n| n.text.contains("has no name")));
        // In two groups: blocks
        let two: Vec<_> = notes.iter().filter(|n| n.level == Level::Block).collect();
        assert_eq!(two.len(), 1, "{notes:?}");
        assert!(two[0].text.contains("seedling 4 is also in group 'Col-0'"));
        let mut f = f;
        f.groups[1].numbers = "15".into();
        let (_, notes) = resolve(&f, Some(56));
        assert!(notes.iter().all(|n| n.level < Level::Block));
        // In a group and left out, or no such seedling: blocks
        let mut g = f.clone();
        g.exclude = "15, 99".into();
        let (_, notes) = resolve(&g, Some(56));
        let blocks: Vec<_> = notes.iter().filter(|n| n.level == Level::Block).collect();
        assert_eq!(blocks.len(), 2, "{notes:?}");
        assert_eq!(notes[0].level, Level::Block, "the worst first");
        // The highest number is not known before an analysis
        let (_, notes) = resolve(&g, None);
        assert_eq!(notes.iter().filter(|n| n.level == Level::Block).count(), 1);
    }

    #[test]
    fn kinds_and_round_trip() {
        let p = Picked {
            include: vec![1, 2],
            exclude: vec![2],
            groups: vec![("A".into(), vec![7]), ("B".into(), vec![8])],
            colours: [("B".to_string(), [1, 2, 3])].into(),
        };
        assert_eq!(p.kind(1), Kind::Plain);
        assert_eq!(p.kind(2), Kind::LeftOut);
        assert_eq!(p.kind(7), Kind::Group(0), "a group is analysed");
        assert_eq!(p.kind(3), Kind::LeftOut, "not among only these");
        assert_eq!(resolve(&fields(&p), None).0, p);
        assert_eq!(p.colour(0), hypophocus::plot::SERIES_COLOURS[0]);
        assert_eq!(p.colour(1), [1, 2, 3]);
    }

    #[test]
    fn new_groups_get_a_free_colour() {
        let mut f = Fields::default();
        f.add_group();
        f.add_group();
        assert_eq!(f.colour(0), PALETTE[0].0);
        assert_eq!(f.colour(1), PALETTE[1].0);
        f.groups.remove(0);
        f.add_group();
        assert_eq!(f.colour(1), PALETTE[0].0, "the blue is free again");
    }
}
