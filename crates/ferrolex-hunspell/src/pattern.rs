//! A small pattern matcher for affix conditions.
//!
//! Lucene checks one part of a condition with `java.util.regex` and the other
//! part with its own `RegExp` class. Both dialects are parsed into the same
//! [`Pattern`]. Matching tracks the set of all reachable positions and remembers
//! where repetitions and look-arounds lead, so its cost is polynomial for every
//! pattern a dictionary may contain.

use std::iter::{self, Peekable};
use std::ptr;
use std::str::Chars;

use rustc_hash::FxHashMap;

use crate::timeout::{Checked, TimeLimit, spend};

/// Why a pattern could not be parsed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PatternError(pub(crate) String);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Pattern {
    /// Matches one character.
    Class(CharClass),
    Concat(Vec<Pattern>),
    Union(Vec<Pattern>),
    Repeat {
        pattern: Box<Pattern>,
        min: usize,
        max: Option<usize>,
    },
    /// As many characters of a class as there are, without trying fewer.
    Possessive {
        class: CharClass,
        min: usize,
        max: Option<usize>,
    },
    /// The start of the text.
    Start,
    /// The end of the text.
    End,
    Look {
        pattern: Box<Pattern>,
        behind: bool,
        negative: bool,
    },
}

/// A set of characters.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CharClass {
    negated: bool,
    ranges: Vec<(char, char)>,
    nested: Vec<CharClass>,
}

impl CharClass {
    fn single(c: char) -> Self {
        Self::of(&[(c, c)])
    }

    fn of(ranges: &[(char, char)]) -> Self {
        Self {
            negated: false,
            ranges: ranges.to_vec(),
            nested: Vec::new(),
        }
    }

    fn negate(mut self) -> Self {
        self.negated = !self.negated;
        self
    }

    /// How many characters or ranges are listed, at least 1.
    pub(crate) fn size(&self) -> usize {
        1 + self.ranges.len() + self.nested.iter().map(Self::size).sum::<usize>()
    }

    pub(crate) fn contains(&self, c: char) -> bool {
        let listed = self
            .ranges
            .iter()
            .any(|&(from, to)| (from..=to).contains(&c))
            || self.nested.iter().any(|class| class.contains(c));
        listed != self.negated
    }
}

impl Pattern {
    /// Whether the pattern matches the whole text, which must not be longer than
    /// [`MAX_TEXT_LENGTH`].
    pub(crate) fn matches(&self, text: &[char], time_limit: Option<&TimeLimit>) -> Checked<bool> {
        debug_assert!(text.len() <= MAX_TEXT_LENGTH);
        let mut search = Search {
            text,
            time_limit,
            reached: FxHashMap::default(),
        };
        Ok(search.step(self, 1)? >> text.len() & 1 != 0)
    }

    /// The character classes of a pattern that is a plain sequence of characters.
    pub(crate) fn as_sequence(&self) -> Option<Vec<CharClass>> {
        match self {
            Self::Class(class) => Some(vec![class.clone()]),
            Self::Concat(parts) => {
                let mut classes = Vec::new();
                for part in parts {
                    classes.extend(part.as_sequence()?);
                }
                Some(classes)
            }
            _ => None,
        }
    }

    /// Whether the number of characters the pattern may match is limited.
    fn is_bounded(&self) -> bool {
        match self {
            Self::Class(_) | Self::Start | Self::End | Self::Look { .. } => true,
            Self::Concat(parts) | Self::Union(parts) => parts.iter().all(Self::is_bounded),
            Self::Repeat { pattern, max, .. } => max.is_some() && pattern.is_bounded(),
            Self::Possessive { max, .. } => max.is_some(),
        }
    }
}

/// The work of finding out where a repetition or a look-around leads if that is known, see
/// [`TimeLimit::spend`].
const REACHED_WORK: usize = 5;

/// Longer texts have more positions than fit into [`Positions`].
pub(crate) const MAX_TEXT_LENGTH: usize = Positions::BITS as usize - 1;

/// A set of positions in a text. The lowest bit stands for the start of the text.
type Positions = u128;

fn each(mut positions: Positions) -> impl Iterator<Item = usize> {
    iter::from_fn(move || {
        let first = positions.checked_ilog2()? as usize;
        positions &= !(1 << first);
        Some(first)
    })
}

