"""The simple form: writes each event to $MESSAGE_LOG."""
import os, sys
from ostrobar import Pill, button, buttons, slider, text

pill = Pill()
message_log = open(os.environ["MESSAGE_LOG"], "a", buffering=1)
for event_name in ("open", "click", "press", "much"):
    pill.on(event_name)(lambda event: message_log.write("simple " + repr({name: value for name, value in event.items() if value}) + "\n"))
pill.show(text="simple", card={"title": "Simple", "items": [text("Hello"), slider("Much", 50, "much", step=10), buttons(button("Press", "press"))]})
pill.run()
