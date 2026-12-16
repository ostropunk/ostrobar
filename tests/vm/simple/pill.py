"""The simple form: writes each event to $HEARD."""
import os, sys
from ostrobar import Pill, button, buttons, slider, text

pill = Pill()
heard = open(os.environ["HEARD"], "a", buffering=1)
for event in ("open", "click", "press", "much"):
    pill.on(event)(lambda e: heard.write("simple " + repr({k: v for k, v in e.items() if v}) + "\n"))
pill.show(text="simple", card={"title": "Simple", "items": [text("Hello"), slider("Much", 50, "much", step=10), buttons(button("Press", "press"))]})
pill.run()
