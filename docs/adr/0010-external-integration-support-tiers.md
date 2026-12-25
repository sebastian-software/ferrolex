# ADR-0010: Node.js is the only direct runtime integration

- Status: accepted
- Date: 2026-08-13
- Last updated: 2026-12-25
- Deciders: ferrolex maintainers

## Context

Up to version 0.4.0, the workspace contained prototypes for a C ABI, Node.js, Python, a
generic LSP, and Visual Studio Code. Together they created API, packaging, platform,
protocol, and CI commitments before the core product boundary was settled.

Node.js is directly useful to the surrounding tool family and follows an
established packaging pattern used by sibling projects. LSP and editor
distribution add a separate end-user product, platform binaries, protocol
behavior, installation lifecycle, and editor support. Python and the C ABI do
not currently have a concrete consumer or distribution requirement.

## Decision

Node.js is the only selected direct non-Rust integration. Its API mirrors the
Rust engine's dictionary, checking, suggestion, and managed-acquisition model.
`@ferrolex/node` is the selected package, with `sebastian-software` as the
repository and release owner. The package names are fixed before publication:
`@ferrolex/node` plus the seven platform packages for Linux glibc/musl,
macOS on Apple silicon, and Windows listed in
[the binding contract](../bindings.md). macOS on Intel is not a target, in line
with the sibling ferromark package. Its
checked-in TypeScript declarations, supported prebuilt matrix, and clean-install
verification are release gates. The release workflow uses npm Trusted
Publishing; publication remains blocked until all eight npm package publishers
are configured for the exact workflow.

The other prototypes were removed when the engine was replaced
([ADR-0012](0012-port-lucene-hunspell-engine.md)). They remain available in the history of
version 0.4.0.

Document and language integrations belong to their owning tools and call the
Rust or Node.js API after parsing. They do not require a ferrolex-owned LSP.

## Consequences

- Maintainers have one direct binding to package and support.
- LSP binaries, editor installation, protocol compatibility, and multi-platform
  smoke matrices are not release requirements.
- Dictionaries remain caller-controlled and follow ADR-0007 in every runtime.

## Promotion criteria

The Node.js binding is promoted as the supported pre-1.0 integration because
it has a named release owner, documented TypeScript API, prebuilt binary
policy, managed dictionary workflow, and clean-install tests on its declared
platforms. The first npm publication additionally requires verified registry
access for the `@ferrolex` scope and trusted publishers for the exact release
workflow; source control and CI do not imply that registry configuration.

Reconsider another direct binding only for a concrete consumer that cannot use
Rust or Node.js and supplies a credible packaging and maintenance owner.

## References

- [Node.js package](../bindings.md)
- [Dictionary distribution](0007-dictionary-distribution.md)