/// One match of a pattern.
struct Search<'t> {
    text: &'t [char],
    time_limit: Option<&'t TimeLimit>,
    /// The positions that a repetition or a look-around reaches from one position.
    /// They are needed several times if such patterns are nested.
    reached: FxHashMap<(*const Pattern, usize), Positions>,
}

impl Search<'_> {
    /// All positions that the pattern reaches from the given ones.
    fn step(&mut self, pattern: &Pattern, from: Positions) -> Checked<Positions> {
        Ok(match pattern {
            Pattern::Class(class) => {
                spend(self.time_limit, from.count_ones() as usize * class.size())?;
                each(from)
                    .filter(|&start| self.text.get(start).is_some_and(|&c| class.contains(c)))
                    .fold(0, |to, start| to | 1 << (start + 1))
            }
            Pattern::Concat(parts) => parts
                .iter()
                .try_fold(from, |positions, part| self.step(part, positions))?,
            Pattern::Union(options) => options
                .iter()
                .try_fold(0, |to, option| Ok(to | self.step(option, from)?))?,
            Pattern::Repeat { .. } | Pattern::Look { .. } => {
                each(from).try_fold(0, |to, start| Ok(to | self.reached_from(pattern, start)?))?
            }
            Pattern::Possessive { class, min, max } => {
                let work = from.count_ones() as usize * self.text.len() * class.size();
                spend(self.time_limit, work)?;
                each(from)
                    .filter_map(|start| {
                        let length = self.text[start..]
                            .iter()
                            .take(max.unwrap_or(usize::MAX))
                            .take_while(|&&c| class.contains(c))
                            .count();
                        (length >= *min).then_some(start + length)
                    })
                    .fold(0, |to, end| to | 1 << end)
            }
            Pattern::Start => from & 1,
            Pattern::End => from & 1 << self.text.len(),
        })
    }

    fn reached_from(&mut self, pattern: &Pattern, start: usize) -> Checked<Positions> {
        spend(self.time_limit, REACHED_WORK)?;
        let key = (ptr::from_ref(pattern), start);
        if let Some(&reached) = self.reached.get(&key) {
            return Ok(reached);
        }
        let reached = match pattern {
            Pattern::Repeat { pattern, min, max } => {
                self.repeat(pattern, *min, *max, 1 << start)?
            }
            Pattern::Look {
                pattern,
                behind,
                negative,
            } if self.is_around(pattern, start, *behind)? != *negative => 1 << start,
            _ => 0,
        };
        self.reached.insert(key, reached);
        Ok(reached)
    }

    fn repeat(
        &mut self,
        pattern: &Pattern,
        min: usize,
        max: Option<usize>,
        from: Positions,
    ) -> Checked<Positions> {
        let mut current = from;
        for _ in 0..min {
            let next = self.step(pattern, current)?;
            // Positions never move back, so this happens before there are more rounds than
            // positions.
            if next == current {
                break;
            }
            current = next;
        }
        let mut reached = current;
        let mut rounds = 0;
        while current != 0 && max.is_none_or(|max| rounds < max - min) {
            // Positions that were reached earlier cannot lead to anything new.
            current = self.step(pattern, current)? & !reached;
            reached |= current;
            rounds += 1;
        }
        Ok(reached)
    }

    fn is_around(&mut self, pattern: &Pattern, position: usize, behind: bool) -> Checked<bool> {
        Ok(if behind {
            let until_here = Positions::MAX >> (MAX_TEXT_LENGTH - position);
            self.step(pattern, until_here)? >> position & 1 != 0
        } else {
            self.step(pattern, 1 << position)? != 0
        })
    }
}

struct Parser<'p> {
    rest: Peekable<Chars<'p>>,
    depth: usize,
}

/// Deeper nesting would overflow the stack of the recursive matcher.
const MAX_DEPTH: usize = 50;

type Parsed<T> = Result<T, PatternError>;

fn error<T>(message: impl Into<String>) -> Parsed<T> {
    Err(PatternError(message.into()))
}

impl<'p> Parser<'p> {
    fn new(pattern: &'p str) -> Self {
        Self {
            rest: pattern.chars().peekable(),
            depth: 0,
        }
    }

