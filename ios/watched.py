#!/usr/bin/env python3
"""Runs the tests in the CI so that a standstill leaves something to look at.
  ios/watched.py <folder> <minutes> <command...>
In the folder: output.log as it is written, machine.log with the load every half minute, and samples of the app once
nothing has moved for two minutes. After five, or at the end of the time, everything is stopped here: a runner whose own
time limit strikes is often too busy to upload anything."""
import os, pathlib, re, signal, subprocess, sys, time

folder, minutes, command = pathlib.Path(sys.argv[1]), float(sys.argv[2]), sys.argv[3:]
folder.mkdir(parents=True, exist_ok=True)
SHOWN = re.compile(r"error:|Test |Suite |Expectation|recorded|Executed|\*\* |Test Case")
OURS = re.compile(r"/(Groschen|GroschenUITests-Runner)\.app/(Groschen|GroschenUITests-Runner)$")


def ask(*args, wait=20):
    try:
        return subprocess.run(args, capture_output=True, text=True, timeout=wait).stdout
    except (subprocess.TimeoutExpired, OSError) as e:
        return f"{args[0]}: {e}\n"


def note_machine():
    parts = [time.strftime("== %H:%M:%S"), ask("uptime"), ask("sysctl", "vm.swapusage", "hw.memsize", "hw.ncpu"), ask("memory_pressure", "-Q"),
             ask("top", "-l", "2", "-s", "2", "-n", "14", "-o", "cpu", "-stats", "pid,command,cpu,mem,state")[-1600:]]
    with open(folder / "machine.log", "a") as f:
        f.write("\n".join(parts) + "\n")


def take_samples():
    stamp = time.strftime("%H%M%S")
    processes = ask("ps", "-Ao", "pid=,stat=,etime=,%cpu=,comm=")
    (folder / f"processes-{stamp}.txt").write_text(processes)
    for line in processes.splitlines():
        pid, *_, path = line.split(None, 4)
        if OURS.search(path):
            ask("sample", pid, "3", "-mayDie", "-file", str(folder / f"sample-{stamp}-{pathlib.Path(path).name}-{pid}.txt"), wait=60)


output = open(folder / "output.log", "wb")
run = subprocess.Popen(command, stdout=output, stderr=subprocess.STDOUT, env={**os.environ, "NSUnbufferedIO": "YES"}, start_new_session=True)
reading = open(folder / "output.log", errors="replace")
start = moved = time.monotonic()
noted, sampled, why, rest = float("-inf"), False, None, ""
while True:
    code = run.poll()
    new = reading.read()
    now = time.monotonic()
    if new:
        moved, sampled = now, False
        *lines, rest = (rest + new).split("\n")
        for line in lines:
            if SHOWN.search(line):
                print(line[:400], flush=True)
    if code is not None:
        sys.exit(code)
    if now - noted > 30:
        note_machine()
        noted = now
    if now - moved > 120 and not sampled:
        print("nothing has moved for two minutes, taking samples", flush=True)
        take_samples()
        sampled = True
    if now - moved > 300:
        why = "nothing has moved for five minutes"
    elif now - start > minutes * 60:
        why = f"not done after {minutes:g} minutes"
    if why:
        print(f"error: {why}", flush=True)
        take_samples()
        note_machine()
        os.killpg(run.pid, signal.SIGKILL)
        # a simulator left running keeps the machine from everything that comes after
        if os.environ.get("CI"):
            ask("xcrun", "simctl", "shutdown", "all", wait=60)
        sys.exit(1)
    time.sleep(2)
