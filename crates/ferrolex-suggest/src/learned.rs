use crate::error_model::Costs;
use rustc_hash::FxHashMap;
use std::borrow::Cow;

const V2_LIMIT: usize = 24;

/// The least weight of a missing space between words that never occur together. The
/// models learned from single words, so they reject every phrase.
const MISSING_SPACE: f64 = -2.5;

/// The least weight of a missing space before a capital letter that follows a small one.
/// More than this hides words with a capital letter by mistake.
const MISSING_SPACE_BEFORE_CAPITAL: f64 = 2.;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Edit {
    Swap(char, char),
    Replace(char, char),
    Omit(char),
    Insert(char),
}

impl Edit {
    fn index(self) -> usize {
        match self {
            Self::Swap(..) => 6,
            Self::Replace(..) => 7,
            Self::Omit(_) => 8,
            Self::Insert(_) => 9,
        }
    }
}

/// A reusable language-specific spelling model trained by `cargo xtask learn`.
/// It only changes the order of suggestions when explicitly applied.
#[derive(Debug)]
pub struct LearnedRanker {
    locale: String,
    tatoeba_context: bool,
    weights: [f64; 10],
    context: Option<[f64; 3]>,
    edits: FxHashMap<Edit, f64>,
}

/// The least weight of a missing space at a position in the typo, given in bytes.
fn space_weight(locale: &str, typo: &str, position: usize, count: u64) -> f64 {
    if matches!(locale, "de_DE" | "en_US")
        && let Some((first, second)) = typo.split_at_checked(position)
        && second.starts_with(char::is_uppercase)
        && first.ends_with(char::is_lowercase)
        // A single small letter is more likely a late shift key.
        && first.chars().nth(1).is_some()
    {
        MISSING_SPACE_BEFORE_CAPITAL
    } else if count > 1 {
        0.
    } else {
        MISSING_SPACE
    }
}

// A longer form in the shortlist is a clue that a rare stem is genuine.
// Only count common inflectional endings, not arbitrary compounds.
fn has_inflection(head: &[String]) -> bool {
    head[1..].iter().any(|other| {
        matches!(
            other.strip_prefix(&head[0]),
            Some("e" | "en" | "n" | "s" | "t")
        )
    })
}

// Moving a single letter across a cluster looks like two edits to the aligner.
fn moved_letter(a: &[char], b: &[char]) -> bool {
    a.len() == b.len()
        && a.len() > 2
        && ((a[0] == b[b.len() - 1] && a[1..] == b[..b.len() - 1])
            || (b[0] == a[a.len() - 1] && b[1..] == a[..a.len() - 1]))
}

// A leading swap preserves all letters. If it also keeps the ending or
// has corpus support, discount the first two frequency doublings of more
// expensive alternatives. A final swap can also be an extra penultimate
// letter, so keep the full frequency signal there for unseen words.
fn supported_swap(input: &[char], word: &str, frequency: &impl Fn(&str) -> u64) -> bool {
    let lower = word.to_lowercase();
    let mut chars = lower.chars();
    for (i, &letter) in input.iter().enumerate() {
        let Some(next) = chars.next() else {
            return false;
        };
        if next != letter {
            return input.get(i + 1) == Some(&next)
                && chars.next() == Some(letter)
                && chars.eq(input[i + 2..].iter().copied())
                && (i + 2 < input.len() || frequency(&lower) > 1);
        }
    }
    false
}

// An inflected German noun can retain its final -e despite a missing
// letter inside the stem. Only use this clue when neither form has a count.
fn preserves_ending(
    input: &[char],
    word: &str,
    head: &[String],
    frequency: &impl Fn(&str) -> u64,
) -> bool {
    let Some(stem) = word.strip_suffix('e') else {
        return false;
    };
    if !word.starts_with(char::is_uppercase) || !head.iter().any(|w| w == stem) {
        return false;
    }
    let lower = stem.to_lowercase();
    if frequency(&lower) > 1 {
        return false;
    }
    let letters: Vec<_> = lower.chars().collect();
    if letters.len() != input.len() {
        return false;
    }
    let common = letters
        .iter()
        .zip(input)
        .take_while(|(a, b)| a == b)
        .count();
    common >= 3
        && common + 1 < letters.len()
        && letters[common + 1..] == input[common..input.len() - 1]
}

// Use a related corpus form only for a single missing letter in a noun.
// A plural in -s or an infinitive behind an agent noun can survive the
// frequency cutoff even when the noun itself does not.
fn supported_noun(
    typo: &str,
    word: &str,
    key: &str,
    count: u64,
    head: &[String],
    frequency: &impl Fn(&str) -> u64,
) -> bool {
    if !typo.starts_with(char::is_uppercase) || !word.starts_with(char::is_uppercase) {
        return false;
    }
    let mut typed = typo.chars();
    let mut letters = word.chars();
    let missing = loop {
        let (Some(letter), Some(next)) = (letters.next(), typed.next()) else {
            return false;
        };
        if next != letter {
            break letters.eq(std::iter::once(next).chain(typed));
        }
    };
    if !missing {
        return false;
    }
    if count > 1 {
        // Preserve a typed plural ending when both forms are common.
        return word.strip_suffix('s').is_some_and(|stem| {
            typo.ends_with('s')
                && head[0] == stem
                && count.saturating_mul(2) >= frequency(&stem.to_lowercase())
        });
    }
    (head.iter().any(|w| w.strip_suffix('s') == Some(word)) && frequency(&format!("{key}s")) > 1)
        || key
            .strip_suffix("er")
            .is_some_and(|stem| frequency(&format!("{stem}en")) > 1)
}

// Restoring a vowel can change the intended part of speech. Require both
// a compatible neighbor and another inflection in the shortlist.
fn restored_vowel<'a>(
    typo: &str,
    left: &str,
    next: Option<&str>,
    head: &'a [String],
) -> Option<&'a str> {
    let (stem, suffix, endings) = if typo.starts_with(char::is_uppercase)
        && (matches!(
            left,
            "das" | "ein" | "mein" | "dein" | "sein" | "ihr" | "unser" | "euer"
        ) || (left.len() > 2 && left.ends_with("es")))
    {
        (typo.strip_suffix("rl")?, "erl", "ns")
    } else if typo.starts_with(char::is_lowercase)
        && matches!(left, "die" | "der" | "das" | "eine" | "diese" | "jene")
        && next?.starts_with(char::is_uppercase)
    {
        (typo.strip_suffix("ge")?, "ige", "mnrs")
    } else {
        return None;
    };
    let word = head.iter().find(|w| w.strip_suffix(suffix) == Some(stem))?;
    head.iter()
        .any(|other| {
            other
                .strip_prefix(word)
                .is_some_and(|ending| ending.len() == 1 && endings.contains(ending))
        })
        .then_some(word)
}

fn plain_vowel(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'î' | 'ï' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' | 'ü' | 'ù' | 'û' => 'u',
        'ç' => 'c',
        _ => c,
    }
}

