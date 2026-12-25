"""Sends things to other pills and asks them, by its commands, and answers with what came of it. For tests."""
import json, sys

calls, request_number = {}, 0


def send(**message):
    print(json.dumps(message), flush=True)


for line in sys.stdin:
    message = json.loads(line)
    kind = message["msg"]
    if kind in ("hello", "settings"):
        instances = message["instances"]
    if kind == "hello":
        send(msg="hello", api=1, commands=["targets", "labels", "send", "withdraw", "state", "ask", "open", "close", "fail", "manage", "set", "words"])
        root = {"type": "text", "text": "giver"}
        for part in ("tab", "full"):
            send(msg="show", place={"instance": "giver"}, part=part, view={"title": "Giver", "root": root})
    elif kind == "ping":
        send(msg="pong", request=message["request"])
    elif kind == "bye":
        break
    elif kind == "call":
        request_number += 1
        command, args = message["command"], message["args"]
        calls[request_number] = (message["request"], [command])
        if command in ("targets", "labels"):
            send(msg="receivers", request=request_number, type=args[0])
        elif command == "send":
            send(msg="send", request=request_number, to=args[0], parcel={"type": args[1], "data": args[2], "key": "k"})
        elif command == "state":
            send(msg="state", request=request_number, to=args[0], id=args[1])
        elif command == "ask":
            send(msg="ask", request=request_number, question=args[0], data=json.loads(args[1]) if len(args) > 1 else {})
        elif command == "manage":
            send(msg="manage", request=request_number, command="x", data=None)
        else:
            if command == "set":
                send(msg="set", instance=args[0], setting=args[1], value=json.loads(args[2]))
            elif command == "words":
                send(msg="reply", request=message["request"], ok=True, text=json.dumps({name: settings.get("word") for name, settings in instances.items()}))
                continue
            elif command == "withdraw":
                send(msg="withdraw", to=args[0], id=args[1])
            elif command in ("open", "close"):
                send(msg=command, place={"instance": "giver"}, **({"part": "full"} if command == "open" else {}))
            send(msg="reply", request=message["request"], ok=command != "fail", text=f"{command}ed")
    elif kind in ("receivers", "sent", "state", "answer", "managed"):
        request, command_and_answers = calls[message["request"]]
        if kind == "receivers":
            text = ",".join(receiver["label" if command_and_answers[0] == "labels" else "id"] for receiver in message["receivers"])
        elif kind == "sent":
            text = f'{message["id"]} {message["info"]}'
        elif kind == "state":
            text = message["state"]
        elif kind == "managed":
            text = json.dumps(message["result"])
        else:
            if message["by"]:
                command_and_answers.append(f'{message["by"]["id"]}={json.dumps(message["answer"])}')
            if not message["last"]:
                continue
            text = " ".join(command_and_answers[1:]) or "nothing"
        send(msg="reply", request=request, ok=True, text=text)
