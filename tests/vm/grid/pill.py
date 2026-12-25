"""A card with a month in it (a group: one keyboard stop), buttons over it and a list beside it, and keys of its own."""
import json, os, sys

message_log = open(os.environ["MESSAGE_LOG"], "a", buffering=1)
current_day = 10


def day_button(number):
    return {"type": "press", "id": f"d{number}", "spoken": f"day {number}", "action": f"day:{number}", "child": {"type": "text", "text": str(number)}}


def button(label):
    return {"type": "button", "label": label, "action": label}


def show():
    month = {"type": "group", "id": "month", "current": f"d{current_day}", "children": [{"type": "grid", "columns": 7, "children": [day_button(number) for number in range(1, 29)]}]}
    events = {"type": "column", "align": "fill", "children": [{"type": "row", "label": f"Event {number}", "value": "12:00", "action": f"event:{number}"} for number in range(1, 4)]}
    root = {"type": "column", "align": "fill", "children": [
        {"type": "line", "children": [button("Before"), button("Today"), button("After")]},
        {"type": "line", "gap": 4, "children": [{**month, "grow": True}, {**events, "grow": True}]},
        {"type": "frame", "child": {"type": "text", "text": "A note in a frame, long enough to go on over several lines of the card so it's seen that it does.", "wrap": True}}]}
    for part in ("tab", "full"):
        view = {"title": "Grid", "width": "M", "root": root if part == "full" else {"type": "text", "text": "grid"}}
        print(json.dumps({"msg": "show", "place": {"instance": "grid"}, "part": part, "view": view}), flush=True)


for line in sys.stdin:
    message = json.loads(line)
    if message["msg"] == "hello":
        print('{"msg": "hello", "api": 1}', flush=True)
        show()
    elif message["msg"] == "ping":
        print(json.dumps({"msg": "pong", "request": message["request"]}), flush=True)
    elif message["msg"] in ("action", "key"):
        message_log.write(f'{message["msg"]} {message["action"]}\n')
        if message["action"].startswith("day:"):
            current_day = int(message["action"][4:])
            show()
    elif message["msg"] == "bye":
        break
