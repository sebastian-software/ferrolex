"""Run the catalog experiment from a built ferrolex-words checkout."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import shutil
import subprocess

from catalog_holdout import prepare as prepare_holdout
from catalog_models import run
from catalog_office import probes
from catalog_samples import prepare


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("words", type=Path)
    parser.add_argument("output", type=Path, help="new directory for local data")
    parser.add_argument("--office", type=Path, help="optional AutoCorrect XML directory")
    parser.add_argument("--rules", type=Path, help="pinned LanguageTool files for fresh probes")
    parser.add_argument("--jobs", type=int, default=2)
    args = parser.parse_args()
    if args.rules and not args.office:
        parser.error("--rules requires --office")
    output = args.output
    output.mkdir(parents=True)
    prepare(args.words, output)
    if args.office:
        probes(output, args.office)
    if args.rules:
        prepare_holdout(output, args.office, args.rules)
    binary = Path("target/release/examples/frequency_rank")
    dictionaries = output / "dictionaries"
    dictionaries.mkdir()
    tables = args.words / "frequencies"
    inputs = sorted(output.glob("*.train"))
    if not inputs:
        parser.error("no dictionary suites")
    for path in inputs:
        for ext in ("aff", "dic"):
            name = f"{path.stem}.{ext}"
            shutil.copyfile(args.words / "dist" / path.stem / name, dictionaries / name)

    def export(path):
        env = dict(os.environ, FERROLEX_EXPORT_CANDIDATES="1", FERROLEX_WIDE_EXPORT="1")
        for key in ("FERROLEX_AUGMENT", "FERROLEX_BENCH_MODE", "FERROLEX_FILTER_SAMPLES"):
            env.pop(key, None)
        if path.suffix != ".test":
            env["FERROLEX_FILTER_SAMPLES"] = "1"
        with Path(str(path) + ".out").open("wb") as stream:
            subprocess.run([binary, dictionaries, tables, path], env=env, stdout=stream, check=True)

    inputs += sorted(output.glob("*.test")) + sorted(output.glob("*.office"))
    inputs += sorted(output.glob("*.reserve")) + sorted(output.glob("*.rules"))
    with ThreadPoolExecutor(args.jobs) as pool:
        list(pool.map(export, inputs))
    run(output)


if __name__ == "__main__":
    main()
