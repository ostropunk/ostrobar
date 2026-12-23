"""A pill that does one thing wrong, for tests/vm/bad.sh: its setting "do" says which. It speaks the full protocol."""
import json, os, subprocess, sys, time


def say(**message):
    print(json.dumps(message), flush=True)


def show(text, **more):
    root = {"type": "text", "text": text, **more}
    say(msg="show", place={"instance": "badPill"}, part="tab", view={"name": "Bad", "root": root})


for line in sys.stdin:
    said = json.loads(line)
    what = said["msg"]
    if what in ("hello", "settings"):
        do = said["instances"]["badPill"]["do"]
        if what == "hello":
            state = said["stateDir"]
            say(msg="hello", api=1)
        if do != "nothing good":
            show("bad")
        if do == "crash":
            time.sleep(0.2)
            sys.exit("on purpose")
        if do == "once":
            mark = os.path.join(state, "been")
            if not os.path.exists(mark):
                open(mark, "w").close()
                sys.exit("only the first time")
            show("well again")
        if do == "nonsense":
            for bad in ("{", "[1, 2]", '"\u0000"', '{"msg": "show"}', "x" * 2_000_000, '{"msg": "nothing the bar knows"}'):
                print(bad, flush=True)
            show("a fixed colour", color="#ff0000")
            say(msg="update", place={"instance": "badPill"}, part="tab", nodes=[{"type": "text", "id": "none", "text": "x"}])
        if do == "nothing good":
            show("a fixed colour", color="#ff0000")
            say(msg="hide", place={"instance": "nobody"})
        if do == "flood":
            n = 0
            while True:
                n += 1
                show(f"{n}")
                print("flooding the log too", file=sys.stderr, flush=True)
        if do == "memory":
            much = []
            while True:
                much.append(os.urandom(1_000_000))
        if do == "processor":
            while True:
                pass
        if do == "helper":
            subprocess.Popen(["sleep", "1234"])
            sys.exit("and it leaves a helper behind, that has its output too")
        if do == "stay":
            # It doesn't end when it is told to.
            while True:
                time.sleep(1)
    elif what == "click":
        if do == "hang":
            time.sleep(10_000)
        if do == "slow":
            time.sleep(8)
        show("clicked")
    elif what == "ping":
        say(msg="pong", request=said["request"])
    elif what == "bye":
        break