    fn eat(&mut self, expected: char) -> bool {
        self.rest.next_if_eq(&expected).is_some()
    }

    fn eat_all(&mut self, expected: &str) -> bool {
        let mut ahead = self.rest.clone();
        for c in expected.chars() {
            if ahead.next() != Some(c) {
                return false;
            }
        }
        self.rest = ahead;
        true
    }

    fn peek(&mut self) -> Option<char> {
        self.rest.peek().copied()
    }

    fn next(&mut self) -> Parsed<char> {
        self.rest
            .next()
            .ok_or_else(|| PatternError("unexpected end".to_owned()))
    }

    fn enter(&mut self) -> Parsed<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return error("too deeply nested");
        }
        Ok(())
    }

    fn number(&mut self) -> Parsed<Option<usize>> {
        let mut digits = String::new();
        while let Some(digit) = self.rest.next_if(char::is_ascii_digit) {
            digits.push(digit);
        }
        if digits.is_empty() {
            return Ok(None);
        }
        match digits.parse::<i32>() {
            Ok(number) => Ok(usize::try_from(number).ok()),
            Err(_) => error("number too large"),
        }
    }

    /// Parses `n}`, `n,}`, or `n,m}`.
    fn bounds(&mut self) -> Parsed<(usize, Option<usize>)> {
        let Some(min) = self.number()? else {
            return error("integer expected");
        };
        let max = if self.eat(',') {
            self.number()?
        } else {
            Some(min)
        };
        if !self.eat('}') {
            return error("expected '}'");
        }
        if max.is_some_and(|max| min > max) {
            return error("invalid repetition range");
        }
        Ok((min, max))
    }
}

fn concat(mut parts: Vec<Pattern>) -> Pattern {
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        Pattern::Concat(parts)
    }
}

fn union(mut options: Vec<Pattern>) -> Pattern {
    if options.len() == 1 {
        options.remove(0)
    } else {
        Pattern::Union(options)
    }
}

/// Parses the dialect of Lucene's `RegExp` class without optional features.
///
/// It knows unions, repetitions, groups, classes, quoted strings, and escapes.
/// Everything else, for example `^` or `$`, stands for itself.
pub(crate) fn parse_lucene(pattern: &str) -> Result<Pattern, PatternError> {
    if pattern.is_empty() {
        return Ok(Pattern::Concat(Vec::new()));
    }
    let mut parser = Parser::new(pattern);
    let parsed = parser.lucene_union()?;
    if parser.peek().is_some() {
        return error("end-of-string expected");
    }
    Ok(parsed)
}

