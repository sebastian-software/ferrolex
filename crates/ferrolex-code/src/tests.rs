use std::error::Error as _;
use std::sync::atomic::{AtomicUsize, Ordering};

use ferrolex_core::{Checker, Dictionary, Normalization, UserDictionary, WordList};
use proptest::prelude::*;
use unicode_normalization::UnicodeNormalization as _;

use crate::{
    Analyzer, CommentSyntax, DirectiveProblem, Document, IdentifierSegment, IdentifierSplitConfig,
    ProjectConfig, SingleLetterPrefix, TokenClass, split_identifier,
};

fn classify(token: &str) -> TokenClass {
    crate::token::classify(token, IdentifierSplitConfig::default())
}

#[derive(Debug)]
struct CountingDictionary {
    accepted: &'static str,
    lookups: AtomicUsize,
}

impl CountingDictionary {
    const fn new(accepted: &'static str) -> Self {
        Self {
            accepted,
            lookups: AtomicUsize::new(0),
        }
    }
}

impl Dictionary for CountingDictionary {
    fn contains(&self, word: &str) -> bool {
        self.lookups.fetch_add(1, Ordering::Relaxed);
        word == self.accepted
    }
}

#[derive(Debug)]
struct ChangingDictionary {
    lookups: AtomicUsize,
}

impl Dictionary for ChangingDictionary {
    fn contains(&self, word: &str) -> bool {
        word == "typo" && self.lookups.fetch_add(1, Ordering::Relaxed) > 0
    }
}

#[test]
fn splits_rfc_identifiers_with_unicode_and_digits() {
    let segments = |identifier| {
        split_identifier(identifier, IdentifierSplitConfig::default())
            .into_iter()
            .map(|segment| segment.text().to_owned())
            .collect::<Vec<_>>()
    };

    assert_eq!(segments("userAuthenticator"), ["user", "Authenticator"]);
    assert_eq!(
        segments("OAuthAuthenticationProvider"),
        ["OAuth", "Authentication", "Provider"]
    );
    assert_eq!(segments("HTTPResponseCode"), ["HTTP", "Response", "Code"]);
    assert_eq!(segments("user_profile_image"), ["user", "profile", "image"]);
    assert_eq!(segments("StraßeÜberblick"), ["Straße", "Überblick"]);
    assert_eq!(segments("version2Parser"), ["version", "2", "Parser"]);
    assert_eq!(segments("cafe\u{301}"), ["cafe\u{301}"]);
}

#[test]
fn joins_a_single_letter_only_with_a_following_word() {
    let segments = |identifier| -> Vec<_> {
        split_identifier(identifier, IdentifierSplitConfig::default())
            .iter()
            .map(IdentifierSegment::text)
            .collect()
    };
    assert_eq!(segments("AAuth"), ["AAuth"]);
    assert_eq!(segments("A1Parser"), ["A", "1", "Parser"]);
    assert_eq!(segments("one-AAuthTwo"), ["one", "AAuth", "Two"]);
}

#[test]
fn avoids_duplicate_nfc_lookups_without_hiding_live_updates() {
    let misses = CountingDictionary::new("");
    let analyzer = Analyzer::builder(&misses).build();
    assert_eq!(analyzer.check(&Document::new("typo")).findings().len(), 1);
    assert_eq!(misses.lookups.load(Ordering::Relaxed), 1);

    let normalized = CountingDictionary::new("café");
    let analyzer = Analyzer::builder(&normalized).build();
    assert_eq!(analyzer.check(&Document::new("cafe\u{301}")).findings(), []);
    assert_eq!(normalized.lookups.load(Ordering::Relaxed), 2);

    let changing = ChangingDictionary {
        lookups: AtomicUsize::new(0),
    };
    let analyzer = Analyzer::builder(&changing).build();
    assert_eq!(
        analyzer.check(&Document::new("typo typo")).findings().len(),
        1
    );
}

