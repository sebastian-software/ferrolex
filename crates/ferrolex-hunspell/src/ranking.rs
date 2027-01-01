//! Optional ranking for the reviewed UTF-8 dictionary bundles.
mod affix;
mod alternatives;
mod beginnings;
mod common;
mod expansion;
mod multi;
mod pairs;
mod phrases;
mod search;

use crate as engine;
use crate::HunspellDictionary;
use crate::affix_condition::{ALWAYS_TRUE_KEY, AffixCondition, AffixKind};
use crate::dictionary::Dictionary;
use crate::edit_filter::EditFilter;
use crate::explanation::Derivations;
use crate::hunspell::Hunspell;
use crate::suggester::SuggesterCache;
use crate::word_case::WordCase;
use beginnings::Beginning;
use common::Matcher;
use expansion::Expansion;
use ferrolex_suggest::{LearnedRanker, error_model::Costs};
use phrases::Phrases;
use rustc_hash::{FxBuildHasher, FxHashMap};
use std::collections::VecDeque;
use std::ops::Range;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::{Builder, Scope};
use std::time::{Duration, Instant};

/// From this size on, threads save more time than they cost.
const LARGE: usize = 256 * 1024;

/// The number of threads that check the entries of a large dictionary.
const CHECKS: usize = 4;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Data {
    locale: String,
    aff: String,
    dic: String,
    frequencies: String,
}

// Keep only complete, context-independent shortlists. Bound both the number
// of retained typos and the size of unusually prolific dictionary responses.
#[derive(Default)]
struct Candidates {
    entries: FxHashMap<Arc<str>, Arc<Shortlist>>,
    order: VecDeque<Arc<str>>,
}

/// The words one after the other, and the lengths of each of them.
struct Shortlist {
    text: String,
    lengths: Vec<u16>,
}

impl Shortlist {
    fn new(words: &[String]) -> Self {
        let lengths = words
            .iter()
            .map(|word| u16::try_from(word.len()).expect("only short lists are kept"));
        Self {
            text: words.concat(),
            lengths: lengths.collect(),
        }
    }

    fn words(&self) -> Vec<String> {
        let mut rest = &self.text[..];
        let words = self.lengths.iter().map(|&length| {
            let word;
            (word, rest) = rest.split_at(usize::from(length));
            word.to_owned()
        });
        words.collect()
    }
}

impl Candidates {
    const CAPACITY: usize = 1024;

    fn insert(&mut self, typo: &str, words: &[String]) {
        if words.len() > 512
            || words.iter().map(String::len).sum::<usize>() > 8192
            || self.entries.contains_key(typo)
        {
            return;
        }
        if self.order.len() == Self::CAPACITY
            && let Some(oldest) = self.order.pop_front()
        {
            self.entries.remove(&oldest);
        }
        let typo = Arc::from(typo);
        self.order.push_back(Arc::clone(&typo));
        self.entries.insert(typo, Arc::new(Shortlist::new(words)));
    }
}

struct Indexes<'a> {
    candidates: Mutex<Candidates>,
    model: LearnedRanker,
    pairs: Option<pairs::Pairs>,
    counts: FxHashMap<&'a str, u64>,
    expansion: Option<Expansion<'a>>,
    noun_evidence: bool,
    bounded: bool,
}

self_cell::self_cell!(
    pub(crate) struct Ranking {
        owner: Data,
        #[covariant]
        dependent: Indexes,
    }
);

impl HunspellDictionary {
    /// Reranks suggestions with a matching language model. Only US English,
    /// German and Austrian German also use the expanded candidate index.
    /// Supply the original UTF-8 affix and dictionary contents and the two TSV files.
    /// Missing, malformed or unsupported data keeps ordinary suggestions.
    #[must_use]
    pub fn with_ranking(
        self,
        locale: &str,
        aff: &[u8],
        dic: &[u8],
        frequencies: &str,
        weights: &str,
    ) -> Self {
        self.with_loaded_ranking(dic.len(), |dictionary| {
            Ranking::load(dictionary, locale, aff, dic, frequencies, weights, None)
        })
    }

    fn with_loaded_ranking(
        mut self,
        dictionary_size: usize,
        load: impl FnOnce(&Dictionary) -> Result<Ranking>,
    ) -> Self {
        let use_threads = dictionary_size >= LARGE;
        let cache = std::thread::scope(|scope| {
            let dictionary = &self.dictionary;
            let cache = background(scope, use_threads && self.extended_suggestions, || {
                SuggesterCache::prepared(dictionary, use_threads)
            });
            self.ranking = load(dictionary).ok().map(Box::new);
            (self.extended_suggestions && self.ranking.is_some()).then(cache)
        });
        if let Some(cache) = cache {
            self.suggester_cache = cache;
        }
        self
    }

