//! Optional ranking for the reviewed UTF-8 dictionary bundles.
mod affix;
mod beginnings;
mod choice;
mod common;
mod expansion;
mod multi;
mod pairs;
mod search;

use crate as engine;
use crate::HunspellDictionary;
use crate::explanation::Derivations;
use crate::suggester::SuggesterCache;
use common::Matcher;
use expansion::Expansion;
use ferrolex_suggest::{LearnedRanker, error_model::Costs};
use rustc_hash::{FxBuildHasher, FxHashMap};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::{Builder, Scope};
use std::time::{Duration, Instant};

/// From this size on, threads save more time than they cost.
const LARGE: usize = 256 * 1024;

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
    entries: HashMap<String, Arc<[String]>>,
    order: VecDeque<String>,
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
        self.order.push_back(typo.to_owned());
        self.entries.insert(typo.to_owned(), Arc::from(words));
    }
}

struct Indexes<'a> {
    candidates: Mutex<Candidates>,
    model: LearnedRanker,
    grouped_choice: bool,
    pairs: Option<pairs::Pairs>,
    counts: FxHashMap<&'a str, u64>,
    expansion: Option<Expansion<'a>>,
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
        self.with_loaded_ranking(dic.len(), || {
            Ranking::load(locale, aff, dic, frequencies, weights, None)
        })
    }

    fn with_loaded_ranking(
        mut self,
        dictionary_size: usize,
        load: impl FnOnce() -> Result<Ranking>,
    ) -> Self {
        let use_threads = dictionary_size >= LARGE;
        let cache = std::thread::scope(|scope| {
            let dictionary = &self.dictionary;
            let cache = background(scope, use_threads && self.extended_suggestions, || {
                SuggesterCache::prepared(dictionary, use_threads)
            });
            self.ranking = load().ok().map(Box::new);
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
            "de_DE" | "de_AT" | "en_US" | "it_IT" | "cs_CZ" => true,
            // Synthetic pilots lack calibrated context measurements.
            "es_ES" | "fr_FR" | "pl_PL" | "ru_RU" | "sk_SK" | "tr_TR" => false,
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
        self.with_loaded_ranking(dic.len(), || {
            Ranking::load(locale, aff, dic, &freq, &weights, pairs.as_deref())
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

// Only prune when cleaning and word breaks cannot change the alphabetic
// candidates. A lowercase initial also excludes Hunspell case variants.
fn prefix_checker<'a>(
    dictionary: &'a HunspellDictionary,
    input: &[char],
    letters: &str,
) -> impl Fn(&[char]) -> bool + 'a {
    let d = &dictionary.dictionary;
    let breaks = &d.directives.breaks;
    let safe = !d.needs_input_cleaning(input)
        && !d.needs_input_cleaning(&crate::to_chars(letters))
        && !breaks
            .starting
            .iter()
            .chain(&breaks.middle)
            .chain(&breaks.ending)
            .any(|s| s.iter().all(|c| c.is_alphabetic()));
    let beginnings = dictionary.suggester_cache.beginnings(d);
    let checker = crate::hunspell::Hunspell::for_batch(
        d,
        dictionary.suggester_cache.compound_starts.as_ref(),
    );
    move |prefix| {
        if !safe || !prefix.first().is_some_and(|&c| crate::chars::is_lower(c)) {
            return true;
        }
        beginnings.is_none_or(|b| {
            b.might_start_with(d, prefix, None) != Ok(false)
                || checker.might_start_compound(prefix, b) != Ok(false)
        })
    }
}

// Related edits often share compound prefixes. Scope their stem cache to one
// expansion and retain ordinary spelling rules, including NOSUGGEST handling.
fn batch_checker(dictionary: &HunspellDictionary) -> impl FnMut(&[char]) -> bool {
    let checker = crate::hunspell::Hunspell::for_batch(
        &dictionary.dictionary,
        dictionary.suggester_cache.compound_starts.as_ref(),
    );
    move |word| checker.spell(word) == Ok(true)
}

// The same for words that most likely are dictionary entries themselves.
fn entry_checker(dictionary: &HunspellDictionary) -> impl FnMut(&str) -> bool {
    let speller = crate::hunspell::Hunspell::new(&dictionary.dictionary);
    let mut letters = Vec::new();
    move |word| {
        letters.clear();
        letters.extend(word.chars());
        speller.is_plain_entry(&letters) || speller.spell(&letters) == Ok(true)
    }
}

// The same for the dictionary entries behind correct words.
fn derivations(dictionary: &HunspellDictionary) -> Derivations<'_> {
    Derivations::new(
        &dictionary.dictionary,
        dictionary.suggester_cache.compound_starts.as_ref(),
    )
}

impl Ranking {
    pub(super) fn uses_context(&self) -> bool {
        self.borrow_dependent().pairs.is_some()
    }

    fn load(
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
        let expand = matches!(locale, "en_US" | "de_DE" | "de_AT");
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
        let model = LearnedRanker::from_tsv(weights).ok_or("invalid weights")?;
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
                    let roots = search::Index::new(&data.aff, &data.dic)?;
                    let multiple = multi::Multi::new(&roots.0, counts.keys().copied());
                    Some(Expansion::new(roots, forms()?, multiple)?)
                } else {
                    None
                };
                let pairs = pairs();
                Ok(Indexes {
                    grouped_choice: matches!(locale, "de_DE" | "it_IT")
                        && weights.starts_with("ferrolex-errors-v2\t")
                        && pairs.is_some(),
                    model: if pairs.is_some() {
                        model.with_tatoeba_context()
                    } else {
                        model
                    },
                    candidates: Mutex::default(),
                    pairs,
                    counts,
                    expansion,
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
        if !(2..=24).contains(&typo.chars().count())
            || !typo.chars().all(char::is_alphabetic)
            || dictionary.contains(typo)
        {
            return true;
        }
        let expired = || limit.is_some_and(|budget| started.elapsed() >= budget);
        let data = self.borrow_owner();
        let indexes = self.borrow_dependent();
        let original = words.len();
        if expired() {
            return false;
        }
        if let Some(expansion) = &indexes.expansion {
            let input: Vec<_> = typo.chars().collect();
            let (roots, forms) = expansion.near(&Matcher::new(&input));
            Expansion::add_roots(dictionary, roots, words);
            let roots = original..words.len();
            if expired() {
                return false;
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
                    let score =
                        costs.of(&word) + common::prior(typo, &word, order, count.is_some()) + 12
                            - count.copied().unwrap_or(1).ilog2().min(12) as usize;
                    (score, word)
                })
                .collect();
            scored.sort_by_key(|pair| pair.0);
            words.extend(scored.into_iter().map(|(_, word)| word));
        }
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
        let mut words = entries.to_vec();
        self.rerank(typo, &mut words, neighbors);
        Some(words)
    }

    fn rerank(&self, typo: &str, words: &mut [String], neighbors: (Option<&str>, Option<&str>)) {
        let indexes = self.borrow_dependent();
        let frequency = |key: &str| indexes.counts.get(key).copied().unwrap_or(1);
        let has_evidence = std::cell::Cell::new(false);
        if let Some(pairs) = &indexes.pairs {
            indexes.model.rerank_with_context(
                typo,
                words,
                frequency,
                neighbors.0,
                neighbors.1,
                |left, right| {
                    let count = pairs.count(left, right);
                    if count > 0 {
                        has_evidence.set(true);
                    }
                    count
                },
            );
        } else {
            indexes.model.rerank(typo, words, frequency);
        }
        // Preserve the contextual winner when the bundle knows a neighboring pair.
        if indexes.grouped_choice && !has_evidence.get() {
            choice::promote(typo, words, &indexes.counts);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::import;

    const AFF: &[u8] = b"SET UTF-8\nNOSUGGEST !\n";
    const DIC: &[u8] = b"3\ncat\ncut\ncot/!\n";
    const FREQ: &str = "# ferrolex-frequency-v1 en\ncat\t5\ncut\t100\ncot\t500\n";
    const MODEL: &str = "ferrolex-errors-v1\ten\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0";

    #[test]
    fn fallback_prunes_only_unchanged_lowercase_prefixes() {
        let input = crate::to_chars("zzzab");
        let dictionary = import(AFF, DIC).unwrap();
        let possible = super::prefix_checker(&dictionary, &input, "abc");
        assert!(!possible(&input));
        assert!(possible(&crate::to_chars("ca")));
        assert!(possible(&crate::to_chars("Zzz")));
        assert!(possible(&crate::to_chars("ZZZ")));
        for rules in ["IGNORE z\n", "ICONV 1\nICONV z c\n", "BREAK 1\nBREAK z\n"] {
            let aff = format!("SET UTF-8\n{rules}");
            let dictionary = import(aff.as_bytes(), DIC).unwrap();
            assert!(super::prefix_checker(&dictionary, &input, "abc")(&input));
        }
    }

    #[test]
    fn synthetic_pilots_load_without_uncalibrated_context() {
        let dir = std::env::temp_dir().join(format!("ferrolex-pilot-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for locale in [
            "es_ES", "fr_FR", "pl_PL", "ru_RU", "sk_SK", "tr_TR", "pt_PT",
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
            assert_eq!(dict.has_ranking(), locale != "pt_PT");
            if let Some(ranking) = dict.ranking.as_ref() {
                assert!(!ranking.uses_context());
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bundle_choice_preserves_pair_evidence_on_cache_hits() {
        let source = format!("# Source SHA-256: {}", "b".repeat(64));
        let dir = std::env::temp_dir().join(format!("ferrolex-choice-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("it.freq.tsv"),
            format!("# ferrolex-frequency-v1 it\n{source}\ncat\t2\ncut\t1000000\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("it.pairs.tsv"),
            format!("# ferrolex-pairs-v1 it\n{source}\na\tcat\t100\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("it.errors-v2.tsv"),
            "ferrolex-errors-v2\tit\n0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0",
        )
        .unwrap();
        let dict = import(AFF, DIC)
            .unwrap()
            .with_bundle(&dir.join("it_IT.aff"), AFF, DIC);
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(dict.suggest_within("cet", None).words, ["cut", "cat"]);
        assert_eq!(
            dict.suggest_with_context("cet", Some("a"), None, None)
                .words,
            ["cat", "cut"]
        );
        assert_eq!(
            dict.suggest_with_context("cet", Some("unknown"), None, None)
                .words,
            ["cut", "cat"]
        );
        assert!(!dict.contains("cet"));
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
