//! `ferrolex suggest`

use ferrolex_core::Completeness;
use ferrolex_suggest::Suggester;
use serde_json::json;

use crate::args::{OutputFormat, SuggestCommand};
use crate::error::CliError;
use crate::output::{RunOutcome, print_line};
use crate::sources::{Purpose, load_dictionaries};

pub(crate) fn suggest(command: &SuggestCommand) -> Result<RunOutcome, CliError> {
    let dictionary = load_dictionaries(&command.sources, Purpose::Suggestions)?;
    let result = Suggester::new(&dictionary, command.options()).suggest(&command.word);
    for word in &result.words {
        match command.format {
            OutputFormat::Text => print_line(format_args!("suggestion: {word}"))?,
            OutputFormat::Json => print_line(json!({ "type": "suggestion", "word": word }))?,
        }
    }
    let is_complete = result.completeness == Completeness::Complete;
    match command.format {
        OutputFormat::Json => print_line(json!({
            "type": "suggestion-summary",
            "word": command.word,
            "completeness": completeness_code(result.completeness),
            "complete": is_complete,
        }))?,
        OutputFormat::Text if !is_complete => eprintln!(
            "the search stopped at the time limit; there may be more suggestions with a higher `--time-limit`"
        ),
        OutputFormat::Text => {}
    }
    Ok(RunOutcome::Success)
}

pub(crate) const fn completeness_code(completeness: Completeness) -> &'static str {
    match completeness {
        Completeness::Complete => "complete",
        Completeness::TimeLimitReached => "time-limit-reached",
        _ => "incomplete",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Programs that read the JSON output know these words.
    #[test]
    fn completeness_codes_are_stable() {
        assert_eq!(completeness_code(Completeness::Complete), "complete");
        let code = completeness_code(Completeness::TimeLimitReached);
        assert_eq!(code, "time-limit-reached");
    }
}
