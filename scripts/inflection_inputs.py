"""Unseen invalid inflections, kept separate from spelling errors."""

import runpy
import sys
from pathlib import Path

from core_inputs import LOCALES, rows


def excluded(root, locale):
    paths = [root / filename for filename in ("observed.tsv", "pilot.candidates")]
    seen = {
        w.casefold()
        for path in paths
        for lang, x, y, *_ in rows(path)
        if lang[:2] == locale[:2]
        for w in (x, y)
    }
    for other in LOCALES:
        if other[:2] != locale[:2]:
            continue
        for path in [
            root / "core/input" / f"{other}.cases",
            *(
                root / "bench39" / f"{other}.{kind}.out"
                for kind in ("dev", "devtest", "cases")
            ),
        ]:
            seen.update(w.casefold() for row in rows(path) for w in row[:2])
    return seen


def prepare(root):
    observed = runpy.run_path(str(Path(__file__).with_name("observed-errors.py")))
    folder = root / "inflection"
    inputs = folder / "core/input"
    inputs.mkdir(parents=True)
    for name in ("all35", "bench39", "ud39", "wf39", "hunspell"):
        (folder / name).symlink_to((root / name).resolve(), target_is_directory=True)
    for locale, lang in (("de_DE", "german"), ("it_IT", "italian")):
        changes = observed["merlin"](root / "merlin.zip", lang, "G_Inflect_Inexist")
        selected = observed["extract"](
            changes, excluded(root, locale), root / "all35", locale
        )
        (inputs / f"{locale}.cases").write_text(
            "".join(f"{a}\t{b}\n" for a, b in selected)
        )
        (inputs / f"{locale}.sources").write_text("inflection\n" * len(selected))
        for kind in ("dev", "devtest"):
            (inputs / f"{locale}.{kind}").touch()


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
