//! Loads the dictionaries that a command names.

use std::fs;
use std::path::Path;

use ferrolex_compiler::{
    CompiledDictionary, LoadError, MAX_COMPILED_ARTIFACT_BYTES, is_frequency_word_list,
    parse_frequency_word_list,
};
use ferrolex_core::{Checker, Normalization, WordList};
use ferrolex_hunspell::{HunspellDictionary, ImportOptions, import_with_options};

use crate::args::DictionarySources;
use crate::error::CliError;
use crate::user_dictionary::load_user_dictionaries;

/// What a command does with the dictionaries that it loads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Purpose {
    /// The command only looks words up. It does not need the ranking data next to a
    /// dictionary, which can take longer to load than the dictionary itself.
    Recognition,
    /// The command suggests corrections and ranks them.
    Suggestions,
}

fn load_word_list(path: &Path) -> Result<WordList, CliError> {
    let text = fs::read_to_string(path).map_err(CliError::read(path))?;
    let words = if is_frequency_word_list(&text) {
        let entries =
            parse_frequency_word_list(&text).map_err(|source| CliError::FrequencyList {
                path: path.to_path_buf(),
                source,
            })?;
        WordList::new(entries.into_iter().map(|(word, _)| word))
    } else {
        WordList::from_text(Normalization::Exact, &text)
    };
    words.map_err(|source| CliError::WordList {
        path: path.to_path_buf(),
        source,
    })
}

/// Loads the user dictionaries and the dictionaries that a command names.
pub(crate) fn load_dictionaries(
    sources: &DictionarySources,
    purpose: Purpose,
) -> Result<Checker, CliError> {
    let mut builder = Checker::builder();
    for dictionary in load_user_dictionaries()? {
        builder = builder.dictionary(dictionary);
    }
    for path in &sources.word_lists {
        builder = builder.dictionary(load_word_list(path)?);
    }
    for path in &sources.compiled {
        builder = builder.dictionary(load_artifact(path)?);
    }
    for path in &sources.hunspell {
        builder = builder.dictionary(load_hunspell_dictionary(path, sources.tolerant, purpose)?);
    }
    let checker = builder.build();
    if checker.dictionary_count() == 0 {
        return Err(CliError::usage(
            "no dictionary: use `--dictionary`, `--compiled`, or `--hunspell`, or add a word \
             with `ferrolex dictionary add-word`",
        ));
    }
    Ok(checker)
}

pub(crate) fn load_artifact(path: &Path) -> Result<CompiledDictionary, CliError> {
    CompiledDictionary::load(read_compiled_artifact(path)?).map_err(|source| {
        CliError::CompiledWordList {
            path: path.to_path_buf(),
            source,
        }
    })
}

/// Loads an affix file and the dictionary file with the same name next to it.
pub(crate) fn load_hunspell_dictionary(
    aff_path: &Path,
    tolerant: bool,
    purpose: Purpose,
) -> Result<HunspellDictionary, CliError> {
    let options = import_options(tolerant);
    import_hunspell_files(aff_path, &aff_path.with_extension("dic"), options, purpose)
}

pub(crate) fn import_options(tolerant: bool) -> ImportOptions {
    if tolerant {
        ImportOptions::tolerant()
    } else {
        ImportOptions::default()
    }
}

pub(crate) fn import_hunspell_files(
    aff_path: &Path,
    dic_path: &Path,
    options: ImportOptions,
    purpose: Purpose,
) -> Result<HunspellDictionary, CliError> {
    let read = |path: &Path| fs::read(path).map_err(CliError::read(path));
    let affix = read(aff_path)?;
    let words = read(dic_path)?;
    import_with_options(&affix, &words, options)
        .map(|dictionary| match purpose {
            Purpose::Recognition => dictionary,
            Purpose::Suggestions => dictionary.with_bundle(aff_path, &affix, &words),
        })
        .map_err(|source| {
            let tolerant = ImportOptions::tolerant();
            CliError::Hunspell {
                path: aff_path.to_path_buf(),
                source,
                is_tolerable: options != tolerant
                    && import_with_options(&affix, &words, tolerant).is_ok(),
            }
        })
}

pub(crate) fn read_compiled_artifact(path: &Path) -> Result<Vec<u8>, CliError> {
    let size = fs::metadata(path).map_err(CliError::read(path))?.len();
    let actual = usize::try_from(size).unwrap_or(usize::MAX);
    if actual > MAX_COMPILED_ARTIFACT_BYTES {
        return Err(CliError::CompiledWordList {
            path: path.to_path_buf(),
            source: LoadError::ArtifactTooLarge { actual },
        });
    }
    fs::read(path).map_err(CliError::read(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_ranking_data_only_for_suggestions() {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [
            ("en_US.aff", "SET UTF-8\n"),
            ("en_US.dic", "2\ncat\ncut\n"),
            ("en.freq.tsv", "# ferrolex-frequency-v1 en\ncut\t100\n"),
            (
                "en.errors.tsv",
                "ferrolex-errors-v1\ten\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0",
            ),
        ] {
            fs::write(dir.path().join(name), text).unwrap();
        }
        let load = |purpose| {
            load_hunspell_dictionary(&dir.path().join("en_US.aff"), false, purpose).unwrap()
        };
        let suggesting = load(Purpose::Suggestions);
        assert!(suggesting.has_ranking());
        let checking = load(Purpose::Recognition);
        assert!(!checking.has_ranking());
        for (word, is_correct) in [("cat", true), ("cut", true), ("cet", false)] {
            assert_eq!(suggesting.contains(word), is_correct, "{word}");
            assert_eq!(checking.contains(word), is_correct, "{word}");
        }
    }
}
