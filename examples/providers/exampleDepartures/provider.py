"""An example of a provider of departures, to copy and change. The stops, lines and times are made up.

The departures pill runs it once for each question. The question comes as JSON on the standard input, and the answer is
written as JSON on the standard output. docs/reference/providers.md describes both.
"""
import json
import sys
import time

MINUTE = 60 * 1000
STOPS = {"harbour": "The Harbour", "square": "Market Square", "hill": "Windmill Hill"}
TRAM = {"name": "7", "mode": "tram", "color": "#0b5cad", "textColor": "#ffffff"}
BUS = {"name": "42", "mode": "bus"}


def stops(question):
    wanted = question["name"].lower()
    found = [(stop, name) for stop, name in STOPS.items() if wanted in name.lower()]
    return {"stops": [{"id": stop, "name": name, "locality": "Exampletown", "modes": ["tram", "bus"]} for stop, name in found]}


def board(question):
    # The trams go every ten minutes and the buses every fifteen, so that the times are the same each time it asks.
    now = int(time.time() * 1000)
    departures = []
    for line, every, to in [(TRAM, 10, "Windmill Hill"), (BUS, 15, "The Harbour")]:
        first = (now // (every * MINUTE) + 1) * every * MINUTE
        for i in range(8):
            at = first + i * every * MINUTE
            departures.append({"line": line, "destination": to, "at": at, "platform": "A"})
    return {"stop": STOPS.get(question["stop"], "Market Square"), "departures": departures}


def trip(question):
    # "at" is when to leave, or when to arrive if "arrive" is true. Without it, the user wants to leave now.
    takes = 18 * MINUTE
    start = question.get("at", int(time.time() * 1000) + 5 * MINUTE)
    if question.get("arrive"):
        start -= takes
    start = -(-start // MINUTE) * MINUTE if not question.get("arrive") else start // MINUTE * MINUTE
    to = STOPS.get(question["to"].get("stop"), "Windmill Hill")
    ride = {"from": STOPS.get(question["from"], "Market Square"), "to": to, "leaves": start, "arrives": start + 12 * MINUTE, "line": TRAM}
    walk = {"from": to, "to": to, "leaves": start + 12 * MINUTE, "arrives": start + takes, "walk": True}
    return {"journeys": [{"legs": [ride, walk]}]}


question = json.load(sys.stdin)
answer = {"stops": stops, "board": board, "trip": trip}.get(question["ask"])
if answer:
    print(json.dumps(answer(question)))
else:
    print(json.dumps({"error": f"it doesn't know what {question['ask']} is"}))
