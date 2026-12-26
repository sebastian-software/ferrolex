# Command-line workflow

`ferrolex --help` lists the commands, and `ferrolex COMMAND --help` describes one of them
with examples. `ferrolex --version` prints the installed version. Options accept their value
as `--option value` and as `--option=value`. Words and paths that begin with a hyphen come
after `--`.

`check --file PATH...` accepts several files: all paths up to the next option belong to it.
After another option, `--file` is needed again, as in
`--file README.md --format json --file CHANGELOG.md`. `check --file=PATH` accepts exactly
one file, also if its name begins with a hyphen; every further file needs its own `--file`.
The path `-` stands for the standard input and is allowed once.

## Exit status

- `0`: the command completed successfully; `check` found no misspelling.
- `1`: `check` or `analyze` found a problem, or `validate` found an invalid dictionary.
- `2`: the command line is invalid, or something is missing from it, such as a dictionary.
- `3`: an operational failure occurred, such as a missing input file, a malformed dictionary
  for another command than `validate`, a failed download, or a download without
  [online services](online-services.md).

Normal findings are written to standard output so callers can process them. For the exit
statuses 2 and 3, standard error has a line that begins with `error: ` and names the problem
and its causes. A line that begins with `hint: ` says what may help. There are two
exceptions: without a command, such as `ferrolex` or `ferrolex dictionary`, standard error
has the help instead. And if the reader of the output goes away, as in `ferrolex … | head`,
the exit status is 3 without a message.

## Output formats

`check`, `suggest`, `analyze`, and `validate` accept
`--format text|json`. The default `text` format is stable and intended for
people, grep-style consumers, and editor problem matchers:

- word checks use `accepted: WORD` or `misspelled: WORD`;
- file checks and spelling analysis use
  `PATH:LINE:COLUMN: misspelled: WORD`;
- analysis suggestions use `PATH:LINE:COLUMN: suggestion: WORD`;
- malformed directives use
  `PATH:LINE:COLUMN: malformed directive: PROBLEM`;
- standalone suggestions use `suggestion: WORD`, the best one first; and
- validation prints `valid: PATH`, or the problem as `PATH:LINE: MESSAGE`.

If a search for suggestions reached its time limit, standard error says so.

`--format json` writes one compact JSON object per line to standard output.
Every line is independently parseable; fields not listed for a record type are
not implied. Paths use the same display representation as text output.

| `type` | Emitted by | Stable fields |
| --- | --- | --- |
| `word` | `check WORD` | `command`, `word`, `status` (`accepted` or `misspelled`) |
| `finding` | `check --file`, `analyze` | `command`, `kind`, `path`, `line`, `column`; spelling findings add `word`, and analyze spelling findings add a `suggestions` array. With `--suggest`, they also have `completeness` (`complete` or `time-limit-reached`) |
| `suggestion` | `suggest` | `word` |
| `suggestion-summary` | `suggest` | `word`, `completeness` (`complete` or `time-limit-reached`), `complete` |
| `diagnostic` | `validate` | `command`, `path`, `line`, `message`, `tolerable` (whether `--tolerant` accepts the file). `line` is `null` if the problem has no line |
| `validation` | `validate` | `path`, `status` (`valid` or `invalid`) |

Directive problem codes are `missing-ignored-words`, `unexpected-arguments`,
`unknown-directive`, and `unsupported` for a future problem unknown to this CLI version.

JSON mode does not change exit statuses. Usage and operational errors remain
human-readable on standard error, so stdout is never mixed with a partial
error envelope. Non-fatal operational warnings, such as skipping a non-UTF-8
analysis input, also remain on standard error.

## Dictionaries

`check`, `suggest`, and `analyze` accept any combination of word lists (`--dictionary`),
compiled word lists (`--compiled`), and Hunspell dictionaries (`--hunspell`). A word is
correct if one of them contains it. The user dictionaries `.ferrolex/words.txt` in the
workspace and the global one are added automatically.

`--hunspell` takes the path of the affix file and expects the `.dic` file next to it. The
files are read on every start, which takes between about 20 ms and one second depending
on the size of the dictionary. `--tolerant` accepts
[slightly malformed files](hunspell-format.md#slightly-malformed-files).

`ferrolex dictionary install` downloads [reviewed dictionaries](dictionary-fetching.md) if
you turn on [online services](online-services.md).
