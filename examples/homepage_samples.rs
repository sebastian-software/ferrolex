//! Prints the samples on the homepage as JSON. Everything in it is real output.
//!
//! `homepage/scripts/render-home-samples.mjs` runs this program and writes its output to
//! `homepage/app/data/home-samples.json`. The only argument is a directory for the
//! dictionaries, which are downloaded if they are missing. Their content is not
//! committed; the JSON only has the words below and the answers.

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use ferrolex::{
    AcceptedPiece, AffixKind, Checker, Completeness, Derivation, Dictionary, DictionaryInstaller,
    Explanation, HunspellDictionary, LIBREOFFICE_CATALOG, LIBREOFFICE_REVISION, Rejection,
    SuggestOptions, Suggester, UreqFetcher, WordList, catalog_import_options, find_locale,
    import_with_options,
};
use ferrolex_code::{
    Analyzer, CommentSyntax, Document, IdentifierSegment, IdentifierSplitConfig, TokenClass,
    split_identifier,
};
use ferrolex_compiler::{CompiledDictionary, compile_words};
use serde_json::{Value, json};

/// The words that are explained and checked for one language.
struct Locale {
    id: &'static str,
    explain: &'static [&'static str],
    check: &'static [&'static str],
    /// Misspelled words for the suggestions.
    misspelled: &'static [&'static str],
}

const LOCALES: [Locale; 2] = [
    Locale {
        id: "en_US",
        explain: &["rewriting", "unhappiness", "WALKED", "paris"],
        check: &[
            "The", "editor", "recieved", "a", "mesage", "about", "speling", "in", "Paris",
        ],
        misspelled: &["recieve", "dictonary", "seperate"],
    },
    Locale {
        id: "de_DE",
        explain: &["Häuser", "Wörterbuch"],
        check: &[
            "Die", "Zeitng", "liegt", "vor", "den", "Häusern", "der", "Strase",
        ],
        misspelled: &["Strase", "Haustürschlüsel"],
    },
];

/// A word whose suggestions are searched under several time limits.
const LIMITED_LOCALE: &str = "de_DE";
const LIMITED_WORD: &str = "Rechtschreibprüfugn";
const TIME_LIMITS: [(&str, Option<u64>); 3] =
    [("short", Some(1)), ("default", Some(250)), ("off", None)];

struct Source {
    name: &'static str,
    comment: &'static str,
    text: &'static str,
}

/// Files for the code analysis, which does not know their languages.
const SOURCES: [Source; 3] = [
    Source {
        name: "provider.ts",
        comment: "//",
        text: "// Retry when the payload was not recieved.\nclass OAuthAuthentcationProvider {\n  maxConcurentSessions = 8;\n  callback = \"https://exmaple.com/cb\";\n}",
    },
    Source {
        name: "retry.rs",
        comment: "//",
        text: "// Wait before the next attempt.\nlet retry_intreval_seconds = 30;\nlet maximum_lenght = 5;\nlet checksum = \"9f86d081884c7d65\";",
    },
    Source {
        name: "settings.py",
        comment: "#",
        text: "# Limits for every enviroment.\nMAX_RESPONCE_SIZE = 5_000_000\nHTTPTimeoutSeconds = 30\nsupport = \"help@exmaple.com\"",
    },
];

/// The words of the project itself.
const PROJECT_WORDS: [&str; 3] = ["OAuth", "callback", "checksum"];

fn main() -> Result<(), Box<dyn Error>> {
    let cache = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("the directory for dictionaries is missing")?,
    );
    let installer = DictionaryInstaller::new(UreqFetcher);
    let mut dictionaries = Vec::new();
    let mut explained = Vec::new();
    let mut verdicts = Vec::new();
    let mut suggested = Vec::new();
    let mut limited = Value::Null;
    let mut code = Value::Null;
    for locale in &LOCALES {
        let source = find_locale(locale.id).ok_or("the catalog lost a language")?;
        let manifest = source.manifest()?;
        let files = installer.install(&manifest, &cache)?;
        let affix = fs::read(files.aff_path())?;
        let words = fs::read(files.dic_path())?;
        let entries = words.split(|&byte| byte == b'\n').skip(1);
        let entries = entries.filter(|line| !line.trim_ascii().is_empty()).count();
        dictionaries.push(json!({
            "locale": locale.id,
            "license": manifest.license_spdx_expression(),
            "aff": manifest.aff().name(),
            "dic": manifest.dic().name(),
            "entries": entries,
        }));

        let dictionary = import_with_options(&affix, &words, catalog_import_options(source))?;
        explained.push(json!({
            "locale": locale.id,
            "words": map(locale.explain, |word| explain(&dictionary, word)),
        }));
        verdicts.push(json!({
            "locale": locale.id,
            "words": map(locale.check, |word| check(&dictionary, word)),
        }));
        suggested.push(json!({
            "locale": locale.id,
            "words": map(locale.misspelled, |word| check(&dictionary, word)),
        }));
        if locale.id == LIMITED_LOCALE {
            let runs = TIME_LIMITS.map(|(id, limit)| {
                let mut run = suggest(&dictionary, LIMITED_WORD, limit.map(Duration::from_millis));
                run["id"] = json!(id);
                run["milliseconds"] = json!(limit);
                run
            });
            limited = json!({ "locale": locale.id, "word": LIMITED_WORD, "runs": runs });
        }
        if locale.id == "en_US" {
            let checker = Checker::builder()
                .dictionary(WordList::new(PROJECT_WORDS)?)
                .dictionary(dictionary)
                .build();
            code = json!({
                "projectWords": PROJECT_WORDS,
                "files": map(&SOURCES, |source| analyze(&checker, source)),
            });
        }
    }
    let samples = json!({
        "catalog": { "locales": LIBREOFFICE_CATALOG.len(), "revision": LIBREOFFICE_REVISION },
        "dictionaries": dictionaries,
        "explain": explained,
        "check": verdicts,
        "suggest": suggested,
        "limited": limited,
        "code": code,
        "compiled": compile()?,
    });
    println!("{samples}");
    Ok(())
}

