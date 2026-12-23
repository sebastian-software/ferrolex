import { type ReactNode, useState } from "ardo/react";
import { MonoStagePair, MonoSubBar } from "ferramenta-family/monografie";

import {
  type BudgetRun,
  byLocale,
  capitalized,
  catalogRevision,
  type Checked,
  completenessText,
  dictionary,
  type Explained,
  LANGUAGES,
  type Locale,
  renderedWith,
  type Rule,
  samples,
  spelled,
  type Suggestion,
} from "./home-data";
import "./lex-specimens.css";

/* The homepage's specimens: every verdict, derivation and suggestion here is
   real output of the released crates, from app/data/home-samples.json. */

const count = (value: number) => value.toLocaleString("en-US");

/** One affix step in words: what the rule removes from the stem and what it adds. */
function step(rule: Rule) {
  const side = rule.kind === "prefix" ? "at the start" : "at the end";
  if (rule.strip.length === 0) return `adds ${rule.add} ${side}`;
  return `removes ${rule.strip} and adds ${rule.add} ${side}`;
}

/** A term and its value in a derivation or a list of limits. */
export function Fact({ term, children }: { term: ReactNode; children: ReactNode }) {
  return (
    <div>
      <dt>{term}</dt>
      <dd>{children}</dd>
    </div>
  );
}

/** The affix rules of a derivation, in words. */
function rulesText(rules: Rule[]) {
  if (rules.length === 0) return "None. The word is stored as written.";
  return rules.map((rule) => `The ${rule.kind} rule ${step(rule)}.`).join(" ");
}

/** How the dictionary arrived at a word, or why it found no way. */
function Derivation({ entry }: { entry: Explained }) {
  const { kind, casing } = entry;
  if (!entry.accepted || kind === undefined) {
    return (
      <dl className="flx-facts">
        <Fact term="Verdict">Not accepted</Fact>
        <Fact term="Why">No stored word, affix rule or compound accepts this spelling.</Fact>
      </dl>
    );
  }
  const fallback = casing?.candidate;
  return (
    <dl className="flx-facts">
      <Fact term="Verdict">Accepted</Fact>
      <Fact term="Stored word">
        <code>{kind.stem ?? entry.word}</code>
      </Fact>
      <Fact term="Rule">{rulesText(kind.rules ?? [])}</Fact>
      <Fact term="Capitals">
        {fallback === undefined ? (
          "Matched as written."
        ) : (
          <>
            Matched as <code>{fallback}</code>, the way Hunspell lets a capitalized word match its
            lowercase entry.
          </>
        )}
      </Fact>
    </dl>
  );
}

type ExplainedWord = { locale: Locale; entry: Explained };
const EXPLAINED: ExplainedWord[] = (
  [
    ["en_US", "rewriting"],
    ["en_US", "unhappiness"],
    ["en_US", "WALKED"],
    ["en_US", "paris"],
    ["de_DE", "Häuser"],
    ["de_DE", "Wörterbuch"],
  ] as const
).map(([locale, word]) => {
  const entry = byLocale(samples.explain, locale).words.find((item) => item.word === word);
  if (!entry) throw new Error(`The explanation sample has no ${word}.`);
  return { locale, entry };
});

/** What the reader should notice, for the two words that are turned down. */
const REJECTIONS: Partial<Record<string, string>> = {
  paris: "Paris is stored as a proper name, so the lowercase spelling is a mistake.",
  Wörterbuch: `Wörterbuch (dictionary) is a correct German compound. Ferrolex ${renderedWith} does not put German compounds together from this dictionary’s parts yet.`,
};

/** A word, explained against its dictionary: stem, affix rule and capitals. */
export function ExplainSpecimen() {
  const [word, setWord] = useState("rewriting");
  const current = EXPLAINED.find((item) => item.entry.word === word) ?? EXPLAINED[0];
  if (!current) throw new Error("The explanation sample has no words.");
  const { entry, locale } = current;
  const source = dictionary(locale);
  return (
    <div className="flx-stage">
      <MonoSubBar
        label="Word"
        options={EXPLAINED.map((item) => ({ id: item.entry.word, label: item.entry.word }))}
        value={entry.word}
        onChange={setWord}
        link={{ href: "/reference/overview/", label: "What the engine reads" }}
      />
      <MonoStagePair
        leftTitle="The word in your text"
        leftMeta={LANGUAGES[locale]}
        leftBody={
          <>
            <p className="flx-word" lang={locale.slice(0, 2)}>
              {entry.word}
            </p>
            <p className="flx-sub">
              {source.dic.name} stores {count(source.stems)} words. {REJECTIONS[entry.word]}
            </p>
          </>
        }
        rightTitle="How the dictionary answers"
        rightMeta="explain()"
        rightBody={<Derivation entry={entry} />}
        caption={
          <>
            Real output of ferrolex-hunspell {renderedWith} with the LibreOffice dictionaries at
            upstream commit {catalogRevision}. The explanation API is meant for diagnosis, not for
            every word of a document.
          </>
        }
      />
    </div>
  );
}

