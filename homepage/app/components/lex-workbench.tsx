import { type ReactNode, useState } from "ardo/react";
import { MonoStagePair, MonoSubBar, MonoWorkbench } from "ferramenta-family/monografie";

import { CodeLines } from "./code-lines";
import {
  byLocale,
  type Checked,
  completenessText,
  type Finding,
  LANGUAGES,
  type Locale,
  samples,
  spelled,
} from "./home-data";
import { CheckStage, Fact, SuggestionList } from "./lex-specimens";

/* The workbench: one input and one output per tab, all from
   app/data/home-samples.json. The tab ids are homepage anchors. */

const { code, compiled } = samples;
const bytes = (value: number) => `${value.toLocaleString("en-US")} bytes`;

/** What is wrong in a file and the edit that repairs the whole token. */
function CodeFindings({ findings }: { findings: Finding[] }) {
  return (
    <ul className="flx-findings">
      {findings.map((finding) => (
        <li key={finding.token}>
          <code>{finding.word}</code>
          <p className="flx-edit">
            <code>{finding.suggestion}</code>
          </p>
          <p className="flx-sub">
            Line {finding.line}.{" "}
            {finding.identifier
              ? `Checked as ${finding.segments.join(" · ")}.`
              : "A word in the comment."}
          </p>
        </li>
      ))}
    </ul>
  );
}

const PROJECT_WORDS = `${code.projectWords.slice(0, -1).join(", ")} and ${code.projectWords.at(-1) ?? ""}`;
const CODE_NOTES: Record<string, string> = {
  "provider.ts": "The callback address is skipped, misspelled domain and all.",
  "retry.rs": "The checksum’s value is skipped, because it looks like a hash.",
  "settings.py": "The email address is skipped, misspelled domain and all.",
};

/** Source files through the generic analyzer: identifiers split into words. */
function CodeStage() {
  const [name, setName] = useState("provider.ts");
  const file = code.files.find((entry) => entry.name === name) ?? code.files[0];
  if (!file) throw new Error("The code sample has no files.");
  return (
    <div className="flx-tab">
      <MonoSubBar
        label="File"
        options={code.files.map((entry) => ({ id: entry.name, label: entry.name }))}
        value={file.name}
        onChange={setName}
        link={{ href: "/evidence/product-boundary/", label: "Why it has no parsers" }}
      />
      <MonoStagePair
        leftTitle="Source file"
        leftMeta={file.name}
        leftBody={<CodeLines file={file.name} />}
        rightTitle="Typos and corrected names"
        rightMeta="analyze"
        rightBody={<CodeFindings findings={file.findings} />}
        caption={
          <>
            Names are split at capitals, underscores and digits. {CODE_NOTES[file.name]} Ferrolex
            sees words and names here, never syntax, so every file type gets the same check. The
            words {PROJECT_WORDS} come from a project word list.
          </>
        }
      />
    </div>
  );
}

type Misspelling = { locale: Locale; entry: Checked };
const MISSPELLED: Misspelling[] = (["en_US", "de_DE"] as const).flatMap((locale) =>
  byLocale(samples.suggest, locale).words.map((entry) => ({ locale, entry })),
);
/** What the reader should notice, for the words that need it. */
const SUGGESTION_NOTES: Partial<Record<string, string>> = {
  Haustürschlüsel:
    "No entry of the dictionary is Haustürschlüssel (front door key). Ferrolex corrects one letter and recognizes a compound of three words.",
  Strase:
    "One letter is missing or wrong. The dictionary has several words that are this close, so the list is longer.",
};

