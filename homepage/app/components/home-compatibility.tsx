import { useState } from "ardo/react";
import { ArdoLink as Link } from "ardo/runtime";
import {
  MonoChapter,
  MonoCredit,
  monoGhostButton,
  MonoModal,
  MonoTable,
  MonoWide,
} from "ferramenta-family/monografie";

import { luceneVersion } from "../data/site.json";
import { agreement, CLOSE, closeCount, comparison } from "./home-data";

/* The compatibility chapter: Ferrolex and Hunspell on the same words, how
   that comparison is made, and where the two are known to differ. */

/** "Dutch (Netherlands)" as "Dutch", unless the catalog has two of that language. */
function language(name: string) {
  const short = name.replace(/ \(.*\)$/, "");
  return comparison.filter((entry) => entry.name.startsWith(short)).length > 1 ? name : short;
}
const count = (value: number) => value.toLocaleString("en-US");
/** Rounds down, so that only full agreement reads as 100%. */
const percent = (value: number) =>
  value === 100 ? "100%" : `${(Math.floor(value * 100) / 100).toFixed(2)}%`;
const sizes = comparison.map((entry) => entry.words);
const sample = `${count(Math.min(...sizes))} to ${count(Math.max(...sizes))}`;
/* Full agreement first, then the closest. */
const ranked = [...comparison].sort(
  (a, b) => agreement(b) - agreement(a) || a.name.localeCompare(b.name, "en-US"),
);

/** The answers of both programs, language by language. */
function AgreementTable() {
  return (
    <MonoTable
      className="mono-coverage"
      caption="Words on which Ferrolex and Hunspell give the same answer"
    >
      <thead>
        <tr>
          <th scope="col">Dictionary</th>
          <th scope="col">Same answer</th>
        </tr>
      </thead>
      <tbody>
        {ranked.map((entry) => (
          <tr key={entry.locale}>
            <th scope="row">
              {language(entry.name)}
              <small>{entry.locale}</small>
            </th>
            <td>
              <div className="mono-score">
                <span aria-hidden="true">
                  <i style={{ width: percent(agreement(entry)) }} />
                </span>
                <b>{percent(agreement(entry))}</b>
              </div>
            </td>
          </tr>
        ))}
      </tbody>
    </MonoTable>
  );
}

/** How the engine is tested against Lucene and compared with Hunspell. */
function Method() {
  return (
    <div className="flx-method">
      <h4>Against Lucene</h4>
      <p>
        We turn off extended ranking for this test. Both engines must agree on every verdict and
        return the same suggestions in the same order. One difference fails the test. This runs for
        every change to the engine, and for all dictionaries before a release.
      </p>
      <h4>Against Hunspell</h4>
      <p>
        The same words also go to Hunspell, and the table shows how often it agrees. For each
        language, these are {sample} words: entries of the dictionary, their inflected forms, joined
        words and generated misspellings.
      </p>
      <h4>What the numbers do not say</h4>
      <p>
        Ordinary text is made of other words than this sample. The table also counts verdicts only.
        Suggestions differ more often, because both programs search in slightly different ways.
      </p>
    </div>
  );
}

/** The languages in which the answers are known to differ. */
function Differences() {
  return (
    <>
      <div className="flx-method">
        <h4>Hungarian</h4>
        <p>
          The dictionary marks its words in a way that Lucene reads differently from Hunspell. As a
          result, Ferrolex accepts some wrong compounds.
        </p>
        <h4>French</h4>
        <p>Some names after a shortened article are rejected, for example d’Osh.</p>
        <h4>Dutch</h4>
        <p>Some compounds are accepted that Hunspell rejects.</p>
        <h4>Suggestions</h4>
        <p>
          In languages with rich inflection, such as Hungarian and Arabic, the first suggestion is
          another one for about every fourth misspelling.
        </p>
      </div>
      <MonoCredit>
        <Link to="/evidence/compatibility/">All numbers and known problems</Link>
      </MonoCredit>
    </>
  );
}

/** The two dialogs behind the table, and the buttons that open them. */
function Details() {
  const [dialog, setDialog] = useState<"differences" | "method" | null>(null);
  const close = () => {
    setDialog(null);
  };
  return (
    <>
      <div className="flx-stage-actions">
        <button
          type="button"
          className={monoGhostButton}
          aria-haspopup="dialog"
          onClick={() => {
            setDialog("method");
          }}
        >
          How we compare
        </button>
        <button
          type="button"
          className={monoGhostButton}
          aria-haspopup="dialog"
          onClick={() => {
            setDialog("differences");
          }}
        >
          Known differences
        </button>
      </div>
      <MonoModal
        open={dialog === "method"}
        title="How we compare"
        subtitle={`With Apache Lucene ${luceneVersion} and with Hunspell.`}
        onClose={close}
      >
        <Method />
      </MonoModal>
      <MonoModal
        open={dialog === "differences"}
        title="Known differences from Hunspell"
        subtitle="We plan to work on these next."
        onClose={close}
      >
        <Differences />
      </MonoModal>
    </>
  );
}

export function Compatibility() {
  return (
    <MonoChapter
      id="compatibility"
      label="Compatibility"
      title="Ported from Lucene, compared with Hunspell."
      lead={
        <>
          <p>
            The engine of Ferrolex is a Rust port of the one in{" "}
            <a href="https://lucene.apache.org/">Apache Lucene</a>, which has read Hunspell
            dictionaries for many years. We test spelling against Lucene with every change. By
            default, Ferrolex searches further and ranks suggestions differently.
          </p>
          <p>
            Lucene and Hunspell are not identical, so we measure that difference, too. For{" "}
            {closeCount} of the {comparison.length} dictionaries in our catalog, Ferrolex agrees
            with Hunspell on at least {CLOSE}% of the tested words. Hungarian is the exception.
          </p>
        </>
      }
    >
      <MonoWide>
        <AgreementTable />
        <Details />
      </MonoWide>
    </MonoChapter>
  );
}