/** The suggestions of one word in their ranked order, each with its edit distance. */
export function SuggestionList({ suggestions }: { suggestions: Suggestion[] }) {
  return (
    <ol className="flx-suggestions">
      {suggestions.map((suggestion) => (
        <li key={suggestion.word}>
          <code>{suggestion.word}</code>
          <span>{suggestion.distance}</span>
        </li>
      ))}
    </ol>
  );
}

/** The words a tool handed over, set as the sentence they came from. */
function Sentence({ words, lang }: { words: Checked[]; lang: string }) {
  return (
    <p className="flx-sentence" lang={lang}>
      {words.map((entry, index) => (
        <span key={`${String(index)}:${entry.word}`}>
          {entry.correct ? entry.word : <mark className="flx-miss">{entry.word}</mark>}{" "}
        </span>
      ))}
    </p>
  );
}

/** Every misspelled word with the first suggestions for it. */
function Misses({ words }: { words: Checked[] }) {
  return (
    <ul className="flx-findings">
      {words
        .filter((entry) => !entry.correct)
        .map((entry) => (
          <li key={entry.word}>
            <code>{entry.word}</code>
            <SuggestionList suggestions={(entry.suggestions ?? []).slice(0, 3)} />
          </li>
        ))}
    </ul>
  );
}

const CHECK_NOTES: Record<Locale, string> = {
  en_US:
    "The closest spelling is not always the word you meant: menage comes before message, because both are one edit away and n sorts before s.",
  de_DE:
    "Häusern is accepted through the stored Haus and one suffix rule. Straße comes first because the German dictionary marks ss and ß as easily confused.",
};

/** A sentence, checked word by word, with suggestions for every miss. */
export function CheckStage() {
  const [locale, setLocale] = useState<Locale>("en_US");
  const { words } = byLocale(samples.check, locale);
  const misses = words.filter((entry) => !entry.correct).length;
  return (
    <div className="flx-tab">
      <MonoSubBar
        label="Language"
        options={[
          { id: "en_US", label: LANGUAGES.en_US },
          { id: "de_DE", label: LANGUAGES.de_DE },
        ]}
        value={locale}
        onChange={setLocale}
        link={{ href: "/guide/getting-started/", label: "Check your first word" }}
      />
      <MonoStagePair
        leftTitle={capitalized(`${spelled(words.length)} words, ${spelled(misses)} misspelled`)}
        leftMeta="contains()"
        leftBody={<Sentence words={words} lang={locale.slice(0, 2)} />}
        rightTitle="First three suggestions"
        rightMeta="suggest()"
        rightBody={<Misses words={words} />}
        caption={
          <>
            Your tool splits the sentence into words and Ferrolex checks each one. The number is the
            edit distance. {CHECK_NOTES[locale]}
          </>
        }
      />
    </div>
  );
}

const BUDGET_LABELS: Record<string, string> = {
  small: "Small budget",
  default: "Default budget",
  large: "Larger budget",
};
const LIMIT_LABELS: Array<[keyof BudgetRun["limits"], ReactNode]> = [
  ["maxCandidates", "Dictionary words it may look at"],
  ["maxEditCells", "Letter comparisons it may make"],
  ["maxEditDistance", "Most edits a suggestion may need"],
  ["maxResults", "Most suggestions it returns"],
];

function budgetRun(id: string) {
  const run = samples.budget.runs.find((entry) => entry.id === id);
  if (!run) throw new Error(`The budget sample has no ${id} run.`);
  return run;
}
const standardRun = budgetRun("default");
const largeRun = budgetRun("large");
const largerBy = largeRun.limits.maxEditCells / standardRun.limits.maxEditCells;

/** One misspelling under three work budgets: what each found, and whether it finished. */
export function BudgetSpecimen() {
  const { runs, word } = samples.budget;
  const [id, setId] = useState("default");
  const current = budgetRun(id);
  return (
    <div className="flx-stage">
      <MonoSubBar
        label="Budget"
        options={runs.map((run) => ({ id: run.id, label: BUDGET_LABELS[run.id] ?? run.id }))}
        value={current.id}
        onChange={setId}
        link={{ href: "/reference/overview/#try-it", label: "Limits on the command line" }}
      />
      <MonoStagePair
        leftTitle="The limits"
        leftMeta="SuggestConfig"
        leftBody={
          <dl className="flx-facts flx-limits">
            {LIMIT_LABELS.map(([key, label]) => (
              <Fact key={key} term={label}>
                {count(current.limits[key])}
              </Fact>
            ))}
          </dl>
        }
        rightTitle={capitalized(`${spelled(current.suggestions.length)} suggestions`)}
        rightMeta={`suggest("${word}")`}
        rightBody={
          <>
            <SuggestionList suggestions={current.suggestions} />
            <p className="flx-sub">{completenessText(current.completeness)}</p>
          </>
        }
        caption={
          <>
            Real output of ferrolex-suggest {renderedWith} with the English dictionary. The larger
            budget allows {count(largerBy)} times the letter comparisons, finishes the search and
            returns the same {spelled(standardRun.suggestions.length)} suggestions.
          </>
        }
      />
    </div>
  );
}
