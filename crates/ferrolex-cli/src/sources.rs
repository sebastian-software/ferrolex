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

pub(crate) fn load_word_list(text: &str) -> Result<WordList, CliError> {
    if is_frequency_word_list(text) {
        let entries = parse_frequency_word_list(text).map_err(CliError::CompileFrequencyList)?;
        return WordList::new(entries.into_iter().map(|(word, _)| word))
            .map_err(CliError::InvalidDictionary);
    }
    WordList::from_text(Normalization::Exact, text).map_err(CliError::InvalidDictionary)
}

/// Loads the user dictionaries and the dictionaries that a command names.
pub(crate) fn load_dictionaries(
    sources: &DictionarySources,
    command: &str,
) -> Result<Checker, CliError> {
    let mut builder = Checker::builder();
    for dictionary in load_user_dictionaries()? {
        builder = builder.dictionary(dictionary);
    }
    for path in &sources.dictionary_paths {
        let text = fs::read_to_string(path).map_err(|source| CliError::ReadDictionary {
            path: path.clone(),
            source,
        })?;
        builder = builder.dictionary(load_word_list(&text)?);
    }
    for path in &sources.compiled_paths {
        builder = builder.dictionary(load_artifact(path)?);
    }
    for path in &sources.hunspell_affix_paths {
        builder = builder.dictionary(load_hunspell_dictionary(path, sources.tolerant)?);
    }
    let checker = builder.build();
    if checker.dictionary_count() == 0 {
        return Err(CliError::Usage(format!(
            "{command} requires a dictionary option or a workspace/global user dictionary"
        )));
    }
    Ok(checker)
}

pub(crate) fn load_artifact(path: &Path) -> Result<CompiledDictionary, CliError> {
    CompiledDictionary::load(read_compiled_artifact(path)?).map_err(|source| {
        CliError::LoadArtifact {
            path: path.to_path_buf(),
            source,
        }
    })
}

/// Loads an affix file and the dictionary file with the same name next to it.
pub(crate) fn load_hunspell_dictionary(
    aff_path: &Path,
    tolerant: bool,
) -> Result<HunspellDictionary, CliError> {
    let options = import_options(tolerant);
    import_hunspell_files(aff_path, &aff_path.with_extension("dic"), options)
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
) -> Result<HunspellDictionary, CliError> {
    let read = |path: &Path| {
        fs::read(path).map_err(|source| CliError::ReadInput {
            path: path.to_path_buf(),
            source,
        })
    };
    let affix = read(aff_path)?;
    let words = read(dic_path)?;
    import_with_options(&affix, &words, options).map_err(|source| {
        let tolerant = ImportOptions::tolerant();
        CliError::ImportHunspell {
            aff_path: aff_path.to_path_buf(),
            source,
            is_tolerable: options != tolerant
                && import_with_options(&affix, &words, tolerant).is_ok(),
        }
    })
}

pub(crate) fn read_compiled_artifact(path: &Path) -> Result<Vec<u8>, CliError> {
    let size = fs::metadata(path)
        .map_err(|source| CliError::ReadInput {
            path: path.to_path_buf(),
            source,
        })?
        .len();
    let actual = usize::try_from(size).unwrap_or(usize::MAX);
    if actual > MAX_COMPILED_ARTIFACT_BYTES {
        return Err(CliError::LoadArtifact {
            path: path.to_path_buf(),
            source: LoadError::ArtifactTooLarge { actual },
        });
    }
    fs::read(path).map_err(|source| CliError::ReadInput {
        path: path.to_path_buf(),
        source,
    })
}