// Compare a single spelling change with an identical prefix and suffix.
fn changed(typo: &str, word: &str, typed: &str, expected: &str) -> bool {
    typo.match_indices(typed).any(|(i, _)| {
        word.strip_prefix(&typo[..i])
            .and_then(|tail| tail.strip_prefix(expected))
            == Some(&typo[i + typed.len()..])
    })
}

const DOUBLED_KEY_STRESS_BONUS: f64 = 14.;

fn portuguese_context(typo: &str, word: &str, left: &str) -> f64 {
    // Restore a vocalized final l, a reduced diphthong, or a consonant
    // lost in a digraph or cluster. Require the rest of the word to match.
    if changed(typo, word, "t", "nt") {
        return 5.;
    }
    if changed(typo, word, "er", "eir") {
        return 7.;
    }
    if typo
        .strip_suffix('u')
        .is_some_and(|stem| word.strip_suffix('l') == Some(stem))
        || changed(typo, word, "h", "nh")
        || changed(typo, word, "f", "sf")
    {
        return 10.;
    }
    // A determiner favors nouns over competing verb forms. Allow
    // j for soft g and a repeated key alongside a missing stress mark.
    if matches!(
        left,
        "o" | "a" | "um" | "uma" | "do" | "da" | "no" | "na" | "pelo" | "pela"
    ) {
        if (matches!(left, "o" | "um" | "do" | "no" | "pelo")
            && word.strip_suffix('r') == Some(typo))
            || changed(typo, word, "aji", "ági")
            || changed(typo, word, "aje", "áge")
        {
            return 10.;
        }
        if word.ends_with(['ê', 'ô'])
            && typo.is_ascii()
            && typo.len() == word.chars().count() + 1
            && typo.as_bytes().windows(2).enumerate().any(|(i, pair)| {
                pair[0] == pair[1]
                    && word
                        .chars()
                        .map(plain_vowel)
                        .eq(typo[..i].chars().chain(typo[i + 1..].chars()))
            })
        {
            return DOUBLED_KEY_STRESS_BONUS;
        }
    }
    0.
}

// Use the leader before spelling bonuses. Ties keep the original order.
fn apply_portuguese_context(
    typo: &str,
    left: &str,
    head: &[String],
    scores: &mut [f64],
    pairs: &[u32],
) {
    let mut leader = 0;
    for i in 1..head.len() {
        if scores[i] > scores[leader] {
            leader = i;
        }
    }
    let supported = pairs[leader] >= 10;
    for (i, word) in head.iter().enumerate() {
        let bonus = portuguese_context(typo, word, left);
        // Keep the separate stress restoration rule for doubled keys.
        if !supported || pairs[i] > 0 || bonus >= DOUBLED_KEY_STRESS_BONUS {
            scores[i] += bonus;
        }
    }
}

// A missing acute accent can coincide with a b/v substitution.
fn spanish_bv(typo: &str, word: &str) -> bool {
    typo.contains('v')
        && word
            .chars()
            .map(plain_vowel)
            .eq(typo.chars().map(|c| if c == 'v' { 'b' } else { c }))
}

// A frequent left pair can disambiguate stress after a b/v error.
fn apply_spanish_accents(typo: &str, head: &[String], scores: &mut [f64], pairs: &[u32]) {
    for (i, word) in head.iter().enumerate() {
        if pairs[i] >= 10 && !word.is_ascii() && spanish_bv(typo, word) {
            scores[i] += 14.;
        }
    }
}

fn ending_changed(typo: &str, word: &str, from: &str, to: &str) -> bool {
    typo.strip_suffix(from)
        .is_some_and(|stem| word.strip_suffix(to) == Some(stem))
}

fn spanish_bonus(typo: &str, word: &str, left: &str) -> f64 {
    if ending_changed(typo, word, "dució", "dujo")
        || ending_changed(typo, word, "ducieron", "dujeron")
    {
        return 22.;
    }
    if changed(typo, word, "ge", "je")
        || changed(typo, word, "gi", "gui")
        || changed(typo, word, "ls", "lz")
    {
        return 13.;
    }
    if matches!(left, "las" | "los" | "unas" | "unos")
        && (ending_changed(typo, word, "nas", "anas") || ending_changed(typo, word, "nes", "ones"))
    {
        return 12.;
    }
    if matches!(left, "he" | "has" | "ha" | "hemos" | "habéis" | "han")
        && ending_changed(typo, word, "ao", "ado")
    {
        return 10.;
    }
    0.
}

fn french_bonus(
    typo: &str,
    word: &str,
    left: Option<&str>,
    frequency: &impl Fn(&str) -> u64,
    leader_count: u64,
) -> f64 {
    if ending_changed(typo, word, "als", "aux")
        || ending_changed(typo, word, "quet", "cket")
        || ending_changed(typo, word, "quets", "ckets")
        || (matches!(left, Some("les" | "des" | "ces")) && ending_changed(typo, word, "aux", "ots"))
    {
        return 22.;
    }
    // Before a final e, a missing consonant can compete with the accent change.
    if (changed(typo, word, "u", "ou") && frequency(word) >= leader_count.max(10))
        || (changed(typo, word, "é", "è") && frequency(word) >= 10)
        || (!typo.ends_with("èe") && changed(typo, word, "è", "é") && frequency(word) > 1)
    {
        return 12.;
    }
    if left == Some("le") && typo.ends_with("ait") && typo.strip_suffix('t') == Some(word) {
        return 10.;
    }
    if typo.ends_with("is") && typo.strip_suffix('s') == Some(word) {
        return 7.;
    }
    0.
}

