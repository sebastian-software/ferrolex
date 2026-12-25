# Node.js package

`@ferrolex/node` makes the engine available in Node.js. It is the only binding besides
the Rust API.
The repository and release owner is `sebastian-software`. The package is
publication-ready but has not yet been published to npm; the first publication
requires verified registry access and an npm Trusted Publisher for the
`release-please.yml` workflow.

The package requires Node.js 22.13 or newer and uses Node-API 8. Its generated
CommonJS loader and TypeScript declarations are checked in so changes to the
JavaScript contract are reviewable.

## TypeScript API

```ts
import { SpellChecker, dictionaryCatalog } from '@ferrolex/node'

// A word list with one word per line
const words = new SpellChecker('ferrolex\nFerris')
words.check('ferrolex') // true
words.suggest('ferolex').suggestions // ['ferrolex']

// Your own Hunspell dictionary
const local = SpellChecker.fromHunspell('dictionary.aff', 'dictionary.dic')
local.check('derived-form')

// A dictionary from the reviewed catalog
const managed = await SpellChecker.install('en_US', '.ferrolex-dictionaries')
managed.suggest('recieve', { maxResults: 5 })

const sources = dictionaryCatalog()
```

`fromHunspell` loads files synchronously. Its option `tolerant` accepts
[slightly malformed files](hunspell-format.md#slightly-malformed-files). `install`
downloads and verifies a dictionary, or uses the copy in the given directory, and loads
it without blocking the event loop. See [Dictionary fetching](dictionary-fetching.md) for
the catalog and its licenses.

`suggest(word, options)` returns `{ suggestions, completeness }`. The suggestions are
strings, the best one first. `maxResults` limits their number. `timeLimitMs` changes the
time limit of 250 ms, and `Infinity` turns it off. If the limit was reached,
`completeness` is `'timeLimitReached'` instead of `'complete'`. `suggest` runs
synchronously. See [Suggestions](suggestions.md) for the order.

The option `normalization` is `'exact'`, `'nfc'`, or `'nfkc'` and applies to word lists
and user words.

`addUserWord`, `removeUserWord`, and `userWords` manage additional words without changing
the dictionary.

## Prebuilt and runtime policy

The package publishes one optional native package for every declared target:

| Target | npm package | CI runtime |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `@ferrolex/node-linux-x64-gnu` | Node.js 22.13 and 24 |
| `aarch64-unknown-linux-gnu` | `@ferrolex/node-linux-arm64-gnu` | Node.js 24 |
| `x86_64-unknown-linux-musl` | `@ferrolex/node-linux-x64-musl` | Build-only |
| `aarch64-unknown-linux-musl` | `@ferrolex/node-linux-arm64-musl` | Build-only |
| `aarch64-apple-darwin` | `@ferrolex/node-darwin-arm64` | Node.js 24 |
| `x86_64-pc-windows-msvc` | `@ferrolex/node-win32-x64-msvc` | Node.js 24 |
| `aarch64-pc-windows-msvc` | `@ferrolex/node-win32-arm64-msvc` | Node.js 24 |

Other CPU, operating-system, and libc combinations, including macOS on Intel,
are unsupported until they have a named maintainer and the same build, runtime,
and clean-install gates.
The root package pins every optional native package to the exact workspace
version; no consumer compiler is required.

CI builds each declared native target, loads every runtime-testable target, runs
the JavaScript API tests,
checks that napi-rs regenerates the committed loader and declarations without a
diff, then installs the packed root and platform tarballs in an empty consumer
directory. Linux CI additionally exercises the managed `en_US` path against a
fresh verified cache. The release-version contract keeps the Cargo crate, npm
root package, lockfile, and platform-package pins on the same version.

For a checkout on a supported host:

```sh
npm ci --prefix crates/ferrolex-node --ignore-scripts
npm run build --prefix crates/ferrolex-node
npm test --prefix crates/ferrolex-node
bash scripts/test-node-package.sh
```

After registry publication, consumers install only the root package:

```sh
npm install @ferrolex/node
```

## Reproducible benchmark

The Node.js runtime check compares 12,000 mixed recognized/missing queries
against a native `Set` containing the same 4,097 words. It also asserts that
`ferolex` suggests `ferrolex`:

```sh
bash scripts/bench-node-binding.sh
```

The command emits JSON with elapsed nanoseconds and the recognized-query count.
Timings are machine-local observations; equality of the count and successful
extension import are the correctness gates.

## Integration into other tools

ferrolex checks words and does not parse documents. Tools that know a format select the
text and call ferrolex. Examples are [ferromark](https://github.com/sebastian-software/ferromark)
for Markdown, [ferrocat](https://github.com/sebastian-software/ferrocat) for translation
catalogs, and [OXC](https://oxc.rs) for TypeScript. No such integration exists yet.

[`ferrolex-text`](family-tooling.md) splits plain text into words.
[ADR-0010](adr/0010-external-integration-support-tiers.md) explains why Node.js is the
only binding.