#[test]
fn supports_the_alternative_single_letter_prefix_policy() {
    let segments = split_identifier(
        "OAuth",
        IdentifierSplitConfig::with_single_letter_prefix(SingleLetterPrefix::Separate),
    );

    assert_eq!(
        segments
            .into_iter()
            .map(|segment| segment.text())
            .collect::<Vec<_>>(),
        ["O", "Auth"]
    );
}

#[test]
fn separated_prefixes_make_a_token_an_identifier() {
    let dictionary = WordList::new(["Oath"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary)
        .identifier_split(IdentifierSplitConfig::with_single_letter_prefix(
            SingleLetterPrefix::Separate,
        ))
        .build();

    let analysis = analyzer.check_identifier("OAuht");
    let finding = analysis.findings().first().expect("the typo is reported");

    assert_eq!(finding.word(), "Auht");
    assert_eq!(finding.class(), TokenClass::Identifier);
    assert_eq!(finding.segment_index(), Some(1));
    assert_eq!(
        finding.whole_identifier_suggestion("auth"),
        Some("OAuth".to_owned())
    );
}

proptest! {
    #[test]
    fn composed_and_decomposed_identifiers_have_the_same_parts(
        identifier in "[aéßжйÉÖAЙᾍ값का1٣_≠\u{338}\u{345}\u{200d}]{0,12}",
        prefix in prop::sample::select(&[SingleLetterPrefix::Join, SingleLetterPrefix::Separate]),
    ) {
        let config = IdentifierSplitConfig::with_single_letter_prefix(prefix);
        let describe = |identifier: &str| {
            let segments: Vec<_> = split_identifier(identifier, config)
                .iter()
                .map(|segment| (segment.text().nfc().collect::<String>(), segment.is_number()))
                .collect();
            (segments, crate::token::classify(identifier, config))
        };
        let composed: String = identifier.nfc().collect();
        let decomposed: String = identifier.nfd().collect();

        prop_assert_eq!(describe(&composed), describe(&decomposed));
    }
}

#[test]
fn checks_composed_and_decomposed_identifiers_alike() {
    let dictionary =
        WordList::new(["café", "Word", "HTTP", "École", "ᾍδης"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let words = |source: &str| -> Vec<String> {
        let analysis = analyzer.check_identifier(source);
        let words = analysis
            .findings()
            .iter()
            .map(|finding| finding.word().nfc().collect());
        words.collect()
    };

    for source in [
        "caféWord",
        "HTTPÉcole",
        "é",
        "caféWrod",
        "ÉÉ",
        "Word_값",
        "caféᾍδης",
        "Word≠Wrod",
    ] {
        let decomposed: String = source.nfd().collect();
        assert_eq!(words(&decomposed), words(source), "{source}");
    }
    assert_eq!(words("cafe\u{301}Word"), [""; 0]);
    assert_eq!(words("cafe\u{301}Wrod"), ["Wrod"]);
    // The mark belongs to the operator, so a suggestion must not replace it.
    // Unicode counts some of these marks as alphabetic.
    for separator in ["=\u{338}", "_\u{345}", "=\u{5b0}"] {
        assert_eq!(words(&format!("Word{separator}Wrod")), ["Wrod"]);
    }
}

#[test]
fn vowel_signs_belong_to_the_letter_before_them() {
    let split = |identifier| -> Vec<_> {
        split_identifier(identifier, IdentifierSplitConfig::default())
            .iter()
            .map(IdentifierSegment::text)
            .collect()
    };
    assert_eq!(split("foo\u{93f}Word"), ["foo\u{93f}", "Word"]);

    // One letter with a vowel sign is shorter than the minimum length.
    let dictionary = WordList::new(["Word"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    assert_eq!(analyzer.check_identifier("Word_का").findings(), []);
    assert_eq!(analyzer.check_identifier("Word_काम").findings().len(), 1);
}

#[test]
fn suggestions_keep_the_case_of_decomposed_words() {
    let dictionary = WordList::new(["get"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let suggest = |source: &str| {
        let analysis = analyzer.check_identifier(source);
        analysis.findings()[0].whole_identifier_suggestion("élan")
    };

    assert_eq!(suggest("getE\u{301}lna").as_deref(), Some("getÉlan"));
    assert_eq!(suggest("get_E\u{301}LNA").as_deref(), Some("get_ÉLAN"));
}

#[test]
fn project_configuration_round_trips_and_changes_analysis() {
    let config: ProjectConfig = "# project policy\nignore-word = Ferrolex\nignore-pattern = ^generated_[a-z]+$\nminimum-word-length = 3\nsingle-letter-prefix = separate\ninclude = **/*.rs\nexclude = target/**\n"
        .parse()
        .expect("configuration is valid");
    assert_eq!(config.to_string().parse(), Ok(config.clone()));

    let dictionary = WordList::new(["Auth"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary)
        .project_config(&config)
        .expect("pattern compiles")
        .build();
    let analysis = analyzer.check(&Document::new("Ferrolex generated_token OAuth"));

    assert_eq!(analysis.findings(), []);
    assert_eq!(config.include_patterns().collect::<Vec<_>>(), ["**/*.rs"]);
    assert_eq!(config.exclude_patterns().collect::<Vec<_>>(), ["target/**"]);
}

#[test]
fn project_configuration_reports_line_or_pattern_errors() {
    let error = "\nunknown = value\n"
        .parse::<ProjectConfig>()
        .expect_err("the key is unknown");
    assert_eq!(error.line(), 2);
    assert_eq!(error.message(), "unknown key `unknown`");
    assert_eq!(error.to_string(), "line 2: unknown key `unknown`");

    let empty = WordList::new(std::iter::empty::<&str>()).expect("empty dictionary is valid");
    for pattern in ["[", "a)|(b"] {
        let config: ProjectConfig = format!("ignore-pattern = {pattern}\n")
            .parse()
            .expect("the pattern is not checked yet");
        let error = Analyzer::builder(&empty)
            .project_config(&config)
            .expect_err("the pattern is not valid");
        assert_eq!(error.pattern(), pattern);
        assert!(error.source().is_some());
    }
}

#[test]
fn classifies_unambiguous_special_tokens_before_identifiers() {
    assert_eq!(classify("https://example.com"), TokenClass::Url);
    assert_eq!(classify("maintainer@example.com"), TokenClass::Email);
    assert_eq!(classify("0xdeadbeef"), TokenClass::Hash);
    assert_eq!(classify("2026"), TokenClass::Number);
    assert_eq!(
        classify("crates/ferrolex-code/src/lib.rs"),
        TokenClass::Path
    );
    assert_eq!(
        classify(r"crates\ferrolex-code\src\lib.rs"),
        TokenClass::Path
    );
    assert_eq!(
        classify("QXV0aGVudGljYXRpb25Qcm92aWRlcg=="),
        TokenClass::Base64
    );
    assert_eq!(
        classify("6f1c2b3a-4d5e-6f70-8123-456789abcdef"),
        TokenClass::Uuid
    );
    assert_eq!(classify("example.com"), TokenClass::Domain);
    assert_eq!(classify("__generated_token__"), TokenClass::GeneratedToken);
    assert_eq!(classify("HTTP"), TokenClass::Acronym);
}

#[test]
fn keeps_words_and_identifiers_out_of_machine_token_classes() {
    assert_eq!(classify("defaced"), TokenClass::NaturalWord);
    assert_eq!(classify("acceded"), TokenClass::NaturalWord);
    assert_eq!(
        classify("sha256HexDigestValidatorTyop"),
        TokenClass::Identifier
    );
}

#[test]
fn checks_identifier_segments_and_preserves_the_whole_identifier() {
    let dictionary = WordList::new(["let", "user", "Authentication", "Provider", "build"])
        .expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let source = "let userAuthentcationProvider = build();";

    let analysis = analyzer.check(&Document::new(source));
    let finding = analysis.findings().first().expect("the typo is reported");

    assert_eq!(finding.word(), "Authentcation");
    assert_eq!(finding.token(), "userAuthentcationProvider");
    assert_eq!(finding.class(), TokenClass::Identifier);
    assert_eq!(&source[finding.range()], finding.word());
    assert_eq!(&source[finding.token_range()], finding.token());
}

#[test]
fn checks_one_identifier_and_exposes_a_whole_identifier_suggestion() {
    let dictionary =
        WordList::new(["OAuth", "Authentication", "Provider"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();

    let analysis = analyzer.check_identifier("OAuthAuthentcationProvider");
    let finding = analysis.findings().first().expect("the typo is reported");

    assert_eq!(finding.word(), "Authentcation");
    assert_eq!(
        finding.whole_identifier_suggestion("authentication"),
        Some("OAuthAuthenticationProvider".to_owned())
    );
}

#[test]
fn normalizes_nfd_lookup_and_keeps_apostrophes_in_prose_words() {
    let dictionary = WordList::new(["café", "don't"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let source = "cafe\u{301} don't typo";

    let analysis = analyzer.check(&Document::new(source));
    let findings = analysis.findings();

    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].word(), "typo");
    assert_eq!(&source[findings[0].range()], "typo");
}

#[test]
fn keeps_words_with_joiners_together() {
    let dictionary = WordList::new(["می\u{200c}شود", "এই"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let source = "می\u{200c}شود এ\u{200c}ই 👩\u{200d}💻 v1\u{200d} می\u{200c}خواهد";

    let analysis = analyzer.check(&Document::new(source));
    let findings = analysis.findings();

    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].word(), "می\u{200c}خواهد");
    assert_eq!(&source[findings[0].range()], findings[0].word());
}

#[test]
fn joiners_after_digits_separate_words() {
    let dictionary = WordList::new(["OAuth"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    // The second digit has a mark, as in the keycap emoji.
    let source = "1\u{200d}OAuth 1\u{20e3}\u{200d}OAuth";

    assert_eq!(analyzer.check(&Document::new(source)).findings(), []);
}

#[test]
fn ignores_default_machine_tokens_and_full_regex_matches() {
    let dictionary = WordList::new(["generated", "token"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary)
        .ignore_pattern("generated_[A-Za-z]+")
        .expect("pattern is valid")
        .build();
    let source = "https://example.com maintainer@example.com 0xdeadbeef crates/ferrolex-code/src/lib.rs QXV0aGVudGljYXRpb25Qcm92aWRlcg== generated_value";

    assert_eq!(analyzer.check(&Document::new(source)).findings(), []);
}

#[test]
fn accepts_words_of_the_dictionary_that_look_like_hashes() {
    let dictionary = WordList::new(["deadbeef1"]).expect("test words are valid");
    let findings = |analyzer: &Analyzer<'_>| {
        let analysis = analyzer.check(&Document::new("deadbeef1 deadbeef2"));
        let words = analysis
            .findings()
            .iter()
            .map(|finding| finding.token().to_owned());
        words.collect::<Vec<_>>()
    };

    assert_eq!(findings(&Analyzer::builder(&dictionary).build()), [""; 0]);
    let strict = Analyzer::builder(&dictionary)
        .check_class(TokenClass::Hash)
        .build();
    assert_eq!(findings(&strict), ["deadbeef2"]);
}

#[test]
fn leaves_punctuation_after_a_word_out_of_its_token() {
    let dictionary = WordList::new(["deadbeef1"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let source = "deadbeef1. deadbeef1: deadbeef2: (see example.com). .typo: typo(). \
                  deadbeef1… deadbeef1。 „deadbeef1” «cafe\u{301}» 👩\u{200d}💻 ❤\u{fe0f} \
                  deadbeef1\u{200d}… __generated__\u{5b0}。";

    let analysis = analyzer.check(&Document::new(source));
    let findings: Vec<_> = analysis
        .findings()
        .iter()
        .map(|finding| (finding.token(), finding.class()))
        .collect();

    assert_eq!(
        findings,
        [
            ("see", TokenClass::NaturalWord),
            (".typo", TokenClass::Unknown),
            ("typo", TokenClass::NaturalWord),
            ("cafe\u{301}", TokenClass::NaturalWord),
        ]
    );
    for finding in analysis.findings() {
        assert_eq!(&source[finding.token_range()], finding.token());
    }
}

#[test]
fn ignore_patterns_match_whole_tokens() {
    let dictionary = WordList::new(std::iter::empty::<&str>()).expect("empty dictionary is valid");
    for pattern in ["foo|foobar", "(?x) foo | foobar # with a comment"] {
        let analyzer = Analyzer::builder(&dictionary)
            .ignore_pattern(pattern)
            .expect("pattern is valid")
            .build();
        let findings = |text| analyzer.check(&Document::new(text)).findings().len();
        assert_eq!(findings("foobar"), 0, "{pattern}");
        assert_eq!(findings("foobars"), 1, "{pattern}");
    }
}

#[test]
fn directives_only_apply_inside_configured_comments() {
    let dictionary = WordList::new(["known"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let source =
        "// ferrolex:ignore local\nlocal typo\n// ferrolex:disable\ntypo\n// ferrolex:enable\ntypo";

    let analysis =
        analyzer.check(&Document::new(source).with_comment_syntax(CommentSyntax::line("//")));

    assert_eq!(
        analysis
            .findings()
            .iter()
            .map(super::Finding::word)
            .collect::<Vec<_>>(),
        ["typo", "typo"]
    );
    assert!(
        analyzer
            .check(&Document::new(source))
            .findings()
            .iter()
            .any(|finding| finding.word() == "local")
    );
}

#[test]
fn directives_in_trailing_comments_are_ignored() {
    let dictionary = WordList::new(["known"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let source = "let value = 1; // ferrolex:ignore typo\ntypo";

    let analysis =
        analyzer.check(&Document::new(source).with_comment_syntax(CommentSyntax::line("//")));

    assert_eq!(analysis.directive_diagnostics(), []);
    assert!(
        analysis
            .findings()
            .iter()
            .any(|finding| finding.word() == "typo")
    );
}

#[test]
fn recognizes_html_comment_directives() {
    let dictionary = WordList::new(["known"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let source = "<!-- ferrolex:ignore typo -->\ntypo";

    assert_eq!(
        analyzer
            .check(&Document::new(source).with_comment_syntax(CommentSyntax::Html))
            .findings(),
        []
    );
}

#[test]
fn reports_malformed_directives_without_stopping_analysis() {
    let dictionary = WordList::new(["known"]).expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let source = "# ferrolex:ignore\nunknown";

    let analysis =
        analyzer.check(&Document::new(source).with_comment_syntax(CommentSyntax::line("#")));

    assert_eq!(
        analysis.directive_diagnostics()[0].problem(),
        DirectiveProblem::MissingIgnoredWords
    );
    assert_eq!(analysis.findings()[0].word(), "unknown");
}

#[test]
fn project_overlay_participates_in_code_analysis_immediately() {
    let base = WordList::new(["Project"]).expect("test words are valid");
    let overlay = UserDictionary::new(Normalization::Exact);
    overlay.insert("Ferrolex").expect("word is valid");
    let checker = Checker::builder()
        .dictionary(base)
        .dictionary(overlay)
        .build();
    let analyzer = Analyzer::builder(&checker).build();

    assert_eq!(
        analyzer.check(&Document::new("FerrolexProject")).findings(),
        []
    );
}

#[test]
fn recombines_identifier_suggestions_with_segment_casing() {
    let dictionary = WordList::new(["OAuth", "Provider"]).expect("test words");
    let analyzer = Analyzer::builder(&dictionary).build();
    let analysis = analyzer.check(&Document::new("OAuthAuthentcationProvider"));
    let finding = analysis.findings().first().expect("one misspelled segment");

    assert_eq!(
        finding.whole_identifier_suggestion("authentication"),
        Some("OAuthAuthenticationProvider".to_owned())
    );
}