    /// Looks for language frequency, optional pair and error files next to a bundled affix file.
    /// Use the same affix and dictionary bytes as for import.
    #[must_use]
    pub fn with_bundle(self, path: &Path, aff: &[u8], dic: &[u8]) -> Self {
        let Some(locale) = path.file_stem().and_then(|s| s.to_str()) else {
            return self;
        };
        let contextual = match locale {
            "de_DE" | "de_AT" | "en_US" | "en_GB" | "es_ES" | "fr_FR" | "pt_PT" | "pt_BR"
            | "it_IT" | "cs_CZ" => true,
            // Further locales can opt in by shipping contextual rules.
            _ if locale.len() == 5
                && locale.is_ascii()
                && path
                    .with_file_name(format!("{}.rules.tsv", &locale[..2]))
                    .is_file() =>
            {
                true
            }
            "pl_PL" | "ru_RU" | "sk_SK" | "tr_TR" => false,
            _ => return self,
        };
        let file_for = |kind: &str| {
            let file = path.with_file_name(format!("{}.{kind}.tsv", &locale[..2]));
            let metadata = file.symlink_metadata().ok()?;
            let limit = if kind == "pairs" {
                8_388_608
            } else {
                4_194_304
            };
            if !metadata.is_file() || metadata.len() > limit {
                return None;
            }
            Some(file)
        };
        let read = |kind| std::fs::read_to_string(file_for(kind)?).ok();
        let Some(weights) = read("errors-v2").or_else(|| read("errors")) else {
            return self;
        };
        let Some(freq) = read("freq") else {
            return self;
        };
        let pairs = if contextual { file_for("pairs") } else { None };
        self.with_loaded_ranking(dic.len(), |dictionary| {
            Ranking::load(
                dictionary,
                locale,
                aff,
                dic,
                &freq,
                &weights,
                pairs.as_deref(),
            )
        })
    }

    /// Whether this dictionary uses a language model to rank suggestions.
    #[must_use]
    pub fn has_ranking(&self) -> bool {
        self.extended_suggestions && self.ranking.is_some()
    }
}

// Keep the same initialization path on platforms without thread support.
// Only borrow immutable inputs so a failed spawn can retry inline.
pub(crate) fn background<'scope, T: Send + 'scope>(
    scope: &'scope Scope<'scope, '_>,
    enabled: bool,
    build: impl FnOnce() -> T + Copy + Send + 'scope,
) -> impl FnOnce() -> T {
    let worker = if enabled {
        Builder::new().spawn_scoped(scope, build).ok()
    } else {
        None
    };
    move || match worker {
        Some(handle) => handle
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e)),
        None => build(),
    }
}

/// Quickly rejects edits of a word that cannot be correct.
struct EditChecker<'d> {
    speller: Hunspell<'d>,
    /// There is none if the check would have to clean or split the edited words.
    cache: Option<&'d SuggesterCache>,
}

impl<'d> EditChecker<'d> {
    /// The edits can only add the given letters, also in upper case.
    fn new(dictionary: &'d HunspellDictionary, input: &[char], letters: &str) -> Self {
        let cache = &dictionary.suggester_cache;
        let dictionary = &dictionary.dictionary;
        let breaks = &dictionary.directives.breaks;
        let mut breaks = [&breaks.starting, &breaks.middle, &breaks.ending]
            .into_iter()
            .flatten();
        let mut possible: Vec<_> = letters.chars().collect();
        possible.extend(letters.chars().flat_map(char::to_uppercase));
        possible.extend(input);
        possible.extend(dictionary.to_lower_case(input));
        let is_safe = !dictionary.needs_input_cleaning(&possible)
            && !breaks.any(|text| text.iter().all(|c| c.is_alphabetic()));
        Self {
            speller: Hunspell::for_batch(dictionary, cache.compound_starts()),
            cache: is_safe.then_some(cache),
        }
    }

    /// Runs a function that tries edits of the word. It gets another one that tells whether
    /// a candidate, which only differs from the word in the given range, might be correct.
    fn around(&self, word: &[char], run: impl FnOnce(&dyn Fn(&[char], Range<usize>) -> bool)) {
        let Some(cache) = self.cache else {
            return run(&|_, _| true);
        };
        let dictionary = self.speller.dictionary;
        let with_lower_initial = |word: &[char]| {
            let mut lower = word.to_vec();
            lower[0] = dictionary.case_fold(lower[0]);
            lower
        };
        let lower = with_lower_initial(word);
        // Without a time limit, there always is a result.
        let filter = |word| EditFilter::new(&self.speller, Some(cache), word).ok();
        let filters = [
            filter(word),
            (lower != word).then(|| filter(&lower)).flatten(),
        ];
        let [same_case, lower_case] = filters.each_ref().map(Option::as_ref);
        let might_accept = |filter: Option<&EditFilter<'_>>, candidate: &[char], changed| {
            filter.is_none_or(|filter| filter.might_accept_edit(candidate, changed) != Ok(false))
        };
        run(&|candidate, changed| {
            // Hunspell also tries capitalized words with a small initial.
            let word_case = self.speller.stemmer.case_of(candidate);
            word_case == WordCase::Upper
                || might_accept(same_case, candidate, changed.clone())
                || word_case == WordCase::Title && {
                    let filter = lower_case.filter(|_| changed.start > 0).or(same_case);
                    // The initial is changed even if it comes from the word.
                    let changed = changed.start..changed.end.max(1);
                    might_accept(filter, &with_lower_initial(candidate), changed)
                }
        });
    }
}

// Related edits often share compound prefixes. Scope their stem cache to one
// expansion and retain ordinary spelling rules, including NOSUGGEST handling.
fn batch_checker(dictionary: &HunspellDictionary) -> impl FnMut(&[char]) -> bool {
    let checker = Hunspell::for_batch(
        &dictionary.dictionary,
        dictionary.suggester_cache.compound_starts(),
    );
    move |word| checker.spell(word) == Ok(true)
}

