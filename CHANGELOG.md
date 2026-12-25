# Changelog

## [0.5.0](https://github.com/sebastian-software/ferrolex/compare/ferrolex-v0.4.0...ferrolex-v0.5.0) (2026-12-25)


### ⚠ BREAKING CHANGES

* **node:** suggestions are strings, and artifacts of Hunspell dictionaries are not supported anymore.
* **cli:** `compile` only accepts word lists, and Hunspell dictionaries are loaded directly. `suggest` prints words without distances and has `--max-results`, `--time-limit`, and `--no-time-limit`.
* `Suggester` returns plain words, the best first, and takes a time limit instead of a work budget.
* **hunspell:** `ferrolex-hunspell` has a new API with `import` and `HunspellDictionary`. Diagnostics, strict and lenient modes, limits, and the runtime cache are removed. The license is now Apache-2.0 only.

### Features

* check and suggest with the new engine ([8c59431](https://github.com/sebastian-software/ferrolex/commit/8c59431f5b6a6220d38d7f2ef9f2063f0b0eb811))
* **cli:** use the new engine on the command line ([0c7a78a](https://github.com/sebastian-software/ferrolex/commit/0c7a78abc66484575e956b2300e3e10b510dff8a))
* **dictionaries:** add Czech, Greek, Korean, Persian, Romanian, and Vietnamese ([f1e6fd0](https://github.com/sebastian-software/ferrolex/commit/f1e6fd01371c74f3ddd0bb5df78701d5a6b001c1))
* **hunspell:** replace the engine with a port of Apache Lucene's ([8b63589](https://github.com/sebastian-software/ferrolex/commit/8b63589aac4b7155adff7522c2df7dff0c0d8624))
* **node:** use the new engine in the Node.js binding ([4306f48](https://github.com/sebastian-software/ferrolex/commit/4306f48b29037bef342d1a23df6be053548b3388))


### Bug Fixes

* **cli:** add words to the file behind a link ([f9b355b](https://github.com/sebastian-software/ferrolex/commit/f9b355b1743aedd93113d1d48be36788f4519567))
* **cli:** keep user dictionaries intact and report every result ([b6ee0c6](https://github.com/sebastian-software/ferrolex/commit/b6ee0c685c4218f1a29dda6dc1ad97a4b4a63ec7))
* **compiler:** reject bytes without a meaning and too large output ([668ebfc](https://github.com/sebastian-software/ferrolex/commit/668ebfcb023456b6d4e31a557b55373fd1c94a86))
* **homepage:** fit the install command on narrow phones ([88aae89](https://github.com/sebastian-software/ferrolex/commit/88aae89fce72449308886b85158429d66e761dc5))
* **hunspell:** bound time and memory with more hostile dictionaries ([6b593ef](https://github.com/sebastian-software/ferrolex/commit/6b593efa8c87ca37a0071b2085dd866b156697c5))
* **hunspell:** keep limits with hostile dictionaries ([68da4e3](https://github.com/sebastian-software/ferrolex/commit/68da4e3bb9c44d4acd2ec558d0bf577452dff1ec))
* **hunspell:** keep suggestions whose suffix begins in a restored prefix ([5fbc662](https://github.com/sebastian-software/ferrolex/commit/5fbc662979d0faad9c5ef7160cdab3fc7871baa0))
* **hunspell:** limit conversions, repeated splits, and nested patterns ([21db216](https://github.com/sebastian-software/ferrolex/commit/21db2168eb55cb8ab687e932cb1c275b08a16367))
* **hunspell:** stop endless searches for prefixes ([9dc9ab0](https://github.com/sebastian-software/ferrolex/commit/9dc9ab0ec83e81dcd35e673d8fc7bdffb9b78912))
* **node:** declare the string options as unions ([12faf07](https://github.com/sebastian-software/ferrolex/commit/12faf0789369220e853c1b19e6037771c13e141d))
* **suggest:** keep the case of listed words for misspellings in capitals ([d37af83](https://github.com/sebastian-software/ferrolex/commit/d37af8395d4c6bf5b01b03d4accc9f7c08566193))
* **text:** keep words with zero-width joiners together ([669e6aa](https://github.com/sebastian-software/ferrolex/commit/669e6aa9cdf89d9dadfbb831fec805af750b7b63))


### Performance Improvements

* **cli:** write findings in blocks ([798027b](https://github.com/sebastian-software/ferrolex/commit/798027b7dc6066e668ed9f97b27adf4741e6baf7))
* **hunspell:** check compounds faster ([524ad45](https://github.com/sebastian-software/ferrolex/commit/524ad4508b47ba1c3db089feaaf9bcbbc30712b8))
* **hunspell:** find suggestions several times faster ([82d4e6b](https://github.com/sebastian-software/ferrolex/commit/82d4e6b34665d33af48c65d193c4e3d8670ae31c))
* **hunspell:** load dictionaries in half the time ([02d806c](https://github.com/sebastian-software/ferrolex/commit/02d806c47807681ba0c0cfcb4d2fb392650a396a))
* **hunspell:** look words up without copying them ([277a1bd](https://github.com/sebastian-software/ferrolex/commit/277a1bd3acc059d162f84e950b186cb4e02f6bfb))

## [0.4.0](https://github.com/sebastian-software/ferrolex/blob/ferrolex-v0.4.0/CHANGELOG.md) and earlier

ferrolex got a new Hunspell engine and a new history after this version. The
changes up to 0.4.0 are listed in the
[changelog of that release](https://github.com/sebastian-software/ferrolex/blob/ferrolex-v0.4.0/CHANGELOG.md).
