import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements
import "../../elements/ThemeMaker.js" as ThemeMaker

// ⚙ → Theme's editor: a whole theme from one colour (elements/ThemeMaker.js works out the rest, readable
// and told apart by brightness). It starts from the theme on now (its accent, light or dark); once you
// change something the whole bar shows the new colours (Theme.preview) and "Save as a new theme" writes
// it to ~/.config/ostrobar/themes/<name>/ (elements/scripts/themesave.py) and switches to it. Closing it
// without saving puts the theme back. Its own file: an inline component new in an update isn't found.
Column {
    id: ed
    property var host                       // SettingsPill: its drop-downs' layer (DropDown.qml)
    signal done()                           // saved or cancelled: the page closes it
    spacing: 0

    // the base colour in OKLCH (lightness, chroma, hue): the sliders move these
    property real hue: 0
    property real chroma: 0.1
    property real lightness: 0.7
    property string harmony: "complementary"
    property bool light: false
    property bool set: false                // a set palette: the fixed hues pulled into the harmony's
    property bool changed: false            // nothing previewed until you change something
    property string name: ""
    property string why: ""                 // why the last save was refused ("name", "builtin", "colors")
    readonly property string base: ThemeMaker.oklch(lightness, chroma, hue)
    readonly property var made: ThemeMaker.make({ base: base, harmony: harmony, light: light, set: set })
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
    function show() { if (changed && visible) Theme.preview = { light: light, colors: made.colors } }
    onMadeChanged: show()
    onChangedChanged: show()
    // ⚙ closed with it open (Esc, a click outside), or stepped aside for a pick: the theme as it was
    // (picked from the screen in its own colours); shown again: the new colours again
    onVisibleChanged: if (visible) show(); else Theme.preview = null
    Component.onCompleted: { setBase(hex(Theme.accent)); light = Theme.light }
    Component.onDestruction: {      // closed without saving: the theme as it was
        Theme.preview = null;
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
    function pick() {
        if (picker.running || picking) return;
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
        stdout: StdioCollector { onStreamFinished: if (ed.setBase(text.trim())) ed.touch() }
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
                Theme.preview = null;
                Catalog.refresh();
                Config.setValue("theme", r.theme);
                ed.done();
            }
        }
    }
    function save() {
        saver.command = ["python3", "-I", Quickshell.shellPath("elements/scripts/themesave.py"),
                         JSON.stringify({ name: name, light: light, base: base, harmony: harmony, set: set, colors: made.colors })];
        saver.running = true;
    }

    FormRow {
        label: Language.t("settings.editor_colour")
        Rectangle {
            width: Theme.px(36); height: Theme.control; radius: Theme.px(6)
            color: ed.base
            border.width: Theme.px(1); border.color: Theme.border
        }
        SettingsField {
            width: Theme.px(90)
            value: ed.base
            accessibleName: Language.t("settings.editor_colour")
            onPicked: t => { if (ed.setBase(t.startsWith("#") ? t : "#" + t)) ed.touch() }
            onEscaped: ed.host.focusCard()
        }
        Chip {
            visible: ed.canPick
            toggles: false      // an action: a screen reader doesn't say on/off
            text: Language.t("settings.editor_pick_from_the_screen")
            onClicked: ed.pick()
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
        Repeater {
            model: ["bg", "text", "accent", "highlight", "error", "warning", "success", "red", "orange", "yellow", "green", "aqua", "blue", "purple"]
            delegate: Rectangle {
                required property string modelData
                width: Theme.px(18); height: Theme.px(18); radius: Theme.px(9)
                color: ed.made.colors[modelData]
                border.width: Theme.px(1); border.color: Theme.border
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
