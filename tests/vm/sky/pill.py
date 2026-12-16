"""Has a setting of every kind, for ⚙."""
from ostrobar import Pill, text

pill = Pill()
pill.show(text=f"sky {pill.settings.get('warnAt')}", card={"title": "Sky", "items": [text("Hello")]})
pill.run()