// Orthographic and agreement clues for shortlists from Romance dictionaries.
// The signals only change ordering. Hunspell decides which forms are valid.
fn romance_bonus(
    language: &str,
    typo: &str,
    word: &str,
    left: Option<&str>,
    head: &[String],
) -> f64 {
    let plural = match (language, left) {
        ("es", Some("las" | "los" | "unas" | "unos"))
        | ("fr", Some("les" | "des" | "ces" | "mes" | "ses"))
        | ("pt", Some("os" | "as" | "uns" | "umas")) => Some(true),
        ("es", Some("el" | "la" | "un" | "una"))
        | ("fr", Some("le" | "la" | "un" | "une" | "du" | "au"))
        | ("pt", Some("o" | "a" | "um" | "uma" | "do" | "da")) => Some(false),
        _ => None,
    };
    let mut bonus = 0.;
    if (language == "pt" || left.is_some())
        && !word.is_ascii()
        && word.chars().map(plain_vowel).eq(typo.chars())
    {
        bonus += 5.;
    }
    let ending =
        match (language, left) {
            ("es", Some("la" | "una" | "las" | "unas"))
            | ("pt", Some("a" | "uma" | "as" | "umas")) => Some('a'),
            ("es", Some("el" | "un" | "los" | "unos"))
            | ("pt", Some("o" | "um" | "os" | "uns")) => Some('o'),
            _ => None,
        };
    if let Some(vowel) = ending
        && word.trim_end_matches('s').ends_with(vowel)
    {
        bonus += 1.;
    }
    if plural == Some(word.ends_with('s')) {
        bonus += 2.;
    }
    match language {
        "es" => {
            if let Some(l) = left {
                bonus += spanish_bonus(typo, word, l);
            }
            if let Some(stem) = typo.strip_suffix("sion")
                && word.strip_suffix("ción") == Some(stem)
            {
                bonus += 16.;
            }
            if matches!(left, Some("he" | "has" | "ha" | "hemos" | "habéis" | "han"))
                && (word.ends_with("ado") || word.ends_with("ido"))
            {
                bonus += 6.;
            }
        }
        "fr" => {
            // An extra final e can otherwise favor a plural in -s.
            if typo.strip_suffix('e') == Some(word)
                && plural != Some(true)
                && head.iter().any(|w| w.strip_suffix('s') == Some(word))
            {
                bonus += 5.;
            }
        }
        "pt" => {
            if left.is_some() && !word.is_ascii() && word.chars().map(plain_vowel).eq(typo.chars())
            {
                bonus += 10.;
            }
            if left.is_some()
                && (typo
                    .strip_prefix('x')
                    .is_some_and(|tail| word.strip_prefix("ch") == Some(tail))
                    || typo
                        .strip_prefix("ch")
                        .is_some_and(|tail| word.strip_prefix('x') == Some(tail))
                    || (typo.contains("ss") && typo.replacen("ss", "ç", 1) == word))
            {
                bonus += 6.;
            }
            if let Some(stem) = word.strip_suffix('s')
                && typo.ends_with('s')
                && plural != Some(false)
                && head.iter().any(|w| w == stem)
            {
                bonus += 4.;
            }
        }
        _ => {}
    }
    bonus
}

// An unobserved split competes with an existing single-word correction
// sharing the entire first component. Keep case boundaries and known pairs.
fn unsupported_split(typo: &str, word: &str, head: &[String]) -> bool {
    let Some((prefix, _)) = word.split_once(' ') else {
        return false;
    };
    prefix.chars().count() >= 4
        && typo.chars().all(char::is_lowercase)
        && head
            .iter()
            .any(|s| !s.contains(' ') && s.starts_with(prefix))
}

fn weight(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|v| v.abs() <= 1e6)
}

impl LearnedRanker {
    /// Loads a versioned TSV model. Returns `None` on invalid or duplicate entries.
    #[must_use]
    pub fn from_tsv(data: &str) -> Option<Self> {
        let mut lines = data.lines();
        let (version, language) = lines.next()?.split_once('\t')?;
        let locale = match language {
            "en" => "en_US",
            "de" => "de_DE",
            code if code.len() == 2 && code.bytes().all(|b| b.is_ascii_lowercase()) => code,
            _ => return None,
        };
        let mut fields = lines.next()?.split('\t');
        let mut weights = [0.; 10];
        for value in &mut weights {
            *value = weight(fields.next()?)?;
        }
        let context = match version {
            "ferrolex-errors-v1" => None,
            "ferrolex-errors-v2" => Some([
                weight(fields.next()?)?,
                weight(fields.next()?)?,
                weight(fields.next()?)?,
            ]),
            _ => return None,
        };
        if fields.next().is_some() {
            return None;
        }
        let mut edits = FxHashMap::default();
        for row in lines {
            let (source, rest) = row.split_once('\t')?;
            let (typed, value) = rest.split_once('\t')?;
            let mut original = source.chars();
            let mut input = typed.chars();
            let edit = match (original.next(), original.next(), input.next(), input.next()) {
                (Some(x), Some(y), Some(u), Some(v)) if x == v && y == u && x != y => {
                    Edit::Swap(x, y)
                }
                (Some(x), None, Some(y), None) if x != y => Edit::Replace(x, y),
                (Some(x), None, None, None) => Edit::Omit(x),
                (None, None, Some(y), None) => Edit::Insert(y),
                _ => return None,
            };
            if original.next().is_some()
                || input.next().is_some()
                || edits.insert(edit, weight(value)?).is_some()
            {
                return None;
            }
        }
        Some(Self {
            locale: locale.to_owned(),
            tatoeba_context: false,
            weights,
            context,
            edits,
        })
    }

    /// Calibrates context scores for matching unigram and pair counts from
    /// `ferrolex-words`. Both callbacks must use the same language and snapshot.
    /// The caller still supplies the counts. Single-word scores are unchanged.
    /// Languages without a calibration retain the raw pair score.
    #[must_use]
    pub fn with_tatoeba_context(mut self) -> Self {
        self.tatoeba_context =
            matches!(self.locale.as_str(), "de_DE" | "en_US" | "it" | "cs" | "pt");
        self
    }

