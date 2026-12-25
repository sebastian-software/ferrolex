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
import { CLOSE, closeCount, comparison, ferrolex, samples } from "../components/home-data";
import { Architecture, Dictionaries, Fit } from "../components/home-engine";
import { Finale } from "../components/home-finale";
import { Capabilities, Explainer, Limits, Workbench } from "../components/home-reading";
import { luceneVersion, rustVersion, version } from "../data/site.json";

// oxlint-disable-next-line react/only-export-components -- Ardo reads route metadata.
export const meta: ArdoMetaFunction = () => [
  { title: "Ferrolex — Pure-Rust spell checking with Hunspell dictionaries" },
  {
    name: "description",
    content:
      "A Rust spell checker that reads Hunspell dictionaries, finds typos in prose and code, and suggests corrections. The engine is a port of Apache Lucene’s and is compared with Hunspell language by language.",
  },
];
// oxlint-disable-next-line react/only-export-components -- Ardo reads the route layout.
export const handle = { layout: "bare" };

const releaseLine = version.split(".").slice(0, 2).join(".");

/* The opening figures, each from the generated homepage data and proven in its chapter. */
const figures = [
  {
    value: `${String(closeCount)} of ${String(comparison.length)}`,
    label: `dictionaries agree with Hunspell on ${String(CLOSE)}% of the tested words or more`,
    href: "#compatibility",
  },
  {
    value: String(samples.catalog.locales),
    label: "LibreOffice dictionaries in the reviewed catalog, none bundled",
    href: "#dictionaries",
  },
  {
    value: luceneVersion,
    label: "is the Apache Lucene release that the engine is ported from and tested against",
    href: "#compatibility",
  },
];

const installation = {
  label: "Installation",
  title: "Start with one word.",
  lead: (
    <>
      <p id="start">
        Install the command line, fetch the dictionary your readers write in, and check a word. That
        takes three commands and no change to your code. Before the first download, it asks whether
        you want <a href="/guide/online-services/">online services</a>.
      </p>
      <p>
        To use it from your own tool, add the <code>ferrolex</code> crate or the{" "}
        <code>@ferrolex/node</code> package instead.
      </p>
    </>
  ),
  commands: [
    {
      value: "cli",
      label: "CLI",
      command: "cargo install ferrolex-cli",
      note: `Requires Rust ${rustVersion}+. Run ferrolex --help to see the commands.`,
    },
    {
      value: "rust",
      label: "Rust",
      command: "cargo add ferrolex",
      note: `Requires Rust ${rustVersion}+.`,
    },
    {
      value: "node",
      label: "Node.js",
      command: "npm install @ferrolex/node",
      note: "Requires Node.js 22.13+. Ready-built for Linux, Windows and macOS on Apple silicon.",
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
        Ferrolex reads the Hunspell dictionaries you already have, without the Hunspell C++ library.
        Its engine comes from Apache Lucene, ported to Rust. It is alpha.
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
        kicker: `Ferrolex ${releaseLine}, ${ferrolex.status} · Rust, Node.js and CLI`,
        title: displayName(ferrolex),
        subtitle: "Spell checking with Hunspell dictionaries, in pure Rust.",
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
