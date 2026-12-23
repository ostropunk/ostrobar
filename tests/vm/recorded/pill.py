"""Plays a recording (recordings/trial) for each of its entries, and writes what the bar says to $HEARD. For tests."""
import json, os, sys

heard = open(os.environ["HEARD"], "a", buffering=1)
later = {}
full = {}


def play(instance, name):
    with open(os.path.join(os.environ["RECORDINGS"], name + ".jsonl")) as f:
        for line in f:
            said = json.loads(line)
            if said["msg"] in ("show", "update"):
                said["place"] = {"instance": instance}
                # The updates wait for a click.
                if said["msg"] == "show" and said["part"] == "full":
                    full[instance] = said
                if said["msg"] == "update":
                    later.setdefault(instance, []).append(said)
                else:
                    print(json.dumps(said), flush=True)


for line in sys.stdin:
    said = json.loads(line)
    what = said["msg"]
    if what == "hello":
        print('{"msg": "hello", "api": 1, "commands": ["peek", "close", "turn"]}', flush=True)
        for instance, settings in said["instances"].items():
            play(instance, settings["play"])
    elif what == "ping":
        print(json.dumps({"msg": "pong", "request": said["request"]}), flush=True)
    elif what == "bye":
        break
    elif what == "call":
        # `recorded peek "recorded 2"` opens the peek, as if the pointer rested on the tab.
        instance = " ".join(said["args"])
        more = {"part": "peek"} if said["command"] == "peek" else {}
        if said["command"] == "turn":
            # Shows the parts of the card in the opposite order.
            full[instance]["view"]["root"]["children"].reverse()
            print(json.dumps(full[instance]), flush=True)
        else:
            print(json.dumps({"msg": "open" if more else "close", "place": {"instance": instance}, **more}), flush=True)
        print(json.dumps({"msg": "reply", "request": said["request"], "ok": True, "text": ""}), flush=True)
        continue
    if what not in ("hello", "ping", "seen", "surroundings", "settings"):
        if isinstance(said.get("value"), dict):
            said["value"] = "(a secret, %d long)" % len(said["value"]["secret"])
        place = said.pop("place", {})
        heard.write(f'{place.get("instance")} {place.get("screen")} {json.dumps(said)}\n')
        if what == "click" and said["button"] == "middle":
            # Shows the whole view again, with a slider and a switch in other positions, and with one row less or a word more.
            said = full[place["instance"]]
            for i, node in reversed(list(enumerate(said["view"]["root"]["children"]))):
                if node["type"] == "slider":
                    node["value"] = 60
                if node["type"] == "toggle":
                    node["on"] = False
                if node["type"] == "button":
                    node["label"] += "!"
                if node["type"] == "scroll":
                    node["child"]["children"].pop()
            print(json.dumps(said), flush=True)
            for message in later.get(place["instance"], []):
                print(json.dumps(message), flush=True)
