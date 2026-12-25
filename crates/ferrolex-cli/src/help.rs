//! Help texts.

pub(crate) const EXIT_CODES: &str =
    "\nExit status: 0 success, 1 finding, 2 usage error, 3 operational failure.";

pub(crate) const USAGE: &str = "\
Usage: ferrolex --help | --version
       ferrolex check [SOURCES] [--format <text|json>] [--] <WORD>
       ferrolex check [SOURCES] [--format <text|json>] --file <PATH|-> [--file <PATH|-> ...] [<PATH> ...]
       ferrolex suggest [SOURCES] [--format <text|json>] [--max-results <COUNT>] [--time-limit <MILLISECONDS> | --no-time-limit] <WORD>
       ferrolex explain --hunspell <AFF_PATH> [--tolerant] <WORD>
       ferrolex analyze [SOURCES] [--format <text|json>] [--config <PATH>] [--include <GLOB> ...] [--exclude <GLOB> ...] [--no-ignore] [--suggest] [--comment-prefix <PREFIX> | --comment-syntax html] <PATH>
       ferrolex compile --dictionary <PATH> -o <ARTIFACT>
       ferrolex inspect <ARTIFACT>
       ferrolex validate [--format <text|json>] [--tolerant] <AFF_PATH> <DIC_PATH>
       ferrolex validate [--format <text|json>] --compiled <ARTIFACT>
       ferrolex dictionary list
       ferrolex dictionary fetch <LOCALE> --cache <PATH>
       ferrolex dictionary install <LOCALE> --cache <PATH>
       ferrolex dictionary add-word [--workspace <PATH> | --global] <WORD>
       ferrolex telemetry [services | status | preview | disable | delete | ...]

SOURCES are any of:
  --dictionary <PATH>    Plain word list (repeatable)
  --compiled <PATH>      Compiled word list (repeatable)
  --hunspell <AFF_PATH>  Hunspell affix file with its .dic file next to it (repeatable)
  --tolerant             Accept slightly malformed Hunspell files";

pub(crate) const CHECK: &str = "\
Usage: ferrolex check [SOURCES] [--format <text|json>] [--] <WORD>
       ferrolex check [SOURCES] [--format <text|json>] --file <PATH|-> [--file <PATH|-> ...] [<PATH> ...]

Checks one word or every natural-language word in one or more UTF-8 inputs.
Automatically includes workspace and global user dictionaries when present.
Word lists use exact casing. Hunspell dictionaries also accept words with an
initial capital or in all capitals.
  --dictionary <PATH>    Plain word list (repeatable)
  --compiled <PATH>      Compiled word list (repeatable)
  --hunspell <AFF_PATH>  Hunspell affix file with its .dic file next to it (repeatable)
  --tolerant             Accept slightly malformed Hunspell files
  --format <text|json>   Human-readable text or JSON Lines output (default: text)
  --file <PATH|->        Check a UTF-8 file, or stdin with `-` (repeatable)
  --                     End options, including before a word beginning with `-`

After the first `--file`, positional arguments are additional file paths.

Examples:
  ferrolex check --dictionary words.txt -- --compound
  printf 'some text' | ferrolex check --format json --dictionary words.txt --file -";

pub(crate) const SUGGEST: &str = "\
Usage: ferrolex suggest [SOURCES] [--format <text|json>] [OPTIONS] <WORD>

Prints spelling suggestions, the best one first.
Automatically includes workspace and global user dictionaries when present.
  --dictionary <PATH>          Plain word list (repeatable)
  --compiled <PATH>            Compiled word list (repeatable)
  --hunspell <AFF_PATH>        Hunspell affix file with its .dic file next to it (repeatable)
  --tolerant                   Accept slightly malformed Hunspell files
  --format <text|json>         Human-readable text or JSON Lines output (default: text)
  --max-results <COUNT>        Maximum number of suggestions (default: all from Hunspell
                               dictionaries, up to eight from word lists)
  --time-limit <MILLISECONDS>  Stop the search in Hunspell dictionaries after this time
                               and print what was found (default: 250)
  --no-time-limit              Search until the end

Example: ferrolex suggest --format json --dictionary words.txt ferolex";

