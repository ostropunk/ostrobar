import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements
import "../../elements/ThemeMaker.js" as ThemeMaker

// ⚙ → Theme's editor: a whole theme from one colour (elements/ThemeMaker.js works out the rest, readable
// and told apart by brightness). It starts from the theme on now (how it was made, if the editor made
// it; else its accent, light or dark). Once you change something the bar shows the new colours at once
// (Theme.preview) and the other apps a moment later. A colour's dot clicked: its row, to set it by hand
// (pins: it stays while the rest changes); the colour square in that row (or the base colour's): a
// colour wheel (ColourWheel.qml), open until Set. What you make is kept, unnamed, as your theme
// "Current" when ⚙ closes or Done (Theme.keepEdit); Cancel puts back the theme you had. "Save as a new theme" keeps it by a name
// (~/.config/ostrobar/themes/<name>/, elements/scripts/themesave.py) and switches to it.
// Its own file: an inline component new in an update isn't found.
Column {
    id: ed
    property var host                       // SettingsPill: its drop-downs' layer (DropDown.qml)
    signal done()                           // saved: the page closes it
    spacing: 0

    // the base colour in OKLCH (lightness, chroma, hue): the sliders move these
    property real hue: 0
    property real chroma: 0.1
    property real lightness: 0.7
    property string harmony: "complementary"
    property bool light: false
    property bool set: false                // a set palette: the fixed hues pulled into the harmony's
    property var pins: ({})                 // colours set by hand: { error: "#rrggbb", … }
    // a dot clicked: its row (its #rrggbb, from the screen, Worked out): `editing` is its name ("base":
    // the base colour, whose row is always there). The colour square in that row clicked: the colour box
    // with the wheel (`wheelOpen`), open until Set (or Cancel). What's in it is the draft: the bar shows
    // it, nothing's kept until Set
    property string editing: ""
    property bool wheelOpen: false
    property string draft: ""               // #rrggbb in the box; "" = untouched (the colour as it is)
    property real dl: 0.7                   // the draft on the wheel: lightness, hue, share of the rim
    property real dh: 0
    property real dr: 0.5
    property string before: ""              // the theme on when the editor opened (Cancel: back to it)
    property bool finished: false           // cancelled or saved by a name: nothing more to keep
    property bool changed: false            // nothing previewed until you change something
    property string name: ""
    property string why: ""                 // why the last save was refused ("name", "builtin", "colors")
    readonly property string base: ThemeMaker.oklch(lightness, chroma, hue)
    // what's kept (Set, "Current", a name), and what's shown: the same with the box's draft in it
    readonly property var kept: ThemeMaker.make({ base: base, harmony: harmony, light: light, set: set, pins: pins })
    readonly property var made: !(wheelOpen && draft) ? kept
        : editing === "base" ? ThemeMaker.make({ base: draft, harmony: harmony, light: light, set: set, pins: pins })
        : ThemeMaker.make({ base: base, harmony: harmony, light: light, set: set, pins: Object.assign({}, pins, { [editing]: draft }) })
    readonly property var checks: made.checks

    function hex(c) { return "#" + [c.r, c.g, c.b].map(v => Math.round(v * 255).toString(16).padStart(2, "0")).join("") }
    function setBase(h) {
        const rgb = ThemeMaker.hexToRgb(h);
        if (!rgb) return false;
        const o = ThemeMaker.rgbToOklch(rgb);
        lightness = o.l; chroma = o.c; if (o.c > 0.005) hue = o.h;
        return true;
    }
    function touch() { changed = true; why = "" }
    function spec() { return { light: light, base: base, harmony: harmony, set: set, pins: pins, colors: kept.colors } }
    // a dot's row; with the box open, it moves to that colour (its draft dropped)
    function openRow(k) {
        if (editing === k) return;
        editing = k;
        if (wheelOpen) { draft = ""; toWheel(current()) }
    }
    function current() { return editing === "base" ? base : kept.colors[editing] }
    // the box: opened on a colour, from where it is now
    property bool changedBefore: false      // (Cancel in the box: as it was before it opened)
    function openWheel(k) {
        if (!wheelOpen) changedBefore = changed;
        editing = k;
        draft = "";
        toWheel(current());
        wheelOpen = true;
    }
    function toWheel(h) {           // a #rrggbb → where it is on the wheel (a grey keeps the hue it had)
        const rgb = ThemeMaker.hexToRgb(h);
        if (!rgb) return false;
        const o = ThemeMaker.rgbToOklch(rgb);
        dl = o.l;
        if (o.c > 0.005) dh = o.h;
        const rimC = ThemeMaker.maxChroma(o.l, dh);
        dr = rimC > 0.0005 ? Math.min(1, o.c / rimC) : 0;
        return true;
    }
    // a #rrggbb written in a dot's row (or picked from the screen): with the box open, exactly that on
    // the wheel (kept on Set); without it, set by hand at once
    function typed(h) {
        h = h.trim(); if (!h.startsWith("#")) h = "#" + h;
        if (!/^#[0-9a-fA-F]{6}$/.test(h)) return;
        if (!wheelOpen) { pin(editing, h); return }
        if (!toWheel(h)) return;
        draft = h.toLowerCase(); changed = true;
    }
    function wheeled() { draft = ThemeMaker.oklch(dl, dr * ThemeMaker.maxChroma(dl, dh), dh); changed = true }
    // the box closing under the keyboard (Set, Cancel, Worked out): back on the square it was opened
    // from, not the page's top (SettingsPill.navBackTo: where the navigation lands when its stop goes)
    function backToSquare() { if (host?.navBackTo) host.navBackTo(editing === "base" ? baseSquare : rowSquare, "") }
    function setBox() {             // Set: the draft becomes the colour (the base, or one set by hand)
        backToSquare();
        const h = draft || current();
        draft = ""; wheelOpen = false;
        if (editing === "base") { if (setBase(h)) touch() }
        else pin(editing, h);
    }
    function closeBox() {
        if (!wheelOpen) return;
        backToSquare();
        draft = ""; wheelOpen = false;
        changed = changedBefore;
        if (!changed) Theme.preview = null;
    }
    // kept as your theme "Current" (the preview stays until it's read: Theme.keepEdit)
    function keep() {
        if (!changed || finished) return;
        changed = false;
        Theme.keepEdit(spec());
    }
    function cancel() {
        finished = true;
        Theme.preview = null;
        if (before && Theme.name !== before) { Config.setValue("theme", before); Theme.setTheme(before) }
    }
    function pin(k, h) {
        h = h.trim(); if (!h.startsWith("#")) h = "#" + h;
        if (!ThemeMaker.hexToRgb(h) || !/^#[0-9a-fA-F]{6}$/.test(h)) return;
        const p = Object.assign({}, pins); p[k] = h.toLowerCase(); pins = p; touch();
    }
    function unpin(k) { const p = Object.assign({}, pins); delete p[k]; pins = p; touch() }
    readonly property var colourKeys: ({
        bg: "settings.editor_c_bg",
        text: "settings.editor_c_text",
        accent: "settings.editor_c_accent",
        highlight: "settings.editor_c_highlight",
        error: "settings.editor_c_error",
        warning: "settings.editor_c_warning",
        success: "settings.editor_c_success",
        red: "settings.editor_c_red",
        orange: "settings.editor_c_orange",
        yellow: "settings.editor_c_yellow",
        green: "settings.editor_c_green",
        aqua: "settings.editor_c_aqua",
        blue: "settings.editor_c_blue",
        purple: "settings.editor_c_purple"
    })
    function colourName(k) { return k === "base" ? Language.t("settings.editor_colour") : colourKeys[k] ? Language.t(colourKeys[k]) : "" }
    function show() { if (changed && visible) Theme.preview = { light: light, colors: made.colors } }
    onMadeChanged: show()
    onChangedChanged: show()
    // ⚙ closed with it open (Esc, a click outside): kept as "Current"; stepped aside for a pick: the
    // colours stay (what you pick from is what you see); shown again: the colours being made again
    onVisibleChanged: if (visible) show(); else if (!picking && !picker.running) keep()
    Component.onCompleted: {
        before = Theme.name;
        light = Theme.light;
        const m = Theme.theme.made;
        if (m && setBase(m.base || "")) {
            if (ThemeMaker.HARMONIES.includes(m.harmony)) harmony = m.harmony;
            set = m.set === true;
            pins = m.pins && typeof m.pins === "object" ? m.pins : {};
        } else setBase(hex(Theme.accent));
    }
    Component.onDestruction: {      // the page closed with it (Done, another section): kept
        keep();
        if (picker.running || picking) { ed.host.grabPaused = false; ed.host.stepAside = false }
    }

    // "pick from the screen": hyprpicker, when it's installed
    property bool canPick: false
    Process {
        running: true
        command: ["sh", "-c", "command -v hyprpicker"]
        onExited: code => ed.canPick = code === 0
    }
    // ⚙'s panel steps aside first (CardPill.stepAside: hidden, still open), so what's under it can be
    // picked too; hyprpicker starts once a frame without it is on the screen (it copies the screen as
    // it starts). grabPaused: its overlay takes the pointer and the keyboard, and ⚙ closing on that
    // took the editor with it and stopped hyprpicker under you
    property bool picking: false        // stepped aside, waiting for the frame without the panel
    property string pickFor: ""         // "" the base at once; else into the colour box
    function pick(k) {
        if (picker.running || picking) return;
        pickFor = k || "";
        ed.host.grabPaused = true;
        ed.host.stepAside = true;
        picking = true;
    }
    Connections {
        target: ed.picking ? ed.Window.window : null
        function onFrameSwapped() { if (!ed.visible && !settle.running) settle.start() }
    }
    // (the compositor shows that frame a little after Qt swaps it, and says nothing when it has:
    // started at the swap, hyprpicker still copied the panel, faded halfway)
    Timer {
        id: settle; interval: 150
        onTriggered: { ed.picking = false; picker.running = true }
    }
    Process {
        id: picker
        command: ["hyprpicker", "-f", "hex"]
        stdout: StdioCollector {
            onStreamFinished: {
                if (ed.pickFor) { if (text.trim()) ed.typed(text.trim()) }       // into the box (kept on Set)
                else if (ed.setBase(text.trim())) ed.touch();
            }
        }
        onExited: {
            ed.host.stepAside = false;
            ed.host.grabPaused = false;
            if (ed.host.pinned) ed.host.takeFocus();
        }
    }
    Process {
        id: saver
        stdout: StdioCollector {
            onStreamFinished: {
                let r = {};
                try { r = JSON.parse(text) } catch (e) { r = { ok: false, why: "colors" } }
                if (!r.ok) { ed.why = r.why || "colors"; return }
                ed.finished = true;
                Theme.preview = null;
                Catalog.refresh();
                Config.setValue("theme", r.theme);
                ed.done();
            }
        }
    }
    function save() {
        saver.command = ["python3", "-I", Quickshell.shellPath("elements/scripts/themesave.py"),
                         JSON.stringify(Object.assign(spec(), { name: name }))];
        saver.running = true;
    }

    FormRow {
        label: Language.t("settings.editor_colour")
        Chip {      // the base colour: clicked, the colour box on it
            id: baseSquare
            text: ""
            toggles: false
            accessibleName: Language.t("settings.editor_colour") + ": " + Language.t("settings.editor_wheel")
            selected: ed.wheelOpen && ed.editing === "base"
            implicitWidth: Theme.px(44)
            onClicked: ed.openWheel("base")
            Rectangle {
                anchors.fill: parent; anchors.margins: Theme.px(4)
                radius: Theme.px(6)
                color: ed.wheelOpen && ed.editing === "base" && ed.draft ? ed.draft : ed.base
                border.width: Theme.px(1); border.color: Theme.border
            }
        }
        SettingsField {
            width: Theme.px(90)
            selectOnFocus: true
            value: ed.base
            accessibleName: Language.t("settings.editor_colour")
            onPicked: t => { if (ed.setBase(t.startsWith("#") ? t : "#" + t)) ed.touch() }
            onEscaped: ed.host.focusCard()
        }
        Chip {
            visible: ed.canPick
            toggles: false      // an action: a screen reader doesn't say on/off
            text: Language.t("settings.editor_pick_from_the_screen")
            onClicked: ed.pick("")
        }
    }
    component Row3: FormRow {       // a slider of the base colour, with its value beside it
        id: r3
        property real from: 0
        property real to: 1
        property real step: 0.01
        property real value: 0
        property string shown: ""
        signal moved(real v)
        Slider {
            width: Math.max(Theme.px(120), r3.width - r3.labelWidth - Theme.px(70))
            from: r3.from; to: r3.to; stepSize: r3.step
            value: r3.value
            accessibleName: r3.label
            accessibleValue: r3.shown
            onMoved: v => r3.moved(v)
        }
        Text {
            height: Theme.control; verticalAlignment: Text.AlignVCenter
            text: r3.shown
            color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }
    Row3 {
        label: Language.t("settings.editor_hue")
        to: 359; step: 1; value: ed.hue; shown: Math.round(ed.hue) + "°"
        onMoved: v => { ed.hue = v; ed.touch() }
    }
    Row3 {
        label: Language.t("settings.editor_colourfulness")
        to: 0.25; step: 0.005; value: ed.chroma; shown: Math.round(ed.chroma / 0.25 * 100) + " %"
        onMoved: v => { ed.chroma = v; ed.touch() }
    }
    Row3 {
        label: Language.t("settings.editor_lightness")
        from: 0.3; to: 0.95; value: ed.lightness; shown: Math.round(ed.lightness * 100) + " %"
        onMoved: v => { ed.lightness = v; ed.touch() }
    }
    FormRow {
        label: Language.t("settings.editor_harmony")
        DropDown {
            host: ed.host; label: Language.t("settings.editor_harmony"); navId: "editor-harmony"
            options: ThemeMaker.HARMONIES.map(h => [h, Language.t(({ complementary: "settings.editor_harmony_complementary",
                analogous: "settings.editor_harmony_analogous", triadic: "settings.editor_harmony_triadic", split: "settings.editor_harmony_split",
                monochrome: "settings.editor_harmony_monochrome", chord: "settings.editor_harmony_chord",
                chordMirror: "settings.editor_harmony_chordMirror" })[h])])
            value: ed.harmony
            onChosen: v => { ed.harmony = v; ed.touch() }
        }
        DropDown {
            host: ed.host; label: Language.t("settings.variant"); navId: "editor-light"
            options: [[false, Language.t("settings.editor_dark")], [true, Language.t("settings.editor_light")]]
            value: ed.light
            onChosen: v => { ed.light = v; ed.touch() }
        }
    }
    FormRow {     // Henri's set palette: every hue from the harmony's, not only the accents
        label: Language.t("settings.editor_set_palette")
        OnOff { name: Language.t("settings.editor_set_palette"); on: ed.set; onTurned: v => { ed.set = v; ed.touch() } }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: Language.t("settings.editor_set_palette_note")
            color: Theme.textDim
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }
    FormRow {     // what it makes: the colours that carry meaning, and how readable it is
        label: Language.t("settings.editor_colours")
        Repeater {      // each a button: clicked, the colour box on it (below)
            model: ["bg", "text", "accent", "highlight", "error", "warning", "success", "red", "orange", "yellow", "green", "aqua", "blue", "purple"]
            delegate: Column {      // the dot, its name under it
                id: sw
                required property string modelData
                readonly property bool pinned: ed.pins[modelData] !== undefined
                spacing: Theme.px(2)
                Chip {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: ""
                    toggles: false
                    accessibleName: ed.colourName(sw.modelData) + (sw.pinned ? ", " + Language.t("settings.editor_by_hand") : "")
                    selected: ed.editing === sw.modelData
                    implicitWidth: height
                    onClicked: ed.openRow(sw.modelData)
                    Rectangle {     // the colour; a colour set by hand ringed in the text colour
                        anchors.centerIn: parent
                        width: Theme.px(18); height: width; radius: width / 2
                        color: ed.made.colors[sw.modelData]
                        border.width: sw.pinned ? Theme.px(3) : Theme.px(1)
                        border.color: sw.pinned ? Theme.text : Theme.border
                    }
                }
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: ed.colourName(sw.modelData)
                    color: ed.editing === sw.modelData ? Theme.text : Theme.textDim
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    Accessible.ignored: true        // (the dot says it)
                }
            }
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: Language.t("settings.editor_readable", { text: ed.checks.text, accent: ed.checks.accent, faint: ed.checks.faint })
                  + "  ·  " + Language.t(ed.checks.ok ? "settings.editor_apart_ok" : "settings.editor_apart_low")
            color: ed.checks.ok ? Theme.textDim : Theme.warning
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: Language.t("settings.editor_colours_note")
            color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }
    FormRow {     // the dot clicked: its colour by hand (kept while the rest changes) or worked out again;
                  // written here, it shows on the wheel below (kept on Set)
        visible: ed.editing !== "" && ed.editing !== "base"
        label: ed.colourName(ed.editing)
        Chip {      // its colour: clicked, the colour box with the wheel on it
            id: rowSquare
            text: ""
            toggles: false
            accessibleName: ed.colourName(ed.editing) + ": " + Language.t("settings.editor_wheel")
            selected: ed.wheelOpen
            implicitWidth: Theme.px(44)
            onClicked: ed.openWheel(ed.editing)
            Rectangle {
                anchors.fill: parent; anchors.margins: Theme.px(4)
                radius: Theme.px(6)
                color: box.now
                border.width: Theme.px(1); border.color: Theme.border
            }
        }
        SettingsField {
            width: Theme.px(90)
            selectOnFocus: true
            value: String(box.now)
            accessibleName: ed.colourName(ed.editing)
            onPicked: t => ed.typed(t)
            onEscaped: ed.host.focusCard()
        }
        Chip {
            visible: ed.canPick
            toggles: false
            text: Language.t("settings.editor_pick_from_the_screen")
            accessibleName: ed.colourName(ed.editing) + ": " + text
            onClicked: ed.pick(ed.editing)
        }
        Chip {
            visible: ed.editing !== "" && ed.pins[ed.editing] !== undefined
            toggles: false
            text: Language.t("settings.editor_worked_out")
            accessibleName: ed.colourName(ed.editing) + ": " + text
            onClicked: { ed.closeBox(); ed.unpin(ed.editing) }
        }
    }
    // the colour box: a wheel (hue round it, colourfulness out to the rim) and the lightness; open until
    // Set (or Cancel). The bar shows the draft meanwhile; Set makes it the colour (a dot's: set by hand,
    // ringed). Its #rrggbb, from the screen and Worked out: the row above (the base's: its own row)
    Rectangle {
        id: box
        visible: ed.wheelOpen
        width: parent.width
        height: visible ? boxRow.implicitHeight + Theme.space(3) * 2 : 0
        radius: Theme.cardRadius
        color: Theme.bgRaised
        border.width: Theme.px(1); border.color: Theme.border
        readonly property color was: !ed.editing ? "transparent" : ed.editing === "base" ? ed.base : ed.kept.colors[ed.editing]
        readonly property color now: ed.wheelOpen && ed.draft ? ed.draft : was
        Row {
            id: boxRow
            // (for the keyboard: a row, the wheel first, then what's beside it; by the screen alone the
            // wheel's middle, lower than the column's top, put it last)
            readonly property string cardLayout: "row"
            x: Theme.space(3); y: Theme.space(3)
            spacing: Theme.space(4)
            ColourWheel {
                lightness: ed.dl; hue: ed.dh; rim: ed.dr
                accessibleName: ed.colourName(ed.editing) + ": " + Language.t("settings.editor_wheel")
                accessibleValue: String(box.now)
                onPicked: (h, r) => { ed.dh = h; ed.dr = r; ed.wheeled() }
            }
            Column {
                spacing: Theme.space(2)
                width: box.width - Theme.space(3) * 2 - Theme.px(170) - Theme.space(4)
                Row {       // as it was | as it would be
                    Rectangle { width: Theme.px(48); height: Theme.control; color: box.was; radius: Theme.px(6) }
                    Rectangle { width: Theme.px(48); height: Theme.control; color: box.now; radius: Theme.px(6) }
                }
                Slider {
                    width: Math.max(Theme.px(100), parent.width)
                    from: 0.05; to: 0.98; stepSize: 0.01
                    value: ed.dl
                    accessibleName: ed.colourName(ed.editing) + ": " + Language.t("settings.editor_lightness")
                    accessibleValue: Math.round(ed.dl * 100) + " %"
                    onMoved: v => { ed.dl = v; ed.wheeled() }
                }
                Flow {
                    width: parent.width
                    spacing: Theme.space(1)
                    Chip {
                        toggles: false
                        text: Language.t("settings.editor_set")
                        accessibleName: ed.colourName(ed.editing) + ": " + text
                        accent: Theme.accent
                        selected: true
                        onClicked: ed.setBox()
                    }
                    Chip {
                        toggles: false
                        text: Language.t("settings.cancel")
                        accessibleName: ed.colourName(ed.editing) + ": " + text
                        onClicked: ed.closeBox()
                    }
                }
            }
        }
    }
    FormRow {
        label: Language.t("settings.editor_name")
        SettingsField {
            width: Theme.px(180)
            value: ed.name
            placeholder: Language.t("settings.editor_name_placeholder")
            accessibleName: Language.t("settings.editor_name")
            onPicked: t => { ed.name = t.trim(); ed.why = "" }
            onEscaped: ed.host.focusCard()
        }
        Chip {
            visible: ed.changed && ed.name !== ""
            toggles: false      // an action: a screen reader doesn't say on/off
            text: Language.t("settings.editor_save")
            accent: Theme.accent
            onClicked: ed.save()
        }
        Text {
            visible: ed.why !== ""
            width: parent.width; wrapMode: Text.WordWrap
            text: ed.why ? Language.t(({ name: "settings.editor_why_name", builtin: "settings.editor_why_builtin" })[ed.why] ?? "settings.editor_why_colors") : ""
            color: Theme.error; font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }
}
