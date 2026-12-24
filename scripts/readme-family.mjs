/**
 * Renders the compact Ferramenta family block into every published ferrolex
 * package README. `--write` updates the blocks, `--check` reports drift.
 *
 * The block is generated, never maintained here: the registry in
 * sebastian-software/ferramenta is the single source of truth for family
 * membership, job wording, tiers, and links. Ferramenta's own README frames
 * use headings and tables; this script renders the same registry as plain
 * Markdown lines, which crates.io, docs.rs, and npm all display alike. The
 * company footer below the block is a separate generated surface;
 * scripts/mirror-readme-footer.py handles it.
 *
 * Needs network access and Node.js 22 or newer, but no installed packages.
 */
import { readFile, writeFile } from "node:fs/promises";

// Pinned so a check is reproducible: a branch ref would verify against
// whatever landed in ferramenta since. To adopt a registry change, move this
// commit, run `--write`, and review the README diff.
const REGISTRY_COMMIT = "ddf9da4e56e718fcb0f444c401c884c2b6c1d56d";
const REGISTRY_URL = `https://raw.githubusercontent.com/sebastian-software/ferramenta/${REGISTRY_COMMIT}/packages/family/src/family.js`;
const CURRENT = "ferrolex";

// The READMEs that crates.io and npm render for a published ferrolex package.
// The unpublished FFI, LSP, and Python crates have no registry page and carry
// no block.
const READMES = [
  "crates/ferrolex-core/README.md",
  "crates/ferrolex-dictionaries/README.md",
  "crates/ferrolex-code/README.md",
  "crates/ferrolex-suggest/README.md",
  "crates/ferrolex-text/README.md",
  "crates/ferrolex-compiler/README.md",
  "crates/ferrolex-hunspell/README.md",
  "crates/ferrolex-cli/README.md",
  "crates/ferrolex-node/README.md",
];

const START = "<!-- ferramenta-family:start -->";
const END = "<!-- ferramenta-family:end -->";

async function loadRegistry() {
  const response = await fetch(REGISTRY_URL, { signal: AbortSignal.timeout(30_000) });
  if (!response.ok) throw new Error(`${REGISTRY_URL}: HTTP ${response.status}`);
  const source = Buffer.from(await response.arrayBuffer());
  // The registry is one dependency-free module, so it loads without a file.
  return import(`data:text/javascript;base64,${source.toString("base64")}`);
}

function renderBlock({ FAMILY_SITE, familyTiers }) {
  // `familyTiers` leaves out the current member and rejects an unknown one.
  const { engines, applications } = familyTiers(CURRENT);
  const list = (tools) =>
    tools.map((tool) => `[${tool.name}](${tool.docs ?? tool.repo}) — ${tool.job}`).join(" · ");
  return [
    START,
    `**${CURRENT}** is part of [Ferramenta](${FAMILY_SITE}), a family of Rust tools.`,
    "",
    `Engines: ${list(engines)}.`,
    "",
    `Applications: ${list(applications)}.`,
    END,
  ].join("\n");
}

function replaceBlock(text, block, readme) {
  const start = text.indexOf(START);
  const end = text.indexOf(END);
  if (
    start < 0 ||
    end < start ||
    start !== text.lastIndexOf(START) ||
    end !== text.lastIndexOf(END)
  ) {
    throw new Error(`${readme}: expected exactly one ${START} block`);
  }
  return text.slice(0, start) + block + text.slice(end + END.length);
}

const mode = process.argv[2];
if (process.argv.length !== 3 || !["--check", "--write"].includes(mode)) {
  console.error("usage: node scripts/readme-family.mjs --check|--write");
  process.exit(2);
}

const block = renderBlock(await loadRegistry());
for (const readme of READMES) {
  const url = new URL(`../${readme}`, import.meta.url);
  // Git on Windows may check text out with CRLF; compare content only.
  const current = (await readFile(url, "utf8")).replaceAll("\r\n", "\n");
  const rendered = replaceBlock(current, block, readme);
  if (rendered === current) continue;
  if (mode === "--write") {
    await writeFile(url, rendered);
    console.log(`${readme}: updated`);
  } else {
    console.error(`${readme}: the family block does not match ferramenta@${REGISTRY_COMMIT}`);
    process.exitCode = 1;
  }
}
if (process.exitCode)
  console.error("Run `node scripts/readme-family.mjs --write` and commit the result.");
else console.log(`The family blocks match ferramenta@${REGISTRY_COMMIT.slice(0, 7)}.`);