/// Checks which of the words are correct. Most of them should be dictionary entries.
fn check_entries(
    dictionary: &Dictionary,
    words: &[(Beginning, &str)],
    use_threads: bool,
) -> Vec<bool> {
    let check = |words: &[(Beginning, &str)]| -> Vec<bool> {
        let speller = Hunspell::new(dictionary);
        let mut letters = Vec::new();
        let is_correct = |&(_, word): &(_, &str)| {
            letters.clear();
            letters.extend(word.chars());
            speller.is_plain_entry(&letters) || speller.spell(&letters) == Ok(true)
        };
        words.iter().map(is_correct).collect()
    };
    let size = words.len().div_ceil(CHECKS).max(1);
    std::thread::scope(|scope| {
        let parts = words
            .chunks(size)
            .map(|part| background(scope, use_threads, move || check(part)));
        let parts: Vec<_> = parts.collect();
        parts.into_iter().flat_map(|part| part()).collect()
    })
}

/// The condition of an affix rule.
struct Condition(AffixCondition);

impl Condition {
    fn new(is_prefix: bool, strip: &str, condition: &str) -> Self {
        let kind = if is_prefix {
            AffixKind::Prefix
        } else {
            AffixKind::Suffix
        };
        let is_trivial = AffixCondition::unique_key(kind, strip, condition) == ALWAYS_TRUE_KEY;
        let condition = (!is_trivial).then(|| AffixCondition::compile(kind, strip, condition));
        // Hunspell checks the forms anyway, so there is no need to report invalid conditions.
        Self(condition.map_or(AffixCondition::AlwaysTrue, |condition| {
            condition.unwrap_or(AffixCondition::AlwaysTrue)
        }))
    }

    /// Checks an entry without the letters that the rule strips.
    fn accepts(&self, rest: &[char]) -> bool {
        self.0.accepts_stem(rest, None) == Ok(true)
    }
}

// The same for the dictionary entries behind correct words.
fn derivations(dictionary: &HunspellDictionary) -> Derivations<'_> {
    Derivations::new(
        &dictionary.dictionary,
        dictionary.suggester_cache.compound_starts(),
    )
}

// A first dictionary suggestion that undoes a single transposition is strong
// evidence even when its spelling is absent from the frequency sample.
fn undoes_swap(input: &[char], word: &str) -> bool {
    let mut chars = word.chars();
    for (i, &letter) in input.iter().enumerate() {
        let next = chars.next();
        if next != Some(letter) {
            return next.is_some()
                && next.as_ref() == input.get(i + 1)
                && chars.next() == Some(letter)
                && chars.eq(input[i + 2..].iter().copied());
        }
    }
    false
}

