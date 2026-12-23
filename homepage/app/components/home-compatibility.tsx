import { useState } from "ardo/react";
import { ArdoLink as Link } from "ardo/runtime";
import {
  MonoChapter,
  MonoCredit,
  monoGhostButton,
  MonoProofs,
  MonoTable,
  MonoWide,
} from "ferramenta-family/monografie";

import { version } from "../data/site.json";
import { Dialog } from "./dialog";
import { compatibility, matching, oracle, spelled } from "./home-data";

/* The compatibility chapter: Ferrolex and Hunspell on the same words, how
   that comparison is made, and the import status of every tested locale. */

const { locales } = compatibility;
const ready = locales.filter((entry) => entry.state === "ready").length;
const STATE_LABELS: Record<string, string> = {
  ready: "Ready",
  progress: "In progress",
  blocked: "Blocked",
};
/** "Dutch (Netherlands)" as "Dutch": the table names languages, not regions. */
const language = (name: string) => name.replace(/ \(.*\)$/, "");
const sizes = oracle.map((entry) => entry.corpus);
const sample = `${String(Math.min(...sizes))} to ${String(Math.max(...sizes))}`;
/* Full agreement first, then the closest. */
const ranked = [...oracle].sort((a, b) => b.agreements / b.corpus - a.agreements / a.corpus);

/** The recorded answers of both engines, language by language. */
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
                  <i style={{ width: `${String((100 * entry.agreements) / entry.corpus)}%` }} />
                </span>
                <b>{`${String(entry.agreements)} / ${String(entry.corpus)}`}</b>
              </div>
            </td>
          </tr>
        ))}
      </tbody>
    </MonoTable>
  );
}

/** How the comparison with Hunspell is made, and what it leaves out. */
function Method() {
  return (
    <div className="flx-method">
      <h4>Same dictionary, same words</h4>
      <p>
        A test installs one dictionary at a fixed upstream version and asks both programs whether
        each word is spelled correctly. Hunspell runs as a separate command-line program. It is not
        part of Ferrolex.
      </p>
      <h4>Which words</h4>
      <p>
        The first 128 stored words made up only of letters, in sorted order, plus a few forms chosen
        for each language and some deliberate misspellings. That makes {sample} words for each
        dictionary: enough to catch a changed rule, far too few to describe a whole language.
      </p>
      <h4>What happens when an answer changes</h4>
      <p>
        The result of every word is part of a reviewed baseline. The comparison runs every week and
        before each release, and any change fails it, even when the totals stay the same.
      </p>
      <h4>What it does not cover</h4>
      <p>
        Suggestions. The two programs rank them differently by design, so only the verdict on each
        word is compared.
      </p>
    </div>
  );
}

/** Every locale of the import tests with its status, from the README's generated block. */
function LocaleStatus() {
  return (
    <>
      <MonoProofs
        className="flx-locales"
        items={locales.map((entry) => ({
          label: (
            <>
              {entry.name} <code>{entry.locale}</code>
            </>
          ),
          value: STATE_LABELS[entry.state] ?? entry.status,
        }))}
      />
      <MonoCredit>
        Ready means that the exact dictionary imports strictly and passes its reviewed word checks.
        That is a narrower test than the comparison with Hunspell.{" "}
        <Link to="/evidence/compatibility/">Every source and its known limits</Link>
      </MonoCredit>
    </>
  );
}

/** The two dialogs behind the table, and the buttons that open them. */
function Details() {
  const [dialog, setDialog] = useState<"locales" | "method" | null>(null);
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
            setDialog("locales");
          }}
        >
          {ready} of {locales.length} tested locales are ready
        </button>
      </div>
      <Dialog
        open={dialog === "method"}
        title="How we compare with Hunspell"
        subtitle="Recorded in the repository and checked before every release."
        onClose={close}
      >
        <Method />
      </Dialog>
      <Dialog
        open={dialog === "locales"}
        title="Dictionary import, locale by locale"
        subtitle={`Ferrolex ${version} with the pinned LibreOffice dictionaries.`}
        onClose={close}
      >
        <LocaleStatus />
      </Dialog>
    </>
  );
}

export function Compatibility() {
  return (
    <MonoChapter
      id="compatibility"
      label="Compatibility"
      title="Checked against Hunspell, word by word."
      lead={
        <>
          <p>
            A different engine is only useful if it reads your dictionary the way Hunspell does. So
            we ask both the same questions. For {spelled(matching)} of the {spelled(oracle.length)}{" "}
            dictionaries compared so far, the answers match on every tested word.
          </p>
          <p>
            Dutch does not get there: its sample includes forms that Ferrolex does not handle yet.
            And every sample is small, {sample} words, so a full row is a good sign, not a promise.
            German has a full row, yet Ferrolex {version} does not recognize every compound;
            Wörterbuch is one it misses.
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
