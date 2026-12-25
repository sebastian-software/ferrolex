import { defineArdoConfig } from "ardo/config";

export default defineArdoConfig({
  title: "Ferrolex",
  description:
    "A Rust spell checker for prose and code. It reads Hunspell dictionaries and suggests corrections, with an engine ported from Apache Lucene.",
  base: "/",
  siteUrl: "https://ferrolex.dev",
  icons: false,
  markdown: { headingAttributes: true },
  linkCheck: { level: "error" },
});
