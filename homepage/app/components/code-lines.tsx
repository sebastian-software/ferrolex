import homeCode from "../data/home-code.json";

const sources: Partial<Record<string, string[]>> = homeCode;

/** Only the build's own markup reaches the HTML sink, highlighted from fixed samples. */
function CodeLine({ html }: { html: string }) {
  // oxlint-disable-next-line react/no-danger -- Written by scripts/highlight-sources.mjs from fixed build inputs.
  return <code dangerouslySetInnerHTML={{ __html: html }} />;
}

/** A sample source file, numbered line by line, with the analyzer's findings underlined. */
export function CodeLines({ file }: { file: string }) {
  const lines = sources[file];
  if (!lines) throw new Error(`Missing highlighted source ${file}.`);
  return (
    <ol className="flx-code">
      {lines.map((line, index) => (
        <li key={`${String(index)}:${line}`}>
          <CodeLine html={line} />
        </li>
      ))}
    </ol>
  );
}
