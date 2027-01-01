#!/usr/bin/env python3
"""Goes through the preview of the iPhone app with a finger, in the simulator of this Mac.

  ios/walk.py <simulator> <folder> [--dark] [test …]

The simulator is a name or an id and has to be running. Pictures, logs and the notes on accessibility go to the folder.
Every test has its own run and is ended when it is through: with iOS 27 the tool then waits for minutes for crash reports
that never come.
"""
import os, plistlib, re, signal, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
LIMIT = 600

arguments = sys.argv[1:]
dark = "--dark" in arguments
arguments = [a for a in arguments if a != "--dark"]
if len(arguments) < 2:
    sys.exit(__doc__)
device, folder, tests = arguments[0], Path(arguments[1]).resolve(), arguments[2:]
if not re.fullmatch(r"[0-9A-F]{8}-[0-9A-F-]{27}", device):
    found = re.search(rf"^ +{re.escape(device)} \(([0-9A-F-]{{36}})\)", subprocess.check_output(["xcrun", "simctl", "list", "devices", "available"], text=True), re.M)
    device = found[1] if found else sys.exit(f"no simulator named {device}")
tests = tests or re.findall(r"func (test\w+)\(", (HERE / "GroschenUITests/PreviewTests.swift").read_text())
folder.mkdir(parents=True, exist_ok=True)

common = ["-project", "Groschen.xcodeproj", "-scheme", "Bedienung", "-derivedDataPath", "build/dd", "-destination", f"id={device}", "ARCHS=arm64"]
subprocess.run(["xcodebuild", "build-for-testing", "-quiet", *common], cwd=HERE, check=True)
APP = plistlib.loads((HERE / "build/dd/Build/Products/Debug-iphonesimulator/Groschen.app/Info.plist").read_bytes())["CFBundleIdentifier"]
before = subprocess.check_output(["xcrun", "simctl", "ui", device, "appearance"], text=True).strip()
subprocess.run(["xcrun", "simctl", "ui", device, "appearance", "dark" if dark else "light"], check=True)
failed = False
try:
    for test in tests:
        for old in [*folder.glob(f"{test}-*.png"), folder / f"tree-{test}.txt"]:
            old.unlink(missing_ok=True)
        # the test would first wait for an app that an earlier run has left somewhere
        subprocess.run(["xcrun", "simctl", "terminate", device, APP], capture_output=True)
        log, start = folder / f"{test}.log", time.time()
        with log.open("wb") as out:
            run = subprocess.Popen(
                ["xcodebuild", "test-without-building", *common, "-parallel-testing-enabled", "NO", "-collect-test-diagnostics", "never", f"-only-testing:GroschenUITests/PreviewTests/{test}"],
                cwd=HERE, stdout=out, stderr=subprocess.STDOUT, env={**os.environ, "TEST_RUNNER_PICTURES": str(folder)}, start_new_session=True)
        end = "not through"
        while run.poll() is None and time.time() - start < LIMIT:
            if "Tear Down" in log.read_text(errors="replace"):
                time.sleep(3)
                end = "through"
                break
            time.sleep(1)
        if run.poll() is None:
            os.killpg(run.pid, signal.SIGTERM)
            run.wait(30)
        text = log.read_text(errors="replace")
        errors = [line[line.index("error:"):] for line in text.splitlines() if "error:" in line]
        if "Tear Down" in text:
            end = "through"
        failed |= bool(errors) or end != "through"
        print(f"{test}: {end}, {len(errors)} errors, {time.time() - start:.0f} s", *errors, sep="\n  ", flush=True)
finally:
    subprocess.run(["xcrun", "simctl", "ui", device, "appearance", before])
sys.exit(failed)
