import { type ReactNode, useState } from "ardo/react";
import { MonoStagePair, MonoSubBar, MonoWorkbench } from "ferramenta-family/monografie";

import { CodeLines } from "./code-lines";
import {
  byLocale,
  type Checked,
  completenessText,
  dictionary,
  type Finding,
  samples,
} from "./home-data";
import { CheckStage, Fact, SuggestionList } from "./lex-specimens";

/* The workbench: one input and one output per tab, all from
   app/data/home-samples.json. The tab ids are homepage anchors. */

const english = dictionary("en_US");
const { code, artifact } = samples;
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

const german = byLocale(samples.check, "de_DE").words.find((entry) => entry.word === "Strase");
if (!german) throw new Error("The German sample has no Strase.");
const RANKED: Checked[] = [...samples.ranked, german];

/** One misspelling and the order its suggestions come back in. */
function RankingStage() {
  const [word, setWord] = useState("recieve");
  const current = RANKED.find((entry) => entry.word === word) ?? RANKED[0];
  if (!current) throw new Error("The ranking sample is empty.");
  const isGerman = current === german;
  return (
    <div className="flx-tab">
      <MonoSubBar
        label="Misspelling"
        options={RANKED.map((entry) => ({ id: entry.word, label: entry.word }))}
        value={current.word}
        onChange={setWord}
        link={{
          href: "https://github.com/sebastian-software/ferrolex/blob/main/docs/suggestions.md",
          label: "The ranking contract",
        }}
      />
      <MonoStagePair
        leftTitle="The misspelling"
        leftMeta={isGerman ? "German" : "English"}
        leftBody={
          <>
            <p className="flx-word" lang={isGerman ? "de" : "en"}>
              <mark className="flx-miss">{current.word}</mark>
            </p>
            <ol className="flx-order">
              <li>Distance after the dictionary’s typo hints</li>
              <li>Edit distance: letters added, removed, replaced or swapped</li>
              <li>Word frequency, if your list has it</li>
              <li>Spelling, byte by byte</li>
            </ol>
          </>
        }
        rightTitle="Suggestions, in order"
        rightMeta="suggest()"
        rightBody={
          <>
            <SuggestionList suggestions={current.suggestions ?? []} />
            <p className="flx-sub">{completenessText(current.completeness)}</p>
          </>
        }
        caption={
          isGerman
            ? "Straße and Strafe are both one edit away. The German dictionary marks ss and ß as easily confused, and that hint puts Straße first."
            : "Each rule breaks the ties of the one before it, and the last one always decides. No clock, thread order or hash seed takes part, so a test that expects this list keeps passing."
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

/** What the loader says about the artifact in one of its three states. */
function LoadResult({ state }: { state: ArtifactState }) {
  if (state !== "intact") {
    return (
      <dl className="flx-facts">
        <Fact term="Result">Refused</Fact>
        <Fact term="Error">
          <code>{artifact.refused[state]}</code>
        </Fact>
        <Fact term="Dictionary">None. A damaged file never loads in part.</Fact>
      </dl>
    );
  }
  return (
    <dl className="flx-facts">
      <Fact term="Result">Loaded</Fact>
      <Fact term="Size">{bytes(artifact.bytes)}</Fact>
      <Fact term="Format">
        Version {artifact.formatVersion}, recognition rules version {artifact.semanticsVersion}
      </Fact>
      <Fact term="Answers">
        Same as the source pair for all {artifact.words.length} words tried
      </Fact>
    </dl>
  );
}

/** A dictionary pair compiled into one file, then loaded intact and damaged. */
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
          href: "https://github.com/sebastian-software/ferrolex/blob/main/docs/hunspell-runtime-cache.md#standalone-artifact",
          label: "The file and its checks",
        }}
      />
      <MonoStagePair
        leftTitle="Two source files"
        leftMeta="ferrolex compile"
        leftBody={
          <dl className="flx-facts">
            <Fact term={<code>{english.aff.name}</code>}>
              The rules, {bytes(artifact.sourceBytes.aff)}
            </Fact>
            <Fact term={<code>{english.dic.name}</code>}>
              The words, {bytes(artifact.sourceBytes.dic)}
            </Fact>
            <Fact term="Command">
              <code>ferrolex compile en_US.aff en_US.dic -o en_US.flexh</code>
            </Fact>
          </dl>
        }
        rightTitle="One file, loaded without them"
        rightMeta="en_US.flexh"
        rightBody={<LoadResult state={state} />}
        caption="The compiled file keeps the affix rules and the SHA-256 digests of its sources. Loading verifies its checksum, versions, bounds and structure before the first lookup. The license of the original dictionary still applies to it."
      />
    </div>
  );
}

const TABS: ReadonlyArray<{ id: string; label: string; meta: string; content: ReactNode }> = [
  { id: "code", label: "Code", meta: "Names → words", content: <CodeStage /> },
  { id: "example", label: "Prose", meta: "Sentence → misses", content: <CheckStage /> },
  { id: "suggestions", label: "Suggestions", meta: "Typo → order", content: <RankingStage /> },
  { id: "artifact", label: "Compiled file", meta: "Pair → artifact", content: <ArtifactStage /> },
];

export function LexWorkbench() {
  return <MonoWorkbench label="Ferrolex workbench" tabs={TABS} />;
}
