/* eslint-disable security/detect-non-literal-fs-filename -- Source and output paths come from the repository-owned document manifest. */
import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { posix } from "node:path";
import { format } from "oxfmt";

import { highlightSources } from "./highlight-sources.mjs";
import { documents } from "./site-pages.mjs";

const repository = new URL("../../", import.meta.url);
const routes = new URL("../app/routes/", import.meta.url);
const data = new URL("../app/data/", import.meta.url);
const destinations = new Map(documents.map(({ source, path }) => [source, `/${path}/`]));
destinations.set("README.md", "/reference/overview/");
const repoUrl = "https://github.com/sebastian-software/ferrolex";
await mkdir(data, { recursive: true });
for (const section of ["guide", "reference", "evidence"]) {
  await rm(new URL(`${section}/`, routes), { recursive: true, force: true });
}

for (const document of documents) {
  const source = await readFile(new URL(document.source, repository), "utf8");
  const body = source.startsWith("---\n") ? source.slice(source.indexOf("\n---\n") + 5) : source;
  const content = rewriteLinks(
    // The badges of the README come from other servers, which would learn who visits the website.
    body.replace(/^# .+\n/, "").replace(/<!-- mdtheme:badges:start -->[\s\S]*?:end -->\n/, ""),
    document.source,
  );
  const destination = new URL(`${document.path}.md`, routes);
  await mkdir(new URL(".", destination), { recursive: true });
  await writeFile(destination, `---\ntitle: ${JSON.stringify(document.title)}\n---\n${content}`);
}

const cargo = await readFile(new URL("Cargo.toml", repository), "utf8");
const version = /^version = "([^"]+)"/m.exec(cargo)?.[1];
if (!version) throw new Error("The package has no release version.");
const workspacePackage = cargo.split(/^\[workspace\.package\]$/m)[1]?.split(/^\[/m)[0] ?? "";
const rustVersion = /^rust-version = "([^"]+)"/m.exec(workspacePackage)?.[1];
if (!rustVersion) throw new Error("The workspace has no rust-version.");
const lucene = await readFile(new URL("reference/lucene/common.sh", repository), "utf8");
const luceneVersion = /^lucene_version=([\d.]+)$/m.exec(lucene)?.[1];
if (!luceneVersion) throw new Error("reference/lucene/common.sh names no Lucene version.");
await writeData("site.json", { version, rustVersion, luceneVersion });
await writeData("comparison.json", await comparison());
await writeData("home-code.json", await highlightSources());
const labels = {
  guide: "Guide",
  reference: "Reference",
  evidence: "Evidence",
  changelog: "Changelog",
};
await writeData(
  "navigation.json",
  Object.entries(labels).map(([id, label]) => {
    const pages = documents
      .filter((document) => document.section === id)
      .map(({ path, title }) => ({ title, to: `/${path}/` }));
    return { id, label, to: pages[0].to, pages };
  }),
);
/** en-US names, set here at build time, so the server and the browser agree. */
function languageName(locale) {
  const names = new Intl.DisplayNames(["en-US"], { type: "language", languageDisplay: "standard" });
  return names.of(locale.replace("_", "-"));
}

/**
 * The comparison with Hunspell from the table in docs/compatibility.md, read at
 * build time, so that the homepage and the guide show the same numbers.
 */
async function comparison() {
  const source = "docs/compatibility.md";
  const text = await readFile(new URL(source, repository), "utf8");
  const entries = text
    .split("\n")
    .filter((line) => line.startsWith("| `"))
    .map((line) => {
      const cells = line.split("|").map((cell) => cell.trim());
      const [locale, words, , onlyFerrolex, onlyHunspell] = cells.slice(1);
      const code = locale.replaceAll("`", "");
      return {
        locale: code,
        name: languageName(code),
        words: number(words),
        different: number(onlyFerrolex) + number(onlyHunspell),
      };
    });
  if (entries.length === 0 || !entries.every((entry) => entry.different <= entry.words)) {
    throw new Error(`The table in ${source} has another form.`);
  }
  return entries;
}

/** The number in a table cell, such as "10,185". */
function number(cell) {
  return Number(cell.replaceAll(",", ""));
}

async function writeData(name, value) {
  const result = await format(name, JSON.stringify(value));
  if (result.errors.length) throw new Error(`Cannot format ${name}`);
  await writeFile(new URL(name, data), result.code);
}

function rewriteLinks(markdown, source) {
  let fence;
  return markdown
    .split("\n")
    .map((line) => {
      const delimiter = /^\s*(`{3,}|~{3,})/.exec(line);
      if (delimiter) {
        if (!fence)
          fence = {
            character: delimiter[1][0],
            length: delimiter[1].length,
            rust: line.slice(delimiter[0].length).trim() === "rust",
          };
        else if (delimiter[1][0] === fence.character && delimiter[1].length >= fence.length)
          fence = undefined;
        return line;
      }
      if (fence) return fence.rust && /^#(?: |$)/.test(line) ? null : line;
      // Release Please copies plain Rust types from commit messages. Without
      // code spans the page compiler interprets <String> as an opening tag.
      const text =
        source === "CHANGELOG.md"
          ? line.replaceAll(/(?<!`)\bOption<String>(?!`)/g, "`Option<String>`")
          : line;
      return text.replaceAll(/(?<=\]\()[^\s)]+/g, (href) => resolveLink(href, source));
    })
    .filter((line) => line !== null)
    .join("\n");
}

function resolveLink(href, source) {
  if (/^(?:[a-z][a-z0-9+.-]*:|\/|#)/i.test(href)) return href;
  const [file, fragment] = href.split("#");
  const target = posix.normalize(posix.join(posix.dirname(source), file));
  const destination = destinations.get(target);
  if (destination) {
    return `${destination}${fragment ? `#${fragment}` : ""}`;
  }
  const kind = file.endsWith("/") || !posix.extname(file) ? "tree" : "blob";
  return `${repoUrl}/${kind}/main/${target}${fragment ? `#${fragment}` : ""}`;
}
