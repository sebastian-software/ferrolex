//! Prints the homepage samples as JSON: real output of the released ferrolex
//! crates at the Git tag pinned in Cargo.toml.
//!
//! `homepage/scripts/render-home-samples.mjs` runs this program and writes its
//! output to `homepage/app/data/home-samples.json`. The program installs the
//! reviewed `LibreOffice` dictionaries into the cache directory given as its
//! only argument, through the release's own digest-checked installer, then
//! imports, checks, explains and suggests with them. No dictionary content is
//! committed; the JSON holds only the words below and what the engine answered.

use std::{env, fs, path::PathBuf, process, thread};

use ferrolex_code::{
    Analyzer, CommentSyntax, Document, IdentifierSplitConfig, TokenClass, split_identifier,
};
use ferrolex_core::{Checker, Dictionary as _, WordList};
use ferrolex_dictionaries::{DictionaryInstaller, LIBREOFFICE_CATALOG, UreqFetcher, find_locale};
use ferrolex_hunspell::{
    AcceptanceKind, AppliedAffixKind, CasingPath, CompoundComponentRole, HunspellDictionary,
    ImportMode, LookupExplanation, RejectionReason, Severity, SourceDigests,
    compile_runtime_artifact, import_bytes, inspect_runtime_cache, load_runtime_artifact,
};
use ferrolex_suggest::{Completeness, SuggestConfig, Suggester};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

/// One locale's inputs: words to explain, and a list of words to check, the
/// way an application hands over the words it extracted from its text.
struct Locale {
    id: &'static str,
    explain: &'static [&'static str],
    check: &'static [&'static str],
}

const LOCALES: [Locale; 2] = [
    Locale {
        id: "en_US",
        explain: &[
            "walked",
            "WALKED",
            "rewriting",
            "dictionaries",
            "unhappiness",
            "Paris",
            "paris",
        ],
        check: &[
            "The", "editor", "recieved", "a", "mesage", "about", "speling", "in", "Paris",
        ],
    },
    Locale {
        id: "de_DE",
        explain: &["Häuser", "Gelaufen", "Straße", "Wörterbuch"],
        check: &[
            "Die", "Zeitng", "liegt", "vor", "den", "Häusern", "der", "Strase",
        ],
    },
];

/// The budget sample: one query under three work budgets, from a deliberately
/// small one through the default to a larger one.
const BUDGET_LOCALE: &str = "en_US";
const BUDGET_WORD: &str = "recieved";
const SMALL_CANDIDATES: usize = 2_000;
const LARGE_EDIT_CELLS: usize = 20_000_000;

/// The ranking samples, one misspelling per run with the default limits. The
/// page adds the German one from `check`.
const RANKED_LOCALE: &str = "en_US";
const RANKED: [&str; 3] = ["recieve", "dictonary", "seperate"];

/// Source files for the generic analyzer. It sees tokens, never a language, so
/// each entry only names the comment marker the CLI would pick by extension.
const SOURCES: [Source; 3] = [
    Source {
        name: "provider.ts",
        comment: "//",
        text: "// Retry when the payload was not recieved.\nclass OAuthAuthentcationProvider {\n  maxConcurentSessions = 8;\n  callback = \"https://exmaple.com/cb\";\n}",
    },
    Source {
        name: "retry.rs",
        comment: "//",
        text: "// Wait before the next attempt.\nlet retry_intervall_seconds = 30;\nlet maximum_lenght = 5;\nlet checksum = \"9f86d081884c7d65\";",
    },
    Source {
        name: "settings.py",
        comment: "#",
        text: "# Limits for every enviroment.\nMAX_RESPONCE_SIZE = 5_000_000\nHTTPTimeoutSeconds = 30\nsupport = \"help@exmaple.com\"",
    },
];

/// Words of the project itself, layered over the English dictionary the way
/// the CLI layers `.ferrolex/words.txt`.
const PROJECT_WORDS: [&str; 3] = ["OAuth", "callback", "checksum"];

struct Source {
    name: &'static str,
    comment: &'static str,
    text: &'static str,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        process::exit(1);
    }
}

