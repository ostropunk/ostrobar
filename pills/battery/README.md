# battery

The laptop's battery: how full it is, and whether it charges. On a computer without one it isn't there.

The card says how long is left, or until it's full, what it draws, its health, and has the power profiles. A notification says when it's low
(`"warnAt"`).

`ostrobar-rs battery get`: the level and what it's doing.

Settings: [BatteryConfig.json](BatteryConfig.json). Needs UPower (Arch: `upower`); for the power profiles also `power-profiles-daemon`.