impl Parser<'_> {
    fn lucene_union(&mut self) -> Parsed<Pattern> {
        self.enter()?;
        let mut options = vec![self.lucene_concat()?];
        while self.eat('|') {
            options.push(self.lucene_concat()?);
        }
        self.depth -= 1;
        Ok(union(options))
    }

    fn lucene_concat(&mut self) -> Parsed<Pattern> {
        let mut parts = vec![self.lucene_repeat()?];
        while self.peek().is_some_and(|c| c != ')' && c != '|') {
            parts.push(self.lucene_repeat()?);
        }
        Ok(concat(parts))
    }

    fn lucene_repeat(&mut self) -> Parsed<Pattern> {
        let mut pattern = if self.eat('[') {
            self.lucene_class()?
        } else {
            self.lucene_simple()?
        };
        let outer_depth = self.depth;
        loop {
            let (min, max) = if self.eat('?') {
                (0, Some(1))
            } else if self.eat('*') {
                (0, None)
            } else if self.eat('+') {
                (1, None)
            } else if self.eat('{') {
                self.bounds()?
            } else {
                self.depth = outer_depth;
                return Ok(pattern);
            };
            self.enter()?;
            pattern = Pattern::Repeat {
                pattern: Box::new(pattern),
                min,
                max,
            };
        }
    }

    fn lucene_class(&mut self) -> Parsed<Pattern> {
        let negated = self.eat('^');
        let mut class = CharClass::of(&[]);
        loop {
            if self.eat('\\') {
                let predefined = self.peek().and_then(lucene_predefined);
                let c = self.next()?;
                if let Some(predefined) = predefined {
                    class.nested.push(predefined?);
                } else {
                    class.ranges.push((c, c));
                }
            } else {
                let from = self.lucene_char()?;
                let to = if self.eat('-') {
                    self.lucene_char()?
                } else {
                    from
                };
                if from > to {
                    return error("invalid range");
                }
                class.ranges.push((from, to));
            }
            if self.peek().is_none_or(|c| c == ']') {
                break;
            }
        }
        if !self.eat(']') {
            return error("expected ']'");
        }
        class.negated = negated;
        Ok(Pattern::Class(class))
    }

    fn lucene_simple(&mut self) -> Parsed<Pattern> {
        if self.eat('.') {
            return Ok(Pattern::Class(CharClass::of(&[]).negate()));
        }
        if self.eat('"') {
            let mut parts = Vec::new();
            loop {
                match self.rest.next() {
                    Some('"') => return Ok(concat(parts)),
                    Some(c) => parts.push(Pattern::Class(CharClass::single(c))),
                    None => return error("expected '\"'"),
                }
            }
        }
        if self.eat('(') {
            if self.eat(')') {
                return Ok(Pattern::Concat(Vec::new()));
            }
            let group = self.lucene_union()?;
            if !self.eat(')') {
                return error("expected ')'");
            }
            return Ok(group);
        }
        if self.eat('\\') {
            if let Some(predefined) = self.peek().and_then(lucene_predefined) {
                self.next()?;
                return Ok(Pattern::Class(predefined?));
            }
            return Ok(Pattern::Class(CharClass::single(self.next()?)));
        }
        Ok(Pattern::Class(CharClass::single(self.next()?)))
    }

    fn lucene_char(&mut self) -> Parsed<char> {
        self.eat('\\');
        self.next()
    }
}

/// The class for a letter or backslash after a backslash.
fn lucene_predefined(c: char) -> Option<Parsed<CharClass>> {
    let space = [('\t', '\n'), ('\r', '\r'), (' ', ' ')];
    if !c.is_ascii_alphabetic() && c != '\\' {
        return None;
    }
    Some(match c {
        '\\' => Ok(CharClass::single('\\')),
        's' => Ok(CharClass::of(&space)),
        'S' => Ok(CharClass::of(&space).negate()),
        _ => digits_or_word(c).map_or_else(|| error(format!("invalid character class \\{c}")), Ok),
    })
}

fn digits_or_word(c: char) -> Option<CharClass> {
    let word = [('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')];
    match c {
        'd' => Some(CharClass::of(&[('0', '9')])),
        'D' => Some(CharClass::of(&[('0', '9')]).negate()),
        'w' => Some(CharClass::of(&word)),
        'W' => Some(CharClass::of(&word).negate()),
        _ => None,
    }
}

/// Parses the dialect of `java.util.regex.Pattern`, limited to what makes sense in
/// an affix condition. Back references, flags, possessive groups, and rare escapes
/// are errors.
pub(crate) fn parse_java(pattern: &str) -> Result<Pattern, PatternError> {
    let mut parser = Parser::new(pattern);
    let parsed = parser.java_union()?;
    if parser.peek().is_some() {
        return error("unmatched closing ')'");
    }
    Ok(parsed)
}

