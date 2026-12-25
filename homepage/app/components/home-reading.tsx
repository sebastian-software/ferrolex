import { ArdoLink as Link } from "ardo/runtime";
import {
  MonoAside,
  MonoAsides,
  MonoCapabilityGrid,
  type MonoCapabilityItem,
  MonoChapter,
} from "ferramenta-family/monografie";

import { dictionary, samples } from "./home-data";
import { ExplainSpecimen, LimitSpecimen } from "./lex-specimens";
import { LexWorkbench } from "./lex-workbench";

/* The homepage's reading chapters: what a Hunspell dictionary is, the
   capabilities, the workbench and the time limit of a suggestion search. */

const english = dictionary("en_US");

export function Explainer() {
  return (
    <MonoChapter
      id="overview"
      label="Dictionaries"
      title="A dictionary is a word list and its rules."
      lead={
        <>
          <p>
            A dictionary does not have to store every form of a word. English has walk, walks,
            walked and walking; German and Hungarian build many more. A Hunspell dictionary comes as
            two files instead: a list of words, and a file of rules that say how each word may
            change.
          </p>
          <p>
            The LibreOffice English dictionary stores {english.entries.toLocaleString("en-US")}{" "}
            words and reaches many more through its rules. Pick a word to see how Ferrolex found it,
            or why it did not.
          </p>
        </>
      }
    >
      <ExplainSpecimen />
    </MonoChapter>
  );
}

const capabilities: readonly MonoCapabilityItem[] = [
  {
    tag: "Prose",
    title: "Use the dictionary you have",
    summary:
      "Load an .aff and .dic pair as it is. Prefixes, suffixes and capitals follow the dictionary’s own rules.",
    meta: "Check a sentence",
    href: "#example",
  },
  {
    tag: "Code",
    title: "Find the typo inside a name",
    summary:
      "maxConcurentSessions is three words, one of them wrong. Get the corrected name back in its own casing.",
    meta: "Check a source file",
    href: "#code",
  },
  {
    tag: "Suggestions",
    title: "Get the word that was meant",
    summary:
      "The dictionary knows which letters people confuse and how words are joined. Ferrolex uses both, so it can suggest words that no list contains.",
    meta: "See suggestions",
    href: "#suggestions",
  },
  {
    tag: "Compiled dictionaries",
    title: "Ship one file, checked on load",
    summary:
      "Compile your word list into a single file. If one bit has changed since, it is refused before the first lookup.",
    meta: "Flip a bit",
    href: "#artifact",
  },
  {
    tag: "Limits",
    title: "Know when a search stopped early",
    summary:
      "You set how long a search may take. You get what was found by then, and the answer says whether the search had finished.",
    meta: "Change the limit",
    href: "#limits",
  },
  {
    tag: "Compatibility",
    title: "An engine with a history",
    summary:
      "Ferrolex is a port of the Hunspell engine in Apache Lucene and is tested against it. We also compare it with Hunspell itself.",
    meta: "Read the results",
    href: "#compatibility",
  },
];

export function Capabilities() {
  return (
    <MonoChapter
      id="capabilities"
      label="Capabilities"
      title="From a word list to a check in CI."
      tone="steel"
      lead={
        <p>
          Your editor, linter or CI job decides which text to check. Ferrolex answers for the words:
          is it spelled right, and if not, what was probably meant?
        </p>
      }
    >
      <MonoCapabilityGrid items={capabilities} label="Ferrolex capabilities" />
    </MonoChapter>
  );
}

export function Workbench() {
  return (
    <MonoChapter
      id="workbench"
      label="Workbench"
      title="Try it on real words."
      lead={
        <p>
          A misspelled variable name, a sentence with three mistakes, a word list with one bit
          flipped. Every answer below is real output of Ferrolex.
        </p>
      }
    >
      <LexWorkbench />
    </MonoChapter>
  );
}

export function Limits() {
  return (
    <MonoChapter
      id="limits"
      label="Limits"
      title="Set a time limit. Know if it ran out."
      tone="steel"
      lead={
        <>
          <p>
            Finding a correction means trying many changed spellings and comparing the misspelling
            with the whole dictionary. Usually this takes a few milliseconds. For some words, it can
            take much longer. Ferrolex therefore stops after 250 milliseconds, or after the time you
            set, and tells you so.
          </p>
          <p>
            Here is the German word <code>{samples.limited.word}</code> under three limits. The
            shortest one ends the search early, but the best answer is already there.
          </p>
        </>
      }
    >
      <LimitSpecimen />
      <MonoAsides>
        <MonoAside label="A limit in time, not in work">
          <p>
            A slow machine finds less in the same time. Turn the limit off where results must be the
            same everywhere, such as in a test. The limit is for suggestions only; checking a word
            takes microseconds.
          </p>
        </MonoAside>
        <MonoAside
          label="Dictionaries are untrusted input"
          links={<Link to="/reference/overview/">What the engine accepts</Link>}
        >
          <p>
            Anyone can write a dictionary, and a broken one must not crash your tool. The parsers
            are fuzzed on every change, and the catalog verifies every download.
          </p>
        </MonoAside>
      </MonoAsides>
    </MonoChapter>
  );
}