/** One misspelling and what the search suggests for it. */
function SuggestionStage() {
  const [word, setWord] = useState("recieve");
  const current = MISSPELLED.find((item) => item.entry.word === word) ?? MISSPELLED[0];
  if (!current) throw new Error("The suggestion sample is empty.");
  const { entry, locale } = current;
  return (
    <div className="flx-tab">
      <MonoSubBar
        label="Misspelling"
        options={MISSPELLED.map((item) => ({ id: item.entry.word, label: item.entry.word }))}
        value={entry.word}
        onChange={setWord}
        link={{
          href: "https://github.com/sebastian-software/ferrolex/blob/main/docs/suggestions.md",
          label: "How suggestions work",
        }}
      />
      <MonoStagePair
        leftTitle="The misspelling"
        leftMeta={LANGUAGES[locale]}
        leftBody={
          <>
            <p className="flx-word" lang={locale.slice(0, 2)}>
              <mark className="flx-miss">{entry.word}</mark>
            </p>
            <ol className="flx-order">
              <li>Letters that people confuse, as the dictionary lists them</li>
              <li>Swapped, missing, extra and neighboring letters</li>
              <li>Similar words from the whole dictionary, with their inflected forms</li>
            </ol>
          </>
        }
        rightTitle="Suggestions, the best first"
        rightMeta="suggest()"
        rightBody={
          <>
            <SuggestionList suggestions={entry.suggestions ?? []} />
            <p className="flx-sub">{completenessText(entry.complete)}</p>
          </>
        }
        caption={
          SUGGESTION_NOTES[entry.word] ??
          "The search goes through these steps in order. It compares the whole dictionary only if the first steps found nothing convincing."
        }
      />
    </div>
  );
}

type ArtifactState = "changed" | "cut" | "intact";
const ARTIFACT_STATES: Array<{ id: ArtifactState; label: string }> = [
  { id: "intact", label: "As compiled" },
  { id: "changed", label: "One bit flipped" },
  { id: "cut", label: "Cut short" },
];

/** What the loader says about the file in one of its three states. */
function LoadResult({ state }: { state: ArtifactState }) {
  if (state !== "intact") {
    return (
      <dl className="flx-facts">
        <Fact term="Result">Refused</Fact>
        <Fact term="Error">
          <code>{compiled.refused[state]}</code>
        </Fact>
        <Fact term="Dictionary">None. A damaged file never loads in part.</Fact>
      </dl>
    );
  }
  return (
    <dl className="flx-facts">
      <Fact term="Result">Loaded</Fact>
      <Fact term="Size">{bytes(compiled.bytes)}</Fact>
      <Fact term="Answers">Accepts all {spelled(compiled.words.length)} words</Fact>
    </dl>
  );
}

/** A word list compiled into one file, then loaded intact and damaged. */
function ArtifactStage() {
  const [state, setState] = useState<ArtifactState>("intact");
  return (
    <div className="flx-tab">
      <MonoSubBar
        label="Compiled file"
        options={ARTIFACT_STATES}
        value={state}
        onChange={setState}
        link={{
          href: "https://github.com/sebastian-software/ferrolex/blob/main/docs/binary-format.md",
          label: "The file and its checks",
        }}
      />
      <MonoStagePair
        leftTitle="A word list"
        leftMeta="words.txt"
        leftBody={
          <dl className="flx-facts">
            <Fact term="Words">
              <code>{compiled.words.join(", ")}</code>
            </Fact>
            <Fact term="Size">{bytes(compiled.sourceBytes)}</Fact>
            <Fact term="Command">
              <code>ferrolex compile --dictionary words.txt -o words.flexdic</code>
            </Fact>
          </dl>
        }
        rightTitle="One compiled file"
        rightMeta="words.flexdic"
        rightBody={<LoadResult state={state} />}
        caption="Loading verifies the checksum and the structure before the first lookup. A damaged file is refused as a whole. Hunspell dictionaries do not need this step; Ferrolex loads their two files directly."
      />
    </div>
  );
}

const TABS: ReadonlyArray<{ id: string; label: string; meta: string; content: ReactNode }> = [
  { id: "code", label: "Code", meta: "Names → words", content: <CodeStage /> },
  { id: "example", label: "Prose", meta: "Sentence → misses", content: <CheckStage /> },
  {
    id: "suggestions",
    label: "Suggestions",
    meta: "Typo → corrections",
    content: <SuggestionStage />,
  },
  { id: "artifact", label: "Compiled file", meta: "Words → one file", content: <ArtifactStage /> },
];

export function LexWorkbench() {
  return <MonoWorkbench label="Ferrolex workbench" tabs={TABS} />;
}