impl Parser<'_> {
    fn java_union(&mut self) -> Parsed<Pattern> {
        self.enter()?;
        let mut options = vec![self.java_concat()?];
        while self.eat('|') {
            options.push(self.java_concat()?);
        }
        self.depth -= 1;
        Ok(union(options))
    }

    fn java_concat(&mut self) -> Parsed<Pattern> {
        let mut parts = Vec::new();
        while let Some(c) = self.peek().filter(|&c| c != ')' && c != '|') {
            self.next()?;
            let atom = match c {
                '(' => self.java_group()?,
                '[' => Pattern::Class(self.java_class()?),
                '^' => Pattern::Start,
                '$' => Pattern::End,
                '.' => Pattern::Class(java_dot()),
                '\\' => Pattern::Class(self.java_escape()?),
                '?' | '*' | '+' => return error(format!("dangling meta character '{c}'")),
                '{' => return error("illegal repetition"),
                c => Pattern::Class(CharClass::single(c)),
            };
            parts.push(self.java_quantifier(atom)?);
        }
        Ok(concat(parts))
    }

    fn java_quantifier(&mut self, atom: Pattern) -> Parsed<Pattern> {
        let (min, max) = if self.eat('?') {
            (0, Some(1))
        } else if self.eat('*') {
            (0, None)
        } else if self.eat('+') {
            (1, None)
        } else if self.eat('{') {
            self.bounds()?
        } else {
            return Ok(atom);
        };
        // A reluctant quantifier matches the same texts as a greedy one.
        if !self.eat('?') && self.eat('+') {
            return match atom {
                Pattern::Class(class) => Ok(Pattern::Possessive { class, min, max }),
                _ => error("possessive quantifier"),
            };
        }
        Ok(Pattern::Repeat {
            pattern: Box::new(atom),
            min,
            max,
        })
    }

    fn java_group(&mut self) -> Parsed<Pattern> {
        let look = if self.eat_all("?=") {
            Some((false, false))
        } else if self.eat_all("?!") {
            Some((false, true))
        } else if self.eat_all("?<=") {
            Some((true, false))
        } else if self.eat_all("?<!") {
            Some((true, true))
        } else {
            None
        };
        if look.is_none() && !self.eat_all("?:") && self.peek() == Some('?') {
            return error("special group");
        }
        let pattern = self.java_union()?;
        if !self.eat(')') {
            return error("unclosed group");
        }
        let Some((behind, negative)) = look else {
            return Ok(pattern);
        };
        if behind && !pattern.is_bounded() {
            return error("look-behind group does not have an obvious maximum length");
        }
        Ok(Pattern::Look {
            pattern: Box::new(pattern),
            behind,
            negative,
        })
    }

    fn java_escape(&mut self) -> Parsed<CharClass> {
        let c = self.next()?;
        if !c.is_ascii_alphanumeric() {
            return Ok(CharClass::single(c));
        }
        let space = [(' ', ' '), ('\t', '\r')];
        match c {
            's' => Ok(CharClass::of(&space)),
            'S' => Ok(CharClass::of(&space).negate()),
            _ => digits_or_word(c).map_or_else(|| error(format!("escape \\{c}")), Ok),
        }
    }

    fn java_class(&mut self) -> Parsed<CharClass> {
        self.enter()?;
        let negated = self.eat('^');
        let mut class = CharClass::of(&[]);
        let mut is_empty = true;
        loop {
            match self.next()? {
                ']' if !is_empty => break,
                '[' => class.nested.push(self.java_class()?),
                '&' if self.peek() == Some('&') => return error("class intersection"),
                '\\' => {
                    let escaped = self.java_escape()?;
                    match escaped.ranges[..] {
                        [(from, to)] if from == to && !escaped.negated => {
                            self.java_range(from, &mut class)?;
                        }
                        _ => class.nested.push(escaped),
                    }
                }
                c => self.java_range(c, &mut class)?,
            }
            is_empty = false;
        }
        self.depth -= 1;
        class.negated = negated;
        Ok(class)
    }

    fn java_range(&mut self, from: char, class: &mut CharClass) -> Parsed<()> {
        let mut ahead = self.rest.clone();
        let is_range =
            ahead.next() == Some('-') && ahead.next().is_some_and(|c| c != ']' && c != '[');
        let to = if is_range {
            self.next()?;
            match self.next()? {
                '\\' => match self.java_escape()?.ranges[..] {
                    [(from, to)] if from == to => to,
                    _ => return error("illegal character range"),
                },
                c => c,
            }
        } else {
            from
        };
        if from > to {
            return error("illegal character range");
        }
        class.ranges.push((from, to));
        Ok(())
    }
}

