"""A card with a month in it (a group: one keyboard stop), buttons over it and a list beside it, and keys of its own."""
import json, os, sys

heard = open(os.environ["HEARD"], "a", buffering=1)
current = 10


def day(n):
    return {"type": "press", "id": f"d{n}", "spoken": f"day {n}", "action": f"day:{n}", "child": {"type": "text", "text": str(n)}}


def button(label):
    return {"type": "button", "label": label, "action": label}


def show():
    month = {"type": "group", "id": "month", "current": f"d{current}", "children": [{"type": "grid", "columns": 7, "children": [day(n) for n in range(1, 29)]}]}
    side = {"type": "column", "align": "fill", "children": [{"type": "row", "label": f"Event {n}", "value": "12:00", "action": f"event:{n}"} for n in range(1, 4)]}
    root = {"type": "column", "align": "fill", "children": [
        {"type": "line", "children": [button("Before"), button("Today"), button("After")]},
        {"type": "line", "gap": 4, "children": [{**month, "grow": True}, {**side, "grow": True}]},
        {"type": "frame", "child": {"type": "text", "text": "A note in a frame, long enough to go on over several lines of the card so it's seen that it does.", "wrap": True}}]}
    for part in ("tab", "full"):
        view = {"name": "Grid", "width": "M", "root": root if part == "full" else {"type": "text", "text": "grid"}}
        print(json.dumps({"msg": "show", "place": {"instance": "grid"}, "part": part, "view": view}), flush=True)


for line in sys.stdin:
    said = json.loads(line)
    if said["msg"] == "hello":
        print('{"msg": "hello", "api": 1}', flush=True)
        show()
    elif said["msg"] == "ping":
        print(json.dumps({"msg": "pong", "request": said["request"]}), flush=True)
    elif said["msg"] in ("action", "key"):
        heard.write(f'{said["msg"]} {said["action"]}\n')
        if said["action"].startswith("day:"):
            current = int(said["action"][4:])
            show()
    elif said["msg"] == "bye":
        break
