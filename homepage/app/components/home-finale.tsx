import { MonoEcosystemFinale, MonoPhotograph, MonoSpread } from "ferramenta-family/monografie";
import { opening } from "ferramenta-family/photography/ferrolex";
import { WORKSHOP } from "ferramenta-family/registry";

import { ferrolex } from "./home-data";

/* The warm-paper close: Hunspell and the dictionaries' authors, the family and the workshop. */

/** The projects Ferrolex builds on, and how it relates to them. */
function Provenance() {
  return (
    <MonoSpread layout="balanced">
      <div>
        <h3>Built on open dictionaries</h3>
        <p>
          <a href="https://github.com/hunspell/hunspell">Hunspell</a> defined the format in which
          people have written dictionaries for languages around the world. The engine of Ferrolex is
          a Rust port of the implementation in{" "}
          <a href="https://lucene.apache.org/">Apache Lucene</a>, which follows Hunspell’s own. The
          credits are in the{" "}
          <a href="https://github.com/sebastian-software/ferrolex/blob/main/NOTICE">NOTICE</a> file.
        </p>
        <p>
          The dictionaries in the catalog come from{" "}
          <a href="https://github.com/sebastian-software/ferrolex-words">ferrolex-words</a> and the{" "}
          <a href="https://github.com/LibreOffice/dictionaries">LibreOffice dictionaries project</a>{" "}
          and belong to their authors. Each keeps its own license. Ferrolex itself is licensed under
          Apache-2.0.
        </p>
      </div>
      <MonoPhotograph {...opening} placement="side" />
    </MonoSpread>
  );
}

export function Finale() {
  return (
    <MonoEcosystemFinale
      product="ferrolex"
      title="Hunspell set the dictionary standard. Ferrolex reads it in Rust."
      lead={
        <p>
          {ferrolex.audience} Made by {WORKSHOP.name} in {WORKSHOP.place}.
        </p>
      }
      provenance={<Provenance />}
    />
  );
}
