# Getting started

Ferrolex checks words with Hunspell dictionaries and word lists and suggests corrections.
You can use it from the command line and as a Rust library. It is pre-1.0, so interfaces
can change in minor releases.

## Install the command-line tool

```sh
cargo install ferrolex-cli
```

Ferrolex contains no dictionaries. Download a reviewed one into a folder of your choice:

```sh
ferrolex dictionary install en_US --cache dictionaries
```

The first download asks whether you want [online services](../../docs/online-services.md).
Without them, download the archive from the
[list of dictionaries](../../docs/dictionary-fetching.md#catalog) and unpack it into
`dictionaries/en_US/`.

Check a word, ask for suggestions, or check whole files:

```sh
ferrolex check --hunspell dictionaries/en_US/en_US.aff recieve
ferrolex suggest --hunspell dictionaries/en_US/en_US.aff recieve
ferrolex check --hunspell dictionaries/en_US/en_US.aff --file README.md
```

[Command-line workflow](../../docs/command-line-workflow.md) describes all commands, exit
statuses, and the JSON output.

## Add your own words

Put names and technical terms into a file with one word per line. Ferrolex reads
`.ferrolex/words.txt` in your project automatically:

```sh
ferrolex dictionary add-word --workspace . Ferrolex
```

Other word lists are added with `--dictionary words.txt`.

## Use the Rust library

```sh
cargo add ferrolex
```

```rust
use ferrolex::import;

let affix = std::fs::read("dictionaries/en_US/en_US.aff")?;
let words = std::fs::read("dictionaries/en_US/en_US.dic")?;
let dictionary = import(&affix, &words)?;

assert!(!dictionary.contains("recieve"));
assert_eq!(dictionary.suggest("recieve").words[0], "receive");
```

The [overview](../../README.md.src#rust) shows how to combine dictionaries, and
[docs.rs](https://docs.rs/ferrolex) has the API documentation.

## Choose a dictionary

The catalog has dictionaries for 32 languages and regions from ferrolex-words
and LibreOffice. Ferrolex downloads one only when you ask for it. You can also download them
as ZIP archives. Each has its own license, which matters if you ship it with your product;
see [Dictionaries](../../docs/dictionary-fetching.md). Other Hunspell dictionaries work as
well.

[Compatibility](../../docs/compatibility.md) shows how closely the answers match those of
Hunspell in each language.

## Check your own formats

Ferrolex checks words, not documents. Your application knows where the text is, for
example in Markdown or in a form, and passes the words on. The
[decision record](../../docs/adr/0009-language-aware-source-analysis.md) explains why.

## Use the Node.js package

```sh
npm install @ferrolex/node
```

```js
const { SpellChecker } = require("@ferrolex/node");

const checker = SpellChecker.fromHunspell(
  "dictionaries/en_US/en_US.aff",
  "dictionaries/en_US/en_US.dic",
);

checker.check("recieve"); // false
checker.suggest("recieve").suggestions[0]; // "receive"
```

The [package documentation](../../docs/bindings.md) lists the supported platforms and all
functions.
