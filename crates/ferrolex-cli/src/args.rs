//! The command line.

use std::error::Error;
use std::fmt;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use app_tracking::cli::TelemetryCommand;
use clap::builder::NonEmptyStringValueParser;
use clap::{Args, Parser, Subcommand, ValueEnum};
use ferrolex_code::CommentSyntax;
use ferrolex_core::DEFAULT_SUGGESTION_TIME_LIMIT;
use ferrolex_dictionaries::{LibreOfficeDictionary, find_locale};
use ferrolex_suggest::SuggestOptions;

const EXIT_STATUS: &str = "\
Exit status:
  0  success
  1  finding, such as a misspelled word or an invalid dictionary
  2  invalid command line
  3  failure, such as a missing file";

/// Checks spelling with Hunspell dictionaries and word lists
#[derive(Debug, Parser)]
#[command(name = "ferrolex", bin_name = "ferrolex", version, after_help = EXIT_STATUS)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    Check(CheckCommand),
    Suggest(SuggestCommand),
    Explain(ExplainCommand),
    Analyze(AnalyzeCommand),
    Compile(CompileCommand),
    Inspect(InspectCommand),
    Validate(ValidateCommand),
    #[command(subcommand)]
    Dictionary(DictionaryCommand),
    /// Show or change your choices for online services and usage reports
    ///
    /// Everything is off until you turn it on, and your files and their text never leave
    /// your computer.
    Telemetry(TelemetryCommand),
}

/// Check a word or the words of text files
///
/// The dictionaries of the project and of the user are always included. Word lists
/// distinguish between upper and lower case. Hunspell dictionaries also accept words with
/// an initial capital or in all capitals.
#[derive(Debug, Args)]
#[command(after_help = "\
Examples:
  ferrolex check --dictionary words.txt word
  ferrolex check --hunspell en_US.aff --file README.md CHANGELOG.md
  printf 'some text' | ferrolex check --dictionary words.txt --file -")]
pub(crate) struct CheckCommand {
    #[command(flatten)]
    pub(crate) target: CheckTarget,
    /// Output format, JSON with one object per line
    #[arg(long, value_enum, default_value_t)]
    pub(crate) format: OutputFormat,
    #[command(flatten)]
    pub(crate) sources: DictionarySources,
}

#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
pub(crate) struct CheckTarget {
    /// Word to check, after `--` if it begins with a hyphen
    pub(crate) word: Option<String>,
    /// UTF-8 files to check, `-` for the standard input
    #[arg(long = "file", value_name = "PATH", num_args = 1..)]
    pub(crate) files: Vec<PathBuf>,
}

/// Suggest corrections for a word, the best one first
///
/// The dictionaries of the project and of the user are always included.
#[derive(Debug, Args)]
#[command(after_help = "Example: ferrolex suggest --hunspell en_US.aff recieve")]
pub(crate) struct SuggestCommand {
    /// Misspelled word, after `--` if it begins with a hyphen
    pub(crate) word: String,
    /// Maximum number of suggestions [default: all from Hunspell dictionaries, up to eight
    /// from word lists]
    #[arg(long, value_name = "COUNT")]
    max_results: Option<NonZeroUsize>,
    /// Stop the search in Hunspell dictionaries after this time and print what was found
    #[arg(
        long,
        value_name = "MILLISECONDS",
        default_value_t = Milliseconds(DEFAULT_SUGGESTION_TIME_LIMIT),
        conflicts_with = "no_time_limit"
    )]
    time_limit: Milliseconds,
    /// Search until the end
    #[arg(long)]
    no_time_limit: bool,
    /// Output format, JSON with one object per line
    #[arg(long, value_enum, default_value_t)]
    pub(crate) format: OutputFormat,
    #[command(flatten)]
    pub(crate) sources: DictionarySources,
}

impl SuggestCommand {
    pub(crate) fn options(&self) -> SuggestOptions {
        SuggestOptions::default()
            .with_max_results(self.max_results.map(NonZeroUsize::get))
            .with_time_limit((!self.no_time_limit).then_some(self.time_limit.0))
    }
}

/// Explain why a Hunspell dictionary accepts or rejects a word
#[derive(Debug, Args)]
#[command(after_help = "Example: ferrolex explain --hunspell de_DE.aff Haustürschlüssel")]
pub(crate) struct ExplainCommand {
    /// Word to explain, after `--` if it begins with a hyphen
    pub(crate) word: String,
    /// Affix file of a Hunspell dictionary with its .dic file next to it
    #[arg(long, value_name = "AFF_PATH")]
    pub(crate) hunspell: PathBuf,
    /// Accept slightly malformed Hunspell files
    #[arg(long)]
    pub(crate) tolerant: bool,
}

