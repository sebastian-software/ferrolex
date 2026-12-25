//! CLI command types and argument parsing.

use std::path::PathBuf;
use std::time::Duration;

use app_tracking::cli::{TelemetryAction, TelemetryCommand};
use clap::{ArgAction, Args, Parser, Subcommand};
use ferrolex_code::CommentSyntax;
use ferrolex_suggest::SuggestOptions;

use crate::error::CliError;
use crate::help;
use crate::user_dictionary::global_user_dictionary_path;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum OutputFormat {
    #[default]
    Text,
    Json,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Command {
    Check(CheckCommand),
    Suggest(SuggestCommand),
    Explain(ExplainCommand),
    Analyze(AnalyzeCommand),
    Compile(CompileCommand),
    Inspect(PathBuf),
    Validate(ValidateCommand),
    Dictionary(DictionaryCommand),
    Telemetry(TelemetryAction),
    Help(&'static str),
    Version,
}

/// The dictionaries that a command uses in addition to user dictionaries.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct DictionarySources {
    pub(crate) dictionary_paths: Vec<PathBuf>,
    pub(crate) compiled_paths: Vec<PathBuf>,
    pub(crate) hunspell_affix_paths: Vec<PathBuf>,
    /// Whether slightly malformed Hunspell files are accepted.
    pub(crate) tolerant: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct CheckCommand {
    pub(crate) sources: DictionarySources,
    pub(crate) output_format: OutputFormat,
    pub(crate) target: CheckTarget,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct SuggestCommand {
    pub(crate) sources: DictionarySources,
    pub(crate) options: SuggestOptions,
    pub(crate) output_format: OutputFormat,
    pub(crate) word: String,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct ExplainCommand {
    pub(crate) hunspell_affix_path: PathBuf,
    pub(crate) tolerant: bool,
    pub(crate) word: String,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum CheckTarget {
    Word(String),
    Inputs(Vec<CheckInput>),
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum CheckInput {
    File(PathBuf),
    Stdin,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct AnalyzeCommand {
    pub(crate) sources: DictionarySources,
    pub(crate) config_path: Option<PathBuf>,
    pub(crate) comment_syntax: Option<CommentSyntax>,
    pub(crate) include_patterns: Vec<String>,
    pub(crate) exclude_patterns: Vec<String>,
    pub(crate) respect_ignore_files: bool,
    pub(crate) suggest: bool,
    pub(crate) output_format: OutputFormat,
    pub(crate) path: PathBuf,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct CompileCommand {
    pub(crate) dictionary_path: PathBuf,
    pub(crate) output_path: PathBuf,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum ValidateCommand {
    Hunspell {
        tolerant: bool,
        aff_path: PathBuf,
        dic_path: PathBuf,
        output_format: OutputFormat,
    },
    Compiled {
        path: PathBuf,
        output_format: OutputFormat,
    },
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum DictionaryCommand {
    List,
    Fetch { locale: String, cache_path: PathBuf },
    Install { locale: String, cache_path: PathBuf },
    AddWord { word: String, path: PathBuf },
}

// The public command model above deliberately stays independent from clap so
// the command implementations and library users of the test-only parser do
// not depend on clap's generated types. These raw types provide the single
// declarative boundary between argv and that model.
#[derive(Debug, Parser)]
#[command(
    name = "ferrolex",
    disable_help_flag = true,
    disable_version_flag = true
)]
struct RawCli {
    #[arg(short = 'h', long = "help", action = ArgAction::SetTrue)]
    help: bool,
    #[arg(short = 'V', long = "version", action = ArgAction::SetTrue)]
    version: bool,
    #[command(subcommand)]
    command: Option<RawCommand>,
}

#[derive(Debug, Subcommand)]
enum RawCommand {
    Check(RawCheck),
    Suggest(RawSuggest),
    Explain(RawExplain),
    Analyze(RawAnalyze),
    Compile(RawCompile),
    Inspect(RawInspect),
    Validate(RawValidate),
    #[command(subcommand)]
    Dictionary(RawDictionary),
    Telemetry(TelemetryCommand),
}

#[derive(Debug, Args)]
struct RawSources {
    #[arg(long = "dictionary", value_name = "PATH", action = ArgAction::Append)]
    dictionary: Vec<String>,
    #[arg(long = "compiled", value_name = "PATH", action = ArgAction::Append)]
    compiled: Vec<String>,
    #[arg(long = "hunspell", value_name = "AFF_PATH", action = ArgAction::Append)]
    hunspell: Vec<String>,
    #[arg(long = "tolerant", action = ArgAction::SetTrue)]
    tolerant: bool,
    #[arg(long = "format", value_name = "text|json", action = ArgAction::Append)]
    format: Vec<String>,
}

#[derive(Debug, Args)]
struct RawCheck {
    #[command(flatten)]
    sources: RawSources,
    #[arg(long = "file", value_name = "PATH|-", action = ArgAction::Append)]
    files: Vec<String>,
    #[arg(value_name = "WORD_OR_PATH", num_args = 0.., allow_hyphen_values = true)]
    positionals: Vec<String>,
}

#[derive(Debug, Args)]
struct RawSuggest {
    #[command(flatten)]
    sources: RawSources,
    #[arg(long = "max-results", value_name = "COUNT", action = ArgAction::Append)]
    max_results: Vec<usize>,
    #[arg(long = "time-limit", value_name = "MILLISECONDS", action = ArgAction::Append)]
    time_limit: Vec<usize>,
    #[arg(long = "no-time-limit", action = ArgAction::SetTrue)]
    no_time_limit: bool,
    #[arg(value_name = "WORD")]
    word: String,
}

#[derive(Debug, Args)]
struct RawExplain {
    #[arg(long = "hunspell", value_name = "AFF_PATH", action = ArgAction::Append)]
    hunspell: Vec<String>,
    #[arg(long = "tolerant", action = ArgAction::SetTrue)]
    tolerant: bool,
    #[arg(value_name = "WORD")]
    word: String,
}

#[derive(Debug, Args)]
struct RawAnalyze {
    #[command(flatten)]
    sources: RawSources,
    #[arg(long = "config", value_name = "PATH", action = ArgAction::Append)]
    config: Vec<String>,
    #[arg(long = "include", value_name = "GLOB", action = ArgAction::Append)]
    include: Vec<String>,
    #[arg(long = "exclude", value_name = "GLOB", action = ArgAction::Append)]
    exclude: Vec<String>,
    #[arg(long = "no-ignore", action = ArgAction::SetTrue)]
    no_ignore: bool,
    #[arg(long = "suggest", action = ArgAction::SetTrue)]
    suggest: bool,
    #[arg(
        long = "comment-prefix",
        value_name = "PREFIX",
        action = ArgAction::Append,
        allow_hyphen_values = true
    )]
    comment_prefix: Vec<String>,
    #[arg(long = "comment-syntax", value_name = "SYNTAX", action = ArgAction::Append)]
    comment_syntax: Vec<String>,
    #[arg(value_name = "PATH", num_args = 0..)]
    paths: Vec<String>,
}

#[derive(Debug, Args)]
struct RawCompile {
    #[arg(long = "dictionary", value_name = "PATH", action = ArgAction::Append)]
    dictionary: Vec<String>,
    #[arg(short = 'o', value_name = "ARTIFACT", action = ArgAction::Append)]
    output: Vec<String>,
}

#[derive(Debug, Args)]
struct RawInspect {
    #[arg(value_name = "ARTIFACT")]
    path: String,
}

#[derive(Debug, Args)]
struct RawValidate {
    #[arg(long = "format", value_name = "text|json", action = ArgAction::Append)]
    format: Vec<String>,
    #[arg(long = "tolerant", action = ArgAction::SetTrue)]
    tolerant: bool,
    #[arg(long = "compiled", value_name = "ARTIFACT", action = ArgAction::Append)]
    compiled: Vec<String>,
    #[arg(value_name = "PATH", num_args = 0..)]
    paths: Vec<String>,
}

#[derive(Debug, Subcommand)]
enum RawDictionary {
    List,
    Fetch {
        locale: String,
        #[arg(long = "cache", value_name = "PATH", action = ArgAction::Append)]
        cache: Vec<String>,
    },
    Install {
        locale: String,
        #[arg(long = "cache", value_name = "PATH", action = ArgAction::Append)]
        cache: Vec<String>,
    },
    AddWord {
        #[arg(long = "workspace", value_name = "PATH", action = ArgAction::Append)]
        workspace: Vec<String>,
        #[arg(long = "global", action = ArgAction::SetTrue)]
        global: bool,
        #[arg(value_name = "WORD")]
        word: String,
    },
}

pub(crate) fn parse_arguments(
    arguments: impl IntoIterator<Item = String>,
) -> Result<Command, CliError> {
    let arguments = arguments.into_iter().collect::<Vec<_>>();
    let Some(_) = arguments.first() else {
        return Err(CliError::Usage("missing command".to_owned()));
    };

    match arguments.get(1).map(String::as_str) {
        Some("--help" | "-h") => return Ok(Command::Help(help::USAGE)),
        Some("--version" | "-V") if arguments.len() == 2 => return Ok(Command::Version),
        Some("--version" | "-V") => {
            return Err(CliError::Usage(
                "`--version` does not accept arguments".to_owned(),
            ));
        }
        None => return Err(CliError::Usage("missing command".to_owned())),
        _ => {}
    }

    if requests_help(&arguments) {
        return Ok(command_help(arguments.get(1).map(String::as_str)));
    }

    let parsed = RawCli::try_parse_from(&arguments)
        .map_err(|error| CliError::Usage(error.to_string().trim().to_owned()))?;
    if parsed.help {
        return Ok(Command::Help(help::USAGE));
    }
    if parsed.version {
        return Ok(Command::Version);
    }

    parsed
        .command
        .ok_or_else(|| CliError::Usage("missing command".to_owned()))
        .and_then(|command| convert_command(command, &arguments))
}

fn command_help(command: Option<&str>) -> Command {
    Command::Help(match command {
        Some("check") => help::CHECK,
        Some("suggest") => help::SUGGEST,
        Some("explain") => help::EXPLAIN,
        Some("analyze") => help::ANALYZE,
        Some("compile") => help::COMPILE,
        Some("inspect") => help::INSPECT,
        Some("validate") => help::VALIDATE,
        Some("dictionary") => help::DICTIONARY,
        Some("telemetry") => help::TELEMETRY,
        _ => help::USAGE,
    })
}

fn requests_help(arguments: &[String]) -> bool {
    let mut arguments = arguments.iter().skip(2);
    while let Some(argument) = arguments.next() {
        if argument == "--" {
            break;
        }
        if takes_value(argument) {
            if !argument.contains('=') {
                let _ = arguments.next();
            }
            continue;
        }
        if matches!(argument.as_str(), "--help" | "-h") {
            return true;
        }
    }
    false
}

fn takes_value(argument: &str) -> bool {
    let option = argument
        .split_once('=')
        .map_or(argument, |(option, _)| option);
    matches!(
        option,
        "--dictionary"
            | "--compiled"
            | "--hunspell"
            | "--file"
            | "--format"
            | "--max-results"
            | "--time-limit"
            | "--config"
            | "--include"
            | "--exclude"
            | "--comment-prefix"
            | "--comment-syntax"
            | "--workspace"
            | "--cache"
            | "-o"
    )
}

fn convert_command(command: RawCommand, arguments: &[String]) -> Result<Command, CliError> {
    match command {
        RawCommand::Check(command) => convert_check(&command, arguments),
        RawCommand::Suggest(command) => convert_suggest(command),
        RawCommand::Explain(command) => Ok(Command::Explain(ExplainCommand {
            hunspell_affix_path: one_path(&command.hunspell, "--hunspell")?.ok_or_else(|| {
                CliError::Usage("explain requires exactly one `--hunspell` path".to_owned())
            })?,
            tolerant: command.tolerant,
            word: command.word,
        })),
        RawCommand::Analyze(command) => convert_analyze(command),
        RawCommand::Compile(command) => convert_compile(&command),
        RawCommand::Inspect(command) => Ok(Command::Inspect(PathBuf::from(command.path))),
        RawCommand::Validate(command) => convert_validate(&command),
        RawCommand::Dictionary(command) => convert_dictionary(command),
        RawCommand::Telemetry(command) => Ok(Command::Telemetry(command.to_action())),
    }
}

fn convert_check(command: &RawCheck, arguments: &[String]) -> Result<Command, CliError> {
    let target = check_target(arguments)?;
    Ok(Command::Check(CheckCommand {
        sources: dictionary_sources(&command.sources)?,
        output_format: output_format(&command.sources.format)?,
        target,
    }))
}

fn convert_suggest(command: RawSuggest) -> Result<Command, CliError> {
    let max_results = one_positive(&command.max_results, "--max-results")?;
    let time_limit = match one_positive(&command.time_limit, "--time-limit")? {
        Some(_) if command.no_time_limit => {
            return Err(CliError::Usage(
                "choose either `--time-limit` or `--no-time-limit`".to_owned(),
            ));
        }
        Some(milliseconds) => Some(Duration::from_millis(milliseconds as u64)),
        None if command.no_time_limit => None,
        None => SuggestOptions::default().time_limit,
    };
    Ok(Command::Suggest(SuggestCommand {
        sources: dictionary_sources(&command.sources)?,
        options: SuggestOptions {
            max_results,
            time_limit,
        },
        output_format: output_format(&command.sources.format)?,
        word: command.word,
    }))
}

fn dictionary_sources(sources: &RawSources) -> Result<DictionarySources, CliError> {
    Ok(DictionarySources {
        dictionary_paths: paths(&sources.dictionary, "--dictionary")?,
        compiled_paths: paths(&sources.compiled, "--compiled")?,
        hunspell_affix_paths: paths(&sources.hunspell, "--hunspell")?,
        tolerant: sources.tolerant,
    })
}

fn check_target(arguments: &[String]) -> Result<CheckTarget, CliError> {
    let mut target = None;
    let mut options_ended = false;
    let mut arguments = arguments.iter().skip(2);
    while let Some(argument) = arguments.next() {
        if options_ended {
            push_check_positional(&mut target, argument.to_owned())?;
            continue;
        }
        if argument == "--" {
            options_ended = true;
            continue;
        }
        if takes_value(argument) {
            let option = argument
                .split_once('=')
                .map_or(argument.as_str(), |(option, _)| option);
            if option == "--file" {
                let value = argument.split_once('=').map_or_else(
                    || arguments.next().map(ToOwned::to_owned),
                    |(_, value)| Some(value.to_owned()),
                );
                let value = value
                    .ok_or_else(|| CliError::Usage("`--file` requires a path or `-`".to_owned()))?;
                push_check_input(&mut target, check_input(value)?)?;
            } else if !argument.contains('=') {
                let _ = arguments.next();
            }
            continue;
        }
        if argument.starts_with('-') {
            continue;
        }
        push_check_positional(&mut target, argument.to_owned())?;
    }
    target.ok_or_else(|| CliError::Usage("check requires a word or `--file`".to_owned()))
}

fn check_input(path: String) -> Result<CheckInput, CliError> {
    if path == "-" {
        return Ok(CheckInput::Stdin);
    }
    if path.is_empty() || path.starts_with('-') {
        return Err(CliError::Usage(
            "`--file` requires a path or `-`".to_owned(),
        ));
    }
    Ok(CheckInput::File(PathBuf::from(path)))
}

fn push_check_input(target: &mut Option<CheckTarget>, input: CheckInput) -> Result<(), CliError> {
    match target {
        None => *target = Some(CheckTarget::Inputs(vec![input])),
        Some(CheckTarget::Inputs(inputs)) => {
            if input == CheckInput::Stdin && inputs.contains(&CheckInput::Stdin) {
                return Err(CliError::Usage(
                    "stdin (`--file -`) may only be supplied once".to_owned(),
                ));
            }
            inputs.push(input);
        }
        Some(CheckTarget::Word(_)) => {
            return Err(CliError::Usage(
                "check cannot mix a word with file inputs".to_owned(),
            ));
        }
    }
    Ok(())
}

fn push_check_positional(target: &mut Option<CheckTarget>, value: String) -> Result<(), CliError> {
    match target {
        None => *target = Some(CheckTarget::Word(value)),
        Some(CheckTarget::Inputs(inputs)) => inputs.push(CheckInput::File(PathBuf::from(value))),
        Some(CheckTarget::Word(_)) => {
            return Err(CliError::Usage(
                "check accepts one word, or one or more file inputs".to_owned(),
            ));
        }
    }
    Ok(())
}

fn convert_analyze(command: RawAnalyze) -> Result<Command, CliError> {
    let path = match command.paths.as_slice() {
        [path] => PathBuf::from(path),
        [] => return Err(CliError::Usage("analyze requires a path".to_owned())),
        _ => {
            return Err(CliError::Usage(
                "analyze accepts exactly one path".to_owned(),
            ));
        }
    };
    let comment_syntax = match (
        command.comment_prefix.as_slice(),
        command.comment_syntax.as_slice(),
    ) {
        ([], []) => None,
        ([prefix], []) if !prefix.is_empty() => Some(CommentSyntax::line(prefix.clone())),
        ([], [syntax]) if syntax == "html" => Some(CommentSyntax::Html),
        ([], [_]) => {
            return Err(CliError::Usage(
                "`--comment-syntax` supports only `html`".to_owned(),
            ));
        }
        _ => {
            return Err(CliError::Usage(
                "only one comment syntax may be supplied".to_owned(),
            ));
        }
    };
    if command.comment_prefix.iter().any(String::is_empty) {
        return Err(CliError::Usage(
            "`--comment-prefix` requires a non-empty prefix".to_owned(),
        ));
    }
    Ok(Command::Analyze(AnalyzeCommand {
        sources: dictionary_sources(&command.sources)?,
        config_path: one_path(&command.config, "--config")?,
        comment_syntax,
        include_patterns: non_empty_strings(command.include, "--include")?,
        exclude_patterns: non_empty_strings(command.exclude, "--exclude")?,
        respect_ignore_files: !command.no_ignore,
        suggest: command.suggest,
        output_format: output_format(&command.sources.format)?,
        path,
    }))
}

fn convert_compile(command: &RawCompile) -> Result<Command, CliError> {
    let output_path = one_path(&command.output, "-o")?
        .ok_or_else(|| CliError::Usage("compile requires an `-o` artifact path".to_owned()))?;
    let dictionary_path = one_path(&command.dictionary, "--dictionary")?
        .ok_or_else(|| CliError::Usage("compile requires a `--dictionary` path".to_owned()))?;
    Ok(Command::Compile(CompileCommand {
        dictionary_path,
        output_path,
    }))
}

fn convert_validate(command: &RawValidate) -> Result<Command, CliError> {
    let output_format = output_format(&command.format)?;
    let compiled = one_path(&command.compiled, "--compiled")?;
    if let Some(path) = compiled {
        if command.tolerant || !command.paths.is_empty() {
            return Err(CliError::Usage(
                "`validate --compiled` accepts only one compiled artifact path".to_owned(),
            ));
        }
        return Ok(Command::Validate(ValidateCommand::Compiled {
            path,
            output_format,
        }));
    }
    if command.paths.len() != 2 {
        return Err(CliError::Usage(
            "validate requires exactly an AFF path and a DIC path".to_owned(),
        ));
    }
    Ok(Command::Validate(ValidateCommand::Hunspell {
        tolerant: command.tolerant,
        aff_path: PathBuf::from(&command.paths[0]),
        dic_path: PathBuf::from(&command.paths[1]),
        output_format,
    }))
}

fn convert_dictionary(command: RawDictionary) -> Result<Command, CliError> {
    let command = match command {
        RawDictionary::List => DictionaryCommand::List,
        RawDictionary::Fetch { locale, cache } => DictionaryCommand::Fetch {
            locale,
            cache_path: one_path(&cache, "--cache")?
                .ok_or_else(|| CliError::Usage("dictionary fetch requires `--cache`".to_owned()))?,
        },
        RawDictionary::Install { locale, cache } => DictionaryCommand::Install {
            locale,
            cache_path: one_path(&cache, "--cache")?.ok_or_else(|| {
                CliError::Usage("dictionary install requires `--cache`".to_owned())
            })?,
        },
        RawDictionary::AddWord {
            workspace,
            global,
            word,
        } => {
            if global && !workspace.is_empty() {
                return Err(CliError::Usage(
                    "choose either `--workspace` or `--global`".to_owned(),
                ));
            }
            let path = if global {
                global_user_dictionary_path()?
            } else {
                one_path(&workspace, "--workspace")?
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".ferrolex/words.txt")
            };
            DictionaryCommand::AddWord { word, path }
        }
    };
    Ok(Command::Dictionary(command))
}

fn paths(values: &[String], option: &str) -> Result<Vec<PathBuf>, CliError> {
    values
        .iter()
        .map(|value| path_value(value, option))
        .collect()
}

fn one_path(values: &[String], option: &str) -> Result<Option<PathBuf>, CliError> {
    match values {
        [] => Ok(None),
        [value] => path_value(value, option).map(Some),
        _ => Err(CliError::Usage(format!(
            "`{option}` may only be supplied once"
        ))),
    }
}

fn path_value(value: &str, option: &str) -> Result<PathBuf, CliError> {
    if value.is_empty() || value.starts_with('-') {
        return Err(CliError::Usage(format!("`{option}` requires a path")));
    }
    Ok(PathBuf::from(value))
}

fn non_empty_strings(values: Vec<String>, option: &str) -> Result<Vec<String>, CliError> {
    if values.iter().any(String::is_empty) {
        return Err(CliError::Usage(format!("`{option}` requires a value")));
    }
    Ok(values)
}

fn output_format(values: &[String]) -> Result<OutputFormat, CliError> {
    match values {
        [] => Ok(OutputFormat::Text),
        [value] => match value.as_str() {
            "text" => Ok(OutputFormat::Text),
            "json" => Ok(OutputFormat::Json),
            _ => Err(CliError::Usage(
                "`--format` supports only `text` or `json`".to_owned(),
            )),
        },
        _ => Err(CliError::Usage(
            "`--format` may only be supplied once".to_owned(),
        )),
    }
}

fn one_positive(values: &[usize], option: &str) -> Result<Option<usize>, CliError> {
    match values {
        [] => Ok(None),
        [0] => Err(CliError::Usage(format!(
            "`{option}` requires a positive integer"
        ))),
        [value] => Ok(Some(*value)),
        _ => Err(CliError::Usage(format!(
            "`{option}` may only be supplied once"
        ))),
    }
}
