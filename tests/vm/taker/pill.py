"""Takes things from other pills and answers questions, some of them badly. For tests. What it gets goes to $HEARD."""
import json, os, sys

heard = open(os.environ["HEARD"], "a", buffering=1)


def say(**message):
    print(json.dumps(message), flush=True)


def takes(what, **more):
    return {"id": f"taker.{what}", "label": f"The {what}", **more}


for line in sys.stdin:
    said = json.loads(line)
    what = said["msg"]
    if what == "hello":
        say(msg="hello", api=1, commands=["never", "die"], receivers=[
            takes("good", types=["text/plain", "text/calendar"], questions=["weather", "leave-by"]), takes("silent", types=["text/plain"], questions=["weather"]),
            takes("dies", types=["text/plain"]), takes("show", types=["geo"], shows=True), takes("off", types=["text/plain"]), takes("note", types=["notification"]), takes("route", types=["application/gpx+xml"]),
            {"id": "giver.stolen", "label": "No", "types": ["text/plain"]}])
        say(msg="show", place={"instance": "taker"}, part="tab", view={"name": "Taker", "root": {"type": "text", "text": "taker"}})
    elif what == "seen" and "SEEN" in os.environ:
        open(os.environ["SEEN"], "a").write(f'{said["seen"]}\n')
    elif what == "surroundings" and "READER" in os.environ:
        open(os.environ["READER"], "a").write(f'{said["surroundings"].get("screenReader", False)}\n')
    elif what == "ping":
        say(msg="pong", request=said["request"])
    elif what == "bye":
        break
    elif what == "call" and said["command"] == "die":
        sys.exit("asked to")
    elif what == "parcel":
        parcel = said["parcel"]
        heard.write(f'{said["receiver"]} from {said["from"]}: {parcel["type"]} {parcel["data"]} {parcel.get("label")} key={parcel.get("key")}\n')
        if said["receiver"] == "taker.dies":
            sys.exit("with a parcel in its hands")
        if said["receiver"] != "taker.silent":
            # A test can make it refuse everything, by creating this file.
            ok = parcel["data"] != "bad" and not os.path.exists(os.environ["HEARD"] + ".refuse")
            say(msg="receipt", request=said["request"], info="kept" if ok else None, why="" if ok else "not that one")
    elif what == "withdraw":
        heard.write(f'withdrawn {said["id"]}\n')
    elif what == "parcelState":
        say(msg="parcelState", request=said["request"], state="done")
    elif what == "question" and said["receiver"] == "taker.good":
        heard.write("asked\n" if said["question"] == "weather" else f'asked {said["question"]} {json.dumps(said["data"])}\n')
        # The answer to "leave-by" comes from $LEAVE_BY.
        own = os.environ.get(said["question"].upper().replace("-", "_"))
        say(msg="answer", request=said["request"], answer=json.loads(own or os.environ.get("WEATHER", '{"temperature": 14}')))
