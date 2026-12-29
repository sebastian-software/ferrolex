# ADR-0013: Online services only after consent

- Status: accepted
- Date: 2026-12-25
- Last updated: 2026-12-29
- Deciders: Sebastian Werner

## Context

People download dictionaries and want to know about new versions. We want to know which
commands, languages, and platforms are used, because that decides what we maintain. The
other tools of Sebastian Software have the same needs and share a client for them,
[app-tracking](https://github.com/sebastian-software/app-tracking).

ferrolex sees texts that are often private. Nobody should have to wonder what a spell
checker sends.

## Decision

The command-line tool offers online services through app-tracking: downloads of
dictionaries from our server, update notices, statistics for the update checks, and usage
reports. All of them are off until the user turns them on. Our tools ask with the same
dialog, store the choice in the same way, and have the same `telemetry` command.

ferrolex asks once, on a terminal, right before the first download. It never asks in CI,
without a terminal, or for another command.

The tool downloads dictionaries only as an online service. There is no other source that it
uses silently. Without online services, it prints the address of the archive, which everyone
can download by hand.

Usage reports count commands and downloaded dictionaries. They use fixed names from the
event catalog of app-tracking and never contain text, words, file names, or paths.

The Rust crates and the Node.js package do not ask, count, or report anything. A library
cannot ask the users of a product, and its developers have to decide what their product
sends.

## Considered options

### Downloads without consent (rejected)

It would be more convenient, and our server could count downloads. But a download tells the
server the IP address, the version, and the language, and it would be the only one of our
tools that does this without asking.

### LibreOffice as a second source (rejected)

ferrolex 0.5.0 downloads from the repository of LibreOffice on GitHub. As a replacement for
users without online services, it would keep a second way with its own errors, and a server
that is not made for this. A link for a manual download is easier to understand.

### Own code instead of app-tracking (rejected)

It would avoid the dependencies of app-tracking, but consent, storage, deletion, and
delivery have to work in the same way in all our tools.

## Consequences

- The first `dictionary install` needs an answer or a manual download. Scripts and CI use
  the archives directly.
- Reports use only values in the app-tracking event catalog. New locales share
  the existing `other` category until the client recognizes them individually.
  A test checks every command and dictionary against that catalog.
- ferrolex has its own [privacy notice](../privacy.md), which is also on the website. It only
  describes what is special about ferrolex and links to the notice of app-tracking for the rest.
  A release that asks its users needs both notices online. A change to what ferrolex sends or
  loads has to update its notice.
- The command-line tool gets more dependencies. The library crates do not.

## Validation and review triggers

- Tests check the names in the reports and the behavior without consent.
- Reopen if the libraries need downloads from our server.

## References

- [Online services](../online-services.md)
- [Privacy](../privacy.md)
- [ADR-0007](0007-dictionary-distribution.md): catalog and archives
