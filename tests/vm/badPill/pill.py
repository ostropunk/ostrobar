"""A pill that does one thing wrong, for tests/vm/bad.sh: its setting "fault" says which. It speaks the full protocol."""
import json, os, subprocess, sys, time


def send(**message):
    print(json.dumps(message), flush=True)


def show(text, **extra):
    root = {"type": "text", "text": text, **extra}
    send(msg="show", place={"instance": "badPill"}, part="tab", view={"title": "Bad", "root": root})


for line in sys.stdin:
    message = json.loads(line)
    kind = message["msg"]
    if kind in ("hello", "settings"):
        fault = message["instances"]["badPill"]["fault"]
        if kind == "hello":
            state_dir = message["stateDir"]
            send(msg="hello", api=1)
        if fault != "nothing good":
            show("bad")
        if fault == "crash":
            time.sleep(0.2)
            sys.exit("on purpose")
        if fault == "crash-once":
            marker_path = os.path.join(state_dir, "has-crashed")
            if not os.path.exists(marker_path):
                open(marker_path, "w").close()
                sys.exit("only the first time")
            show("well again")
        if fault == "nonsense":
            for bad_message in ("{", "[1, 2]", '"\u0000"', '{"msg": "show"}', "x" * 2_000_000, '{"msg": "nothing the bar knows"}'):
                print(bad_message, flush=True)
            show("a fixed colour", color="#ff0000")
            send(msg="update", place={"instance": "badPill"}, part="tab", nodes=[{"type": "text", "id": "none", "text": "x"}])
        if fault == "nothing good":
            show("a fixed colour", color="#ff0000")
            send(msg="hide", place={"instance": "nobody"})
        if fault == "flood":
            count = 0
            while True:
                count += 1
                show(f"{count}")
                print("flooding the log too", file=sys.stderr, flush=True)
        if fault == "memory":
            blocks = []
            while True:
                blocks.append(os.urandom(1_000_000))
        if fault == "processor":
            while True:
                pass
        if fault == "child-process":
            child = subprocess.Popen(["sleep", "1234"])
            print(child.pid, file=open(os.path.join(state_dir, "child-pids"), "a"), flush=True)
            sys.exit("and it leaves a helper behind, that has its output too")
        if fault == "will-not-end":
            # It doesn't end when it is told to.
            while True:
                time.sleep(1)
    elif kind == "click":
        if fault == "hang":
            time.sleep(10_000)
        if fault == "slow":
            time.sleep(8)
        show("clicked")
    elif kind == "ping":
        send(msg="pong", request=message["request"])
    elif kind == "bye":
        break
