//! Bounded, conjunctive spelling rules from a dictionary bundle.
use super::{changed, plain_vowel, supported_swap};

#[derive(Debug, Default)]
pub(super) struct Rules {
    pub(super) endings: Vec<(String, String)>,
    pub(super) calibration: Option<(f64, f64)>,
    pub(super) options: Vec<String>,
    keep: Vec<Test>,
    stages: [Vec<(f64, Vec<Test>)>; 2],
}

#[derive(Debug)]
enum Test {
    Left(Vec<String>),
    Word(Vec<String>),
    Input(Vec<String>),
    Initial(bool),
    NextUpper,
    Inflection(String),
    LeftEnding(String),
    Edit(String, String),
    Prefix(String, String),
    Suffix(String, String),
    Fold,
    ReplaceFold(char, char),
    Double,
    Accent,
    Swap(usize),
    Count(u64),
    Pair(u32),
    Guard(u32),
    Competitive,
    Longer(String),
    Shorter(String),
    Not(Box<Self>),
}

fn parts(arg: &str) -> Option<(String, String)> {
    let (a, b) = arg.split_once(':')?;
    (a != b && !b.contains(':')).then(|| (a.into(), b.into()))
}

impl Test {
    fn parse(field: &str) -> Option<Self> {
        let (key, arg) = field.strip_prefix('!').unwrap_or(field).split_once('=')?;
        if arg.is_empty() {
            return None;
        }
        let list = || arg.split(',').map(String::from).collect();
        let test = match key {
            "left" => Self::Left(list()),
            "word" => Self::Word(list()),
            "initial" if matches!(arg, "upper" | "lower") => Self::Initial(arg == "upper"),
            "right" if arg == "upper" => Self::NextUpper,
            "inflection" => Self::Inflection(arg.into()),
            "left-ending" => Self::LeftEnding(arg.into()),
            "input" => Self::Input(list()),
            "edit" | "prefix" | "suffix" => {
                let (a, b) = parts(arg)?;
                match key {
                    "edit" if !a.is_empty() => Self::Edit(a, b),
                    "suffix" => Self::Suffix(a, b),
                    "prefix" => Self::Prefix(a, b),
                    _ => return None,
                }
            }
            "fold" if arg == "accent" => Self::Fold,
            "fold" if arg == "double" => Self::Double,
            "fold" => {
                let (a, b) = parts(arg)?;
                if a.chars().count() != 1 || b.chars().count() != 1 {
                    return None;
                }
                Self::ReplaceFold(a.chars().next()?, b.chars().next()?)
            }
            "has" if arg == "accent" => Self::Accent,
            "swap" => Self::Swap(arg.parse().ok()?),
            "count" if arg == "leader" => Self::Competitive,
            "count" => Self::Count(arg.parse().ok()?),
            "pair" => Self::Pair(arg.parse().ok()?),
            "guard" => Self::Guard(arg.parse().ok()?),
            "longer" => Self::Longer(arg.into()),
            "shorter" => Self::Shorter(arg.into()),
            _ => return None,
        };
        Some(if field.starts_with('!') {
            Self::Not(Box::new(test))
        } else {
            test
        })
    }

    fn spelling(&self, t: &str, w: &str) -> bool {
        match self {
            Self::Fold => !w.is_ascii() && w.chars().map(plain_vowel).eq(t.chars()),
            Self::ReplaceFold(a, b) => {
                t.contains(*a)
                    && w.chars()
                        .map(plain_vowel)
                        .eq(t.chars().map(|c| if c == *a { *b } else { c }))
            }
            Self::Double => {
                t.is_ascii()
                    && t.len() == w.chars().count() + 1
                    && t.as_bytes().windows(2).enumerate().any(|(i, p)| {
                        p[0] == p[1]
                            && w.chars()
                                .map(plain_vowel)
                                .eq(t[..i].chars().chain(t[i + 1..].chars()))
                    })
            }
            _ => false,
        }
    }

    fn matches(&self, c: &Candidate<'_>) -> bool {
        let (typo, word) = (c.typo, c.word);
        match self {
            Self::Left(ls) => c
                .left
                .is_some_and(|l| ls.iter().any(|s| s == "*" || s == l)),
            Self::Word(ls) => ls.iter().any(|s| word.ends_with(s)),
            Self::Initial(upper) => {
                if *upper {
                    typo.starts_with(char::is_uppercase)
                } else {
                    typo.starts_with(char::is_lowercase)
                }
            }
            Self::NextUpper => c.next_upper,
            Self::LeftEnding(end) => c
                .left
                .is_some_and(|s| s.len() > end.len() && s.ends_with(end)),
            Self::Inflection(chars) => c.head.iter().any(|other| {
                other
                    .strip_prefix(word)
                    .is_some_and(|ending| ending.chars().count() == 1 && chars.contains(ending))
            }),
            Self::Input(ls) => ls.iter().any(|s| typo.ends_with(s)),
            Self::Edit(a, b) => changed(typo, word, a, b),
            Self::Suffix(a, b) => typo
                .strip_suffix(a)
                .is_some_and(|stem| word.strip_suffix(b) == Some(stem)),
            Self::Prefix(a, b) => typo
                .strip_prefix(a)
                .is_some_and(|stem| word.strip_prefix(b) == Some(stem)),
            Self::Accent => !word.is_ascii(),
            Self::Swap(n) => c.input.len() >= *n && supported_swap(c.input, word, &c.freq),
            Self::Count(n) => (c.freq)(word) >= *n,
            Self::Competitive => (c.freq)(word) >= c.lead_count,
            Self::Pair(n) => c.pair >= *n,
            Self::Guard(n) => c.lead_pair < *n || c.pair > 0,
            Self::Longer(s) => c
                .head
                .iter()
                .any(|other| other.strip_suffix(s) == Some(word)),
            Self::Shorter(s) => word
                .strip_suffix(s)
                .is_some_and(|stem| c.head.iter().any(|other| other == stem)),
            Self::Not(test) => !test.matches(c),
            _ => self.spelling(typo, word),
        }
    }
}