fn run() -> Result<(), Failure> {
    let cache = PathBuf::from(
        env::args()
            .nth(1)
            .ok_or("usage: ferrolex-homepage-samples <dictionary-cache>")?,
    );
    let installer = DictionaryInstaller::new(UreqFetcher);
    let mut dictionaries = Vec::new();
    let mut explained = Vec::new();
    let mut checked = Vec::new();
    let mut budget = Value::Null;
    let mut ranked = Vec::new();
    let mut code = Value::Null;
    let mut artifact = Value::Null;
    for locale in &LOCALES {
        let entry = find_locale(locale.id).ok_or("the catalog lost a homepage locale")?;
        let manifest = entry.manifest()?;
        let files = installer.install(&manifest, &cache)?;
        let aff = fs::read(files.aff_path())?;
        let dic = fs::read(files.dic_path())?;
        let imported = import_bytes(
            manifest.aff().name(),
            &aff,
            manifest.dic().name(),
            &dic,
            ImportMode::Strict,
        )
        .map_err(|error| format!("{} does not import strictly: {error:?}", locale.id))?;
        let dictionary = imported.dictionary();
        let warnings = imported
            .diagnostics()
            .iter()
            .filter(|diagnostic| diagnostic.severity() == Severity::Warning)
            .map(|diagnostic| diagnostic.directive().to_owned())
            .collect::<std::collections::BTreeSet<_>>();
        dictionaries.push(json!({
            "locale": locale.id,
            "revision": manifest.revision(),
            "license": manifest.license_spdx_expression(),
            "licenseNotice": manifest.license_notice_url(),
            "aff": { "name": manifest.aff().name(), "sha256": manifest.aff().sha256_hex() },
            "dic": { "name": manifest.dic().name(), "sha256": manifest.dic().sha256_hex() },
            "stems": dictionary.stems().count(),
            "warnings": warnings,
        }));
        explained.push(json!({
            "locale": locale.id,
            "words": locale.explain.iter().map(|word| explain(dictionary, word)).collect::<Vec<_>>(),
        }));
        // Determinism: a second, independent run must answer word for word the same.
        let run = || check(dictionary, locale.check, SuggestConfig::default());
        let (words, again) = thread::scope(|scope| {
            let again = scope.spawn(run);
            (run(), again.join())
        });
        assert_eq!(
            Ok(&words),
            again.as_ref().map_err(|_| "the second run failed"),
            "suggestions changed between two runs"
        );
        checked.push(json!({ "locale": locale.id, "words": words }));
        if locale.id == RANKED_LOCALE {
            ranked = check(dictionary, &RANKED, SuggestConfig::default());
        }
        if locale.id == BUDGET_LOCALE {
            let budgets = [
                (
                    "small",
                    SuggestConfig {
                        max_candidates: SMALL_CANDIDATES,
                        ..SuggestConfig::default()
                    },
                ),
                ("default", SuggestConfig::default()),
                (
                    "large",
                    SuggestConfig {
                        max_edit_cells: LARGE_EDIT_CELLS,
                        ..SuggestConfig::default()
                    },
                ),
            ];
            budget = json!({
                "locale": locale.id,
                "word": BUDGET_WORD,
                "runs": budgets.iter().map(|(id, config)| {
                    let mut run = suggest(dictionary, BUDGET_WORD, *config);
                    run["id"] = json!(id);
                    run["limits"] = limits(*config);
                    run
                }).collect::<Vec<_>>(),
            });
            artifact = standalone(dictionary, &aff, &dic, locale)?;
            let project = WordList::new(PROJECT_WORDS)?;
            let checker = Checker::builder()
                .dictionary(project)
                .dictionary(dictionary.clone())
                .build();
            code = json!({
                "projectWords": PROJECT_WORDS,
                "files": SOURCES
                    .iter()
                    .map(|source| analyze(&checker, dictionary, source))
                    .collect::<Vec<_>>(),
            });
        }
    }
    let samples = json!({
        "catalog": {
            "locales": LIBREOFFICE_CATALOG.len(),
            "revision": LIBREOFFICE_CATALOG[0].revision(),
        },
        "dictionaries": dictionaries,
        "explain": explained,
        "check": checked,
        "budget": budget,
        "ranked": ranked,
        "code": code,
        "artifact": artifact,
    });
    println!("{}", serde_json::to_string(&samples)?);
    Ok(())
}