/// Check the words and identifiers of source code
///
/// The dictionaries of the project and of the user are always included.
#[derive(Debug, Args)]
#[command(after_help = "Example: ferrolex analyze --dictionary words.txt --suggest src")]
pub(crate) struct AnalyzeCommand {
    /// File or directory with source code
    pub(crate) path: PathBuf,
    /// Project configuration
    #[arg(long, value_name = "PATH")]
    pub(crate) config: Option<PathBuf>,
    /// Only analyze files that match this pattern
    #[arg(long, value_name = "GLOB", value_parser = NonEmptyStringValueParser::new())]
    pub(crate) include: Vec<String>,
    /// Do not analyze files and directories that match this pattern
    #[arg(long, value_name = "GLOB", value_parser = NonEmptyStringValueParser::new())]
    pub(crate) exclude: Vec<String>,
    /// Also analyze files that .gitignore or .ignore files exclude
    #[arg(long)]
    pub(crate) no_ignore: bool,
    /// Suggest corrections for the findings
    #[arg(long)]
    pub(crate) suggest: bool,
    /// Beginning of a comment line with a directive [default: depends on the file name]
    #[arg(
        long,
        value_name = "PREFIX",
        value_parser = NonEmptyStringValueParser::new(),
        allow_hyphen_values = true,
        conflicts_with = "comment_syntax"
    )]
    comment_prefix: Option<String>,
    /// Syntax of a comment with a directive
    #[arg(long, value_enum, value_name = "SYNTAX")]
    comment_syntax: Option<BlockComments>,
    /// Output format, JSON with one object per line
    #[arg(long, value_enum, default_value_t)]
    pub(crate) format: OutputFormat,
    #[command(flatten)]
    pub(crate) sources: DictionarySources,
}

impl AnalyzeCommand {
    pub(crate) fn comment_syntax(&self) -> Option<CommentSyntax> {
        match self.comment_syntax {
            Some(BlockComments::Html) => Some(CommentSyntax::Html),
            None => self.comment_prefix.as_deref().map(CommentSyntax::line),
        }
    }
}

/// Compile a word list, with or without frequencies, so that it loads faster
///
/// Hunspell dictionaries cannot be compiled. Use them directly with `--hunspell`.
#[derive(Debug, Args)]
#[command(after_help = "Example: ferrolex compile --dictionary words.txt -o words.flexdic")]
pub(crate) struct CompileCommand {
    /// Word list with one word per line
    #[arg(long, value_name = "PATH")]
    pub(crate) dictionary: PathBuf,
    /// Compiled word list to write
    #[arg(short, long, value_name = "PATH")]
    pub(crate) output: PathBuf,
}

/// Print the metadata of a compiled word list
#[derive(Debug, Args)]
#[command(after_help = "Example: ferrolex inspect words.flexdic")]
pub(crate) struct InspectCommand {
    /// Compiled word list
    pub(crate) path: PathBuf,
}

/// Check whether a Hunspell dictionary or a compiled word list is valid
#[derive(Debug, Args)]
#[command(override_usage = "\
ferrolex validate [OPTIONS] <AFF_PATH> <DIC_PATH>
       ferrolex validate [OPTIONS] --compiled <PATH>")]
#[command(after_help = "\
Examples:
  ferrolex validate en_US.aff en_US.dic
  ferrolex validate --compiled words.flexdic")]
pub(crate) struct ValidateCommand {
    /// Affix file of a Hunspell dictionary
    #[arg(required_unless_present = "compiled")]
    aff_path: Option<PathBuf>,
    /// Dictionary file of a Hunspell dictionary
    #[arg(required_unless_present = "compiled")]
    dic_path: Option<PathBuf>,
    /// Compiled word list
    #[arg(
        long,
        value_name = "PATH",
        conflicts_with_all = ["aff_path", "dic_path", "tolerant"]
    )]
    compiled: Option<PathBuf>,
    /// Accept slightly malformed Hunspell files
    #[arg(long)]
    pub(crate) tolerant: bool,
    /// Output format, JSON with one object per line
    #[arg(long, value_enum, default_value_t)]
    pub(crate) format: OutputFormat,
}

/// What `ferrolex validate` has to check.
pub(crate) enum ValidationTarget<'command> {
    Hunspell {
        aff_path: &'command Path,
        dic_path: &'command Path,
    },
    Compiled(&'command Path),
}

impl ValidateCommand {
    pub(crate) fn target(&self) -> ValidationTarget<'_> {
        match (&self.compiled, &self.aff_path, &self.dic_path) {
            (Some(path), ..) => ValidationTarget::Compiled(path),
            (None, Some(aff_path), Some(dic_path)) => {
                ValidationTarget::Hunspell { aff_path, dic_path }
            }
            _ => unreachable!("clap requires both paths without `--compiled`"),
        }
    }
}

