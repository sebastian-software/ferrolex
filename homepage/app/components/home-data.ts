import { family } from "ferramenta-family/registry";

import comparison from "../data/comparison.json";
import homeSamples from "../data/home-samples.json";

/* Everything the homepage shows is generated, never edited by hand: the
   specimens in app/data/home-samples.json (scripts/render-home-samples.mjs,
   real output of the engine), the comparison with Hunspell in
   app/data/comparison.json (scripts/write-site-data.mjs, from the table in
   docs/compatibility.md at build time), the highlighted sources in
   app/data/home-code.json. */
export type Affix = { kind: string; strip: string; add: string };
export type Part = { word: string; stem: string; affixes: Affix[] };
export type Explained = {
  word: string;
  accepted: boolean;
  compound?: boolean;
  parts?: Part[];
  reason?: string;
};
export type Checked = {
  word: string;
  correct: boolean;
  suggestions?: string[];
  complete?: boolean;
};
export type LimitedRun = {
  id: string;
  milliseconds: null | number;
  complete: boolean;
  suggestions: string[];
};
export type Finding = {
  word: string;
  line: number;
  token: string;
  identifier: boolean;
  segments: string[];
  suggestion: string;
};
type SourceFile = { name: string; text: string; findings: Finding[] };
type HomeSamples = {
  catalog: { locales: number; revision: string };
  dictionaries: Array<{
    locale: string;
    license: string;
    aff: string;
    dic: string;
    entries: number;
  }>;
  explain: Array<{ locale: string; words: Explained[] }>;
  check: Array<{ locale: string; words: Checked[] }>;
  suggest: Array<{ locale: string; words: Checked[] }>;
  limited: { locale: string; word: string; runs: LimitedRun[] };
  code: { projectWords: string[]; files: SourceFile[] };
  compiled: {
    words: string[];
    sourceBytes: number;
    bytes: number;
    refused: { changed: string; cut: string };
  };
};

/** The generated file, read through the shape the specimens rely on. */
export const samples: HomeSamples = homeSamples;

/** The comparison with Hunspell, one entry for each dictionary of the catalog. */
export { comparison };

/** The share of the tested words on which both programs agree, in percent. */
export const agreement = (entry: { words: number; different: number }) =>
  100 * (1 - entry.different / entry.words);

/** The agreement that most languages reach, and how many do. */
export const CLOSE = 99.9;
export const closeCount = comparison.filter((entry) => agreement(entry) >= CLOSE).length;

/** The upstream LibreOffice commit every catalog source is pinned to. */
export const catalogRevision = samples.catalog.revision.slice(0, 7);

const member = family.find((entry) => entry.name === "ferrolex");
if (!member) throw new Error("Ferrolex is missing from the family registry.");
export const ferrolex = member;

export type Locale = "de_DE" | "en_US";

/** The locale's sample, by the order the samples program wrote them. */
export function byLocale<T extends { locale: string }>(list: T[], locale: Locale): T {
  const found = list.find((entry) => entry.locale === locale);
  if (!found) throw new Error(`The homepage samples have no ${locale} entry.`);
  return found;
}

/** The dictionary a locale's specimens were checked against. */
export const dictionary = (locale: Locale) => byLocale(samples.dictionaries, locale);

export const LANGUAGES: Record<Locale, string> = {
  en_US: "English",
  de_DE: "German",
};

const NUMBERS = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
/** Small counts in words, as the reading text writes them. */
export const spelled = (count: number) => NUMBERS[count] ?? count.toLocaleString("en-US");

/** The first letter in upper case, for a label that starts with a count. */
export const capitalized = (text: string) => `${text.charAt(0).toUpperCase()}${text.slice(1)}`;

/** Whether a suggestion search finished, in words. */
export const completenessText = (complete: boolean | undefined) =>
  complete
    ? "Complete: the search has finished."
    : "Stopped at the time limit; this is what was found until then.";