/// The analyzer's findings in one file, each with the replacement for the whole
/// token, and the way it splits every identifier it found a mistake in.
fn analyze(checker: &Checker, dictionary: &HunspellDictionary, source: &Source) -> Value {
    let document =
        Document::new(source.text).with_comment_syntax(CommentSyntax::line(source.comment));
    let analysis = Analyzer::builder(checker).build().check(&document);
    let findings = analysis
        .findings()
        .iter()
        .map(|finding| {
            let result = suggest(dictionary, finding.word(), SuggestConfig::default());
            let first = result["suggestions"][0]["word"]
                .as_str()
                .unwrap_or_default();
            let identifier = finding.class() == TokenClass::Identifier;
            json!({
                "word": finding.word(),
                "line": source.text[..finding.range().start].matches('\n').count() + 1,
                "token": finding.token(),
                "identifier": identifier,
                "segments": if identifier {
                    split_identifier(finding.token(), IdentifierSplitConfig::default())
                        .iter()
                        .map(|segment| segment.text())
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                },
                "suggestion": finding
                    .whole_identifier_suggestion(first)
                    .unwrap_or_else(|| first.to_owned()),
            })
        })
        .collect::<Vec<_>>();
    json!({ "name": source.name, "text": source.text, "findings": findings })
}

/// The dictionary pair compiled into one standalone artifact, then loaded
/// intact, with one byte changed and cut short.
fn standalone(
    dictionary: &HunspellDictionary,
    aff: &[u8],
    dic: &[u8],
    locale: &Locale,
) -> Result<Value, Failure> {
    let sources = SourceDigests::from_source_bytes(aff, dic);
    let bytes = compile_runtime_artifact(dictionary, sources)?;
    assert_eq!(
        bytes,
        compile_runtime_artifact(dictionary, sources)?,
        "two compilations of the same pair differ"
    );
    let metadata = inspect_runtime_cache(&bytes)?;
    let loaded = load_runtime_artifact(&bytes)?;
    let words = locale
        .explain
        .iter()
        .chain(locale.check)
        .map(|word| {
            let accepted = loaded.contains(word);
            assert_eq!(accepted, dictionary.contains(word), "{word} changed");
            json!({ "word": word, "accepted": accepted })
        })
        .collect::<Vec<_>>();
    let mut changed = bytes.clone();
    let middle = changed.len() / 2;
    changed[middle] ^= 1;
    let refusal = |bytes: &[u8]| {
        load_runtime_artifact(bytes)
            .err()
            .map(|error| error.to_string())
            .ok_or("a damaged artifact was loaded")
    };
    Ok(json!({
        "locale": locale.id,
        "sourceBytes": { "aff": aff.len(), "dic": dic.len() },
        "bytes": bytes.len(),
        "formatVersion": metadata.format_version(),
        "semanticsVersion": metadata.semantics_version(),
        "words": words,
        "refused": {
            "changed": refusal(&changed)?,
            "cut": refusal(&bytes[..64])?,
        },
    }))
}

fn limits(config: SuggestConfig) -> Value {
    json!({
        "maxResults": config.max_results,
        "maxEditDistance": config.max_edit_distance,
        "maxCandidates": config.max_candidates,
        "maxEditCells": config.max_edit_cells,
    })
}

/// Every word on its own thread: a suggestion search over the German
/// dictionary takes many seconds.
fn check(dictionary: &HunspellDictionary, words: &[&str], config: SuggestConfig) -> Vec<Value> {
    let answer = |word: &str| {
        if dictionary.contains(word) {
            return json!({ "word": word, "correct": true });
        }
        let mut result = suggest(dictionary, word, config);
        result["word"] = json!(word);
        result["correct"] = json!(false);
        result
    };
    thread::scope(|scope| {
        let searches = words
            .iter()
            .map(|word| scope.spawn(move || answer(word)))
            .collect::<Vec<_>>();
        searches
            .into_iter()
            .map(|search| search.join().expect("a check does not panic"))
            .collect()
    })
}

