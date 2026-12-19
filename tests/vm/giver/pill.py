"""Sends things to other pills and asks them, by its commands, and answers with what came of it. For tests."""
import json, sys

calls, number = {}, 0


def say(**message):
    print(json.dumps(message), flush=True)


for line in sys.stdin:
    said = json.loads(line)
    what = said["msg"]
    if what in ("hello", "settings"):
        instances = said["instances"]
    if what == "hello":
        say(msg="hello", api=1, commands=["targets", "labels", "send", "withdraw", "state", "ask", "open", "close", "fail", "manage", "set", "words"])
        root = {"type": "text", "text": "giver"}
        for part in ("tab", "full"):
            say(msg="show", place={"instance": "giver"}, part=part, view={"name": "Giver", "root": root})
    elif what == "ping":
        say(msg="pong", request=said["request"])
    elif what == "bye":
        break
    elif what == "call":
        number += 1
        command, args = said["command"], said["args"]
        calls[number] = (said["request"], [command])
        if command in ("targets", "labels"):
            say(msg="targets", request=number, kind=args[0])
        elif command == "send":
            say(msg="send", request=number, to=args[0], parcel={"type": args[1], "data": args[2], "key": "k"})
        elif command == "state":
            say(msg="state", request=number, to=args[0], id=args[1])
        elif command == "ask":
            say(msg="ask", request=number, question=args[0], data=json.loads(args[1]) if len(args) > 1 else {})
        elif command == "manage":
            say(msg="manage", request=number, command="x", data=None)
        else:
            if command == "set":
                say(msg="set", instance=args[0], setting=args[1], value=json.loads(args[2]))
            elif command == "words":
                say(msg="reply", request=said["request"], ok=True, text=json.dumps({n: s.get("word") for n, s in instances.items()}))
                continue
            elif command == "withdraw":
                say(msg="withdraw", to=args[0], id=args[1])
            elif command in ("open", "close"):
                say(msg=command, place={"instance": "giver"}, **({"part": "full"} if command == "open" else {}))
            say(msg="reply", request=said["request"], ok=command != "fail", text=f"{command}ed")
    elif what in ("targets", "sent", "state", "answer", "managed"):
        request, so_far = calls[said["request"]]
        if what == "targets":
            text = ",".join(t["label" if so_far[0] == "labels" else "id"] for t in said["targets"])
        elif what == "sent":
            text = f'{said["id"]} {said["info"]}'
        elif what == "state":
            text = said["state"]
        elif what == "managed":
            text = json.dumps(said["result"])
        else:
            if said["by"]:
                so_far.append(f'{said["by"]["id"]}={json.dumps(said["answer"])}')
            if not said["last"]:
                continue
            text = " ".join(so_far[1:]) or "nothing"
        say(msg="reply", request=request, ok=True, text=text)