struct Candidate<'a> {
    typo: &'a str,
    input: &'a [char],
    word: &'a str,
    left: Option<&'a str>,
    head: &'a [String],
    freq: &'a dyn Fn(&str) -> u64,
    lead_count: u64,
    pair: u32,
    lead_pair: u32,
    next_upper: bool,
}

impl Rules {
    pub(super) fn parse(text: &str, locale: &str) -> Option<Self> {
        if text.len() > 16384 {
            return None;
        }
        let mut lines = text.lines();
        if lines.next()? != format!("ferrolex-rules-v1\t{locale}") {
            return None;
        }
        let mut rules = Self::default();
        for (i, line) in lines
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .enumerate()
        {
            if i >= 64 || line.len() > 512 {
                return None;
            }
            let fields: Vec<_> = line.split('\t').collect();
            match fields.as_slice() {
                ["calibration", weight, scale] if rules.calibration.is_none() => {
                    let weight = super::weight(weight)?;
                    let scale = super::weight(scale)?;
                    if !(0.0..=10.).contains(&weight) || scale <= 0. {
                        return None;
                    }
                    rules.calibration = Some((weight, scale));
                }
                ["generate", a, b]
                    if !a.is_empty()
                        && !b.is_empty()
                        && a.len() <= 32
                        && b.len() <= 32
                        && [a, b].iter().all(|s| s.chars().all(char::is_alphabetic))
                        && rules.endings.len() < 8 =>
                {
                    rules.endings.push(((*a).into(), (*b).into()));
                }
                [
                    "option",
                    key @ ("expand" | "protect-first" | "regional" | "full-search"
                    | "noun-evidence" | "split-penalty" | "initial-swap"),
                ] => rules.options.push((*key).into()),
                ["keep", field] if field.starts_with("fold=") => {
                    rules.keep.push(Test::parse(field)?);
                }
                [stage @ ("score" | "late"), weight, conditions @ ..]
                    if (1..=8).contains(&conditions.len()) =>
                {
                    let value = super::weight(weight)?;
                    if value.abs() > 32. {
                        return None;
                    }
                    let tests = conditions
                        .iter()
                        .map(|s| Test::parse(s))
                        .collect::<Option<Vec<_>>>()?;
                    rules.stages[usize::from(*stage == "late")].push((value, tests));
                }
                _ => return None,
            }
        }
        Some(rules)
    }

    pub(super) fn keep(&self, typo: &str, word: &str) -> bool {
        !word.is_ascii() && self.keep.iter().any(|test| test.spelling(typo, word))
    }

    pub(super) fn apply(
        &self,
        query: (&str, &[char], Option<&str>, bool),
        head: &[String],
        scores: &mut [f64],
        pairs: &[u32],
        freq: &impl Fn(&str) -> u64,
    ) {
        let (typo, input, left, next_upper) = query;
        for stage in &self.stages {
            if stage.is_empty() {
                continue;
            }
            let mut best = 0;
            for i in 1..head.len() {
                if scores[i] > scores[best] {
                    best = i;
                }
            }
            let lead_count = freq(&head[best]);
            for (i, word) in head.iter().enumerate() {
                let c = Candidate {
                    typo,
                    input,
                    left,
                    head,
                    word,
                    freq,
                    lead_count,
                    pair: pairs[i],
                    lead_pair: pairs[best],
                    next_upper,
                };
                for (bonus, tests) in stage {
                    if tests.iter().all(|test| test.matches(&c)) {
                        scores[i] += bonus;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_partial_mismatched_and_excessive_rules() {
        let parse =
            |rows: &str| Rules::parse(&format!("ferrolex-rules-v1\txx_XX\n{rows}"), "xx_XX");
        for bad in [
            "score\tNaN\tleft=*",
            "score\t99\tleft=*",
            "generate\ta\tb\nunknown",
            "late\t2\tunknown=x",
            "score\t2\tedit=:",
        ] {
            assert!(parse(bad).is_none());
        }
        assert!(parse(&"generate\ta\tb\n".repeat(9)).is_none());
        assert!(Rules::parse("ferrolex-rules-v1\txx_XX", "yy_YY").is_none());
    }
    #[test]
    fn late_guard_uses_the_leader_after_the_first_pass() {
        let rules = Rules::parse(
            "ferrolex-rules-v1\txx_XX\nscore\t2\tleft=a\tsuffix=s:x\nlate\t5\tedit=s:z\tguard=10",
            "xx_XX",
        )
        .unwrap();
        for (pairs, expected) in [([0, 9], 5.), ([0, 10], 0.), ([1, 10], 5.)] {
            let mut scores = [0., 0.];
            rules.apply(
                ("as", &['a', 's'], Some("a"), false),
                &["az".into(), "ax".into()],
                &mut scores,
                &pairs,
                &|_| 1,
            );
            assert!((scores[0] - expected).abs() < f64::EPSILON);
        }
    }
}
