use crate::error_model::Costs;
use rustc_hash::FxHashMap;
use std::borrow::Cow;

const V2_LIMIT: usize = 24;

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

/// A reusable language-specific spelling model trained by `scripts/learn_errors.py`.
/// It only changes the order of suggestions when explicitly applied.
#[derive(Debug)]
pub struct LearnedRanker {
    locale: String,
    tatoeba_context: bool,
    weights: [f64; 10],
    context: Option<[f64; 3]>,
    edits: FxHashMap<Edit, f64>,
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
        self.tatoeba_context = matches!(self.locale.as_str(), "de_DE" | "en_US" | "it" | "cs");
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

    pub(crate) fn shortlist_len(&self) -> usize {
        if self.context.is_some() { V2_LIMIT } else { 10 }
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
        let next = next.map(normalize);
        let costs = Costs::new(&self.locale, typo);
        let mut scores = [0.; V2_LIMIT];
        let (mut candidate, mut distances) = (Vec::new(), Vec::new());
        let mut lower = String::new();
        for (i, word) in head.iter().enumerate() {
            if word.is_ascii() {
                lower.clear();
                lower.push_str(word);
                lower.make_ascii_lowercase();
            } else {
                lower = word.to_lowercase();
            }
            let key = if lower.contains('’') {
                Cow::Owned(lower.replace('’', "'"))
            } else {
                Cow::Borrowed(&lower[..])
            };
            let count = frequency(&key).max(1);
            let cost = costs.of(word);
            let w = &self.weights;
            #[expect(
                clippy::cast_precision_loss,
                reason = "log frequencies need only approximate counts and lengths are bounded"
            )]
            let base = w[0] / (i + 1) as f64
                + w[1] * (count as f64).log2() / 8.
                + w[2] * cost as f64 / 8.
                + w[3] * f64::from(word.chars().next() != typo.chars().next())
                + w[4] * f64::from(word.chars().next_back() != typo.chars().next_back())
                + w[5] * f64::from(count == 1);
            scores[i] = base;
            if let Some(left) = &previous {
                scores[i] += self.pair_score(pair_count(left, &key), count);
            }
            if let Some(right) = &next {
                scores[i] += self.pair_score(pair_count(&key, right), count);
            }
            candidate.clear();
            candidate.extend(lower.chars());
            let mut vowels = 0_u32;
            align(&candidate, &input, &mut distances, |edit| {
                if self.context.is_some()
                    && let Edit::Replace(x, y) = edit
                    && "aeiouyäöü".contains(x)
                    && "aeiouyäöü".contains(y)
                {
                    vowels += 1;
                }
                scores[i] += w[edit.index()] + self.edits.get(&edit).copied().unwrap_or_default();
            });
            if let Some([prefix, suffix, vowel]) = self.context {
                let left = candidate
                    .iter()
                    .zip(&input)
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
                scores[i] += prefix * ratio(left);
                scores[i] += suffix * ratio(right);
                scores[i] += vowel * f64::from(vowels);
                // A single repeated keystroke, including at the end of the word.
                if self.locale == "de_DE"
                    && input.len() == candidate.len() + 1
                    && left > 0
                    && input[left] == input[left - 1]
                    && input[left + 1..] == candidate[left..]
                {
                    scores[i] += 1.5;
                }
            }
        }
        // Stable insertion sort on the bounded shortlist.
        for i in 1..n {
            let mut j = i;
            while j > 0 && scores[j] > scores[j - 1] {
                scores.swap(j, j - 1);
                head.swap(j, j - 1);
                j -= 1;
            }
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