/// Download reviewed dictionaries or add your own words
///
/// Downloads need online services. The first one on a terminal asks whether you want them.
/// Without them, download an archive from the catalog and unpack it into the cache.
#[derive(Debug, Subcommand)]
#[command(after_help = "\
Examples:
  ferrolex dictionary install pl_PL --cache .ferrolex-dictionaries
  ferrolex dictionary add-word Ferrolex")]
pub(crate) enum DictionaryCommand {
    /// Print the catalog
    List,
    /// Download and verify a dictionary
    Fetch(DownloadArguments),
    /// Download, verify, and load a dictionary
    Install {
        #[command(flatten)]
        download: DownloadArguments,
        /// Replace existing dictionary files that differ from the catalog
        #[arg(long)]
        replace: bool,
    },
    /// Add a word that `check`, `suggest`, and `analyze` know from now on
    AddWord {
        /// Word to add, after `--` if it begins with a hyphen
        word: String,
        /// Directory of the project that uses the word
        #[arg(
            long,
            value_name = "PATH",
            default_value = ".",
            conflicts_with = "global"
        )]
        workspace: PathBuf,
        /// Use the word in all projects
        #[arg(long)]
        global: bool,
    },
}

#[derive(Debug, Args)]
pub(crate) struct DownloadArguments {
    /// Locale from `ferrolex dictionary list`
    #[arg(value_name = "LOCALE", value_parser = catalog_dictionary)]
    pub(crate) dictionary: LibreOfficeDictionary,
    /// Directory for downloaded dictionaries
    #[arg(long, value_name = "PATH")]
    pub(crate) cache: PathBuf,
}

fn catalog_dictionary(locale: &str) -> Result<LibreOfficeDictionary, &'static str> {
    find_locale(locale).ok_or("`ferrolex dictionary list` prints all locales")
}

