import { highlightCode } from "ardo/vite";
import { foundryTheme } from "ferramenta-family/syntax";

import samples from "../app/data/home-samples.json" with { type: "json" };

const LANGUAGES = { ts: "typescript", rs: "rust", py: "python" };

/** Marks a word in one line's markup, where it must stand inside a single token. */
function marked(line, word, file) {
  const parts = line.split(word);
  if (parts.length !== 2) throw new Error(`${file}: "${word}" is not one piece of its line.`);
  return parts.join(`<mark class="flx-miss">${word}</mark>`);
}

/** The code tab's files, highlighted for the Foundry surface, with each finding marked in place. */
export async function highlightSources() {
  const rendered = {};
  for (const { name, text, findings } of samples.code.files) {
    const language = LANGUAGES[name.split(".").at(-1)];
    const html = await highlightCode(text, language, { theme: foundryTheme });
    const lines = html.split("<code>")[1]?.split("</code>")[0]?.split("\n") ?? [];
    if (lines.length !== text.split("\n").length || !html.includes("color:")) {
      throw new Error(`${name} was not highlighted line by line.`);
    }
    for (const { word, line } of findings) lines[line - 1] = marked(lines[line - 1], word, name);
    rendered[name] = lines;
  }
  return rendered;
}
