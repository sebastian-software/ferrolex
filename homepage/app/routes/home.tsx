// cspell:ignore recieve -- The misspelling the first check finds.
import type { ArdoMetaFunction } from "ardo/runtime";

import {
  MonoActions,
  MonoHeroInstall,
  MonoProductPage,
  type MonoProductPageProps,
} from "ferramenta-family/monografie";
import { opening } from "ferramenta-family/photography/ferrolex";
import { displayName } from "ferramenta-family/registry";

import { Compatibility } from "../components/home-compatibility";
import { capitalized, ferrolex, matching, oracle, samples, spelled } from "../components/home-data";
import { Architecture, Dictionaries, Fit } from "../components/home-engine";
import { Finale } from "../components/home-finale";
import { Capabilities, Explainer, Limits, Workbench } from "../components/home-reading";
import { rustVersion, version } from "../data/site.json";

// oxlint-disable-next-line react/only-export-components -- Ardo reads route metadata.
export const meta: ArdoMetaFunction = () => [
  { title: "Ferrolex — Pure-Rust spell checking with Hunspell dictionaries" },
  {
    name: "description",
    content:
      "A Rust spell checker that reads Hunspell dictionaries, finds typos in prose and code, and returns the same suggestions on every run. Alpha, with compatibility measured language by language.",
  },
];
// oxlint-disable-next-line react/only-export-components -- Ardo reads the route layout.
export const handle = { layout: "bare" };

const releaseLine = version.split(".").slice(0, 2).join(".");

/* The opening figures, each from the generated homepage data and proven in its chapter. */
const figures = [
  {
    value: `${String(matching)} of ${String(oracle.length)}`,
    label: "dictionaries match Hunspell on every tested word",
    href: "#compatibility",
  },
  {
    value: String(samples.catalog.locales),
    label: "LibreOffice dictionaries in the reviewed catalog, none bundled",
    href: "#dictionaries",
  },
  {
    value: "1 file",
    label: "for a compiled dictionary, verified before the first lookup",
    href: "#artifact",
  },
];

const REPOSITORY = "https://github.com/sebastian-software/ferrolex";
const installation = {
  label: "Installation",
  title: "Start with one word.",
  lead: (
    <>
      <p id="start">
        Install the command line, fetch the dictionary your readers write in, and check a word. That
        takes three commands and no change to your code.
      </p>
      <p>
        Ferrolex is not on crates.io yet, so Cargo builds it from the main branch on GitHub. To use
        it from your own tool, add the <code>ferrolex</code> crate the same way.
      </p>
    </>
  ),
  commands: [
    {
      value: "cli",
      label: "CLI",
      command: `cargo install --locked --git ${REPOSITORY} ferrolex-cli`,
      note: `Requires Rust ${rustVersion}+. Run ferrolex --help to see the commands.`,
    },
    {
      value: "rust",
      label: "Rust",
      command: `cargo add --git ${REPOSITORY} ferrolex`,
      note: `Requires Rust ${rustVersion}+.`,
    },
  ],
  after: (
    <ol className="flx-steps">
      <li>
        <span>Fetch the English dictionary</span>
        <code>ferrolex dictionary install en_US --cache dictionaries</code>
      </li>
      <li>
        <span>Check a word</span>
        <code>ferrolex check --hunspell dictionaries/en_US/en_US.aff recieve</code>
      </li>
    </ol>
  ),
} satisfies MonoProductPageProps["install"];

function Pitch() {
  return (
    <>
      <p>
        Ferrolex reads the Hunspell dictionaries you already have, without the Hunspell C++ library.{" "}
        {capitalized(spelled(matching))} of {spelled(oracle.length)} languages matched Hunspell on
        every word we tested. It is alpha.
      </p>
      <MonoHeroInstall
        commands={installation.commands.map(({ value, label, command }) => ({
          id: value,
          label,
          command,
        }))}
      />
    </>
  );
}

export default function HomePage() {
  return (
    <MonoProductPage
      hero={{
        product: "ferrolex",
        photo: opening,
        figures,
        instrumentLabel: opening.alt,
        kicker: `Ferrolex ${releaseLine}, ${ferrolex.status} · Rust and CLI`,
        title: displayName(ferrolex),
        subtitle: "Pure-Rust spell checking. Same answers, every run.",
        pitch: <Pitch />,
      }}
      guide="/guide/getting-started/"
      install={installation}
      finale={<Finale />}
      links={
        <MonoActions>
          <a href="/guide/getting-started/">Start with Rust</a>
          <a href="/reference/overview/">Engine and CLI</a>
          <a href="/changelog/">Changelog</a>
          <a href={ferrolex.repo}>GitHub&nbsp;↗</a>
        </MonoActions>
      }
    >
      <Explainer />
      <Capabilities />
      <Compatibility />
      <Workbench />
      <Limits />
      <Architecture />
      <Dictionaries />
      <Fit />
    </MonoProductPage>
  );
}
