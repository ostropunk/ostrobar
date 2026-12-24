"""An example of a provider of weather, to copy and change. The weather is made up.

The weather pill runs it once for each question. The question comes as JSON on the standard input, and the answer is
written as JSON on the standard output. docs/reference/providers.md describes both.
"""
import json
import math
import sys
import time

HOUR = 60 * 60 * 1000
question = json.load(sys.stdin)
if question["ask"] != "forecast":
    print(json.dumps({"error": f"it doesn't know what {question['ask']} is"}))
    sys.exit()

# Replace this with the real weather at question["lat"] and question["lon"].
now = int(time.time() * 1000) // HOUR * HOUR
steps = []
for hour in range(7 * 24):
    warmth = math.sin((hour % 24) / 24 * 2 * math.pi)
    is_wet = hour % 30 < 5
    steps.append({
        "at": now + hour * HOUR,
        "temperature": round(8 + 5 * warmth, 1),
        "wind": 4,
        "gust": 9,
        "from": 270,
        "rain": 0.4 if is_wet else 0,
        "chance": 80 if is_wet else 5,
        "humidity": 90 if is_wet else 60,
        "sky": "lightRain" if is_wet else "partlyCloudy",
    })
print(json.dumps({"forecast": steps}))
