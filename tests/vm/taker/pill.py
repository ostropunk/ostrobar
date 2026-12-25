"""Takes things from other pills and answers questions, some of them badly. For tests. What it gets goes to $MESSAGE_LOG."""
import json, os, sys

message_log = open(os.environ["MESSAGE_LOG"], "a", buffering=1)


def send(**message):
    print(json.dumps(message), flush=True)


def receiver(name, **extra):
    return {"id": f"taker.{name}", "label": f"The {name}", **extra}


for line in sys.stdin:
    message = json.loads(line)
    kind = message["msg"]
    if kind == "hello":
        send(msg="hello", api=1, commands=["never", "die"], receivers=[
            receiver("good", types=["text/plain", "text/calendar"], questions=["weather", "leave-by"]), receiver("silent", types=["text/plain"], questions=["weather"]),
            receiver("dies", types=["text/plain"]), receiver("show", types=["geo"], shows=True), receiver("off", types=["text/plain"]), receiver("note", types=["notification"]), receiver("route", types=["application/gpx+xml"]),
            {"id": "giver.stolen", "label": "No", "types": ["text/plain"]}])
        send(msg="show", place={"instance": "taker"}, part="tab", view={"title": "Taker", "root": {"type": "text", "text": "taker"}})
    elif kind == "visible" and "VISIBILITY_LOG" in os.environ:
        open(os.environ["VISIBILITY_LOG"], "a").write(("shown" if message["visible"] else "hidden") + (", away" if message["userAway"] else "") + "\n")
    elif kind == "surroundings" and "SCREEN_READER_LOG" in os.environ:
        open(os.environ["SCREEN_READER_LOG"], "a").write(f'{message["surroundings"].get("screenReader", False)}\n')
    elif kind == "ping":
        send(msg="pong", request=message["request"])
    elif kind == "bye":
        break
    elif kind == "call" and message["command"] == "die":
        sys.exit("asked to")
    elif kind == "parcel":
        parcel = message["parcel"]
        message_log.write(f'{message["receiver"]} from {message["from"]}: {parcel["type"]} {parcel["data"]} {parcel.get("label")} key={parcel.get("key")}\n')
        if message["receiver"] == "taker.dies":
            sys.exit("with a parcel in its hands")
        if message["receiver"] != "taker.silent":
            # A test can make it refuse everything, by creating this file.
            is_accepted = parcel["data"] != "bad" and not os.path.exists(os.environ["MESSAGE_LOG"] + ".refuse")
            send(msg="receipt", request=message["request"], info="kept" if is_accepted else None, reason="" if is_accepted else "not that one")
    elif kind == "withdraw":
        message_log.write(f'withdrawn {message["id"]}\n')
    elif kind == "parcelState":
        send(msg="parcelState", request=message["request"], state="done")
    elif kind == "question" and message["receiver"] == "taker.good":
        message_log.write("asked\n" if message["question"] == "weather" else f'asked {message["question"]} {json.dumps(message["data"])}\n')
        # The answer to "leave-by" comes from $LEAVE_BY.
        own_answer = os.environ.get(message["question"].upper().replace("-", "_"))
        send(msg="answer", request=message["request"], answer=json.loads(own_answer or os.environ.get("WEATHER", '{"temperature": 14}')))