    fn pair_score(&self, pairs: u32, frequency: u64) -> f64 {
        if pairs == 0 {
            return 0.;
        }
        let pairs = f64::from(pairs);
        if !self.tatoeba_context {
            return 0.75 * (1. + pairs).log2();
        }
        // Common candidates occur in many pairs by chance. Discount them
        // before taking the log, retaining evidence for rare candidates.
        let (weight, scale) = if self.locale == "en_US" {
            (0.25, 100.)
        } else {
            (0.75, 10.)
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "only the relative frequency affects the log score"
        )]
        let discounted = pairs * scale / (scale + frequency as f64);
        weight * (1. + discounted).log2()
    }

    fn score_edits(
        &self,
        candidate: &[char],
        input: &[char],
        distances: &mut Vec<usize>,
        space: f64,
        score: &mut f64,
    ) -> u32 {
        let mut vowels = 0_u32;
        align(candidate, input, distances, |edit| {
            if self.context.is_some()
                && let Edit::Replace(x, y) = edit
                && "aeiouyäöü".contains(x)
                && "aeiouyäöü".contains(y)
            {
                vowels += 1;
            }
            let mut learned = self.edits.get(&edit).copied().unwrap_or_default();
            if edit == Edit::Omit(' ') && self.context.is_some() {
                learned = learned.max(space);
            }
            *score += self.weights[edit.index()] + learned;
        });

        vowels
    }

    /// Adds the signals of version 2 that compare the whole words.
    fn compare(
        &self,
        mut score: f64,
        candidate: &[char],
        input: &[char],
        vowels: u32,
        leader: Option<&[String]>,
        unseen: bool,
    ) -> f64 {
        let Some([prefix, suffix, vowel]) = self.context else {
            return score;
        };
        let left = candidate
            .iter()
            .zip(input)
            .take_while(|(a, b)| a == b)
            .count();
        let right = candidate
            .iter()
            .rev()
            .zip(input.iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        #[expect(
            clippy::cast_precision_loss,
            reason = "both lengths are bounded before alignment"
        )]
        let ratio = |n: usize| n as f64 / input.len().max(1) as f64;
        score += prefix * ratio(left);
        score += suffix * ratio(right);
        score += vowel * f64::from(vowels);
        // The frequency sample drops singletons. A leading adjacent swap
        // or a capitalized German form with an intact ending can still be valid.
        let capitalized = leader.is_some_and(|head| head[0].starts_with(char::is_uppercase));
        let internal_gap = capitalized
            && self.locale == "de_DE"
            && candidate.len().abs_diff(input.len()) == 1
            && left > 0
            && right >= left
            && right >= 2
            && left + right == input.len().min(candidate.len());
        let swap = candidate.len() == input.len()
            && left + right + 2 == input.len()
            && candidate[left] == input[left + 1]
            && candidate[left + 1] == input[left];
        if unseen
            && leader.is_some()
            && matches!(self.locale.as_str(), "de_DE" | "en_US")
            && self.weights[5] < 0.
            && (swap || internal_gap)
        {
            score -= self.weights[5];
        }
        if self.locale == "de_DE"
            && let Some(head) = leader
        {
            // The regional dictionary can put a contracted diminutive first.
            if capitalized
                && input.ends_with(&['e', 'l'])
                && candidate.ends_with(&['l'])
                && left + 2 == input.len()
                && candidate.len() == left + 1
            {
                score += 3. - self.weights[5].min(0.) * f64::from(unseen);
            }
            let moved = capitalized
                && left > 0
                && candidate.len() == input.len()
                && left + right < input.len()
                && moved_letter(
                    &input[left..input.len() - right],
                    &candidate[left..candidate.len() - right],
                );
            // A final swap can be an insertion before the last letter instead.
            if (moved
                || (unseen
                    && ((swap && right > 0) || (internal_gap && candidate.len() < input.len()))))
                && has_inflection(head)
            {
                score += 2.;
                if moved {
                    // Refund the second edit and any missing-count penalty.
                    score -= self.weights[5].min(0.) * f64::from(unseen) + self.weights[2].min(0.);
                }
            }
        }
        // Swapping the first two letters always changes the first one, so
        // this alone says nothing against the word.
        if left == 0
            && let ([x, y, tail @ ..], [u, v, rest @ ..]) = (candidate, input)
            && (x, y, tail) == (v, u, rest)
        {
            score -= self.weights[3];
        }
        // A single repeated keystroke, including at the end of the word.
        if self.locale == "de_DE"
            && input.len() == candidate.len() + 1
            && left > 0
            && input[left] == input[left - 1]
            && input[left + 1..] == candidate[left..]
        {
            score += 1.5;
        }
        score
    }

    /// Keep Portuguese and Spanish accent restorations within the bounded candidate list.
    pub fn restores_diacritics(&self, typo: &str, word: &str) -> bool {
        !word.is_ascii()
            && match self.locale.as_str() {
                "pt" => word.chars().map(plain_vowel).eq(typo.chars()),
                "es" => spanish_bv(typo, word),
                _ => false,
            }
    }

    pub(crate) fn shortlist_len(&self) -> usize {
        if self.context.is_some() { V2_LIMIT } else { 10 }
    }

    fn penalize_split(&self, typo: &str, word: &str, head: &[String]) -> bool {
        self.context.is_some() && self.locale == "en_US" && unsupported_split(typo, word, head)
    }

    fn apply_left_pairs(
        &self,
        typo: &str,
        left: Option<&str>,
        head: &[String],
        scores: &mut [f64],
        pairs: &[u32],
    ) {
        if self.context.is_some()
            && let Some(previous) = left
        {
            match self.locale.as_str() {
                "pt" => apply_portuguese_context(typo, previous, head, scores, pairs),
                "fr" => {
                    for (i, word) in head.iter().enumerate() {
                        if pairs[i] >= 10 && !typo.ends_with("èe") && changed(typo, word, "è", "ai")
                        {
                            scores[i] += 12.;
                        }
                    }
                }
                "es" => apply_spanish_accents(typo, head, scores, pairs),
                _ => {}
            }
        }
    }

    fn apply_agreement(
        &self,
        input: &[char],
        frequency: &impl Fn(&str) -> u64,
        typo: &str,
        previous: Option<&str>,
        head: &[String],
        scores: &mut [f64],
    ) {
        if self.context.is_some() && matches!(self.locale.as_str(), "es" | "fr" | "pt") {
            // Compare against the scored leader, which may differ from
            // the first candidate in dictionary order.
            let leader_count = if self.locale == "pt" {
                0
            } else {
                let mut best = 0;
                for i in 1..head.len() {
                    if scores[i] > scores[best] {
                        best = i;
                    }
                }
                frequency(&head[best])
            };
            for (score, word) in scores.iter_mut().zip(head) {
                // Short swaps often produce unrelated, equally common words.
                if previous.is_some()
                    && !(self.locale == "fr"
                        && previous == Some("tu")
                        && typo.ends_with("es")
                        && !word.ends_with("es"))
                    && input.len() >= 6
                    && (self.locale == "pt" || frequency(word) >= leader_count.max(10))
                    && supported_swap(input, word, frequency)
                {
                    *score += 6.;
                }
                if self.locale == "es"
                    && previous.is_some()
                    && spanish_bv(typo, word)
                    && frequency(word) > 1
                {
                    *score += 13.;
                }
                if self.locale == "fr" {
                    *score += french_bonus(typo, word, previous, frequency, leader_count);
                }
                *score += romance_bonus(&self.locale, typo, word, previous, head);
            }
        }
    }

    /// Reranks the first 10 (v1) or 24 (v2) candidates in place.
    /// The callback receives a lowercase
    /// spelling with straight apostrophes. Return zero or one for unknown words.
    /// Ties retain their input order. Lists with inputs or shortlisted words
    /// longer than 64 characters stay unchanged to bound alignment work.
    pub fn rerank(&self, typo: &str, words: &mut [String], frequency: impl Fn(&str) -> u64) {
        self.rerank_with_context(typo, words, frequency, None, None, |_, _| 0);
    }

    /// Like [`Self::rerank`], with optional immediate neighbors in reading order.
    /// Pass None at sentence boundaries. The pair callback receives lowercase
    /// words with straight apostrophes and should return zero for unknown pairs.
    /// By default each pair contributes `0.75 * log2(1 + count)`. For the
    /// published tables, see [`Self::with_tatoeba_context`].
    ///
    /// Models of version 2 also request the count of the two words of a suggested
    /// phrase, and use it as the frequency of the phrase.
    pub fn rerank_with_context(
        &self,
        typo: &str,
        words: &mut [String],
        frequency: impl Fn(&str) -> u64,
        previous: Option<&str>,
        next: Option<&str>,
        pair_count: impl Fn(&str, &str) -> u32,
    ) {
        let n = words.len().min(self.shortlist_len());
        let head = &mut words[..n];
        if n < 2
            || typo.chars().nth(64).is_some()
            || head.iter().any(|w| w.chars().nth(64).is_some())
        {
            return;
        }
        let input: Vec<_> = typo.to_lowercase().chars().collect();
        let normalize = |word: &str| word.to_lowercase().replace('’', "'");
        let previous = previous.map(normalize);
        let left = previous.as_deref();

        let costs = Costs::new(&self.locale, typo);
        let german = self.context.is_some() && self.locale == "de_DE";
        let restoration = left
            .filter(|_| german)
            .and_then(|left| restored_vowel(typo, left, next, head));
        let next = next.map(normalize);
        let discount = german && supported_swap(&input, &head[0], &frequency);
        let plural = german && typo.starts_with(char::is_uppercase) && input.ends_with(&['e']);
        let mut left_pairs = [0; V2_LIMIT];
        let mut scores = [0.; V2_LIMIT];
        let (mut candidate, mut distances) = (Vec::new(), Vec::new());
        let mut lower = String::new();
        for (i, word) in head.iter().enumerate() {
            lowercase_into(word, &mut lower);
            let key = normalized_key(&lower);
            let mut count = frequency(&key).max(1);
            // Neighbors of a phrase are next to its first or last word.
            let (mut space, mut cost_of_phrase) = (MISSING_SPACE, None);
            let mut first = (&key[..], count);
            let mut last = first;
            if let Some((a, b)) = key.split_once(' ')
                && self.context.is_some()
            {
                count = count.max(pair_count(a, b).into());
                first = (a, frequency(a));
                last = (b, frequency(b));
                space = space_weight(&self.locale, typo, a.len(), count);
                cost_of_phrase = Some(costs.of_phrase(word));
            }
            let cost = cost_of_phrase.unwrap_or_else(|| costs.of(word));
            let w = &self.weights;
            let mut has_other_initial = word.chars().next() != typo.chars().next();
            if cost_of_phrase.is_some() && self.locale != "de_DE" {
                has_other_initial = lower.chars().next() != input.first().copied();
            }
            #[expect(clippy::cast_precision_loss, reason = "relative counts only")]
            let log_count = (count as f64).log2();
            #[expect(
                clippy::cast_precision_loss,
                reason = "log frequencies need only approximate counts and lengths are bounded"
            )]
            let base = w[0] / (i + 1) as f64
                + w[1] * log_count / 8.
                + w[2] * cost as f64 / 8.
                + w[3] * f64::from(has_other_initial)
                + w[4] * f64::from(word.chars().next_back() != typo.chars().next_back())
                + w[5] * f64::from(count == 1);
            scores[i] = base;
            if german && supported_noun(typo, word, &key, count, head, &frequency) {
                // Related forms support the correction without inventing a count.
                scores[i] += 2. - w[5].min(0.) * f64::from(count == 1);
            }
            scores[i] += 2. * f64::from(restoration == Some(word.as_str()));
            if discount && i > 0 && cost >= 8 && w[1] > 0. {
                scores[i] -= w[1] * log_count.min(2.) / 8.;
            }
            if count == 1 && plural && preserves_ending(&input, word, head, &frequency) {
                scores[i] += 2.;
            }
            if count == 1 && self.penalize_split(typo, word, head) {
                scores[i] -= 1.;
            }
            if let Some(left) = &previous {
                left_pairs[i] = pair_count(left, first.0);
                scores[i] += self.pair_score(left_pairs[i], first.1);
            }
            if let Some(right) = &next {
                scores[i] += self.pair_score(pair_count(last.0, right), last.1);
            }
            candidate.clear();
            candidate.extend(lower.chars());
            let vowels =
                self.score_edits(&candidate, &input, &mut distances, space, &mut scores[i]);
            scores[i] = self.compare(
                scores[i],
                &candidate,
                &input,
                vowels,
                (i == 0).then_some(head),
                count == 1,
            );
        }
        self.apply_agreement(&input, &frequency, typo, left, head, &mut scores);
        self.apply_left_pairs(typo, left, head, &mut scores, &left_pairs);
        sort_shortlist(head, &mut scores[..n]);
    }
}

