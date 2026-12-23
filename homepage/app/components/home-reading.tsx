import { ArdoLink as Link } from "ardo/runtime";
import {
  MonoAside,
  MonoAsides,
  MonoCapabilityGrid,
  type MonoCapabilityItem,
  MonoChapter,
} from "ferramenta-family/monografie";

import { dictionary, oracle, samples, spelled } from "./home-data";
import { BudgetSpecimen, ExplainSpecimen } from "./lex-specimens";
import { LexWorkbench } from "./lex-workbench";

/* The homepage's reading chapters: what a Hunspell dictionary is, the
   capabilities, the workbench and the budget every suggestion search keeps. */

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
            The LibreOffice English dictionary stores {english.stems.toLocaleString("en-US")} words
            and reaches many more through its rules. Pick a word to see how Ferrolex found it, or
            why it did not.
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
    title: "The same list, every time",
    summary:
      "The ranking has a fixed last rule for ties, so a CI run and your laptop return the same words in the same order.",
    meta: "See the ranking",
    href: "#suggestions",
  },
  {
    tag: "Compiled dictionaries",
    title: "Ship one file, checked on load",
    summary:
      "Compile the pair into a single file. If one bit has changed since, it is refused before the first lookup.",
    meta: "Flip a bit",
    href: "#artifact",
  },
  {
    tag: "Limits",
    title: "Know when a search stopped early",
    summary:
      "You set how much work a suggestion may cost. The answer says whether the search finished or hit a limit.",
    meta: "Change the budget",
    href: "#limits",
  },
  {
    tag: "Compatibility",
    title: "Compared with Hunspell itself",
    summary: `We ask Hunspell and Ferrolex about the same words and record every difference, for ${spelled(oracle.length)} languages so far.`,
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
          A misspelled variable name, a sentence with three mistakes, a dictionary file with one bit
          flipped. Every answer below is real output of Ferrolex {samples.renderedWith.ferrolex}.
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
      title="Set the budget. Know if it ran out."
      tone="steel"
      lead={
        <>
          <p>
            Finding a correction means comparing the misspelling with a lot of words. Ferrolex caps
            how many it looks at and how many letters it compares, then tells you whether the search
            finished or stopped at a limit.
          </p>
          <p>
            Here is <code>{samples.budget.word}</code> under three budgets. The smallest one stops
            before it reaches the best answer, and says that it stopped.
          </p>
        </>
      }
    >
      <BudgetSpecimen />
      <MonoAsides>
        <MonoAside label="A budget counts work, not time">
          <p>
            The same budget gives the same answer on a slow machine; it just takes longer. With
            large dictionaries such as German, one search can still take many seconds. Ask for
            suggestions when someone wants them, not on every keystroke.
          </p>
        </MonoAside>
        <MonoAside
          label="Dictionaries are untrusted input"
          links={<Link to="/reference/overview/">What the engine accepts</Link>}
        >
          <p>
            Dictionary files have size limits, and the parsers are fuzzed on every change. A rule
            that Ferrolex does not support stops a strict import instead of being skipped quietly.
          </p>
        </MonoAside>
      </MonoAsides>
    </MonoChapter>
  );
}
