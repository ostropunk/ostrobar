import QtQuick
import Quickshell
import Quickshell.Hyprland
import qs.elements
import qs.pills.weather

// Weather from SMHI, in the same style as the other widgets.
//   pill   : symbol + temperature
//   hover  : card (growing leftwards) — now, the next 12 hours, the next 7 days
//   click  : pins it open; click outside / Esc closes
CardPill {
    id: root
    accessibleName: Language.t("weather.weather")      // for screen readers

    onOpenChanged: {
        if (open && Date.now() - Weather.fetched > 10 * 60000) Weather.refresh();
        if (open) hourAt = 0;      // (the keyboard on the hours starts at the first one)
    }

    // ── settings: defaults in WeatherConfig.json, your own in config.json; the backend reads them itself
    // (Weather.settings), so they hold for its services without the pill too ──
    property string provider: "smhi"
    property string model: ""
    property string contact: ""
    SeenBy { key: "weather"; on: root.seen }     // (its backend fetches every half hour while one is seen)

    readonly property var now: Weather.now
    readonly property int pillWidth: pillRow.implicitWidth + Theme.px(20)
    readonly property int cardWidth: Theme.card("S")
    readonly property int cardHeight: Theme.px(232) + Math.max(1, Weather.days.length) * Theme.px(27) + Theme.px(12)


    function dayName(iso, i) {
        if (i === 0) return Language.t("weather.today");
        if (i === 1) return Language.t("weather.tomorrow");
        const p = iso.split("-").map(Number);
        return Language.cap(Language.locale.toString(new Date(p[0], p[1] - 1, p[2]), "ddd d"));
    }

    // for screen readers: every part of the card is a stop of its own, said in words (the icons and
    // "mm", "m/s" say nothing aloud): mm and m/s as words, the wind's direction in full
    // the keyboard on the hours: one stop, ←/→ along it (starts at the first hour each time the card opens)
    property int hourAt: 0
    function mmSpoken(v) { return Language.t("weather.millimetres", { count: v }) }
    function msSpoken(v) { return Language.t("weather.metres_per_second", { count: v }) }

    // ───────── the pill (CardPill in a PillBox) ─────────
    tabInset: Theme.px(10)
    tabWidth: root.pillWidth
    peekWidth: root.cardWidth
    peekHeight: root.cardHeight

    tab: TabRow {
        id: pillRow
        spacing: Theme.space(1.5)
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: root.now ? Weather.icon(root.now.symbol, root.now.night) : Theme.icon("cloudy")
            color: root.now ? Weather.tint(root.now.symbol, root.now.night) : Theme.textFaint
            font.pixelSize: Theme.iconSize + Theme.px(1)
        }
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: root.now ? Units.temp(root.now.temp, root.units) : "–"
            color: Weather.error && !root.now ? Theme.textFaint : Theme.text
        }
    }

    peekView: Component { Item {
        width: root.cardWidth; height: root.cardHeight
        // the keyboard (elements/CardNavigation.js): the place, now (and its details), the hours, the days
        readonly property string cardLayout: "list"
        // place + source
        CardHeading {   // place · source (· offline when showing the last saved forecast), beside the box's tabs
            pill: root; fill: true
            font.capitalization: Font.MixedCase; font.letterSpacing: 0     // a line of text, not a title
            readonly property bool navStop: visible
            readonly property bool a11ySpeaks: true
            Accessible.role: Accessible.StaticText
            Accessible.name: text.replace(/\s+·\s+/g, ", ")
            Accessible.ignored: !visible
            text: Weather.place + "  ·  " + (Weather.providerName || "…") + (Weather.stale ? "  ·  " + Language.t("weather.offline") : "")
            color: Weather.stale ? Theme.error : Theme.textDim
            font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true
        }

        Text {
            visible: !root.now
            x: Theme.px(16); y: Theme.px(46)
            width: parent.width - Theme.px(32)
            wrapMode: Text.WordWrap
            text: Weather.outside ? Language.t("weather.has_no_forecast_for_choose_another", { provider_name: Weather.providerName, place: Weather.place })
                : Weather.error ? Language.t("weather.can_t_be_reached", { provider_name: Weather.providerName || "SMHI" }) : Language.t("weather.loading")
            color: Theme.textFaint
            font.family: Theme.font; font.pixelSize: Theme.fs("medium")
        }

        // ── now ──
        Item {
            visible: root.now !== null
            readonly property bool navStop: visible
            readonly property string cardLayout: "list"     // a stop itself, holding the details: ↓ into them
            readonly property bool a11ySpeaks: true
            Accessible.role: Accessible.StaticText
            Accessible.name: !root.now ? "" : [Units.temp(root.now.temp, root.units), Weather.describe(root.now.symbol),
                                              Language.t("weather.feels_like", { temp: Units.temp(root.now.feels, root.units) })].join(", ")
            Accessible.ignored: !visible
            x: Theme.px(16); y: Theme.px(32)
            width: parent.width - Theme.px(32); height: Theme.px(72)
            Text {
                id: bigIcon
                y: Theme.px(2)
                text: root.now ? Weather.icon(root.now.symbol, root.now.night) : ""
                color: root.now ? Weather.tint(root.now.symbol, root.now.night) : Theme.text
                font.family: Theme.font; font.pixelSize: Theme.px(44)
            }
            Text {
                id: bigTemp
                x: bigIcon.width + Theme.px(12); y: -2
                text: root.now ? Units.temp(root.now.temp, root.units) : ""
                color: Theme.text
                font.family: Theme.font; font.pixelSize: Theme.px(34); font.bold: true
            }
            Text {
                x: bigTemp.x; y: Theme.px(40)
                width: Theme.px(190)
                elide: Text.ElideRight
                text: root.now ? Weather.describe(root.now.symbol) : ""
                color: Theme.text
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }
            Text {
                x: bigTemp.x; y: Theme.px(56)
                text: root.now ? Language.t("weather.feels_like", { temp: Units.temp(root.now.feels, root.units) }) : ""
                color: Theme.textDim
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            // sunrise and sunset, under the temperature: each glyph before its time
            Row {
                x: bigTemp.x; y: Theme.px(76)
                visible: root.now !== null && root.now !== undefined
                spacing: Theme.space(1)
                readonly property bool navStop: true
                readonly property bool a11ySpeaks: true
                Accessible.role: Accessible.StaticText
                Accessible.name: Language.cap(Language.t("weather.sunrise_sunset", { sunrise: DateTime.time(Weather.sun.rise, root.dateTime), sunset: DateTime.time(Weather.sun.set, root.dateTime) }))
                Accessible.ignored: !visible
                Text { text: Theme.icon("sunrise"); color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("body"); anchors.verticalCenter: parent.verticalCenter }
                Text { text: DateTime.time(Weather.sun.rise, root.dateTime); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small"); anchors.verticalCenter: parent.verticalCenter }
                Item { width: Theme.space(2); height: Theme.px(1) }
                Text { text: Theme.icon("sunset"); color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("body"); anchors.verticalCenter: parent.verticalCenter }
                Text { text: DateTime.time(Weather.sun.set, root.dateTime); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small"); anchors.verticalCenter: parent.verticalCenter }
            }
            // details on the right
            CardList {
                anchors.right: parent.right
                spacing: Theme.space(0.5)
                Repeater {
                    // [icon, what it shows, what a screen reader says]
                    model: root.now ? [
                        [Theme.icon("wind"), Language.t("weather.wind_speed", { n: Units.number(root.now.wind, 1) }) + " " + Weather.compass(root.now.windDir)
                                      + (root.now.gust > root.now.wind + 2 ? "  ·  " + Language.t("weather.gusts", { gust: Math.round(root.now.gust) }) : ""),
                         Language.t("weather.wind") + ": " + root.msSpoken(Math.round(root.now.wind * 10) / 10) + " " + Weather.compassSpoken(root.now.windDir)
                                      + (root.now.gust > root.now.wind + 2 ? ", " + Language.t("weather.gusts", { gust: root.msSpoken(Math.round(root.now.gust)) }) : "")],
                        [Theme.icon("precipitation"), Units.percent(root.now.precipProb) + "  ·  " + Language.t("weather.mm", { n: Units.number(root.now.precip, 1) }),
                         Language.t("weather.rain") + ": " + Math.round(root.now.precipProb) + " %, " + root.mmSpoken(Math.round(root.now.precip * 10) / 10)],
                        [Theme.icon("humidity"), Units.percent(root.now.humidity), Language.t("weather.humidity", { humidity: Math.round(root.now.humidity) })]
                    ] : []
                    delegate: Row {
                        required property var modelData
                        readonly property bool navStop: true
                        readonly property bool a11ySpeaks: true
                        Accessible.role: Accessible.StaticText
                        Accessible.name: Language.cap(modelData[2])
                        Accessible.ignored: !visible
                        anchors.right: parent.right
                        spacing: Theme.space(1.5)
                        Text { text: modelData[1]; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                        Text { width: Theme.px(14); text: modelData[0]; color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("body"); horizontalAlignment: Text.AlignHCenter }
                    }
                }
            }
        }

        Rectangle { x: Theme.px(16); y: Theme.px(132); width: parent.width - Theme.px(32); height: Theme.px(1); color: Theme.bgHigh }

        // ── next 12 hours ──
        Row {
            id: hoursRow
            x: Theme.px(16); y: Theme.px(142)
            spacing: 0
            Repeater {
                model: Weather.hours
                delegate: Item {
                    id: hcol
                    required property var modelData
                    width: (root.cardWidth - Theme.px(32)) / 12; height: Theme.px(76)
                    required property int index
                    readonly property bool navStop: true     // one stop (Bar.qml's group), ←/→ along the hours
                    readonly property var navGroup: hoursRow
                    readonly property bool navGroupHere: index === root.hourAt
                    function navOwnKey(k) {
                        const d = k === Qt.Key_Left ? -1 : k === Qt.Key_Right ? 1 : 0;
                        if (!d) return false;
                        root.hourAt = Math.max(0, Math.min(Weather.hours.length - 1, root.hourAt + d));
                        return true;
                    }
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.StaticText
                    Accessible.name: [DateTime.time(hcol.modelData.t, root.dateTime), Units.temp(hcol.modelData.temp, root.units),
                                      Weather.describe(hcol.modelData.symbol),
                                      hcol.modelData.precip > 0.05 ? root.mmSpoken(Math.round(hcol.modelData.precip * 10) / 10) : "",
                                      hcol.modelData.precipProb >= 20 ? Language.t("weather.rain") + " " + Units.percent(hcol.modelData.precipProb) : ""].filter(x => x).join(", ")
                    Accessible.ignored: !visible
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: DateTime.hour(hcol.modelData.t, root.dateTime, hcol.index === 0 || new Date(hcol.modelData.t).getHours() % 12 === 0)
                        color: Theme.textDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: Theme.px(16)
                        text: Weather.icon(hcol.modelData.symbol, hcol.modelData.night)
                        color: Weather.tint(hcol.modelData.symbol, hcol.modelData.night)
                        font.family: Theme.font; font.pixelSize: Theme.px(17)
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: Theme.px(42)
                        text: Units.temp(hcol.modelData.temp, root.units)
                        color: Theme.text
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    // precipitation: bar (mm) with the chance under it
                    Rectangle {
                        anchors.horizontalCenter: parent.horizontalCenter
                        anchors.bottom: parent.bottom; anchors.bottomMargin: Theme.space(3)
                        width: Theme.px(8); radius: Theme.px(2)
                        height: Math.min(Theme.px(12), Math.max(Theme.px(2), Math.round(hcol.modelData.precip * Theme.px(8))))
                        visible: hcol.modelData.precip > 0.05
                        color: Theme.blue
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        anchors.bottom: parent.bottom
                        visible: hcol.modelData.precipProb >= 20
                        text: Units.percent(hcol.modelData.precipProb)
                        font.letterSpacing: -0.5
                        color: Theme.blue
                        font.family: Theme.font; font.pixelSize: Theme.px(9)
                    }
                }
            }
        }

        Rectangle { x: Theme.px(16); y: Theme.px(224); width: parent.width - Theme.px(32); height: Theme.px(1); color: Theme.bgHigh }

        // ── next 7 days: name, symbol, min–max on a shared scale, precipitation ──
        CardList {   // ↑/↓ through the days, "3 of 7"
            x: Theme.px(16); y: Theme.px(232)
            width: parent.width - Theme.px(32)
            spacing: 0
            announcePosition: true
            readonly property real lo: Math.min(...Weather.days.map(d => d.min), 0)
            readonly property real hi: Math.max(...Weather.days.map(d => d.max), 1)
            Repeater {
                model: Weather.days
                delegate: Item {
                    id: drow
                    required property var modelData
                    required property int index
                    width: parent.width; height: Theme.px(27)
                    readonly property bool navStop: true     // ↑/↓ through the days
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.StaticText
                    Accessible.name: root.dayName(drow.modelData.date, drow.index) + ": " + [Weather.describe(drow.modelData.symbol),
                                     Units.temp(drow.modelData.min, root.units) === Units.temp(drow.modelData.max, root.units) ? Units.temp(drow.modelData.max, root.units)
                                     : Language.t("weather.to", { low: Units.temp(drow.modelData.min, root.units), high: Units.temp(drow.modelData.max, root.units) }),
                                     drow.modelData.precip >= 0.1 ? root.mmSpoken(Math.round(drow.modelData.precip * 10) / 10) : ""].filter(x => x).join(", ")
                    Accessible.ignored: !visible
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Theme.px(74)
                        text: root.dayName(drow.modelData.date, drow.index)
                        color: drow.index === 0 ? Theme.text : Theme.textSoft
                        font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: drow.index === 0
                    }
                    Text {
                        x: Theme.px(78)
                        anchors.verticalCenter: parent.verticalCenter
                        width: Theme.px(22); horizontalAlignment: Text.AlignHCenter
                        text: Weather.icon(drow.modelData.symbol, false)
                        color: Weather.tint(drow.modelData.symbol, false)
                        font.family: Theme.font; font.pixelSize: Theme.px(15)
                    }
                    Text {
                        x: Theme.px(108)
                        anchors.verticalCenter: parent.verticalCenter
                        width: Theme.px(32); horizontalAlignment: Text.AlignRight
                        text: Units.temp(drow.modelData.min, root.units)
                        color: Theme.textDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    Rectangle {   // the day's range on the week's scale
                        id: track
                        // what's left after the columns either side (the max and the precipitation)
                        x: Theme.px(146); width: drow.width - x - Theme.px(110); height: Theme.px(4); radius: Theme.px(2)
                        anchors.verticalCenter: parent.verticalCenter
                        color: Theme.bgHigh
                        readonly property real span: Math.max(1, drow.parent.hi - drow.parent.lo)
                        Rectangle {
                            x: (drow.modelData.min - drow.parent.lo) / track.span * track.width
                            width: Math.max(Theme.px(4), (drow.modelData.max - drow.modelData.min) / track.span * track.width)
                            height: parent.height; radius: Theme.px(2)
                            color: drow.modelData.max <= 0 ? Theme.blue : drow.modelData.min >= 15 ? Theme.orange : Theme.aqua
                        }
                    }
                    Text {
                        x: track.x + track.width + Theme.px(6)
                        anchors.verticalCenter: parent.verticalCenter
                        width: Theme.px(30)
                        text: Units.temp(drow.modelData.max, root.units)
                        color: Theme.text
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    Text {
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        visible: drow.modelData.precip >= 0.1
                        text: Language.t("weather.mm", { n: Units.number(drow.modelData.precip, 1) })
                        color: Theme.blue
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                }
            }
        }

    } }
}