#[derive(Clone, Debug, Default, Args)]
#[command(next_help_heading = "Dictionaries")]
pub(crate) struct DictionarySources {
    /// Word list with one word per line (repeatable)
    #[arg(long = "dictionary", value_name = "PATH")]
    pub(crate) word_lists: Vec<PathBuf>,
    /// Compiled word list (repeatable)
    #[arg(long, value_name = "PATH")]
    pub(crate) compiled: Vec<PathBuf>,
    /// Affix file of a Hunspell dictionary with its .dic file next to it (repeatable)
    #[arg(long, value_name = "AFF_PATH")]
    pub(crate) hunspell: Vec<PathBuf>,
    /// Accept slightly malformed Hunspell files
    #[arg(long)]
    pub(crate) tolerant: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub(crate) enum OutputFormat {
    #[default]
    Text,
    Json,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum BlockComments {
    Html,
}

/// A time limit of at least one millisecond.
#[derive(Clone, Copy, Debug)]
struct Milliseconds(Duration);

impl fmt::Display for Milliseconds {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.as_millis().fmt(formatter)
    }
}

impl FromStr for Milliseconds {
    type Err = Box<dyn Error + Send + Sync>;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.parse()? {
            0 => Err("the search needs at least one millisecond".into()),
            milliseconds => Ok(Self(Duration::from_millis(milliseconds))),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use clap::CommandFactory as _;
    use clap::error::ErrorKind;

    use super::*;

    fn parse(arguments: &str) -> Result<Command, ErrorKind> {
        let arguments = arguments.split_whitespace().map(OsString::from);
        parse_from(arguments.collect::<Vec<_>>())
    }

    fn parse_from(mut arguments: Vec<OsString>) -> Result<Command, ErrorKind> {
        arguments.insert(0, "ferrolex".into());
        Cli::try_parse_from(arguments)
            .map(|cli| cli.command)
            .map_err(|error| error.kind())
    }

    macro_rules! parse {
        ($variant:ident, $arguments:expr) => {
            match parse($arguments).expect("the command line is valid") {
                Command::$variant(command) => command,
                other => panic!("another command: {other:?}"),
            }
        };
    }

    #[test]
    fn the_definition_has_no_contradictions() {
        Cli::command().debug_assert();
    }

    #[test]
    fn invalid_command_lines_are_refused() {
        for (arguments, kind) in [
            ("", ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand),
            ("chekc word", ErrorKind::InvalidSubcommand),
            ("check", ErrorKind::MissingRequiredArgument),
            ("check --tyop word", ErrorKind::UnknownArgument),
            ("check word other", ErrorKind::UnknownArgument),
            ("check word --file text.txt", ErrorKind::ArgumentConflict),
            (
                "check --file one.txt --format json two.txt",
                ErrorKind::ArgumentConflict,
            ),
            ("check --file=one.txt two.txt", ErrorKind::ArgumentConflict),
            ("check --dictionary= word", ErrorKind::InvalidValue),
            (
                "check --dictionary --tolerant word",
                ErrorKind::InvalidValue,
            ),
            ("check --format xml word", ErrorKind::InvalidValue),
            (
                "check --format text --format json word",
                ErrorKind::ArgumentConflict,
            ),
            ("suggest --max-results 0 word", ErrorKind::ValueValidation),
            ("suggest --max-results few word", ErrorKind::ValueValidation),
            (
                "suggest --max-results 1 --max-results 2 word",
                ErrorKind::ArgumentConflict,
            ),
            ("suggest --time-limit 0 word", ErrorKind::ValueValidation),
            ("suggest --time-limit fast word", ErrorKind::ValueValidation),
            (
                "suggest --time-limit 5 --no-time-limit word",
                ErrorKind::ArgumentConflict,
            ),
            ("explain word", ErrorKind::MissingRequiredArgument),
            ("analyze --comment-prefix= src", ErrorKind::InvalidValue),
            (
                "analyze --comment-prefix # --comment-syntax html src",
                ErrorKind::ArgumentConflict,
            ),
            (
                "compile --dictionary words.txt",
                ErrorKind::MissingRequiredArgument,
            ),
            (
                "compile --hunspell en.aff -o words.flexdic",
                ErrorKind::UnknownArgument,
            ),
            ("validate en.aff", ErrorKind::MissingRequiredArgument),
            (
                "validate en.aff en.dic --compiled words.flexdic",
                ErrorKind::ArgumentConflict,
            ),
            (
                "validate --compiled words.flexdic --tolerant",
                ErrorKind::ArgumentConflict,
            ),
            ("dictionary fetch de_DE", ErrorKind::MissingRequiredArgument),
            (
                "dictionary fetch xx_XX --cache cache",
                ErrorKind::ValueValidation,
            ),
            (
                "dictionary add-word word --global --workspace src",
                ErrorKind::ArgumentConflict,
            ),
        ] {
            assert_eq!(parse(arguments).expect_err(arguments), kind, "{arguments}");
        }
    }

    #[test]
    fn dictionaries_and_files_can_be_repeated() {
        let command = parse!(
            Check,
            "check --dictionary a.txt --dictionary=b.txt --compiled c.flexdic --hunspell d.aff \
             --file 1.txt - --file=-2.txt --format json"
        );
        let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(command.sources.word_lists, paths(&["a.txt", "b.txt"]));
        assert_eq!(command.sources.compiled, paths(&["c.flexdic"]));
        assert_eq!(command.sources.hunspell, paths(&["d.aff"]));
        assert!(!command.sources.tolerant);
        assert_eq!(command.target.word, None);
        assert_eq!(command.target.files, paths(&["1.txt", "-", "-2.txt"]));
        assert_eq!(command.format, OutputFormat::Json);
    }

    #[test]
    fn everything_after_the_separator_is_a_word() {
        for word in ["-ish", "--help", "--file=x"] {
            let command = parse!(Check, &format!("check -- {word}"));
            assert_eq!(command.target.word.as_deref(), Some(word));
        }
    }

    #[test]
    fn suggestions_have_a_time_limit_unless_it_is_turned_off() {
        for (arguments, max_results, time_limit) in [
            ("", None, Some(DEFAULT_SUGGESTION_TIME_LIMIT)),
            (
                "--max-results 3 --time-limit 1500",
                Some(3),
                Some(Duration::from_millis(1_500)),
            ),
            ("--no-time-limit", None, None),
        ] {
            let options = parse!(Suggest, &format!("suggest {arguments} word")).options();
            assert_eq!(options.max_results, max_results, "{arguments}");
            assert_eq!(options.time_limit, time_limit, "{arguments}");
        }
    }

    #[test]
    fn comments_can_begin_with_hyphens() {
        for (arguments, syntax) in [
            ("", None),
            ("--comment-prefix #", Some(CommentSyntax::line("#"))),
            ("--comment-prefix --", Some(CommentSyntax::line("--"))),
            (
                "--comment-prefix --help",
                Some(CommentSyntax::line("--help")),
            ),
            ("--comment-syntax html", Some(CommentSyntax::Html)),
        ] {
            let command = parse!(Analyze, &format!("analyze {arguments} src"));
            assert_eq!(command.comment_syntax(), syntax, "{arguments}");
            assert_eq!(command.path, PathBuf::from("src"), "{arguments}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn paths_do_not_need_to_be_unicode_but_words_do() {
        use std::os::unix::ffi::OsStringExt as _;

        let invalid = || OsString::from_vec(vec![0xff]);
        let arguments = vec!["inspect".into(), invalid()];
        assert!(matches!(
            parse_from(arguments),
            Ok(Command::Inspect(command)) if command.path.as_os_str() == invalid()
        ));
        let arguments = vec!["check".into(), invalid()];
        assert!(matches!(parse_from(arguments), Err(ErrorKind::InvalidUtf8)));
    }
}
