#!/usr/bin/env python3
"""Runs the tests in the CI so that a standstill leaves something to look at.
  ios/watched.py <folder> <minutes> <command...>
In the folder: output.log as it is written, machine.log with the load every half minute, and samples of the app once
nothing has moved for two minutes. The most important part goes to the console too. After five minutes, or at the end of
the time, everything is stopped here, the simulator first of all: it can keep these small machines so busy that nothing
after it gets on, not even the upload. The result is 75 if it was stopped before a test had begun: then the simulator
never let the tests at the app, and one more try is worth it. The same goes for xcodebuild not finding the simulator that was just
started: the service it asks did not answer in time. A hang in the app itself comes back the second time."""
import os, pathlib, re, signal, subprocess, sys, threading, time

folder, minutes, command = pathlib.Path(sys.argv[1]), float(sys.argv[2]), sys.argv[3:]
folder.mkdir(parents=True, exist_ok=True)
SHOWN = re.compile(r"error:|Test |Suite |Expectation|recorded|Executed|\*\* |Test Case")
STARTED = re.compile(r"Test run started|Test Case .* started|Test Suite .* started|[◇✔✘]")
LOST = re.compile(r"Unable to find a device matching")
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
    used = re.search(r"PhysMem: (.*)", parts[4]), re.search(r"used = (\S+)", parts[2]), re.search(r"averages?: (.*)", parts[1])
    print(f"   [{parts[0][3:]}] memory {used[0] and used[0][1]}, swap {used[1] and used[1][1]}, load {used[2] and used[2][1]}", flush=True)
    return parts[4]


def watch_machine():
    while True:
        note_machine()
        time.sleep(25)


def stop():
    """Nothing that was started may go on. Only on a machine of the CI: elsewhere simulators belong to somebody."""
    try:
        os.killpg(run.pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        # the second is what macOS says when it has just ended by itself
        pass
    if os.environ.get("CI"):
        # not by way of simctl, which needs a service that may not answer either
        for _ in range(5):
            ask("sudo", "-n", "pkill", "-9", "-f", "[C]oreSimulator", wait=60)
            time.sleep(3)
            if not ask("pgrep", "-f", "[C]oreSimulator/Volumes"):
                break


def take_samples():
    stamp = time.strftime("%H%M%S")
    processes = ask("ps", "-Ao", "pid=,stat=,etime=,%cpu=,comm=", wait=60)
    (folder / f"processes-{stamp}.txt").write_text(processes)
    for line in processes.splitlines():
        # a machine that is too busy gives no list, only the reason
        pid, *_, path = line.split(None, 4) if line.strip()[:1].isdigit() else ("", "")
        if OURS.search(path):
            file = folder / f"sample-{stamp}-{pathlib.Path(path).name}-{pid}.txt"
            ask("sample", pid, "2", "-mayDie", "-file", str(file), wait=40)
            if file.exists():
                print(f"---- {path}\n" + "\n".join(line[:200] for line in file.read_text(errors="replace").splitlines()[20:75]), flush=True)


output = open(folder / "output.log", "wb")
run = subprocess.Popen(command, stdout=output, stderr=subprocess.STDOUT, env={**os.environ, "NSUnbufferedIO": "YES"}, start_new_session=True)
reading = open(folder / "output.log", errors="replace")
if os.environ.get("CI"):
    # before everything that is watched
    ask("sudo", "-n", "renice", "-n", "-20", "-p", str(os.getpid()))
threading.Thread(target=watch_machine, daemon=True).start()
start = moved = last = time.monotonic()
sampled, why, rest, began, lost = False, None, "", False, False
while True:
    code = run.poll()
    new = reading.read()
    now = time.monotonic()
    if now - last > 30:
        print(f"the machine stood still for {now - last:.0f} seconds", flush=True)
    last = now
    if new:
        moved, sampled = now, False
        *lines, rest = (rest + new).split("\n")
        for line in lines:
            began = began or bool(STARTED.search(line))
            lost = lost or bool(LOST.search(line))
            if SHOWN.search(line):
                print(line[:400], flush=True)
    if code is not None:
        # the start of a simulator is no use without the simulator
        if code or "bootstatus" not in command:
            stop()
        sys.exit(75 if code and lost and not began else code)
    if now - moved > 300:
        why = "nothing has moved for five minutes"
    elif now - start > minutes * 60:
        why = f"not done after {minutes:g} minutes"
    if why or now - moved > 120 and not sampled:
        print(f"error: {why}" if why else "nothing has moved for two minutes", flush=True)
        print("last output: " + (folder / "output.log").read_text(errors="replace")[-600:], flush=True)
        if why or not sampled:
            print(ask("top", "-l", "2", "-s", "2", "-n", "14", "-o", "cpu", "-stats", "pid,command,cpu,mem,state")[-1600:], flush=True)
            take_samples()
        sampled, last = True, time.monotonic()
    if why:
        stop()
        sys.exit(1 if began else 75)
    time.sleep(2)
