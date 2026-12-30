# ADR-0007: Reviewed dictionaries, own archives, and local caches

- Status: accepted
- Date: 2026-08-10
- Last updated: 2026-12-29
- Deciders: Sebastian Werner

## Context

The core engine ships without dictionaries to stay license-clean.
Users still need a low-friction way to obtain dictionaries, and dictionary licenses
(often GPL/LGPL/MPL or custom) must remain explicit and separate from the Apache-2.0
license of the engine.

Until 0.5.0, ferrolex only downloaded files from the LibreOffice repository on GitHub.
That repository is not made for downloads: its server repeatedly failed during releases. It
also offers no single file per language that a person could download and unpack.

## Decision

No package of ferrolex contains a dictionary. A reviewed catalog describes the dictionaries
that ferrolex offers. Every entry pins an immutable upstream revision, paths, SHA-256
digests of the source bytes, an SPDX license expression, and the license notice.

The catalog offers one dictionary per locale. This keeps the locale sufficient to
select a dictionary in the CLI and the Rust API. [ferrolex-words v0.6.0](https://github.com/sebastian-software/ferrolex-words/releases/tag/v0.6.0)
supplies all 39 dictionaries, including Estonian and Finnish. The release owns
the upstream inputs, language-specific additions, and notices. We mirror the
ZIPs unchanged and pin both the archives and their extracted dictionary pairs.

We offer every dictionary of the catalog as a ZIP archive on our own server,
`assets.ferrolex.dev`. People can download it by hand, and the command-line tool downloads
it for users who turned [online services](0013-optional-online-services.md) on. An archive
contains
the unchanged `.aff` and `.dic` files, the notices of the authors, the texts of all licenses
that the expression names, and the origin. With version 3 of the LGPL, it also contains the
GPL, which the LGPL refers to. If another project maintains the dictionary or its basis, the
archive names that project.

The GPL and the LGPL ask everybody who passes on a generated file to offer its source. If a
dictionary was generated from files that its project publishes, our server therefore also
offers an unchanged copy of these files, and the archive names its address. A link to the
project alone would not be enough: the project can remove the file at any time.

Archives are immutable. Their address contains a part of their digest, the catalog pins
size and digest, and nothing on the server is replaced or deleted, because released
versions refer to it.

The server keeps a request log for three days, without IP addresses. It shows errors and how
often each file is downloaded, also by hand. All our public download servers have the same
settings, and the [privacy notice](../privacy.md) describes them.

`ferrolex dictionary fetch <locale>` unpacks the archive into a cache that the caller
chooses. It verifies the files before it writes one of them. It never downloads
during normal checking, compilation, tests, or CI; it follows no redirects and performs no
background updates. `dictionary install` additionally loads the dictionary once to make sure
that it works. If cached files differ from the catalog, only an explicit
`dictionary install --replace` may overwrite them. Both new files must pass
verification before either is written.

Archives may include word frequencies, word pair counts, error weights and a ranking
notice. The CLI extracts these from the verified ZIP alongside the dictionary.
The catalog checks the dictionary pair on cache hits. Optional local ranking
files are trusted like other user-supplied files and do not trigger downloads.
Their individual licenses and credits travel with the data.

The library crates and the Node.js package cannot download anything. An application would
otherwise contact a server without the consent that the command-line tool asks for. The Rust
library has the same cache with the same checks, but the caller has to provide the files. The
Node.js package loads files from any path and does not compare them with the catalog.

A product that redistributes a dictionary must retain and comply with that locale's
recorded license notice. This also applies to our archives.

## Considered options

### No distribution initially (rejected)

Lowest effort, but every adopter re-solves the same problem; adoption
friction directly against the project's goals.

### Per-language crates with embedded dictionaries (rejected)

Convenient for Rust users, but mixes dictionary licenses into the crate
graph and fights crates.io size limits permanently.

### Only verified upstream sources (chosen first, extended since)

Keeps the engine license-clean without redistributing third-party content. It makes every
download depend on a server that we do not control, and it offers nothing for manual
downloads.

### Own archives (chosen)

Adds a build, an upload, and the duties of redistribution. In return, there is one file per
language with everything that its license asks for, and the origin stays verifiable because
the files in the archive have the pinned upstream digests.

### Precompiled dictionaries (rejected)

They would load faster, but tie each file to one version of ferrolex. The archives also work
with other programs.

## Consequences

- We redistribute third-party content under its own licenses. Adding or updating a locale
  requires a review of its source revision, digests, license identity, and all notices that
  belong into the archive.
- The catalog is a reviewed source manifest, not a claim that all LibreOffice
  dictionaries share one license.
- Each install is an explicit action and needs a caller-supplied cache location. It only
  uses the network to fetch missing files or to replace different files on request.
  Checking text always works offline.
- Old archives stay on the server, so its storage only grows. All archives of the first
  catalog together have 33 MB, and the source files 19 MB.
- German and Korean ZIPs include their source archives. Users unpack each
  flat ZIP into the corresponding locale directory.
- Swedish uses [SALDOM](https://doi.org/10.23695/agcm-ny22) under CC BY 4.0.
  This avoids the [unresolved source questions](https://github.com/sebastian-software/ferrolex-words/blob/v0.2.0/reviews/sv_SE.md)
  in other Swedish dictionaries.

## Validation and review triggers

- A test compares the documented catalog with the one in the code. CI builds new archives
  and compares them with the pinned digests before they are uploaded.
- Reopen when a consuming product needs precompiled artifacts or a release cadence
  independent of the CLI.

## References

- [Dictionary fetching](../dictionary-fetching.md)
- [Dictionary archives](../../CONTRIBUTING.md#dictionary-archives)
- [Compatibility](../compatibility.md)
- [Dictionary distribution epic](https://github.com/sebastian-software/ferrolex/issues/12)
- [Compatibility delivery epic](https://github.com/sebastian-software/ferrolex/issues/80)
