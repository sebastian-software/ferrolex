# Online services

The command-line tool works offline. It can use services of Sebastian Software GmbH, the
company behind ferrolex, if you turn them on:

| Service | What it does |
| --- | --- |
| Downloads | `ferrolex dictionary install` and `fetch` get [dictionaries](dictionary-fetching.md) from our server |
| Update notices | tells you on the terminal when there is a new version |
| Statistics | adds the platform and version, and optionally a hash for the repository and device, to update checks |
| Usage reports | sends how often you use which command and which dictionaries you download |

ferrolex asks once, when you download a dictionary on a terminal for the first time. You
can turn on everything, nothing, or single services. Without an answer, everything is off.
Downloads and update notices also work without statistics and reports.

The Rust crates and the Node.js package have no online services. They never ask, download, or
send anything.

## Change your choice

```sh
ferrolex telemetry            # show the current choices
ferrolex telemetry services   # choose again
ferrolex telemetry preview    # show the reports that wait to be sent
ferrolex telemetry disable    # turn statistics and reports off
ferrolex telemetry delete     # turn everything off and delete the reports on the server
```

These environment variables turn statistics and reports off, whatever you have chosen:
`DO_NOT_TRACK=1` for all programs that know it, and `APP_TRACKING_TELEMETRY=off` for all
tools of Sebastian Software. While one of them is set, ferrolex does not ask on its own.
You can still turn on downloads and update notices with `ferrolex telemetry services`.

## What the reports contain

A report counts these events for each day:

- a command, for example `check` or `dictionary`, without its arguments
- a downloaded dictionary, for example `de_de`

It also contains a random number for this installation, the version of ferrolex, and the
operating system and processor with their versions; on Linux, also the distribution and the
kernel version. In a project, it contains a hash of the repository address from Git or
`package.json`. Reports never contain checked text, words, suggestions, file names, or paths.

The dialog shows how long the data is kept. The
[privacy notice](https://sebastian-software.com/privacy#tool-usage-reports) has the
details, and `ferrolex telemetry preview` shows the exact content.

## CI

Online services are not available in CI, and ferrolex does not ask there. Download the
archive from the [catalog](dictionary-fetching.md#catalog) instead:

```sh
curl --fail --remote-name <address of pl_PL.zip from the catalog>
unzip pl_PL.zip -d dictionaries
```

An address always gives the same file, so you can cache it.
