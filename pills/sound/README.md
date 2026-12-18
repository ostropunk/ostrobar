# sound

The volume. A microphone beside its icon while an app records from the microphone; the card says which.

- **The wheel** on the pill changes the volume, **the middle button** mutes.
- **The card**: the output, the microphone with its level, and the apps that play, each with its volume. With several devices, a click
  chooses one.
- A slider goes to 100 %; the wheel and ← → go on to `"most"`.
- Where the bar can't be seen (a fullscreen window), a changed volume or a mute shows on the screen for a moment; how long is
  `"cardTimes"`' `"indicator"`.

The microphone is listened to for its level only while the card is open. Nothing is kept.

Settings: [SoundConfig.json](SoundConfig.json). Needs PipeWire with its tools (`pw-dump`, `pw-cli`, `pw-record`) and WirePlumber (`wpctl`);
on Arch `pipewire` and `wireplumber`.