// An unseen German noun can be a regional form. Keep the dictionary's lead
// for one internal gap with a long intact ending or a single moved letter.
fn regional_candidate(input: &[char], word: &str) -> bool {
    if !input[0].is_uppercase() || !word.starts_with(input[0]) {
        return false;
    }
    let letters: Vec<_> = word.chars().collect();
    let left = letters
        .iter()
        .zip(input)
        .take_while(|(a, b)| a == b)
        .count();
    let right = letters
        .iter()
        .rev()
        .zip(input.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let shorter = input.len().min(letters.len());
    if input.len().abs_diff(letters.len()) == 1 {
        return left + right == shorter && right >= left && right >= 2;
    }
    if letters.len() != input.len() || left + right >= shorter {
        return false;
    }
    let end = shorter - right;
    let a = &input[left..end];
    let b = &letters[left..end];
    (a[0] == b[b.len() - 1] && a[1..] == b[..b.len() - 1])
        || (b[0] == a[a.len() - 1] && b[1..] == a[..a.len() - 1])
}

fn load_model(
    weights: &str,
    locale: &str,
    language: &str,
    pair_path: Option<&Path>,
) -> Result<LearnedRanker> {
    if weights.len() > 4_194_304 {
        return Err("unsupported model size".into());
    }
    let mut model = LearnedRanker::from_tsv(weights).ok_or("invalid weights")?;
    if let Some(path) = pair_path {
        let file = path.with_file_name(format!("{language}.rules.tsv"));
        if let Ok(meta) = file.symlink_metadata()
            && (!meta.is_file()
                || meta.len() > 16384
                || !model.load_rules(locale, &std::fs::read_to_string(file)?))
        {
            return Err("invalid spelling rules".into());
        }
    }

    Ok(model)
}

impl Ranking {
    pub(super) fn uses_context(&self) -> bool {
        self.borrow_dependent().pairs.is_some()
    }

    fn load(
        dictionary: &Dictionary,
        locale: &str,
        aff: &[u8],
        dic: &[u8],
        freq: &str,
        weights: &str,
        pair_path: Option<&Path>,
    ) -> Result<Self> {
        let (language, region) = locale.split_once('_').unwrap_or((locale, "XX"));
        if language.len() != 2
            || !language.bytes().all(|b| b.is_ascii_lowercase())
            || region.len() != 2
            || !region.bytes().all(|b| b.is_ascii_uppercase())
        {
            return Err("unsupported ranking locale".into());
        }
        let model = load_model(weights, locale, language, pair_path)?;
        let bounded = model.policy(
            "expand",
            matches!(locale, "es_ES" | "pt_PT" | "pt_BR") && pair_path.is_some(),
        );
        let expand = model.policy(
            "full-search",
            matches!(locale, "en_US" | "en_GB" | "de_DE" | "de_AT"),
        ) || bounded;
        if (expand && (aff.len() > 4_194_304 || dic.len() > 16_777_216))
            || freq.len() > 4_194_304
            || weights.len() > 4_194_304
        {
            return Err("unsupported bundle size".into());
        }
        let mut lines = freq.lines();
        if lines.next() != Some(format!("# ferrolex-frequency-v1 {language}").as_str())
            || weights
                .lines()
                .next()
                .and_then(|line| line.split_once('\t'))
                .map(|(_, code)| code)
                != Some(language)
        {
            return Err("wrong language".into());
        }

        let data = Data {
            locale: locale.to_owned(),
            aff: if expand {
                std::str::from_utf8(aff)?.to_owned()
            } else {
                String::new()
            },
            dic: if expand {
                std::str::from_utf8(dic)?.to_owned()
            } else {
                String::new()
            },
            frequencies: freq.to_owned(),
        };
        Self::try_new(data, |data| {
            std::thread::scope(|scope| {
                let pairs = background(scope, pair_path.is_some(), || {
                    let file = std::fs::File::open(pair_path?).ok()?;
                    pairs::Pairs::load(std::io::BufReader::new(file), freq, language)
                });
                let forms = background(scope, data.dic.len() >= LARGE, || {
                    affix::Affixes::new(&data.aff, &data.dic).map_err(|e| e.to_string())
                });
                let mut counts = FxHashMap::with_capacity_and_hasher(
                    data.frequencies.lines().count().min(100_000),
                    FxBuildHasher,
                );
                for row in data.frequencies.lines().filter(|s| !s.starts_with('#')) {
                    let (word, n) = row.split_once('\t').ok_or("missing count")?;
                    let count = n.parse()?;
                    if count < 2 || word.is_empty() || counts.insert(word, count).is_some() {
                        return Err("invalid frequency".into());
                    }
                }
                if counts.is_empty() {
                    return Err("empty frequency table".into());
                }
                let expansion = if expand {
                    let roots = search::Index::new(&data.aff, &data.dic, |roots| {
                        check_entries(dictionary, roots, data.dic.len() >= LARGE)
                    })?;
                    let multiple = multi::Multi::new(&roots.0, counts.keys().copied());
                    Some(Expansion::new(roots, forms()?, multiple)?)
                } else {
                    None
                };
                let pairs = pairs();
                let noun_evidence = model.policy("noun-evidence", language == "de")
                    && weights.starts_with("ferrolex-errors-v2\t");
                Ok(Indexes {
                    bounded,
                    model: if pairs.is_some() {
                        model.with_tatoeba_context()
                    } else {
                        model
                    },
                    candidates: Mutex::default(),
                    pairs,
                    counts,
                    expansion,
                    noun_evidence,
                })
            })
        })
    }

    pub(super) fn apply(
        &self,
        dictionary: &HunspellDictionary,
        typo: &str,
        words: &mut Vec<String>,
        started: Instant,
        limit: Option<Duration>,
        neighbors: (Option<&str>, Option<&str>),
    ) -> bool {
        let input: Vec<_> = typo.chars().collect();
        if !(2..=24).contains(&input.len())
            || !input.iter().all(|c| c.is_alphabetic())
            || batch_checker(dictionary)(&input)
        {
            return true;
        }
        let expired = || limit.is_some_and(|budget| started.elapsed() >= budget);
        let data = self.borrow_owner();
        let indexes = self.borrow_dependent();
        if indexes.pairs.is_some() {
            alternatives::add(
                dictionary,
                &indexes.model,
                typo,
                words,
                limit.map(|d| d.saturating_sub(started.elapsed())),
            );
        }
        let original = words.len();
        if expired() {
            return false;
        }
        if let Some(expansion) = &indexes.expansion {
            let (roots, forms) = expansion.near(&Matcher::new(&input));
            Expansion::add_roots(roots, words);
            let roots = original..words.len();
            if expired() {
                return false;
            }
            if indexes.bounded {
                // Preserve existing candidates and put the closest additions first.
                expansion.add_forms(dictionary, forms, roots, words);
                let costs = Costs::new(&data.locale, typo);
                words[original..].sort_by_cached_key(|word| {
                    (
                        !indexes.model.restores_diacritics(typo, word),
                        costs.of(word),
                    )
                });
                words.truncate(original.max(24));
                return self.finish(typo, words, neighbors, expired);
            }
            expansion
                .roots
                .add_forms(dictionary, &data.locale, typo, words);
            if expired() {
                return false;
            }
            expansion
                .multiple
                .add(&expansion.roots, dictionary, typo, words);
            if expired() {
                return false;
            }
            expansion.add_forms(dictionary, forms, roots, words);
            if expired() {
                return false;
            }
            let phrases = Phrases {
                dictionary,
                counts: &indexes.counts,
                pairs: indexes.pairs.as_ref(),
                is_german: data.locale.starts_with("de_"),
            };
            let phrases_from = words.len();
            phrases.add(&input, words);
            if expired() {
                return false;
            }
            self.order_candidates(typo, &input, words, original, phrases_from);
        }
        self.finish(typo, words, neighbors, expired)
    }

    fn order_candidates(
        &self,
        typo: &str,
        input: &[char],
        words: &mut Vec<String>,
        original: usize,
        phrases_from: usize,
    ) {
        let data = self.borrow_owner();
        let indexes = self.borrow_dependent();
        let costs = Costs::new(&data.locale, typo);
        let mut key = String::new();
        let mut scored: Vec<_> = words
            .drain(..)
            .enumerate()
            .map(|(position, word)| {
                let count = if word.is_ascii() {
                    key.clear();
                    key.push_str(&word);
                    key.make_ascii_lowercase();
                    indexes.counts.get(key.as_str())
                } else {
                    let key = word.replace('’', "'").to_lowercase();
                    indexes.counts.get(key.as_str())
                };
                let order = if position < original { position } else { 2 };
                // The steps in between only add single words.
                let cost = if (original..phrases_from).contains(&position) {
                    costs.of(&word)
                } else {
                    costs.of_phrase(&word)
                };
                let score = cost + common::prior(typo, &word, order, count.is_some()) + 12
                    - count.copied().unwrap_or(1).ilog2().min(12) as usize;
                // Preserve the dictionary's lead going into v2, which can
                // still demote it on the basis of edits or sentence context.
                let lead = position == 0
                    && original > 0
                    && indexes.noun_evidence
                    && (undoes_swap(input, &word)
                        || ((count.is_none()
                            || (indexes.model.policy("regional", data.locale == "de_AT")
                                && input.len() == word.chars().count()))
                            && regional_candidate(input, &word)));
                // Keep Austrian diminutives such as Beisl for Beisel in contention.
                let contracted = indexes.noun_evidence
                    && indexes.model.policy("regional", data.locale == "de_AT")
                    && position < original
                    && typo.starts_with(char::is_uppercase)
                    && typo.ends_with("el")
                    && word.ends_with('l')
                    && typo.strip_suffix("el") == word.strip_suffix('l');
                (
                    (
                        !(lead
                            || contracted
                            || (indexes
                                .model
                                .policy("protect-first", data.locale == "en_GB")
                                && position == 0
                                && original > 0)),
                        score,
                    ),
                    word,
                )
            })
            .collect();
        scored.sort_by_key(|pair| pair.0);
        words.extend(scored.into_iter().map(|(_, word)| word));
    }

    fn finish(
        &self,
        typo: &str,
        words: &mut [String],
        neighbors: (Option<&str>, Option<&str>),
        expired: impl Fn() -> bool,
    ) -> bool {
        let indexes = self.borrow_dependent();
        if expired() {
            return false;
        }
        if let Ok(mut cache) = indexes.candidates.try_lock() {
            cache.insert(typo, words);
        }
        self.rerank(typo, words, neighbors);
        !expired()
    }

    pub(super) fn cached(
        &self,
        typo: &str,
        neighbors: (Option<&str>, Option<&str>),
    ) -> Option<Vec<String>> {
        let entries = self
            .borrow_dependent()
            .candidates
            .try_lock()
            .ok()?
            .entries
            .get(typo)
            .cloned()?;
        let mut words = entries.words();
        self.rerank(typo, &mut words, neighbors);
        Some(words)
    }

    fn rerank(&self, typo: &str, words: &mut [String], neighbors: (Option<&str>, Option<&str>)) {
        let indexes = self.borrow_dependent();
        let frequency = |key: &str| indexes.counts.get(key).copied().unwrap_or(1);
        if let Some(pairs) = &indexes.pairs {
            indexes.model.rerank_with_context(
                typo,
                words,
                frequency,
                neighbors.0,
                neighbors.1,
                |left, right| pairs.count(left, right),
            );
        } else {
            indexes.model.rerank(typo, words, frequency);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::affix::Affixes;
    use super::multi::Multi;
    use super::search::Index;
    use super::{Beginning, Condition, EditChecker, Expansion, Matcher, Shortlist, SuggesterCache};
    use crate::import;
    use crate::word_storage::common_prefix;

    const AFF: &[u8] = b"SET UTF-8\nNOSUGGEST !\n";
    const DIC: &[u8] = b"3\ncat\ncut\ncot/!\n";
    const FREQ: &str = "# ferrolex-frequency-v1 en\ncat\t5\ncut\t100\ncot\t500\n";
    const MODEL: &str = "ferrolex-errors-v1\ten\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0";

    #[test]
    fn rare_nouns_can_keep_a_moved_letter_or_an_intact_ending() {
        for (typo, word, expected) in [
            ("Gascht", "Gatsch", true),
            ("Gatsch", "Gascht", true),
            ("Hastag", "Hashtag", true),
            ("Gescheiterl", "Gscheiterl", true),
            ("Gascht", "Gesicht", false),
            ("gascht", "gatsch", false),
            ("Haus", "Haus", false),
            ("Haus", "Haust", false),
            ("Haus", "Häuser", false),
        ] {
            assert_eq!(
                super::regional_candidate(&typo.chars().collect::<Vec<_>>(), word),
                expected,
                "{typo}"
            );
        }
    }

    #[test]
    fn only_a_single_adjacent_swap_can_keep_the_dictionary_lead() {
        let input: Vec<_> = "Bücher".chars().collect();
        for word in ["üBcher", "Büchre", "Bcüher"] {
            assert!(super::undoes_swap(&input, word));
        }
        for word in [
            "Bücher", "Büche", "Bücherx", "Büch", "üBchre", "cühBer", "Büchx",
        ] {
            assert!(!super::undoes_swap(&input, word));
        }
    }

    fn words(letters: &[char], lengths: std::ops::RangeInclusive<usize>) -> Vec<Vec<char>> {
        let mut words = vec![Vec::new()];
        let mut all = Vec::new();
        for length in 1..=*lengths.end() {
            let longer = words.iter().flat_map(|word| {
                let add = |&letter| [&word[..], &[letter]].concat();
                letters.iter().map(add)
            });
            words = longer.collect();
            if lengths.contains(&length) {
                all.extend_from_slice(&words);
            }
        }
        all
    }

    #[test]
    fn edits_that_lead_to_correct_words_are_not_rejected() {
        let aff = "SET UTF-8\nCOMPOUNDFLAG C\nCOMPOUNDMIN 1\nKEEPCASE K\n\
                   SFX S Y 1\nSFX S 0 ba .\nPFX P Y 1\nPFX P 0 ab .\n";
        for dic in ["3\nab/C\nBa/CS\nBAB\n", "4\naab/KP\nAbb/K\nbbA\nbaa/SP\n"] {
            let mut dictionary = import(aff.as_bytes(), dic.as_bytes()).unwrap();
            dictionary.suggester_cache = SuggesterCache::prepared(&dictionary.dictionary, false);
            let letters = ['a', 'b', 'A', 'B'];
            let mut correct = words(&letters, 1..=5);
            correct.retain(|word| dictionary.contains(&word.iter().collect::<String>()));
            assert!(correct.len() > 10);
            for word in words(&letters, 3..=4) {
                let checker = EditChecker::new(&dictionary, &word, "ab");
                checker.around(&word, |might_be_correct| {
                    for candidate in &correct {
                        let shortest = word.len().min(candidate.len());
                        let start = common_prefix(&word, candidate);
                        let ends = word.iter().rev().zip(candidate.iter().rev());
                        let end = ends.take_while(|(a, b)| a == b).count();
                        for start in 0..=start {
                            for rest in 0..=end.min(shortest - start) {
                                let changed = start..candidate.len() - rest;
                                assert!(
                                    might_be_correct(candidate, changed.clone()),
                                    "{changed:?} in {candidate:?} from {word:?}"
                                );
                            }
                        }
                    }
                });
            }
        }
    }

    #[test]
    fn letters_before_a_title_case_letter_are_not_rejected() {
        // This letter is neither upper nor lower case, but has a lower-case variant.
        let dic = "2\nabǅab\nxǅab\n".as_bytes();
        let mut dictionary = import(b"SET UTF-8\n", dic).unwrap();
        dictionary.suggester_cache = SuggesterCache::prepared(&dictionary.dictionary, false);
        assert!(dictionary.contains("Xǅab"));
        let word = crate::to_chars("ǅab");
        EditChecker::new(&dictionary, &word, "x").around(&word, |might_be_correct| {
            assert!(might_be_correct(&crate::to_chars("Xǅab"), 0..1));
            assert!(!might_be_correct(&crate::to_chars("Yǅab"), 0..1));
        });
    }

    #[test]
    fn all_edits_after_a_transposition_are_tried() {
        let aff = "SET UTF-8\nSFX S Y 1\nSFX S 0 s .\n";
        let dic = "1\nplant/S\n";
        let mut dictionary = import(aff.as_bytes(), dic.as_bytes()).unwrap();
        dictionary.suggester_cache = SuggesterCache::prepared(&dictionary.dictionary, false);
        let (index, _) = Index::new(aff, dic, |roots| vec![true; roots.len()]).unwrap();
        for (typo, expected) in [
            ("plnst", "plants"),
            ("plxnats", "plants"),
            ("Plnst", "Plants"),
            ("Lnats", "Plants"),
        ] {
            let mut words = Vec::new();
            index.add_forms(&dictionary, "en_US", typo, &mut words);
            assert_eq!(words, [expected], "{typo}");
        }
    }

    #[test]
    fn edits_are_only_rejected_if_nothing_else_changes_them() {
        let is_rejected = |rules: &str| {
            let aff = format!("SET UTF-8\n{rules}");
            let mut dictionary = import(aff.as_bytes(), DIC).unwrap();
            dictionary.suggester_cache = SuggesterCache::prepared(&dictionary.dictionary, false);
            let word = crate::to_chars("zzab");
            let mut result = false;
            EditChecker::new(&dictionary, &word, "abc").around(&word, |might_be_correct| {
                result = !might_be_correct(&crate::to_chars("zzcab"), 2..3);
            });
            result
        };
        assert!(is_rejected(""));
        for rules in [
            "IGNORE z\n",
            "ICONV 1\nICONV z c\n",
            "ICONV 1\nICONV C c\n",
            "BREAK 1\nBREAK z\n",
        ] {
            assert!(!is_rejected(rules), "{rules}");
        }
    }

    #[test]
    fn conditions_that_the_strip_text_meets_are_always_true() {
        for (is_prefix, strip, condition, rest, expected) in [
            (true, "ab", "a", "x", true),
            (false, "ab", "b", "x", true),
            (false, "", ".", "x", true),
            (false, "b", "[^a]b", "xa", false),
            (false, "b", "[^a]b", "ax", true),
            (true, "", "[ab]", "xa", false),
            (true, "", "[ab]", "ax", true),
            (false, "", "[", "ax", true),
        ] {
            let condition = Condition::new(is_prefix, strip, condition);
            let result = condition.accepts(&crate::to_chars(rest));
            assert_eq!(result, expected, "{strip} {rest}");
        }
    }

    #[test]
    fn leaves_out_forms_whose_condition_is_not_met() {
        let aff = "SFX S Y 4\nSFX S 0 en s\nSFX S 0 en t\nSFX S y ies [^e]y\nSFX S 0 s .\n\
                   PFX P Y 1\nPFX P a 0 a[^b]\n";
        let dic = "6\nlast/S\nkurs/S\nform/S\nparty/S\nhockey/S\nabcde/P\nacbde/P\n";
        let roots = Index::new(aff, dic, |roots| vec![true; roots.len()]).unwrap();
        let forms = Affixes::new(aff, dic).unwrap();
        let multiple = Multi::new(&roots.0, std::iter::empty());
        let expansion = Expansion::new(roots, forms, multiple).unwrap();
        for (form, is_proposed) in [
            ("lasten", true),
            ("kursen", true),
            ("formen", false),
            ("forms", true),
            ("parties", true),
            ("hockeies", false),
            ("cbde", true),
            ("bcde", false),
        ] {
            let forms = expansion.near(&Matcher::new(&crate::to_chars(form))).1;
            assert_eq!(forms.iter().any(|word| word == form), is_proposed, "{form}");
        }
    }

    #[test]
    fn only_correct_entries_are_indexed() {
        let dictionary = import(b"SET UTF-8\n", "4\ncat\ncut\nTür\nA1\n".as_bytes()).unwrap();
        let words =
            ["cat", "cot", "cut", "tür", "Tür", "Cat"].map(|word| (Beginning::default(), word));
        for use_threads in [false, true] {
            let are_correct = super::check_entries(&dictionary.dictionary, &words, use_threads);
            assert_eq!(are_correct, [true, false, true, false, true, true]);
            let none = super::check_entries(&dictionary.dictionary, &[], use_threads);
            assert_eq!(none, Vec::<bool>::new());
        }
    }

    #[test]
    fn only_contextual_locales_load_matching_pairs() {
        let dir = std::env::temp_dir().join(format!("ferrolex-pilot-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for locale in [
            "en_GB", "es_ES", "fr_FR", "pl_PL", "ru_RU", "sk_SK", "tr_TR", "pt_PT", "pt_BR",
            "nl_NL",
        ] {
            let code = &locale[..2];
            let source = format!("# Source SHA-256: {}", "a".repeat(64));
            let freq = format!("# ferrolex-frequency-v1 {code}\n{source}\ncat\t5\ncut\t6\n");
            let pairs = format!("# ferrolex-pairs-v1 {code}\n{source}\na\tcat\t5\n");
            let model = MODEL.replace("\ten", &format!("\t{code}"));
            std::fs::write(dir.join(format!("{code}.freq.tsv")), freq).unwrap();
            std::fs::write(dir.join(format!("{code}.pairs.tsv")), pairs).unwrap();
            std::fs::write(dir.join(format!("{code}.errors.tsv")), model).unwrap();
            let dict =
                import(AFF, DIC)
                    .unwrap()
                    .with_bundle(&dir.join(format!("{locale}.aff")), AFF, DIC);
            assert_eq!(dict.has_ranking(), locale != "nl_NL");
            if let Some(ranking) = dict.ranking.as_ref() {
                assert_eq!(
                    ranking.uses_context(),
                    matches!(locale, "en_GB" | "es_ES" | "fr_FR" | "pt_PT" | "pt_BR")
                );
            }
        }
        // A locale outside the legacy list needs no new engine branch.
        std::fs::write(
            dir.join("nl.errors-v2.tsv"),
            "ferrolex-errors-v2\tnl\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0",
        )
        .unwrap();
        let load = || {
            import(AFF, DIC)
                .unwrap()
                .with_bundle(&dir.join("nl_NL.aff"), AFF, DIC)
        };
        std::fs::write(
            dir.join("nl.rules.tsv"),
            "ferrolex-rules-v1\tnl_NL\nscore\t30\tleft=the\tedit=e:a",
        )
        .unwrap();
        let dictionary = load();
        assert_eq!(
            dictionary
                .suggest_with_context("cet", Some("the"), None, None)
                .words[0],
            "cat"
        );
        assert_eq!(dictionary.suggest_within("cet", None).words[0], "cut");
        std::fs::write(
            dir.join("nl.rules.tsv"),
            "ferrolex-rules-v1\tnl_BE\nscore\t30\tleft=the",
        )
        .unwrap();
        assert!(!load().has_ranking());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn context_also_ranks_without_an_expanded_index() {
        let source = format!("# Source SHA-256: {}", "a".repeat(64));
        let freq = format!("# ferrolex-frequency-v1 it\n{source}\ncat\t5\ncut\t6\n");
        let pairs = format!("# ferrolex-pairs-v1 it\n{source}\na\tcat\t5\n");
        let model = MODEL.replace("\ten", "\tit");
        let dir = std::env::temp_dir().join(format!("ferrolex-it-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("it.freq.tsv"), freq).unwrap();
        std::fs::write(dir.join("it.pairs.tsv"), pairs).unwrap();
        std::fs::write(dir.join("it.errors.tsv"), model).unwrap();
        let dictionary = import(AFF, DIC)
            .unwrap()
            .with_bundle(&dir.join("it_IT.aff"), AFF, DIC);
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(dictionary.suggest_within("cet", None).words[0], "cut");
        let result = dictionary.suggest_with_context("cet", Some("a"), None, None);
        assert_eq!(result.words[0], "cat");
        assert_eq!(dictionary.suggest_within("cet", None).words[0], "cut");
    }

    #[test]
    fn multilingual_models_only_reorder_the_plain_candidates() {
        for locale in ["it_IT", "cs_CZ", "fr_FR", "ar"] {
            let code = &locale[..2];
            let plain = import(AFF, DIC).unwrap();
            let mut expected = plain.suggest_within("cet", None).words;
            let ranked = plain.with_ranking(
                locale,
                AFF,
                DIC,
                &FREQ.replace(" en", &format!(" {code}")),
                &MODEL.replace("\ten", &format!("\t{code}")),
            );
            assert!(ranked.has_ranking());
            let mut actual = ranked.suggest_within("cet", None).words;
            assert_eq!(actual[0], "cut");
            actual.sort();
            expected.sort();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn bundle_ranks_without_changing_acceptance_or_compatibility() {
        let plain = import(AFF, DIC)
            .expect("fixture")
            .with_extended_suggestions(false);
        let ranked = import(AFF, DIC)
            .expect("fixture")
            .with_ranking("en_US", AFF, DIC, FREQ, MODEL);
        assert!(ranked.has_ranking());
        assert!(!ranked.contains("cet"));
        let suggestions = ranked.suggest_within("cet", None);
        assert_eq!(suggestions.words, ["cut", "cat"]);
        let compatible = ranked.with_extended_suggestions(false);
        assert!(!compatible.has_ranking());
        assert_eq!(compatible.suggest("cet"), plain.suggest("cet"));
    }

    #[test]
    fn cache_bounds_responses_and_evicts_in_insertion_order() {
        let mut cache = super::Candidates::default();
        cache.insert("too many", &vec![String::new(); 513]);
        cache.insert("too long", &["x".repeat(8193)]);
        assert!(cache.entries.is_empty());
        for i in 0..=super::Candidates::CAPACITY {
            let key = i.to_string();
            cache.insert(&key, &[]);
            cache.insert(&key, &[]);
        }
        assert_eq!(cache.entries.len(), super::Candidates::CAPACITY);
        assert!(!cache.entries.contains_key("0"));
        assert!(cache.entries.contains_key("1"));
        for words in [
            &[][..],
            &["Tür".to_owned(), String::new(), "a’b".to_owned()],
        ] {
            assert_eq!(Shortlist::new(words).words(), words);
        }
    }

    #[test]
    fn cache_respects_case_and_deadlines_and_batch_checks_allow_nosuggest() {
        use std::time::Duration;
        let dictionary = import(AFF, DIC)
            .expect("fixture")
            .with_ranking("en_US", AFF, DIC, FREQ, MODEL);
        assert!(super::batch_checker(&dictionary)(&['c', 'o', 't']));
        let ranking = dictionary.ranking.as_ref().expect("ranked");
        let expired = || dictionary.suggest_within("cet", Some(Duration::ZERO));
        assert_eq!(
            expired().completeness,
            crate::Completeness::TimeLimitReached
        );
        assert!(ranking.cached("cet", (None, None)).is_none());
        let first = dictionary.suggest_within("cet", None);
        assert_eq!(ranking.cached("cet", (None, None)), Some(first.words));
        assert!(ranking.cached("Cet", (None, None)).is_none());
        assert_eq!(
            expired().completeness,
            crate::Completeness::TimeLimitReached
        );
    }

    #[test]
    fn large_bundle_uses_the_same_ranking_and_rejects_duplicate_counts() {
        let dic = format!("3\ncat\ncut\ncot/!\n{}", "\n".repeat(256 * 1024));
        let load = |freq| {
            import(AFF, dic.as_bytes()).expect("fixture").with_ranking(
                "en_US",
                AFF,
                dic.as_bytes(),
                freq,
                MODEL,
            )
        };
        let dictionary = load(FREQ);
        assert!(dictionary.has_ranking());
        assert_eq!(dictionary.suggest_within("cet", None).words, ["cut", "cat"]);
        assert!(!load(&format!("{FREQ}cut\t4\n")).has_ranking());
    }

    #[test]
    fn wrong_language_or_malformed_tables_keep_plain_search() {
        for (freq, model) in [
            (FREQ, "broken"),
            ("", MODEL),
            ("# ferrolex-frequency-v1 de\ncat\t3", MODEL),
        ] {
            let ranked = import(AFF, DIC)
                .expect("fixture")
                .with_ranking("en_US", AFF, DIC, freq, model);
            assert!(!ranked.has_ranking());
        }
    }
}
