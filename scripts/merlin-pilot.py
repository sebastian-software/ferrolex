"""Extract unseen single-word Italian and Czech corrections from MERLIN v1.2."""
import argparse
from pathlib import Path
import runpy

observed = runpy.run_path(str(Path(__file__).with_name("observed-errors.py")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("dictionaries", type=Path)
    parser.add_argument("words", type=Path)
    args = parser.parse_args()
    samples = []
    for locale, language in [("it_IT", "italian"), ("cs_CZ", "czech")]:
        tests = args.words / "languages" / locale / "tests" / "typos.tsv"
        excluded = {word.casefold() for line in tests.read_text(encoding="utf-8").splitlines()
                    if not line.startswith("#") for word in line.split("\t")}
        rows = observed["merlin"](args.archive, language)
        eligible = observed["extract"](rows, excluded, args.dictionaries, locale)
        samples.extend(f"{locale}\t{a}\t{b}\n" for a, b in eligible)
    Path("target/pilot.tsv").write_text(
        "# Wisniewski et al., MERLIN v1.2 https://hdl.handle.net/20.500.12124/59\n"
        "# Adapted error pairs, CC BY-SA 4.0 https://creativecommons.org/licenses/by-sa/4.0/\n"
        + "".join(samples), encoding="utf-8")


if __name__ == "__main__":
    main()
