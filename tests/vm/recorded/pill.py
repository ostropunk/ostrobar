"""Plays a recording (recordings/trial) for each of its entries, and writes what the bar says to $MESSAGE_LOG. For tests."""
import json, os, sys

message_log = open(os.environ["MESSAGE_LOG"], "a", buffering=1)
pending_updates = {}
full_cards = {}


def play_recording(instance, recording_name):
    with open(os.path.join(os.environ["RECORDINGS"], recording_name + ".jsonl")) as recording:
        for line in recording:
            message = json.loads(line)
            if message["msg"] in ("show", "update"):
                message["place"] = {"instance": instance}
                # The updates wait for a click.
                if message["msg"] == "show" and message["part"] == "full":
                    full_cards[instance] = message
                if message["msg"] == "update":
                    pending_updates.setdefault(instance, []).append(message)
                else:
                    print(json.dumps(message), flush=True)


for line in sys.stdin:
    message = json.loads(line)
    kind = message["msg"]
    if kind == "hello":
        print('{"msg": "hello", "api": 1, "commands": ["peek", "close", "turn"]}', flush=True)
        for instance, settings in message["instances"].items():
            play_recording(instance, settings["play"])
    elif kind == "ping":
        print(json.dumps({"msg": "pong", "request": message["request"]}), flush=True)
    elif kind == "bye":
        break
    elif kind == "call":
        # `recorded peek "recorded 2"` opens the peek, as if the pointer rested on the tab.
        instance = " ".join(message["args"])
        extra = {"part": "peek"} if message["command"] == "peek" else {}
        if message["command"] == "turn":
            # Shows the parts of the card in the opposite order.
            full_cards[instance]["view"]["root"]["children"].reverse()
            print(json.dumps(full_cards[instance]), flush=True)
        else:
            print(json.dumps({"msg": "open" if extra else "close", "place": {"instance": instance}, **extra}), flush=True)
        print(json.dumps({"msg": "reply", "request": message["request"], "ok": True, "text": ""}), flush=True)
        continue
    if kind not in ("hello", "ping", "visible", "surroundings", "settings"):
        if isinstance(message.get("value"), dict):
            message["value"] = "(a secret, %d long)" % len(message["value"]["secret"])
        place = message.pop("place", {})
        message_log.write(f'{place.get("instance")} {place.get("screen")} {json.dumps(message)}\n')
        if kind == "click" and message["button"] == "middle":
            # Shows the whole view again, with a slider and a switch in other positions, and with one row less or a word more.
            full_card = full_cards[place["instance"]]
            for i, node in reversed(list(enumerate(full_card["view"]["root"]["children"]))):
                if node["type"] == "slider":
                    node["value"] = 60
                if node["type"] == "toggle":
                    node["on"] = False
                if node["type"] == "button":
                    node["label"] += "!"
                if node["type"] == "scroll":
                    node["child"]["children"].pop()
            print(json.dumps(full_card), flush=True)
            for update in pending_updates.get(place["instance"], []):
                print(json.dumps(update), flush=True)