pub(crate) const EXPLAIN: &str = "\
Usage: ferrolex explain --hunspell <AFF_PATH> [--tolerant] <WORD>

Explains why a Hunspell dictionary accepts or rejects a word.
  --hunspell <AFF_PATH>  Hunspell affix file with its .dic file next to it
  --tolerant             Accept slightly malformed Hunspell files

Example: ferrolex explain --hunspell de_DE.aff Haustürschlüssel";

pub(crate) const ANALYZE: &str = "\
Usage: ferrolex analyze [SOURCES] [--format <text|json>] [OPTIONS] <PATH>

Analyzes source files using dictionaries or a project config.
Automatically includes workspace and global user dictionaries when present.
  --dictionary <PATH>    Plain word list (repeatable)
  --compiled <PATH>      Compiled word list (repeatable)
  --hunspell <AFF_PATH>  Hunspell affix file with its .dic file next to it (repeatable)
  --tolerant             Accept slightly malformed Hunspell files
  --format <text|json>   Human-readable text or JSON Lines output (default: text)
  --config <PATH>        Project configuration
  --include <GLOB>       Include glob (repeatable)
  --exclude <GLOB>       Exclude glob (repeatable)
  --no-ignore            Also analyze files that .gitignore or .ignore files exclude
  --suggest              Include suggestions for findings
  --comment-prefix <P>   Line-comment directive prefix
  --comment-syntax html  HTML comment directives

Example: ferrolex analyze --format json --dictionary words.txt src";

pub(crate) const COMPILE: &str = "\
Usage: ferrolex compile --dictionary <PATH> -o <ARTIFACT>

Compiles a plain or frequency-annotated word list. Hunspell dictionaries are
loaded directly with `--hunspell` and cannot be compiled.
  --dictionary <PATH>  Word list
  -o <ARTIFACT>        Output artifact path

Example: ferrolex compile --dictionary words.txt -o words.flexdic";

pub(crate) const INSPECT: &str = "\
Usage: ferrolex inspect <ARTIFACT>

Prints the metadata of a compiled word list.

Example: ferrolex inspect words.flexdic";

pub(crate) const VALIDATE: &str = "\
Usage: ferrolex validate [--format <text|json>] [--tolerant] <AFF_PATH> <DIC_PATH>
       ferrolex validate [--format <text|json>] --compiled <ARTIFACT>

Checks whether a Hunspell dictionary or a compiled word list can be loaded.
  --tolerant            Accept slightly malformed Hunspell files
  --format <text|json>  Human-readable text or JSON Lines output (default: text)

Example: ferrolex validate --format json dictionary.aff dictionary.dic";

pub(crate) const DICTIONARY: &str = "\
Usage: ferrolex dictionary <list | fetch | install | add-word> [OPTIONS]

Lists reviewed dictionaries, downloads one, or records a user word.
User words are automatically included by check, suggest, and analyze.
Downloads need online services. The first one on a terminal asks whether you want them.
Without them, download an archive from the catalog and unpack it into the cache.
  list                               Print the catalog
  fetch <LOCALE> --cache <PATH>      Download and verify a dictionary
  install <LOCALE> --cache <PATH>    Download, verify, and load a dictionary
  add-word [--workspace <PATH> | --global] <WORD>

Example: ferrolex dictionary install pl_PL --cache .ferrolex-dictionaries";

pub(crate) const TELEMETRY: &str = "\
Usage: ferrolex telemetry [<COMMAND>]

Shows and changes your choices for online services and usage reports. Everything is off
until you turn it on, and your files and their text never leave your computer.
  services            Choose online services and statistics
  status              Show the current choices (default)
  preview             Show the usage reports that wait to be sent
  enable [--accept]   Turn usage reports on
  enable-ci           Turn usage reports on for one CI job
  disable             Turn usage reports and statistics off
  delete              Turn everything off and delete the reports on the server
  sync                Send pending changes of your choices now
  history <enable [--accept] | disable | status | sync>
                      Keep monthly summaries for 24 months
  publication <enable [--accept] | disable | status | sync>
                      Include your usage in published monthly totals
  profile <enable [--accept] | disable | status | sync | reset --all-tools>
                      Link the reports of our tools on this computer

Example: ferrolex telemetry services";