fn java_dot() -> CharClass {
    CharClass::of(&[
        ('\n', '\n'),
        ('\r', '\r'),
        ('\u{85}', '\u{85}'),
        ('\u{2028}', '\u{2029}'),
    ])
    .negate()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(pattern: Result<Pattern, PatternError>, text: &str) -> bool {
        let text: Vec<char> = text.chars().collect();
        pattern.unwrap().matches(&text, None).unwrap()
    }

    #[test]
    fn lucene_treats_anchors_and_look_arounds_as_text() {
        assert!(matches(parse_lucene("ক[^ােো]$"), "কখ$"));
        assert!(!matches(parse_lucene("ক[^ােো]$"), "কখ"));
        assert!(matches(parse_lucene("(?<!i)[z]"), "?<!iz"));
        assert!(matches(parse_lucene("(^|[^b])"), "^"));
        assert!(matches(parse_lucene("(^|[^b])"), "a"));
    }

    #[test]
    fn lucene_supports_repetition_quotes_and_escapes() {
        assert!(matches(parse_lucene("ab*c?"), "abbb"));
        assert!(matches(parse_lucene("(ab){2,3}"), "ababab"));
        assert!(!matches(parse_lucene("(ab){2,3}"), "ab"));
        assert!(matches(parse_lucene("\"a.\"b"), "a.b"));
        assert!(matches(parse_lucene("[^\\-]a"), "ba"));
        assert!(!matches(parse_lucene("[^\\-]a"), "-a"));
        assert!(matches(parse_lucene("\\d[\\w]"), "1a"));
        assert!(matches(parse_lucene("()"), ""));
        assert!(matches(parse_lucene("(a*)*"), "aaaa"));
        assert!(matches(parse_lucene("(a|bc){2}{2}"), "abcaa"));
        assert!(!matches(parse_lucene("(a|bc){2}{2}"), "abca"));
        assert!(!matches(parse_lucene("(a|bc){2}{2}"), "abcaaa"));
        for invalid in ["a)", "(a", "[a", "\"a", "a{x}", "a{3,2}", "\\a", "a|"] {
            assert!(parse_lucene(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn java_supports_anchors_and_look_arounds() {
        assert!(matches(parse_java("(^|[^b])ti"), "ti"));
        assert!(matches(parse_java("(^|[^b])ti"), "ati"));
        assert!(!matches(parse_java("(^|[^b])ti"), "bti"));
        assert!(matches(parse_java("a(?<!b)[z]"), "az"));
        assert!(!matches(parse_java("a(?<!a)[z]"), "az"));
        assert!(matches(parse_java("ab$"), "ab"));
        assert!(matches(parse_java("a(?=b)."), "ab"));
        assert!(matches(parse_java("a|"), ""));
    }

    #[test]
    fn nested_patterns_are_not_searched_again() {
        let text = "a".repeat(40);
        let stars = "*".repeat(45);
        assert!(matches(parse_lucene(&format!("a{stars}")), &text));
        assert!(!matches(parse_lucene(&format!("(a{stars})b")), &text));
        let ahead = |last: &str| format!("{}{last}{}", "(?=.*".repeat(40), ").*".repeat(40));
        assert!(matches(parse_java(&ahead("a")), &text));
        assert!(!matches(parse_java(&ahead("b")), &text));
    }

    #[test]
    fn texts_can_have_the_maximum_length() {
        let text = "a".repeat(MAX_TEXT_LENGTH);
        assert!(matches(parse_java("^a*a$"), &text));
        assert!(matches(parse_java("a*(?<=aa)(?=a)a"), &text));
        assert!(matches(parse_java("a*+$"), &text));
        assert!(!matches(parse_java("a{128,}"), &text));
        assert!(!matches(parse_java("a*(?=a)"), &text));
        assert!(!matches(parse_java("a*b"), &text));
    }

    #[test]
    fn java_classes_know_ranges_and_literal_dashes() {
        assert!(matches(parse_java("[a-c]"), "b"));
        assert!(matches(parse_java("[^cug^-]er"), "der"));
        assert!(!matches(parse_java("[^cug^-]er"), "-er"));
        assert!(!matches(parse_java("[^cug^-]er"), "^er"));
        assert!(matches(parse_java("[]a]"), "]"));
        assert!(matches(parse_java("[a[bc]]"), "c"));
        assert!(matches(parse_java(".*+b?"), "ab"));
        assert!(!matches(parse_java(".*+b"), "ab"));
        for invalid in ["a)", "(a", "[a", "*a", "[c-a]", "a**", "{", "(?<=a*)b"] {
            assert!(parse_java(invalid).is_err(), "{invalid}");
        }
        assert!(parse_java("\\p{L}").is_err());
    }
}