fn normalized_key(lower: &str) -> Cow<'_, str> {
    if lower.contains('’') {
        Cow::Owned(lower.replace('’', "'"))
    } else {
        Cow::Borrowed(lower)
    }
}

fn lowercase_into(word: &str, lower: &mut String) {
    if word.is_ascii() {
        lower.clear();
        lower.push_str(word);
        lower.make_ascii_lowercase();
    } else {
        *lower = word.to_lowercase();
    }
}

// Stable insertion sort on the bounded shortlist.
fn sort_shortlist(head: &mut [String], scores: &mut [f64]) {
    for i in 1..head.len() {
        let mut j = i;
        while j > 0 && scores[j] > scores[j - 1] {
            scores.swap(j, j - 1);
            head.swap(j, j - 1);
            j -= 1;
        }
    }
}

// Trace the same minimum-edit path as the trainer, including tie order.
fn align(a: &[char], b: &[char], distance: &mut Vec<usize>, mut emit: impl FnMut(Edit)) {
    // The path starts with all letters that match at the end.
    let pairs = a.iter().rev().zip(b.iter().rev());
    let matching = pairs.take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[..a.len() - matching], &b[..b.len() - matching]);
    let width = b.len() + 1;
    distance.clear();
    distance.resize((a.len() + 1) * width, 0);
    for (j, v) in distance[..width].iter_mut().enumerate() {
        *v = j;
    }
    for i in 1..=a.len() {
        distance[i * width] = i;
        for j in 1..width {
            let cell = i * width + j;
            distance[cell] = (distance[cell - 1] + 1)
                .min(distance[cell - width] + 1)
                .min(distance[cell - width - 1] + usize::from(a[i - 1] != b[j - 1]));
            if i >= 2 && j >= 2 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                distance[cell] = distance[cell].min(distance[cell - 2 * width - 2] + 1);
            }
        }
    }
    let (mut i, mut j) = (a.len(), b.len());
    while i + j > 0 {
        let cell = i * width + j;
        if i > 0 && j > 0 && a[i - 1] == b[j - 1] {
            i -= 1;
            j -= 1;
        } else if i >= 2
            && j >= 2
            && a[i - 1] == b[j - 2]
            && a[i - 2] == b[j - 1]
            && distance[cell] == distance[cell - 2 * width - 2] + 1
        {
            i -= 2;
            j -= 2;
            emit(Edit::Swap(a[i], a[i + 1]));
        } else if i > 0 && j > 0 && distance[cell] == distance[cell - width - 1] + 1 {
            i -= 1;
            j -= 1;
            emit(Edit::Replace(a[i], b[j]));
        } else if i > 0 && distance[cell] == distance[cell - width] + 1 {
            i -= 1;
            emit(Edit::Omit(a[i]));
        } else {
            j -= 1;
            emit(Edit::Insert(b[j]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "ferrolex-errors-v1\tde\n0\t0\t0\t0\t0\t0\t0\t0\t0\t0\n";

    #[test]
    fn swap_discount_requires_support_for_a_final_swap() {
        let letters = |word: &str| word.to_lowercase().chars().collect::<Vec<_>>();
        assert!(supported_swap(&letters("Traige"), "Triage", &|_| 0));
        assert!(supported_swap(&letters("Burgre"), "Burger", &|_| 9));
        assert!(!supported_swap(&letters("Kontro"), "Kontor", &|_| 0));
        assert!(!supported_swap(&letters("Kontro"), "Konto", &|_| 99));
    }

    #[test]
    fn inflection_support_requires_a_short_ending_and_excludes_final_swaps() {
        let ranker = LearnedRanker::from_tsv(
            "ferrolex-errors-v2\tde\n0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\n",
        )
        .unwrap();
        let bonus = |typo: &str, other: &str| {
            let head = ["Karte".into(), other.into()];
            let input: Vec<_> = typo.to_lowercase().chars().collect();
            let word: Vec<_> = "karte".chars().collect();
            ranker.compare(0., &word, &input, 0, Some(&head), true)
        };
        assert!(bonus("Krate", "Karten") > 0.);
        assert!(bonus("Karet", "Karten") <= 0.);
        assert!(bonus("Krate", "Kartei") <= 0.);
        assert!(bonus("Katre", "Karten") > 0.);
        assert!(bonus("Ktare", "Karten") > 0.);
        assert!(bonus("Ktear", "Karten") <= 0.);
        assert!(bonus("Karte", "Karten") <= 0.);
    }

    #[test]
    fn regional_evidence_survives_a_frequency_entry_without_refunding_an_absent_penalty() {
        let ranker = LearnedRanker::from_tsv(
            "ferrolex-errors-v2\tde\n0\t0\t0\t0\t0\t-1\t0\t0\t0\t0\t0\t0\t0\n",
        )
        .unwrap();
        for (typo, word, other) in [
            ("beisel", "Beisl", "Beispiel"),
            ("gascht", "Gatsch", "Gatscht"),
        ] {
            let head = [word.to_owned(), other.to_owned()];
            let input: Vec<_> = typo.chars().collect();
            let candidate: Vec<_> = word.to_lowercase().chars().collect();
            let seen = ranker.compare(0., &candidate, &input, 0, Some(&head), false);
            let missing = ranker.compare(-1., &candidate, &input, 0, Some(&head), true);
            assert!(seen > 0. && (seen - missing).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn restoring_a_suffix_vowel_needs_context_and_an_inflection() {
        let ranker = LearnedRanker::from_tsv(
            "ferrolex-errors-v2\tde\n1\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\n",
        )
        .unwrap();
        let first = |typo: &str, candidates: &[&str], left, right| {
            let mut words: Vec<_> = candidates.iter().map(ToString::to_string).collect();
            ranker.rerank_with_context(typo, &mut words, |_| 0, left, right, |_, _| 0);
            words.remove(0)
        };
        let bin = &["Mistkübel", "Mistküberl", "Mistküberln"];
        assert_eq!(first("Mistkübrl", bin, Some("neues"), None), "Mistküberl");
        assert_eq!(first("Mistkübrl", bin, Some("der"), None), "Mistkübel");
        assert_eq!(first("Mistkübrl", bin, None, None), "Mistkübel");
        let sticky = &["pickte", "pickige", "pickigen"];
        let adjective = |words: &[&str]| first("pickge", words, Some("Die"), Some("Tischplatte"));
        assert_eq!(adjective(sticky), "pickige");
        assert_eq!(adjective(&sticky[..2]), "pickte");
        assert_eq!(
            first("pickge", sticky, Some("sie"), Some("Körner")),
            "pickte"
        );
        assert_eq!(first("pickge", sticky, Some("die"), Some("am")), "pickte");
    }

    #[test]
    fn noun_support_requires_a_missing_letter_and_a_related_count() {
        let frequency = |key: &str| match key {
            "fahren" | "teams" => 3,
            "team" => 8,
            _ => 0,
        };
        let head = ["Team".into(), "Teams".into()];
        let supported = |typo: &str, word: &str, count| {
            supported_noun(typo, word, &word.to_lowercase(), count, &head, &frequency)
        };
        assert!(supported("Faher", "Fahrer", 1));
        assert!(!supported("Faher", "Falter", 1));
        assert!(!supported("Fahr", "Fahrer", 1));
        assert!(!supported("faher", "Fahrer", 1));
        assert!(supported("Tem", "Team", 1));
        assert!(!supported("Tems", "Teams", 3));
        assert!(supported("Tems", "Teams", 4));
        assert!(!supported("Team", "Teams", 4));
    }

    #[test]
    fn plural_evidence_requires_a_matching_unseen_stem() {
        let head = ["Briefe".into(), "Brief".into()];
        let input: Vec<_> = "brife".chars().collect();
        assert!(preserves_ending(&input, "Briefe", &head, &|_| 0));
        assert!(!preserves_ending(&input, "Briefe", &head, &|_| 30));
        assert!(!preserves_ending(&input, "Briefe", &head[..1], &|_| 0));
    }

    #[test]
    fn a_split_needs_a_competing_word_with_the_same_prefix() {
        let head = ["middle wear".into(), "middleware".into()];
        assert!(unsupported_split("middlewear", "middle wear", &head));
        assert!(!unsupported_split("middleWear", "middle wear", &head));
        assert!(!unsupported_split("middlewear", "middle wear", &head[..1]));
    }

    #[test]
    fn context_weights_use_case_insensitive_edges_and_aligned_vowels() {
        let header = "ferrolex-errors-v2\tde\n0\t0\t0\t0\t0\t0\t0\t0\t0\t0";
        assert!(LearnedRanker::from_tsv(header).is_none());
        for (extra, expected) in [("1\t0\t0", "Tuch"), ("0\t1\t0", "nur"), ("0\t0\t1", "Tür")] {
            let model = LearnedRanker::from_tsv(&format!("{header}\t{extra}")).expect("v2");
            let mut words = ["nur".into(), "Tuch".into(), "Tür".into()];
            model.rerank("tur", &mut words, |_| 1);
            assert_eq!(words[0], expected);
        }
    }

    #[test]
    fn only_german_v2_favors_undoing_a_single_repeated_keystroke() {
        for (language, expected) in [("de", "Tür"), ("en", "Tor")] {
            let model = LearnedRanker::from_tsv(&format!(
                "ferrolex-errors-v2\t{language}\n0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0"
            ))
            .expect("v2");
            for typo in ["TTür", "tüür", "Türr", "Tüürs", "Tüxr"] {
                let mut words = ["Tor".into(), "Tür".into()];
                model.rerank(typo, &mut words, |_| 1);
                assert_eq!(
                    words[0],
                    if matches!(typo, "Tüürs" | "Tüxr") {
                        "Tor"
                    } else {
                        expected
                    }
                );
            }
        }
    }

    #[test]
    fn missing_counts_do_not_demote_a_leading_swap_in_expanded_v2_models() {
        for (version, language, extra, expected) in [
            ("v2", "en", "\t0\t0\t0", "form"),
            ("v2", "de", "\t0\t0\t0", "form"),
            ("v2", "fr", "\t0\t0\t0", "farm"),
            ("v1", "de", "", "farm"),
        ] {
            let model = LearnedRanker::from_tsv(&format!(
                "ferrolex-errors-{version}\t{language}\n0\t0\t0\t0\t0\t-1\t0\t0\t0\t0{extra}"
            ))
            .unwrap();
            for typo in ["from", "frox", "foam"] {
                let mut words = ["form".into(), "farm".into()];
                model.rerank(typo, &mut words, |key| if key == "form" { 0 } else { 42 });
                assert_eq!(words[0], if typo == "from" { expected } else { "farm" });
            }
        }
    }

    #[test]
    fn only_v2_ignores_the_first_letter_if_the_first_two_are_swapped() {
        for (version, extra) in [("v1", ""), ("v2", "\t0\t0\t0")] {
            let model = LearnedRanker::from_tsv(&format!(
                "ferrolex-errors-{version}\tde\n0\t0\t0\t-1\t0\t0\t0\t0\t0\t0{extra}"
            ))
            .expect("model");
            for (typo, word, swapped) in [
                ("rfau", "Frau", true),
                ("Rfau", "Frau", true),
                ("rF", "Fr", true),
                ("rfaus", "Frau", false),
                ("arfu", "Frau", false),
                ("aal", "Aal", false),
                ("r", "Fr", false),
            ] {
                let same_start = typo.chars().next().expect("letter").to_string();
                let mut words = [word.to_owned(), same_start];
                model.rerank(typo, &mut words, |_| 1);
                assert_eq!(words[0] == word, swapped && version == "v2", "{typo}");
            }
        }
    }

    #[test]
    fn only_v2_scores_phrases_by_how_often_their_words_occur_together() {
        // One point for each doubling of the count, and the penalty for a missing space.
        let header = "\ten\n0\t8\t0\t0\t0\t0\t0\t0\t0\t0";
        let v1 = format!("ferrolex-errors-v1{header}\n \t\t-4");
        let v2 = format!("ferrolex-errors-v2{header}\t0\t0\t0\n \t\t-4");
        let rerank = |model: &str, pairs, frequency| {
            let model = LearnedRanker::from_tsv(model).expect("model");
            let mut words = ["lot".into(), "a-lot".into(), "A lot".into()];
            let count = |key: &str| if key == "lot" { frequency } else { 0 };
            let pair = |a: &str, b: &str| if (a, b) == ("a", "lot") { pairs } else { 0 };
            model.rerank_with_context("Alot", &mut words, count, None, None, pair);
            words.iter().position(|word| word == "A lot").unwrap()
        };
        assert_eq!(rerank(&v2, 33, 32), 0);
        assert_eq!(rerank(&v2, 31, 32), 1);
        assert_eq!(rerank(&v1, 33, 32), 2);
        assert_eq!(rerank(&format!("{v1}\n-\t\t-3"), 0, 32), 2);
        // Words that never occur together keep a smaller penalty.
        let hyphen = |weight| format!("{v2}\n-\t\t{weight}");
        assert_eq!(rerank(&hyphen(-4.5), 0, 32), 1);
        assert_eq!(rerank(&hyphen(-2.6), 0, 32), 1);
        assert_eq!(rerank(&hyphen(-2.4), 0, 32), 2);
        assert_eq!(rerank(&hyphen(-2.6).replace("-4", "-2.7"), 0, 32), 1);
        assert_eq!(rerank(&hyphen(-2.4).replace("-4", "-2.3"), 0, 32), 1);
    }

    #[test]
    fn a_capital_letter_in_a_word_is_a_sign_of_a_missing_space() {
        // The space costs more than the hyphen, unless the typo shows where it belongs.
        let rerank = |language: &str, typo: &str, phrase: &str, hyphen: f64| {
            let model = LearnedRanker::from_tsv(&format!(
                "ferrolex-errors-v2\t{language}\n0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\n-\t\t{hyphen}"
            ))
            .expect("model");
            let mut words = [phrase.replace(' ', "-"), phrase.to_owned()];
            model.rerank(typo, &mut words, |_| 1);
            words[0] == phrase
        };
        for language in ["de", "en"] {
            assert!(rerank(language, "anTür", "an Tür", 1.9));
            assert!(rerank(language, "anTür", "an tür", 1.9));
            assert!(!rerank(language, "anTür", "an Tür", 2.1));
        }
        for (typo, phrase) in [
            ("antür", "an Tür"),
            ("AnTür", "AnT ür"),
            ("ANTür", "AN Tür"),
            ("aTür", "a Tür"),
        ] {
            assert!(!rerank("de", typo, phrase, 1.9), "{typo}");
        }
        assert!(!rerank("it", "anTür", "an Tür", 1.9));
    }

    #[test]
    fn capital_initials_of_a_phrase_are_not_errors() {
        // Two points for each edit, and one for a different first letter.
        for (language, typo, words, expected) in [
            ("de", "jedesmal", ["jedes Mal", "jedes mal"], "jedes Mal"),
            ("de", "jedesmal", ["jedes mal", "jedes Mal"], "jedes mal"),
            ("de", "ilove", ["I love", "i love"], "i love"),
            ("en", "ilove", ["I love", "i love"], "I love"),
            ("en", "ilove", ["U love", "i love"], "i love"),
            // The other first letter still counts in words, and in German.
            ("en", "lisa", ["Lisa", "lisat"], "lisat"),
            ("de", "ilove", ["I love", "ilovexy"], "ilovexy"),
        ] {
            let model = LearnedRanker::from_tsv(&format!(
                "ferrolex-errors-v2\t{language}\n0\t0\t-2\t-1\t0\t0\t0\t0\t0\t0\t0\t0\t0"
            ))
            .expect("model");
            let mut words = words.map(str::to_owned);
            model.rerank(typo, &mut words, |_| 1);
            assert_eq!(words[0], expected, "{language} {words:?}");
        }
    }

    #[test]
    fn neighbors_are_next_to_the_first_or_last_word_of_a_phrase() {
        let model = LearnedRanker::from_tsv(
            "ferrolex-errors-v2\ten\n0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0",
        )
        .expect("model")
        .with_tatoeba_context();
        let first = |previous, next, rare: &str| {
            let mut words = ["lot".into(), "a lot".into()];
            let count = |key: &str| if key == rare { 1 } else { 100_000 };
            model.rerank_with_context("alot", &mut words, count, previous, next, |a, b| {
                u32::from(matches!((a, b), ("have", "a") | ("lot", "of"))) * 1000
            });
            words[0].clone()
        };
        assert_eq!(first(Some("have"), None, ""), "a lot");
        assert_eq!(first(None, Some("of"), ""), "lot");
        assert_eq!(first(Some("have"), Some("of"), ""), "a lot");
        // Rare words need fewer common pairs, also as a part of a phrase.
        assert_eq!(first(Some("have"), Some("of"), "lot"), "a lot");
        let mut words = ["alto".into(), "a lot".into()];
        let count = |key: &str| if key == "a" { 1 } else { 100_000 };
        model.rerank_with_context("alot", &mut words, count, Some("have"), None, |_, b| {
            if b == "a" { 5 } else { 1000 }
        });
        assert_eq!(words[0], "a lot");
    }

    #[test]
    fn corpus_weights_depend_on_language_and_candidate_frequency() {
        for (language, scale, expected) in [
            ("en", 100, 0.25),
            ("de", 10, 0.75),
            ("it", 10, 0.75),
            ("cs", 10, 0.75),
        ] {
            let model = LearnedRanker::from_tsv(&MODEL.replace("de", language)).expect("model");
            assert!((model.pair_score(3, scale) - 1.5).abs() < f64::EPSILON);
            let model = model.with_tatoeba_context();
            assert!(model.pair_score(0, scale).abs() < f64::EPSILON);
            assert!((model.pair_score(2, scale) - expected).abs() < f64::EPSILON);
            assert!(model.pair_score(2, scale * 10) < expected);
            let mut words = ["common".into(), "rare".into()];
            model.rerank_with_context(
                "typo",
                &mut words,
                |w| if w == "common" { 10000 } else { 5 },
                Some("the"),
                None,
                |_, w| if w == "common" { 20 } else { 3 },
            );
            assert_eq!(words[0], "rare");
        }
    }

    #[test]
    fn neighbors_are_directional_and_missing_evidence_preserves_ties() {
        let model = LearnedRanker::from_tsv(MODEL).expect("model");
        for (previous, next, expected) in [
            (Some("IT’S"), None, "rain"),
            (None, Some("Station"), "train"),
            (Some("unknown"), None, "ran"),
            (None, None, "ran"),
        ] {
            let mut words = ["ran".into(), "rain".into(), "train".into()];
            model.rerank_with_context(
                "rainn",
                &mut words,
                |_| 1,
                previous,
                next,
                |a, b| match (a, b) {
                    ("it's", "rain") | ("train", "station") => u32::MAX,
                    _ => 0,
                },
            );
            assert_eq!(words[0], expected);
        }
    }

    #[test]
    fn rejects_invalid_weights_and_edits() {
        for row in [
            "a\tb\tNaN",
            "a\tb\tinf",
            "a\tb\t1\na\tb\t2",
            "abc\tba\t1",
            "ab\tcd\t1",
            "\t\t0",
        ] {
            assert!(LearnedRanker::from_tsv(&format!("{MODEL}{row}")).is_none());
        }
        assert!(LearnedRanker::from_tsv("ferrolex-errors-v1\tde\n0").is_none());
    }

    #[test]
    fn learned_edits_follow_the_direction_of_typing() {
        let model = LearnedRanker::from_tsv(&format!("{MODEL}ü\tu\t1\na\t\t1\n\tr\t1\nat\tta\t1"))
            .expect("model");
        for (input, word) in [
            ("Tur", "Tür"),
            ("ht", "hat"),
            ("hart", "hat"),
            ("hta", "hat"),
        ] {
            let mut words = ["zzz".to_owned(), word.to_owned()];
            model.rerank(input, &mut words, |_| 1);
            assert_eq!(words[0], word);
        }
    }

    #[test]
    fn v2_can_promote_the_last_shortlisted_word_but_leaves_the_tail_alone() {
        let model = LearnedRanker::from_tsv(
            "ferrolex-errors-v2\tde\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0",
        )
        .expect("v2");
        let mut words: Vec<_> = (0..25).map(|i| i.to_string()).collect();
        model.rerank("test", &mut words, |key| match key {
            "23" => 2,
            "24" => panic!("outside shortlist"),
            _ => 1,
        });
        assert_eq!(words[0], "23");
        assert_eq!(words[1], "0");
        assert_eq!(words[24], "24");
    }

    #[test]
    fn preserves_ties_tail_and_long_inputs() {
        let model = LearnedRanker::from_tsv(&format!("{MODEL}ü\tu\t1")).expect("model");
        let mut words: Vec<_> = (0..10).map(|i| i.to_string()).collect();
        words.push("Tür".into());
        let original = words.clone();
        model.rerank("Tur", &mut words, |_| 1);
        assert_eq!(words, original);
        model.rerank(&"a".repeat(65), &mut words, |_| unreachable!());
    }
}

#[cfg(test)]
mod romance_tests {
    use super::{apply_portuguese_context, portuguese_context, romance_bonus};

    #[test]
    fn spanish_and_french_spelling_clues_require_matching_stems() {
        assert!(super::spanish_bonus("tradució", "tradujo", "ella") > 0.);
        assert!(
            super::spanish_bonus("cantao", "cantado", "hemos")
                > super::spanish_bonus("cantao", "cantado", "los")
        );
        assert!(super::french_bonus("journals", "journaux", Some("les"), &|_| 1, 1) > 0.);
        assert!(super::french_bonus("crule", "croule", None, &|_| 6, 1).abs() < f64::EPSILON);
        assert!(super::french_bonus("crule", "croule", None, &|_| 20, 1) > 0.);
    }

    #[test]
    fn frequent_left_pair_blocks_only_unseen_alternatives() {
        let head = ["quartos".to_owned(), "quantos".to_owned()];
        for (pairs, expected) in [([9, 0], 5.), ([10, 0], 0.), ([10, 1], 5.)] {
            let mut scores = [1., 0.];
            apply_portuguese_context("quatos", "os", &head, &mut scores, &pairs);
            assert!((scores[1] - expected).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn portuguese_changes_require_a_matching_stem_and_context() {
        for (typo, word) in [
            ("papeu", "papel"),
            ("fera", "feira"),
            ("miha", "minha"),
            ("cato", "canto"),
            ("abaju", "abajur"),
            ("metrro", "metrô"),
        ] {
            assert!(portuguese_context(typo, word, "o") > 0., "{typo}");
        }
        assert!(portuguese_context("televiso", "televisor", "a").abs() < f64::EPSILON);
        assert!(portuguese_context("mettro", "método", "o").abs() < f64::EPSILON);
        assert!(romance_bonus("pt", "varau", "varal", None, &[]).abs() < f64::EPSILON);
    }

    #[test]
    fn agreement_depends_on_language_and_context() {
        let bonus = |lang, typo, word, left| romance_bonus(lang, typo, word, left, &[]);
        assert!(bonus("es", "estasion", "estación", None) > bonus("es", "estasion", "están", None));
        assert!(bonus("es", "comio", "comido", Some("he")) > bonus("es", "comio", "comido", None));
        assert!(
            bonus("fr", "porte", "portes", Some("les"))
                > bonus("fr", "porte", "portes", Some("la"))
        );
        assert!(
            bonus("pt", "comoda", "cômoda", Some("a")) > bonus("pt", "comoda", "comida", Some("a"))
        );
        assert!(
            bonus("pt", "passoca", "paçoca", Some("uma")) > bonus("pt", "passoca", "paçoca", None)
        );
        assert!(bonus("es", "gat", "gata", Some("la")) > bonus("es", "gat", "gato", Some("la")));
    }
}
