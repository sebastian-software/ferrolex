# Changelog

## [0.9.0](https://github.com/sebastian-software/ferrolex/compare/ferrolex-v0.8.0...ferrolex-v0.9.0) (2027-01-01)


### Features

* load bounded spelling and ranking rules from dictionary bundles ([#457](https://github.com/sebastian-software/ferrolex/issues/457)) ([6c6bef6](https://github.com/sebastian-software/ferrolex/commit/6c6bef6a6c1e3a063686f7b00605040da2b7f44e))
* rank British English, Spanish, French and Portuguese suggestions in context ([#449](https://github.com/sebastian-software/ferrolex/issues/449)) ([952f9ff](https://github.com/sebastian-software/ferrolex/commit/952f9ffd01f1d9988baeead1855eca41da706495))


### Bug Fixes

* **hunspell:** do not try the same prefixes again and again ([#439](https://github.com/sebastian-software/ferrolex/issues/439)) ([ba83f73](https://github.com/sebastian-software/ferrolex/commit/ba83f7344d012830a657af3909d889886ae15b49))
* **ranking:** preserve Austrian corrections when corpus counts become available ([#444](https://github.com/sebastian-software/ferrolex/issues/444)) ([5c96685](https://github.com/sebastian-software/ferrolex/commit/5c966859544037901db1d4eaf4231129ddabee3f))
* retain Portuguese accent restorations and rank spelling variants in context ([#455](https://github.com/sebastian-software/ferrolex/issues/455)) ([c6e6198](https://github.com/sebastian-software/ferrolex/commit/c6e6198fc872e7ad35a29797d95e09afe1cbb457))
* **suggestions:** find German phrases that were written as one word ([#438](https://github.com/sebastian-software/ferrolex/issues/438)) ([cd62461](https://github.com/sebastian-software/ferrolex/commit/cd6246140c16f24835db13a1bede00c0de9d1254))
* **suggestions:** preserve leading letter swaps for rare words in v2 ranking ([#441](https://github.com/sebastian-software/ferrolex/issues/441)) ([d5cd810](https://github.com/sebastian-software/ferrolex/commit/d5cd810f7548614ce80967deeac570280a8f25d5))
* **suggestions:** put phrases first that were written as one word ([#435](https://github.com/sebastian-software/ferrolex/issues/435)) ([9bcc814](https://github.com/sebastian-software/ferrolex/commit/9bcc814ee94e082b49f8125764002479b12c70f3))
* **suggestions:** use German sentence context to restore missing suffix vowels ([#445](https://github.com/sebastian-software/ferrolex/issues/445)) ([51d81a2](https://github.com/sebastian-software/ferrolex/commit/51d81a2d269adfb3d57ce0e911a1d318993c99e5))
* **suggestions:** use related German noun forms and Austrian contractions in v2 ([#443](https://github.com/sebastian-software/ferrolex/issues/443)) ([8e7f58f](https://github.com/sebastian-software/ferrolex/commit/8e7f58f2632b2b91e58ca29370a1da706cd1add6))
* **suggestions:** weigh rare German forms, swaps and English word splits in v2 ([#442](https://github.com/sebastian-software/ferrolex/issues/442)) ([635d3f9](https://github.com/sebastian-software/ferrolex/commit/635d3f917777a74df693f3bb04c9be5e15cd8f36))


### Performance Improvements

* **cli:** analyze directories two to three times as fast ([#453](https://github.com/sebastian-software/ferrolex/issues/453)) ([172b76d](https://github.com/sebastian-software/ferrolex/commit/172b76d4c7a1ed18099a9af6db942a66aa3742b1))
* **cli:** check words twice as fast when ranking data is installed ([#446](https://github.com/sebastian-software/ferrolex/issues/446)) ([ae73998](https://github.com/sebastian-software/ferrolex/commit/ae7399891695f53b7f0431e19eb49117d848edda))
* **hunspell:** check text in 25 to 36% less time ([#447](https://github.com/sebastian-software/ferrolex/issues/447)) ([824d189](https://github.com/sebastian-software/ferrolex/commit/824d1891daf751ca82127428e8efc3026d98f58e))
* **hunspell:** find suggestions up to 13 times as fast without ranking data ([#454](https://github.com/sebastian-software/ferrolex/issues/454)) ([c8cebda](https://github.com/sebastian-software/ferrolex/commit/c8cebdaa976f022282468913dee50d6e96b0d0a5))
* **hunspell:** index large dictionaries in half the time ([#450](https://github.com/sebastian-software/ferrolex/issues/450)) ([1efbeb3](https://github.com/sebastian-software/ferrolex/commit/1efbeb37aab96fd86d4be8c6b34307148cb99fa1))
* **hunspell:** load most dictionaries about 20% faster ([#451](https://github.com/sebastian-software/ferrolex/issues/451)) ([764b3f8](https://github.com/sebastian-software/ferrolex/commit/764b3f8f1f0460ca5b84cb59a4e8edbc993a086d))
* **text:** check long texts in half the time ([#452](https://github.com/sebastian-software/ferrolex/issues/452)) ([a9092a7](https://github.com/sebastian-software/ferrolex/commit/a9092a76399c93a081a8fc56554ed6d52aefd731))

## [0.8.0](https://github.com/sebastian-software/ferrolex/compare/ferrolex-v0.7.0...ferrolex-v0.8.0) (2026-12-31)


### Features

* **dictionaries:** install ferrolex-words v0.6.0 with bundled ranking tables ([#436](https://github.com/sebastian-software/ferrolex/issues/436)) ([db63e16](https://github.com/sebastian-software/ferrolex/commit/db63e166abbfd6ad2a099f89253c669ab5dff5f5))
* **hunspell:** rank German and Italian bundle suggestions with native grouped scores ([#431](https://github.com/sebastian-software/ferrolex/issues/431)) ([2b96637](https://github.com/sebastian-software/ferrolex/commit/2b96637ac7a0cd3f6d243a21ef3cb577f9cb990b))
* **suggestions:** apply calibrated bundle ranking when neighbors are available ([#396](https://github.com/sebastian-software/ferrolex/issues/396)) ([75abc00](https://github.com/sebastian-software/ferrolex/commit/75abc003cc68ecc80eac533e9ad15675b1ef6218))
* **suggestions:** calibrate catalog ranking and support six optional pilots ([#402](https://github.com/sebastian-software/ferrolex/issues/402)) ([7f519f7](https://github.com/sebastian-software/ferrolex/commit/7f519f7b4457684e301a14e8d8ba1d20ecd1f16a))
* **suggestions:** calibrate Tatoeba context weights by language ([#395](https://github.com/sebastian-software/ferrolex/issues/395)) ([4730685](https://github.com/sebastian-software/ferrolex/commit/47306856484f6a7fef99f02cc74feda91deff5db))
* **suggestions:** learn word boundaries and vowel substitutions from spelling errors ([#391](https://github.com/sebastian-software/ferrolex/issues/391)) ([902245f](https://github.com/sebastian-software/ferrolex/commit/902245f3ec0549f2e4b6f0bdca0884e6ce12b781))
* **suggestions:** rank corrections with neighboring word counts ([#393](https://github.com/sebastian-software/ferrolex/issues/393)) ([42e5476](https://github.com/sebastian-software/ferrolex/commit/42e547606f0cffaf1c83559239eab81e5a418bb6))
* **suggestions:** rerank up to 24 candidates with v2 models ([#392](https://github.com/sebastian-software/ferrolex/issues/392)) ([3cd5adc](https://github.com/sebastian-software/ferrolex/commit/3cd5adc0e70d05ba74a33c49dddedd8419a6d73f))
* **suggestions:** support multilingual reranking and evaluate Italian and Czech ([#397](https://github.com/sebastian-software/ferrolex/issues/397)) ([0df87b9](https://github.com/sebastian-software/ferrolex/commit/0df87b96ac357a68932760eb1dc4a9593c3a0677))
* **suggest:** run the reserve candidate search with a native Rust index ([#430](https://github.com/sebastian-software/ferrolex/issues/430)) ([c36c87a](https://github.com/sebastian-software/ferrolex/commit/c36c87ab6bcc9f171ec6c19d8588dfffaf31d9a2))


### Bug Fixes

* **suggestions:** keep correct phrases and swaps first in German and Italian ([#434](https://github.com/sebastian-software/ferrolex/issues/434)) ([3112ad7](https://github.com/sebastian-software/ferrolex/commit/3112ad72bab20d3f8b1a44c599ecc4d2cbcd8642))


### Performance Improvements

* **suggestions:** compact ranking indexes and parallelize bundle loading ([#390](https://github.com/sebastian-software/ferrolex/issues/390)) ([4679bdc](https://github.com/sebastian-software/ferrolex/commit/4679bdcd48e096feab0fc744c750f66f5700ad10))
* **suggestions:** filter second-pass candidates with character bitsets ([#428](https://github.com/sebastian-software/ferrolex/issues/428)) ([96b5584](https://github.com/sebastian-software/ferrolex/commit/96b5584e8e10ebd1ff55342409f1f1a8180ebf0a))
* **suggestions:** index character sequences for ranked dictionaries ([#400](https://github.com/sebastian-software/ferrolex/issues/400)) ([4ba6642](https://github.com/sebastian-software/ferrolex/commit/4ba6642bffd313bef7fd6373602746e501692dcb))
* **suggestions:** prune low-scoring roots and impossible edits ([#405](https://github.com/sebastian-software/ferrolex/issues/405)) ([b995673](https://github.com/sebastian-software/ferrolex/commit/b995673cfa5cbded86e2d20856e9d4ebcde2010f))
* **suggestions:** read the text around an edit only once ([#416](https://github.com/sebastian-software/ferrolex/issues/416)) ([6b26aa6](https://github.com/sebastian-software/ferrolex/commit/6b26aa6c8e066cc25796d87c6635699747a30c27))
* **suggestions:** reject impossible edits with less work ([#429](https://github.com/sebastian-software/ferrolex/issues/429)) ([abd7006](https://github.com/sebastian-software/ferrolex/commit/abd700613e38bf0238a7882df7c0e9cdd806b6b6))
* **suggestions:** reuse candidates across contexts and favor German repeated-key fixes ([#399](https://github.com/sebastian-software/ferrolex/issues/399)) ([46c5abd](https://github.com/sebastian-software/ferrolex/commit/46c5abda12ba8c2baeac9a9d91737e8688377f89))
* **suggestions:** reuse character masks for n-gram and subsequence scoring ([#408](https://github.com/sebastian-software/ferrolex/issues/408)) ([d1243c0](https://github.com/sebastian-software/ferrolex/commit/d1243c09265e44cc34b31d4eb37be621feeb89e7))
* **suggestions:** reuse compound boundaries across trial insertions ([#412](https://github.com/sebastian-software/ferrolex/issues/412)) ([c79a674](https://github.com/sebastian-software/ferrolex/commit/c79a674245b18ab7d36e3a860d97ce9c83628cae))
* **suggestions:** reuse prefix checks and batch affix filtering ([#406](https://github.com/sebastian-software/ferrolex/issues/406)) ([ab48a68](https://github.com/sebastian-software/ferrolex/commit/ab48a68d0bdba35de4c8bd4b1436958b1b883f7f))
* **suggestions:** rule out impossible compound starts before splitting ([#403](https://github.com/sebastian-software/ferrolex/issues/403)) ([567ffeb](https://github.com/sebastian-software/ferrolex/commit/567ffeb13bd126b0858aa9d3a92b51efad3c97c8))
* **suggestions:** share work between candidates in the ranking ([#425](https://github.com/sebastian-software/ferrolex/issues/425)) ([d21ced4](https://github.com/sebastian-software/ferrolex/commit/d21ced4e7152c9787742cafff491923dc7f3e175))
* **suggestions:** skip impossible edits and sort the entry index ([#415](https://github.com/sebastian-software/ferrolex/issues/415)) ([bfe7b5f](https://github.com/sebastian-software/ferrolex/commit/bfe7b5f80ed94a44f437e15267d7b9d947543fc0))
* **suggestions:** store one bit per root in the index ([#420](https://github.com/sebastian-software/ferrolex/issues/420)) ([2784a7d](https://github.com/sebastian-software/ferrolex/commit/2784a7d18f88bbfb241d0f34079580c80bf3b6ee))
* **suggestions:** store short candidates and compound prefixes inline ([#401](https://github.com/sebastian-software/ferrolex/issues/401)) ([038d762](https://github.com/sebastian-software/ferrolex/commit/038d762761e0ae27aa37363dec1b9f78888d05f3))
* **suggestions:** stream pair indexes in parallel and accelerate candidate matching ([#398](https://github.com/sebastian-software/ferrolex/issues/398)) ([c47634f](https://github.com/sebastian-software/ferrolex/commit/c47634f400f015a1f5884de0def71cce3f467924))
* **suggestions:** try fewer candidates in the ranking ([#433](https://github.com/sebastian-software/ferrolex/issues/433)) ([343f30c](https://github.com/sebastian-software/ferrolex/commit/343f30c5a41ca7f0161494e210200073b070d9ad))
* **suggestions:** vectorize scoring for frequent n-grams ([#409](https://github.com/sebastian-software/ferrolex/issues/409)) ([6a40fb2](https://github.com/sebastian-software/ferrolex/commit/6a40fb2dff201f315bc78a959ac3fb3fa3174fe7))

## [0.7.0](https://github.com/sebastian-software/ferrolex/compare/ferrolex-v0.6.0...ferrolex-v0.7.0) (2026-12-29)


### ⚠ BREAKING CHANGES

* **dictionaries:** aff_url() and dic_url() return Option<String> because ferrolex-words publishes ZIPs only. German and French now use de_DE and fr_FR as file stems.

### Features

* **dictionaries:** add Baltic and South Slavic EU dictionaries ([#379](https://github.com/sebastian-software/ferrolex/issues/379)) ([767ca49](https://github.com/sebastian-software/ferrolex/commit/767ca49867c1cc74c55d46a8f0ada844ec926838))
* **dictionaries:** add Danish and support verified dictionary updates ([#362](https://github.com/sebastian-software/ferrolex/issues/362)) ([90e5cab](https://github.com/sebastian-software/ferrolex/commit/90e5cabefcf269f154dd1c0932ddebe3b9f72519))
* **dictionaries:** update the catalog to ferrolex-words v0.4.0 ([#389](https://github.com/sebastian-software/ferrolex/issues/389)) ([db5da87](https://github.com/sebastian-software/ferrolex/commit/db5da8763b25881f7a83a5c0913614d58db8d9fd))
* **dictionaries:** use ferrolex-words for eleven locales ([#364](https://github.com/sebastian-software/ferrolex/issues/364)) ([af5c14e](https://github.com/sebastian-software/ferrolex/commit/af5c14e7e95d350d1a3390738d3aef542d33b14d))
* **dictionaries:** use ferrolex-words v0.2.0 and add five locales ([#377](https://github.com/sebastian-software/ferrolex/issues/377)) ([df5bc0b](https://github.com/sebastian-software/ferrolex/commit/df5bc0b7e58d2dd43c29db88d7ffd4f6cb2ccbc9))
* **dictionaries:** use ferrolex-words v0.3.0 across all 39 locales ([#382](https://github.com/sebastian-software/ferrolex/issues/382)) ([85be49a](https://github.com/sebastian-software/ferrolex/commit/85be49a17ab9bb5b16d07f86ae74abd86be8a4b2))
* **hunspell:** enable extended ranking by default and compare native suggestions ([#370](https://github.com/sebastian-software/ferrolex/issues/370)) ([8a6e483](https://github.com/sebastian-software/ferrolex/commit/8a6e4838a14a2bef8f86cc21e4810528ff2a8f63)), closes [#359](https://github.com/sebastian-software/ferrolex/issues/359)
* **hunspell:** favor adjacent swaps and doubled-letter corrections ([#369](https://github.com/sebastian-software/ferrolex/issues/369)) ([7aad03a](https://github.com/sebastian-software/ferrolex/commit/7aad03ab03e14b8f7c66d845c0b770c5ab391125))
* **hunspell:** opt into searching beyond REP matches ([#366](https://github.com/sebastian-software/ferrolex/issues/366)) ([7ad50e7](https://github.com/sebastian-software/ferrolex/commit/7ad50e7d3a0de10dfbe6a0311d3589e8690b296c)), closes [#359](https://github.com/sebastian-software/ferrolex/issues/359)
* **hunspell:** rank compound-only suggestions after standalone words ([#368](https://github.com/sebastian-software/ferrolex/issues/368)) ([8cbdc64](https://github.com/sebastian-software/ferrolex/commit/8cbdc6422927381d70afeb6fc08b61f06c888302)), closes [#359](https://github.com/sebastian-software/ferrolex/issues/359)
* **suggestions:** enable expanded search and learned ranking for dictionary bundles ([#388](https://github.com/sebastian-software/ferrolex/issues/388)) ([ad0237f](https://github.com/sebastian-software/ferrolex/commit/ad0237f82a73b74740edba2dd1d0a113fae8afb4))
* **suggest:** rerank spelling suggestions with learned error weights in Rust ([#387](https://github.com/sebastian-software/ferrolex/issues/387)) ([4aba57a](https://github.com/sebastian-software/ferrolex/commit/4aba57ae0b146ad0172b4ff542993c4710feb969))


### Bug Fixes

* handle surrogate flags in Lucene compression reports ([#361](https://github.com/sebastian-software/ferrolex/issues/361)) ([eb56a26](https://github.com/sebastian-software/ferrolex/commit/eb56a26507ffc71ec063ef6902cf54162749d31c))
* **hunspell:** prefer nearby compounds over distant suggestions ([#373](https://github.com/sebastian-software/ferrolex/issues/373)) ([6fadfb6](https://github.com/sebastian-software/ferrolex/commit/6fadfb6a171264d61342e114e825e75d69d3ecf7))


### Performance Improvements

* **hunspell:** batch trigram bounds for short queries ([#372](https://github.com/sebastian-software/ferrolex/issues/372)) ([5b209bf](https://github.com/sebastian-software/ferrolex/commit/5b209bf7796e7648671207f14ba68721cd3934d9))
* **hunspell:** prune impossible Finnish and Dutch suggestion candidates ([#386](https://github.com/sebastian-software/ferrolex/issues/386)) ([188a2a3](https://github.com/sebastian-software/ferrolex/commit/188a2a34e5a86dc77b5be420b43b6df7bc7a5c15))

## [0.6.0](https://github.com/sebastian-software/ferrolex/compare/ferrolex-v0.5.0...ferrolex-v0.6.0) (2026-12-27)


### ⚠ BREAKING CHANGES

* The modules `hunspell` and `suggest` are gone, because everything from them is in the root of the crate. The catalog is only in `ferrolex::dictionaries`. `CandidateIndex` is only in `ferrolex-core`.
* **dictionaries:** `DictionaryCache` replaces `DictionaryInstaller` and `Fetcher`, and `CacheError` replaces `FetchError`. `VerifiedDictionary`, `VerifiedFile`, and `ManifestError` are gone: `LibreOfficeDictionary` has the names and digests of its files. `LIBREOFFICE_CATALOG` is a slice.
* **code:** `ProjectConfig` implements `FromStr` and `Display` instead of `from_text` and `to_text`. `ProjectConfigError` has the methods `line` and `message`. `IgnorePatternError` replaces `AnalyzerConfigError`. `CommentSyntax` can get more variants.
* **suggest:** `SuggestOptions` can no longer be written as a literal outside of its crate. Use `SuggestOptions::default().with_max_results(3).with_time_limit(None)`.
* **core:** `Dictionary` requires `Debug`. `CheckerBuilder::dictionary` replaces `shared_dictionary`. `check_text` and `Analyzer::builder` take `&dyn Dictionary`.
* **core:** `CandidateSource::visit_candidates` takes the misspelled word and the largest distance, and its visitor gets a `Candidate`. The other methods of the trait are gone. `CandidateIndex` returns the positions of similar words. `Suggester` is no longer generic, so `Suggester::new` takes any `&dyn Dictionary`.
* **cli:** `check --file=PATH` takes exactly one file; use `--file PATH...` for several. Malformed directives in the text output of `analyze` have the same codes as in the JSON output. The error messages have changed, and hints are on their own line.
* `UreqFetcher` and the `InsecureUrl`, `Redirect`, and `Timeout` variants of `FetchError` no longer exist. `DictionaryInstaller` needs a `Fetcher` from the caller. The Node.js package no longer has `SpellChecker.install`, `dictionaryCatalog`, and `CatalogDictionary`. Load the files with `SpellChecker.fromHunspell`.
* **cli:** the CLI no longer downloads dictionaries from the LibreOffice repository. In CI and other automation, download the archive and unpack it into the cache directory.
* **dictionaries:** `find_locale("sv_SE")` returns `None`, and the command-line tool no longer installs `sv_SE`. The dictionary from another source still works.
* **core:** keep every word of a saved user dictionary

### Features

* **cli:** describe the command line with clap ([c5c5b7c](https://github.com/sebastian-software/ferrolex/commit/c5c5b7ccacfe7feafc98917f113a79f0fba9b9d6))
* **cli:** download dictionaries through online services ([451deb3](https://github.com/sebastian-software/ferrolex/commit/451deb388984de01a9ae71ebe77c98d6aebe2aa8))
* **cli:** name the privacy notice when asking for online services ([cd60a78](https://github.com/sebastian-software/ferrolex/commit/cd60a78cf58e08a73356c3516887607ff451e6bd))
* **code:** parse and print a project configuration with the standard traits ([dc1f9c7](https://github.com/sebastian-software/ferrolex/commit/dc1f9c77db7d1d9b064fd65df99ba0aa792d7fee))
* **core:** ask word lists for similar words with one method ([cdfea2c](https://github.com/sebastian-software/ferrolex/commit/cdfea2c43f76e39217fd2a9c3512151dc7f189e8))
* **core:** make dictionaries easier to share and to use ([c3712ac](https://github.com/sebastian-software/ferrolex/commit/c3712acf758bb4aa238b746fa88ed2e3900fdb6a))
* **dictionaries:** leave Swedish out of the catalog ([ba3934a](https://github.com/sebastian-software/ferrolex/commit/ba3934a7716403c228ede3527bb576d587deede8))
* **dictionaries:** offer every dictionary as a ZIP archive ([ee7d728](https://github.com/sebastian-software/ferrolex/commit/ee7d728121654576b1c0750f040d0eedeb518d59))
* **dictionaries:** offer the source files of generated dictionaries ([2fe9743](https://github.com/sebastian-software/ferrolex/commit/2fe97431328264910ba785370f4da83a8fdaf582))
* **dictionaries:** replace the installer with a cache ([ef791d1](https://github.com/sebastian-software/ferrolex/commit/ef791d19e571241ab89853fc43b648865f440934))
* export every name of the main crate only once ([b9fe82f](https://github.com/sebastian-software/ferrolex/commit/b9fe82f04f65072f14be1541e72be0d0ffc44f4d))
* remove dictionary downloads from the library and the Node.js package ([f8549e4](https://github.com/sebastian-software/ferrolex/commit/f8549e4d45475f9826723b935341dce4c2831155))
* **suggest:** set suggestion options with methods ([2e67f3d](https://github.com/sebastian-software/ferrolex/commit/2e67f3d2a282c84b9db3522d44f1f7ee42364e92))


### Bug Fixes

* **code:** accept dictionary words that look like hashes ([3173f7b](https://github.com/sebastian-software/ferrolex/commit/3173f7b3d04916b629625274cf38004a5f6ff3ad))
* **code:** classify identifiers the way they are split ([395d4f0](https://github.com/sebastian-software/ferrolex/commit/395d4f069ce193567d1cf92bfa2f490761117d4a))
* **code:** leave punctuation after a word out of its token ([58827d9](https://github.com/sebastian-software/ferrolex/commit/58827d92207a06efa621720cbdff3d0d660274ec))
* **code:** treat composed and decomposed identifiers alike ([5b9e128](https://github.com/sebastian-software/ferrolex/commit/5b9e1282de6e64af559bb58dc4b34f34caa68977))
* **core:** keep every word of a saved user dictionary ([3c67735](https://github.com/sebastian-software/ferrolex/commit/3c67735c1d4f10633aabcbb8a1491b9a8bbbf0cb))
* **dictionaries:** complete the license texts in the archives ([ff82b57](https://github.com/sebastian-software/ferrolex/commit/ff82b57644a28c48503745ea7115f327ad764bed))
* **dictionaries:** offer the source of the extra German words ([ec915bc](https://github.com/sebastian-software/ferrolex/commit/ec915bc35314b9037e0c23d4e38b7f66368c3584))
* **hunspell:** explain a text without a word as what it is ([e4633c3](https://github.com/sebastian-software/ferrolex/commit/e4633c30b5a093e625adf6ca15a3c8cef4c7f667))
* **hunspell:** tell a finished search for roots from a stopped one ([465605f](https://github.com/sebastian-software/ferrolex/commit/465605fb4c6cf1b0e5808a4a1cc47a3d39da7714))
* include the license and the files of the tests in all packages ([ab31710](https://github.com/sebastian-software/ferrolex/commit/ab3171019348ea44e59d5553c2b867e49bd3a5a4))
* name the cause of an error only once ([7807752](https://github.com/sebastian-software/ferrolex/commit/78077521a02fd1c93cd907302da5b7a2176008ae))
* **text:** leave the marks of symbols out of words ([e51ed8b](https://github.com/sebastian-software/ferrolex/commit/e51ed8be5f60d1358ac347f9ec0fa335b83d45e0))
* **text:** look up words with hyphens as a whole ([9be1d2e](https://github.com/sebastian-software/ferrolex/commit/9be1d2ebaf23e9615020c55c00cb50e46462d223))


### Performance Improvements

* **hunspell:** count common trigrams faster ([4b805bf](https://github.com/sebastian-software/ferrolex/commit/4b805bf8613bd72231c24816468bc51b5e1e7e88))
* **hunspell:** skip more corrections that no word starts with ([c31ea7a](https://github.com/sebastian-software/ferrolex/commit/c31ea7a9c78a40f1156966f80b0fa64acbf696bf))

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
