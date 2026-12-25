import { type ReactNode, useState } from "ardo/react";
import { MonoStagePair, MonoSubBar } from "ferramenta-family/monografie";

import {
  type Affix,
  byLocale,
  capitalized,
  catalogRevision,
  type Checked,
  completenessText,
  dictionary,
  type Explained,
  LANGUAGES,
  type LimitedRun,
  type Locale,
  type Part,
  samples,
  spelled,
} from "./home-data";
import "./lex-specimens.css";

/* The homepage's specimens: every verdict, derivation and suggestion here is
   real output of the engine, from app/data/home-samples.json. */

const count = (value: number) => value.toLocaleString("en-US");

/** One affix in words: what the rule removes from the entry and what it adds. */
function step({ kind, strip, add }: Affix) {
  const side = kind === "prefix" ? "at the start" : "at the end";
  if (strip.length === 0) return `adds ${add} ${side}`;
  return `removes ${strip} and adds ${add} ${side}`;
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

/** The affix rules of a word, in words. A rule can also change nothing but the word's use. */
function rulesText(parts: Part[]) {
  const steps = parts
    .flatMap((part) => part.affixes)
    .filter((affix) => affix.strip !== affix.add)
    .map((affix) => `The ${affix.kind} rule ${step(affix)}.`);
  return steps.length === 0 ? "None. The word is stored as written." : steps.join(" ");
}

/** How the dictionary arrived at a word, or why it found no way. */
function Derivation({ entry }: { entry: Explained }) {
  const { parts = [], compound } = entry;
  const [first] = parts;
  if (!entry.accepted || first === undefined) {
    return (
      <dl className="flx-facts">
        <Fact term="Verdict">Not accepted</Fact>
        <Fact term="Why">No stored word, affix rule or compound accepts this spelling.</Fact>
      </dl>
    );
  }
  return (
    <dl className="flx-facts">
      <Fact term="Verdict">Accepted</Fact>
      <Fact term={compound ? "Stored words" : "Stored word"}>
        <code>{parts.map((part) => part.stem).join(" + ")}</code>
      </Fact>
      <Fact term="Rule">
        {compound ? "The dictionary allows these words to be joined." : rulesText(parts)}
      </Fact>
      <Fact term="Capitals">
        {compound || first.word === entry.word ? (
          "Matched as written."
        ) : (
          <>
            Matched as <code>{first.word}</code>. A word in capitals may stand for its lowercase
            entry.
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

/** What the reader should notice, for the words that need it. */
const NOTES: Partial<Record<string, string>> = {
  paris: "Paris is stored as a proper name, so the lowercase spelling is a mistake.",
  Wörterbuch: "Wörterbuch (dictionary) is not one of them. It is made of two that are.",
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
              {source.dic} has {count(source.entries)} entries. {NOTES[entry.word]}
            </p>
          </>
        }
        rightTitle="How the dictionary answers"
        rightMeta="explain()"
        rightBody={<Derivation entry={entry} />}
        caption={
          <>
            Real output with the LibreOffice dictionaries at upstream commit {catalogRevision}. Use{" "}
            <code>explain()</code> to understand a single answer. For the words of a document,{" "}
            <code>contains()</code> is faster.
          </>
        }
      />
    </div>
  );
}

/** The suggestions for one word, the best first. */
export function SuggestionList({ suggestions }: { suggestions: string[] }) {
  return (
    <ol className="flx-suggestions">
      {suggestions.map((suggestion) => (
        <li key={suggestion}>
          <code>{suggestion}</code>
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
  en_US: "The best suggestion comes first, but only you know which word was meant.",
  de_DE:
    "Häusern is accepted through the stored Haus and one suffix rule. For Strase, Strafe and Straße are equally close; which one was meant depends on the sentence.",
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
            Your tool splits the sentence into words and Ferrolex checks each one.{" "}
            {CHECK_NOTES[locale]}
          </>
        }
      />
    </div>
  );
}

const LIMIT_LABELS: Record<string, string> = {
  short: "Very short",
  default: "Default",
  off: "No limit",
};
const limitText = (run: LimitedRun) =>
  run.milliseconds === null ? "None" : `${count(run.milliseconds)} ms`;

/** One misspelling under three time limits: what each found, and whether it finished. */
export function LimitSpecimen() {
  const { runs, word } = samples.limited;
  const [id, setId] = useState("default");
  const current = runs.find((run) => run.id === id) ?? runs[0];
  if (!current) throw new Error("The time-limit sample has no runs.");
  return (
    <div className="flx-stage">
      <MonoSubBar
        label="Time limit"
        options={runs.map((run) => ({ id: run.id, label: LIMIT_LABELS[run.id] ?? run.id }))}
        value={current.id}
        onChange={setId}
        link={{
          href: "https://github.com/sebastian-software/ferrolex/blob/main/docs/suggestions.md#time-limit",
          label: "How the limit works",
        }}
      />
      <MonoStagePair
        leftTitle="The search"
        leftMeta="SuggestOptions"
        leftBody={
          <dl className="flx-facts flx-limits">
            <Fact term="Time limit">{limitText(current)}</Fact>
            <Fact term="Finished">{current.complete ? "Yes" : "No"}</Fact>
          </dl>
        }
        rightTitle={capitalized(
          `${spelled(current.suggestions.length)} suggestion${current.suggestions.length === 1 ? "" : "s"}`,
        )}
        rightMeta={`suggest("${word}")`}
        rightBody={
          <>
            <SuggestionList suggestions={current.suggestions} />
            <p className="flx-sub">{completenessText(current.complete)}</p>
          </>
        }
        caption="Real output with the German dictionary. The first steps of the search, such as swapping neighboring letters, find most corrections. The comparison with the whole dictionary comes later."
      />
    </div>
  );
}
