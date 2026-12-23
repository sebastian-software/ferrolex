import { ArdoLink as Link } from "ardo/runtime";
import {
  MonoChapter,
  MonoCredit,
  type MonoLayerItem,
  MonoLayerStack,
  MonoTerms,
  MonoWide,
} from "ferramenta-family/monografie";

import { dictionary, matching, oracle, samples } from "./home-data";

/* The homepage's engine chapters: dictionary data, the layers and the scope. */

const REPOSITORY = "https://github.com/sebastian-software/ferrolex";
const english = dictionary("en_US");

const DICTIONARY_TERMS = [
  {
    term: "Installed when you ask",
    description: (
      <>
        <code>ferrolex dictionary install</code> downloads a pair into a folder you name and refuses
        a file whose bytes differ from the catalog.
      </>
    ),
  },
  {
    term: "One license per dictionary",
    description: `Every catalog entry names its license and links the original notice. The English dictionary is ${english.license}, for example. The engine is MIT or Apache-2.0.`,
  },
  {
    term: "Your own words on top",
    description:
      "Product names and jargon go into a word list next to the dictionary. The command line picks up .ferrolex/words.txt on its own.",
  },
];

export function Dictionaries() {
  return (
    <MonoChapter
      id="dictionaries"
      label="Dictionary data"
      title="You choose the data you ship."
      lead={
        <p>
          A dictionary has its own authors and its own license, so Ferrolex bundles none. A reviewed
          catalog lists {samples.catalog.locales} LibreOffice dictionaries, each pinned to its exact
          bytes. Nothing is downloaded or updated while you check.
        </p>
      }
    >
      <MonoWide>
        <MonoTerms prose columns={3} items={DICTIONARY_TERMS} />
      </MonoWide>
      <MonoCredit>
        <Link to="/guide/dictionaries/">How dictionary installation works</Link>
      </MonoCredit>
    </MonoChapter>
  );
}

const layers: readonly MonoLayerItem[] = [
  {
    code: "L1",
    role: "Dictionaries",
    title: "Hunspell pairs, word lists and compiled files",
    metric: String(samples.catalog.locales),
    status: "dictionaries in the catalog",
    chips: ["Strict .aff and .dic import", "One checksummed file", "Project word lists"],
    tone: "core",
  },
  {
    code: "L2",
    role: "Recognition",
    title: "Prefixes, suffixes, compounds and capitals",
    metric: `${String(matching)} of ${String(oracle.length)}`,
    status: "match Hunspell on every tested word",
    chips: ["Rules applied on lookup", "Nothing expanded in advance", "explain() for one word"],
    tone: "standard",
  },
  {
    code: "L3",
    role: "Suggestions",
    title: "A ranking with a rule for every tie",
    metric: "4",
    status: "ranking rules, always in order",
    chips: ["Edit distance", "The dictionary’s typo hints", "A budget you set"],
    tone: "optional",
  },
  {
    code: "L4",
    role: "Interfaces",
    title: "Prose and code, from Rust or the command line",
    metric: "2",
    status: "interfaces you can use today",
    chips: ["ferrolex crate", "ferrolex command", "Node.js binding, not on npm yet"],
    tone: "ecosystem",
  },
];

export function Architecture() {
  return (
    <MonoChapter
      id="architecture"
      label="Architecture"
      title="Four layers, all in Rust."
      lead={
        <p>
          Each layer builds on the one above it. You can stop after the second if you only need a
          yes or no for each word.
        </p>
      }
    >
      <MonoLayerStack
        label="Ferrolex’s layers"
        layers={layers}
        footerText="The engine crates contain no unsafe code and link no C or C++ library. Only the optional dictionary downloader brings native code, for its TLS connection."
        footerActions={
          <>
            <Link to="/reference/overview/">Engine and CLI</Link>
            <a href={`${REPOSITORY}/blob/main/ARCHITECTURE.md`}>Architecture</a>
          </>
        }
      />
    </MonoChapter>
  );
}

const FIELD = [
  {
    term: <a href="https://github.com/hunspell/hunspell">Hunspell</a>,
    description:
      "The C++ original, used by LibreOffice and Firefox. Choose it when you need its exact behavior in every language today.",
  },
  {
    term: <a href="https://github.com/wooorm/nspell">nspell</a>,
    description:
      "A JavaScript spell checker for Hunspell dictionaries. Choose it for a browser or a Node.js project without native code.",
  },
  {
    term: <a href="https://github.com/helix-editor/spellbook">Spellbook</a>,
    description:
      "A Rust library for Hunspell dictionaries from the team behind the Helix editor. Choose it if you want what Helix uses.",
  },
];

export function Fit() {
  return (
    <MonoChapter
      id="fit"
      label="Scope"
      title="A spell checker, not a parser."
      lead={
        <>
          <p>
            Ferrolex does not know Markdown, HTML or TypeScript. Your tool does, so it picks out the
            text and asks about the words. For source code there is a helper that splits names into
            words, whatever the language.
          </p>
          <p>
            It is alpha. The Rust interfaces can still change between minor versions, and the
            compiled format can change with them. The Node.js binding is built and tested but not
            published. C, Python and editor support are prototypes.
          </p>
        </>
      }
    >
      <div id="field">
        <MonoWide>
          <MonoTerms prose columns={3} items={FIELD} />
        </MonoWide>
      </div>
      <MonoCredit>
        <Link to="/evidence/product-boundary/">Why parsing stays outside</Link>
      </MonoCredit>
    </MonoChapter>
  );
}
