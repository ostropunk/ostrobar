"""Changes what it shows when it's told to with a command, at moments that suit few other pills. For tests. What it's told goes to $MESSAGE_LOG."""
import json, os, sys, time

message_log = open(os.environ["MESSAGE_LOG"], "a", buffering=1)
if os.path.exists(os.environ["MESSAGE_LOG"] + ".cant-start"):
    sys.exit("it can't start")
instances = []


def send(**message):
    print(json.dumps(message), flush=True)


def text(value):
    return {"type": "text", "text": value}


def show(part, root, instance="changer", **place):
    send(msg="show", place={"instance": instance, **place}, part=part, view={"title": "Changer", "root": root} if root else None)


def show_field():
    show("peek", {"type": "textField", "id": "field", "label": "A field", "action": "typed", "focusInPeek": True})


def send_popup(**where):
    send(msg="popups", place={"instance": "changer"}, popups=[{"id": "1", "view": {"title": "A popup", "root": text("a popup")}}], **where)


def change_tabs():
    """Adds and removes a tab for two seconds, so that the bar is filled again each time."""
    for number in range(40):
        send(msg="tabs", place={"instance": "changer"}, tabs=["first", "second"][:number % 2 + 1])
        for tab in ("first", "second"):
            show("tab", text(tab), tab=tab)
            show("peek", text("a peek"), tab=tab)
        time.sleep(0.05)


def show_tabs_with_field(*tabs):
    for tab in tabs:
        show("tab", text(tab), tab=tab)
        show("full", text("a card"), tab=tab)
        show("peek", {"type": "textField", "id": "field", "label": "A field", "action": "sent", "focusInPeek": True}, tab=tab)
    send(msg="tabs", place={"instance": "changer"}, tabs=tabs)


def run_command(command):
    if command == "preview":
        send(msg="manage", request=1, command="preview", data={"colors": {"bg": "#402020"}})
    elif command == "field":
        show_field()
        send(msg="open", place={"instance": "changer"}, part="peek")
    elif command == "tabField":
        show_tabs_with_field("last")
        time.sleep(0.5)
        send(msg="open", place={"instance": "changer", "tab": "last"}, part="peek")
    elif command == "tabBefore":
        show_tabs_with_field("first", "last")
    elif command == "tabs":
        change_tabs()
    elif command == "problem":
        send(msg="settingsProblems", instance="changer", problems=["Something is wrong"])
    elif command == "popup":
        send_popup()
    elif command == "fine":
        send(msg="settingsProblems", instance="changer", problems=[])
    elif command == "vanish":
        open(os.environ["MESSAGE_LOG"] + ".cant-start", "w").close()
        # The bar reads 200 messages at once and then 100 each second, and starts the program again after a second. So it reads the popup
        # when the program has ended and not started again yet.
        for number in range(250):
            show("tab", text(f"tab {number}"))
        send_popup(group="last", spot={"corner": "bottom-left"})
        os._exit(1)


for line in sys.stdin:
    message = json.loads(line)
    kind = message["msg"]
    if kind in ("hello", "settings"):
        if kind == "hello":
            send(msg="hello", api=1, manages=True, commands=["preview", "field", "tabField", "tabBefore", "tabs", "problem", "popup", "fine", "vanish"])
        for instance in message["instances"]:
            show("tab", text(instance), instance)
            show("full", text("a card"), instance)
            show("peek", text("a peek"), instance)
        message_log.write(f'{kind} {",".join(sorted(message["instances"]))}\n')
    elif kind == "ping":
        send(msg="pong", request=message["request"])
    elif kind == "call":
        send(msg="reply", request=message["request"], ok=True, text="")
        run_command(message["command"])
    elif kind in ("opened", "closed"):
        message_log.write(f'{kind} {message["place"]["instance"]}\n')
    elif kind == "action":
        message_log.write(f'{message["action"]} {message.get("value")}\n')
        if message["action"] == "typed":
            show_field()
    elif kind == "bye":
        break
