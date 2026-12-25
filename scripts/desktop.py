"""Build or run the native desktop from this source checkout without packaging."""
import argparse
import subprocess

from dev_env import ROOT, configure


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["build", "run"])
    parser.add_argument("--welcome", action="store_true", help="Show the guided introduction with built examples")
    args = parser.parse_args()
    configure()
    if args.action == "build":
        from package import native
        native()
        return
    desktop = ROOT / "out/seedbench/SeedBench.exe"
    if not desktop.is_file() or not (desktop.parent / "SeedTiming.exe").is_file():
        raise SystemExit("Run python scripts/desktop.py build first.")
    if not (ROOT / "benchmarks/build-controls/controls.elf").is_file():
        print("Gain example missing. Use your own trusted ELF or see docs/development/building.md.")
    command = [desktop]
    if args.welcome:
        if not all((ROOT / asset).is_file() for asset in (
            "benchmarks/build-controls/controls.elf", "firmware/build/passthrough.elf",
            "benchmarks/build-ambience/ambience.elf", "benchmarks/build-delay/delay.elf",
        )):
            raise SystemExit("Build the examples before using --welcome. See docs/development/building.md.")
        command.append("--welcome")
    raise SystemExit(subprocess.run(command, cwd=ROOT).returncode)


if __name__ == "__main__":
    main()
