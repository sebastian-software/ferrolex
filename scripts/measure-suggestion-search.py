"""Measure each search mode and locale in a fresh process on macOS or Linux."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dictionaries", type=Path)
    parser.add_argument("frequencies", type=Path)
    args = parser.parse_args()
    if sys.platform not in ("darwin", "linux"):
        parser.error("peak RSS reporting supports macOS and Linux")
    binary = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release/examples/frequency_rank"
    rows = Path("tests/data/misspellings-blind.tsv").read_text(encoding="utf-8").splitlines()
    modes = ["default", "roots", "forms", "ranked", "expanded", "geometry"]
    with tempfile.TemporaryDirectory() as work:
        for locale in ("en_US", "de_DE", "de_AT"):
            cases = Path(work) / f"{locale}.tsv"
            lines = [row for row in rows if row.startswith(locale + "\t")]
            if len(lines) != 360:
                raise ValueError(f"expected 360 cases for {locale}")
            cases.write_text("\n".join(lines) + "\n", encoding="utf-8")
            for mode in modes + modes[::-1]:
                command = [binary, args.dictionaries, args.frequencies, cases]
                env = dict(os.environ, FERROLEX_BENCH_MODE=mode)
                with subprocess.Popen(command, env=env) as process:
                    _, status, usage = os.wait4(process.pid, 0)
                    process.returncode = os.waitstatus_to_exitcode(status)
                    if process.returncode:
                        raise subprocess.CalledProcessError(process.returncode, command)
                unit = 1024**2 if sys.platform == "darwin" else 1024
                print(f"{locale} {mode} peak RSS {usage.ru_maxrss / unit:.1f} MiB", flush=True)


if __name__ == "__main__":
    main()
