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
          people have written dictionaries for languages around the world. Ferrolex is an
          independent implementation of that format and contains none of Hunspell’s code. Hunspell
          runs in our tests, as the reference we compare answers with.
        </p>
        <p>
          The dictionaries in the catalog come from the{" "}
          <a href="https://github.com/LibreOffice/dictionaries">LibreOffice dictionaries project</a>{" "}
          and belong to their authors. Each keeps its own license. Ferrolex itself is licensed under
          MIT or Apache-2.0.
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