/// Suggestions wired the way the released CLI wires them: the dictionary's
/// REP rules and its KEY and MAP ranking signals, with OCONV applied to output.
fn suggest(dictionary: &HunspellDictionary, word: &str, config: SuggestConfig) -> Value {
    let result = Suggester::new(dictionary, config)
        .with_replacement_rules(dictionary.replacement_rules())
        .with_ranking_signals(dictionary.ranking_signals())
        .suggest(word);
    json!({
        "suggestions": result
            .suggestions()
            .iter()
            .map(|suggestion| json!({
                "word": dictionary.normalize_output(suggestion.word()),
                "distance": suggestion.distance(),
            }))
            .collect::<Vec<_>>(),
        "completeness": completeness(result.completeness()),
    })
}

const fn completeness(value: Completeness) -> &'static str {
    match value {
        Completeness::Complete => "complete",
        Completeness::CandidateLimitReached => "candidate-limit",
        Completeness::EditBudgetReached => "edit-budget",
        Completeness::QueryTooLong => "query-too-long",
        Completeness::RelatedSeedTooLong => "related-seed-too-long",
    }
}

fn explain(dictionary: &HunspellDictionary, word: &str) -> Value {
    let explanation: LookupExplanation = dictionary.explain(word);
    if let Some(acceptance) = explanation.accepted() {
        {
            let casing = match acceptance.casing() {
                CasingPath::Exact => json!({ "path": "exact" }),
                CasingPath::CaseFallback { candidate } => {
                    json!({ "path": "fallback", "candidate": candidate })
                }
                _ => json!({ "path": "other" }),
            };
            let kind = match acceptance.kind() {
                AcceptanceKind::Stem { stem } => json!({ "type": "stem", "stem": stem }),
                AcceptanceKind::Affixed { stem, rules } => json!({
                    "type": "affixed",
                    "stem": stem,
                    "rules": rules.iter().map(|rule| json!({
                        "kind": match rule.kind() {
                            AppliedAffixKind::Prefix => "prefix",
                            AppliedAffixKind::Suffix => "suffix",
                        },
                        "strip": rule.strip(),
                        "add": rule.add(),
                    })).collect::<Vec<_>>(),
                }),
                AcceptanceKind::Compound { components } => json!({
                    "type": "compound",
                    "components": components.iter().map(|component| json!({
                        "spelling": component.spelling(),
                        "stem": component.stem(),
                        "role": match component.role() {
                            CompoundComponentRole::Generic => "generic",
                            CompoundComponentRole::Begin => "begin",
                            CompoundComponentRole::Middle => "middle",
                            CompoundComponentRole::End => "end",
                        },
                    })).collect::<Vec<_>>(),
                }),
                AcceptanceKind::Compatibility { detail } => {
                    json!({ "type": "compatibility", "detail": detail })
                }
                _ => json!({ "type": "other" }),
            };
            return json!({ "word": word, "accepted": true, "casing": casing, "kind": kind });
        }
    }
    match explanation.rejected() {
        Some(rejection) => {
            let reason = match rejection.reason() {
                RejectionReason::ForbiddenStem { stem } => {
                    json!({ "type": "forbidden", "stem": stem })
                }
                RejectionReason::NeedsAffix { stem } => {
                    json!({ "type": "needs-affix", "stem": stem })
                }
                RejectionReason::OnlyInCompound { stem } => {
                    json!({ "type": "only-in-compound", "stem": stem })
                }
                RejectionReason::KeepCase { stem } => json!({ "type": "keep-case", "stem": stem }),
                RejectionReason::NoDerivation => json!({ "type": "no-derivation" }),
                _ => json!({ "type": "other" }),
            };
            json!({ "word": word, "accepted": false, "reason": reason })
        }
        None => json!({ "word": word, "accepted": false, "reason": { "type": "other" } }),
    }
}
