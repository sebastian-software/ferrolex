# Privacy

This notice covers the command-line tool `ferrolex`, the Rust crates, the Node.js package, and
the website [ferrolex.dev](https://ferrolex.dev). For the services that all our tools share,
there is also a
[notice for all our developer tools](https://app-tracking.sebastian-software.com/privacy)
([German](https://app-tracking.sebastian-software.de/privacy)).

Last updated: December 27, 2026

It describes ferrolex 0.6.0 and later. Version 0.5.0 has no online services. It downloads
dictionaries from the repository of LibreOffice on GitHub, only when you ask for it.

## In short

- ferrolex checks your text on your computer. It never sends text, words, suggestions, file
  names, or paths.
- The command-line tool contacts our servers only if you turn on
  [online services](online-services.md).
- The Rust crates and the Node.js package never contact a server.
- The website sets no cookies and does not analyze your visit.

## Who is responsible

Sebastian Software GmbH, Dalheimer Straße 12, 55128 Mainz, Germany\
Email: [info@sebastian-software.de](mailto:info@sebastian-software.de)\
[Imprint](https://sebastian-software.com/imprint)

## Dictionary downloads

If you turn on downloads, `ferrolex dictionary install` and `fetch` get the dictionaries from our
server `assets.ferrolex.dev`. It receives:

- your IP address
- the address of the file, which shows the language of the dictionary
- the name and version of ferrolex

You can also download the same files in your browser, from the
[list of dictionaries](dictionary-fetching.md#catalog). This works without the tool and without
online services. The server then receives your IP address, the address of the file, and the usual
information about your browser.

We need this data to deliver the file and to protect the server. That is our legitimate interest
under Article 6(1)(f) GDPR. Our provider BunnyWay d.o.o. (Bunny.net) in Slovenia runs the server
for us and [explains how it handles data](https://bunny.net/gdpr/).

The server keeps a log of the downloads for three days. An entry has the time, the address of the
file, the result, and the name and version of ferrolex or of your browser. It also has technical
details of the connection, such as the country, the network provider, and the type of encryption,
and the page with the link if your browser sends it. Bunny.net removes your IP address before we
can see the entry.

We use the log to find errors and misuse, and to count how often each file is downloaded. That is
our legitimate interest as well. We only keep the totals for longer, and they say nothing about
you.

## Update notices, statistics, and usage reports

You choose each of them separately, and all of them are off until then.
[Online services](online-services.md) describes what they do and how to change your choice.

The usage reports of ferrolex count two things: which commands you use, without their arguments,
and which dictionaries you download.
[What the reports contain](online-services.md#what-the-reports-contain) has the complete list.
The legal basis is your consent under Article 6(1)(a) GDPR and, for the data on your computer,
section 25(1) of the German TDDDG.

These services work in the same way in all our tools. The shared notice names the providers and
says how long we keep the data:

- [usage reports](https://app-tracking.sebastian-software.com/privacy#tool-usage-reports)
- [update notices and their statistics](https://app-tracking.sebastian-software.com/privacy#tool-version-statistics)

## On your computer

ferrolex stores the dictionaries that you install, your own word lists, and your choice for online
services. If you agree to usage reports, it also stores a random number for this installation and
the counts that it has not sent yet.

## This website

GitHub Pages hosts ferrolex.dev. When you visit it, GitHub receives your IP address, the address of
the page, and the usual information about your browser. GitHub
[stores the IP address for security purposes](https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages#data-collection).
We don't get these logs. We use GitHub Pages to offer the website reliably and securely, which is
our legitimate interest under Article 6(1)(f) GDPR.

GitHub can process the data in the United States. According to its
[privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement),
it uses the standard contractual clauses of the European Commission and complies with the EU-U.S.
Data Privacy Framework.

The website loads nothing from other servers, sets no cookies, and stores nothing in your browser.

## Your rights

You have the right to access your data (Article 15 GDPR), to have it corrected (Article 16) or
deleted (Article 17), to restrict its processing (Article 18), and to receive the data that you
gave us in a common format (Article 20).

**You can object at any time to processing that is based on our legitimate interests (Article 21
GDPR). We then stop it, unless we have compelling reasons that outweigh your interests or need the
data for legal claims.**

You can withdraw your consent at any time. `ferrolex telemetry disable` stops statistics and
reports, and `ferrolex telemetry delete` also deletes the reports on our server. What we did before
remains lawful.

For all of this, you can write to [info@sebastian-software.de](mailto:info@sebastian-software.de).
You can also complain to a data protection authority, for example to the one that is responsible
for us:
[Der Landesbeauftragte für den Datenschutz und die Informationsfreiheit Rheinland-Pfalz](https://www.datenschutz.rlp.de),
Postfach 30 40, 55020 Mainz, Germany.