fn map<T>(values: &[T], function: impl Fn(&T) -> Value) -> Vec<Value> {
    values.iter().map(function).collect()
}

fn explain(dictionary: &HunspellDictionary, word: &str) -> Value {
    match dictionary.explain(word) {
        Explanation::Accepted(pieces) => {
            let compound = matches!(pieces[..], [AcceptedPiece::Compound(_)]);
            let derivations = pieces.into_iter().flat_map(|piece| match piece {
                AcceptedPiece::Word(derivation) => vec![derivation],
                AcceptedPiece::Compound(parts) => parts,
                _ => Vec::new(),
            });
            json!({
                "word": word,
                "accepted": true,
                "compound": compound,
                "parts": derivations.map(|part| derivation(&part)).collect::<Vec<_>>(),
            })
        }
        Explanation::Rejected(rejection) => json!({
            "word": word,
            "accepted": false,
            "reason": match rejection {
                Rejection::Forbidden { .. } => "forbidden",
                Rejection::OnlyInCompound { .. } => "only-in-compound",
                Rejection::NeedsAffix { .. } => "needs-affix",
                _ => "not-found",
            },
        }),
        _ => Value::Null,
    }
}

fn derivation(derivation: &Derivation) -> Value {
    let affixes = map(&derivation.affixes, |affix| {
        json!({
            "kind": if affix.kind == AffixKind::Prefix { "prefix" } else { "suffix" },
            "strip": affix.strip,
            "add": affix.add,
        })
    });
    json!({ "word": derivation.word, "stem": derivation.stem, "affixes": affixes })
}

fn check(dictionary: &HunspellDictionary, word: &str) -> Value {
    if dictionary.contains(word) {
        return json!({ "word": word, "correct": true });
    }
    let mut result = suggest(dictionary, word, None);
    result["word"] = json!(word);
    result["correct"] = json!(false);
    result
}

fn suggest(dictionary: &dyn Dictionary, word: &str, time_limit: Option<Duration>) -> Value {
    let options = SuggestOptions {
        time_limit,
        ..SuggestOptions::default()
    };
    let result = Suggester::new(dictionary, options).suggest(word);
    json!({
        "suggestions": result.words,
        "complete": result.completeness == Completeness::Complete,
    })
}

/// The misspelled words of a file with the corrected token for each.
fn analyze(checker: &Checker, source: &Source) -> Value {
    let document =
        Document::new(source.text).with_comment_syntax(CommentSyntax::line(source.comment));
    let analysis = Analyzer::builder(checker).build().check(&document);
    let findings = map(analysis.findings(), |finding| {
        let result = suggest(checker, finding.word(), None);
        let first = result["suggestions"][0].as_str().unwrap_or_default();
        let identifier = finding.class() == TokenClass::Identifier;
        let segments = split_identifier(finding.token(), IdentifierSplitConfig::default());
        let segments = segments.iter().filter(|_| identifier);
        json!({
            "word": finding.word(),
            "line": source.text[..finding.range().start].matches('\n').count() + 1,
            "token": finding.token(),
            "identifier": identifier,
            "segments": segments.map(IdentifierSegment::text).collect::<Vec<_>>(),
            "suggestion": finding
                .whole_identifier_suggestion(first)
                .unwrap_or_else(|| first.to_owned()),
        })
    });
    json!({ "name": source.name, "text": source.text, "findings": findings })
}

/// A compiled word list that is loaded intact, with a changed bit, and cut short.
fn compile() -> Result<Value, Box<dyn Error>> {
    let text = PROJECT_WORDS.map(|word| format!("{word}\n")).concat();
    let bytes = compile_words(PROJECT_WORDS)?;
    let loaded = CompiledDictionary::load(bytes.clone())?;
    assert!(PROJECT_WORDS.iter().all(|word| loaded.contains(word)));

    let mut changed = bytes.clone();
    let middle = changed.len() / 2;
    changed[middle] ^= 1;
    let error = |bytes: &[u8]| match CompiledDictionary::load(bytes.to_vec()) {
        Ok(_) => Err("a damaged file was loaded"),
        Err(error) => Ok(error.to_string()),
    };
    Ok(json!({
        "words": PROJECT_WORDS,
        "sourceBytes": text.len(),
        "bytes": bytes.len(),
        "refused": {
            "changed": error(&changed)?,
            "cut": error(&bytes[..bytes.len() - 8])?,
        },
    }))
}
