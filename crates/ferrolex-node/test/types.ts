// Compiled by `npm run test:types`, never executed. Consumers often compile every file
// on its own (`isolatedModules`), which does not work with every kind of declaration.

import { type NormalizationMode, SpellChecker, dictionaryCatalog } from "../index.js";

const normalization: NormalizationMode = "nfc";
const checker = new SpellChecker("ferrolex", { normalization });
const hunspell = SpellChecker.fromHunspell("en.aff", "en.dic", { normalization: "nfkc" });

// @ts-expect-error Only the documented names are accepted.
export const unknown = new SpellChecker("ferrolex", { normalization: "nfd" });

export const isComplete: boolean =
  checker.suggest("ferolex", { maxResults: 3, timeLimitMs: Infinity }).completeness === "complete";
export const isStopped: boolean = hunspell.suggest("ferolex").completeness === "timeLimitReached";
export const installed: Promise<SpellChecker> = SpellChecker.install("en_US", "cache");
export const locales: string[] = dictionaryCatalog().map(({ locale }) => locale);
