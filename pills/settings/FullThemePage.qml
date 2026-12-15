import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// Theme in All settings: the themes (the card's page), then the wallpaper and the pointer of the
// theme on now: yours (config.json) over the theme's own (its file's "wallpaper", "cursor"), and
// "Restore default" while yours is there. Each only while it follows the theme (themeApps).
CardList {
    id: tf
    property var pill              // SettingsPill
    width: parent ? parent.width : 0
    spacing: 0
    Loader { width: parent.width; sourceComponent: Component { ThemePage { pill: tf.pill } } }
    Gap {}

    // ── the wallpaper: an automation's, yours (config.json "wallpaper" "pictures"), the theme's, a gradient ──
    readonly property bool wallOn: Config.themeApps.wallpaper !== false
    readonly property var pics: Config.wallpaper.pictures && typeof Config.wallpaper.pictures === "object" ? Config.wallpaper.pictures : ({})
    readonly property string scheme: Theme.name.split("/")[0]
    // yours that this theme takes, the most exact first (as theming/apply.py picks): its key, or ""
    readonly property string ownKey: [Theme.name, scheme, Theme.light ? "light" : "dark", "default"]
        .find(k => typeof pics[k] === "string" && pics[k] !== "") ?? ""
    readonly property var themeWall: Theme.theme.wallpaper ?? null
    function setPic(path) {
        const p = JSON.parse(JSON.stringify(pics));
        if (path) p[ownKey || Theme.name] = path; else delete p[ownKey];
        Config.setMembers("wallpaper", { pictures: Object.keys(p).length ? p : null });
    }
    function wallSource() {
        if (Theme.automationWallpaper) return Language.t("settings.wall_from_automation", { path: Theme.automationWallpaper });
        if (ownKey) return Language.t({ default: "settings.wall_yours_every", light: "settings.wall_yours_light", dark: "settings.wall_yours_dark" }[ownKey]
                                      ?? (ownKey === scheme ? "settings.wall_yours_scheme" : "settings.wall_yours_theme"),
                                      { path: pics[ownKey], scheme: Theme.theme.name ?? scheme });
        // the theme's only once it's there (not downloaded yet, or offline: the gradient shows)
        if (themeWall?.url && wallShown.startsWith(themePictures)) return Language.t("settings.wall_the_theme_s", { credit: themeWall.credit ?? "", licence: themeWall.licence ?? "" });
        return Language.t("settings.wall_gradient");
    }
    // the one shown now (theming/apply.py's link) and where it points: read again after each run of it
    readonly property string wallLink: Paths.state + "/theme/wallpaper"
    readonly property string themePictures: Paths.data + "/wallpapers/"
    property string wallShown: ""
    Process {
        id: wallRead
        running: tf.wallOn
        command: ["readlink", "-f", tf.wallLink]
        stdout: StdioCollector { onStreamFinished: tf.wallShown = text.trim() }
    }
    readonly property int applied: Theme.applied
    onAppliedChanged: {
        wallImage.source = ""; wallImage.source = Qt.binding(() => tf.wallOn ? "file://" + tf.wallLink : "");
        if (wallOn) wallRead.running = true      // (it's done by then: a quick one)
    }

    FormRow {
        label: Language.t("settings.wallpaper")
        Note {
            visible: !tf.wallOn
            x: 0; width: parent.width
            text: Language.t("settings.the_wallpaper_doesn_t_follow_the")
        }
        Rectangle {     // what it looks like now
            visible: tf.wallOn
            width: Theme.px(120); height: Theme.px(68); radius: Theme.px(6)
            color: Theme.bgRaised; clip: true
            Image {
                id: wallImage
                anchors.fill: parent
                source: tf.wallOn ? "file://" + tf.wallLink : ""
                sourceSize.width: Theme.px(240)
                asynchronous: true; cache: false
                fillMode: Image.PreserveAspectCrop
            }
        }
        Column {
            visible: tf.wallOn
            width: Math.max(Theme.px(160), parent.width - Theme.px(120) - Theme.space(1.5))
            spacing: Theme.space(1)
            Note { x: 0; width: parent.width; text: tf.wallSource() }
            SettingsField { onEscaped: pill.focusCard();
                width: parent.width
                value: tf.ownKey ? tf.pics[tf.ownKey] : ""
                placeholder: Language.t("settings.a_picture_or_a_folder_of")
                accessibleName: Language.t("settings.wallpaper")
                onPicked: t => tf.setPic(t.trim())
            }
            Chip {
                visible: tf.ownKey !== ""
                toggles: false      // an action: a screen reader doesn't say on/off
                text: Language.t("settings.restore_default")
                accessibleName: Language.t("settings.wallpaper") + ": " + text
                onClicked: tf.setPic("")
            }
        }
    }

    // ── the pointer: yours (config.json "cursorTheme", "cursorColor", "cursorOutline") over the theme's ──
    readonly property bool cursorOn: Config.themeApps.cursor === true
    readonly property string ownCursor: Config.data.cursorTheme || ""
    readonly property bool ownColours: !!(Config.data.cursorColor || Config.data.cursorOutline)
    property var cursorThemes: []       // the installed ones (theming/apply.py cursors)
    Process {
        running: tf.cursorOn
        command: ["python3", "-I", Quickshell.shellPath("theming/apply.py"), "cursors"]
        stdout: StdioCollector { onStreamFinished: { try { tf.cursorThemes = JSON.parse(text) } catch (e) { tf.cursorThemes = [] } } }
    }
    FormRow {
        label: Language.t("settings.pointer")
        Note {
            visible: !tf.cursorOn
            x: 0; width: parent.width
            text: Language.t("settings.the_pointer_doesn_t_follow_the")
        }
        DropDown {
            visible: tf.cursorOn
            host: pill; label: Language.t("settings.pointer"); navId: "pointer"
            options: [["", Language.t("settings.pointer_the_theme_s")]]
                .concat(tf.cursorThemes.map(n => [n, n]))
                .concat(tf.ownCursor && !tf.cursorThemes.includes(tf.ownCursor) ? [[tf.ownCursor, Language.t("settings.pointer_not_installed", { name: tf.ownCursor })]] : [])
            value: tf.ownCursor
            onChosen: v => Config.setValue("cursorTheme", v || null)
        }
        Text {      // your colours for the theme's pointer
            visible: tf.cursorOn && !tf.ownCursor && tf.ownColours
            height: Theme.control; verticalAlignment: Text.AlignVCenter
            text: Language.t("settings.pointer_your_colours", { color: Config.data.cursorColor || "accent", outline: Config.data.cursorOutline || "text" })
            color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
        Chip {
            visible: tf.cursorOn && (tf.ownCursor !== "" || tf.ownColours)
            toggles: false      // an action: a screen reader doesn't say on/off
            text: Language.t("settings.restore_default")
            accessibleName: Language.t("settings.pointer") + ": " + text
            onClicked: { Config.setValue("cursorTheme", null); Config.setValue("cursorColor", null); Config.setValue("cursorOutline", null) }
        }
    }

    FormRow {   // config.json "contrast": the theme's own colours, or every text colour readable (WCAG AA)
        label: Language.t("settings.contrast")
        DropDown {
            host: pill; label: Language.t("settings.contrast"); navId: "theme-contrast"
            options: [[false, Language.cap(Language.t("settings.the_theme_s"))], [true, Language.cap(Language.t("settings.readable_wcag_aa"))]]
            value: Theme.readable === true
            onChosen: v => Config.setValue("contrast", v ? "readable" : null)
        }
    }
    Item { width: Theme.px(1); height: Theme.px(14) }
    Label { leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.fonts") }
    CardList {
        spacing: 0
        id: fontsBlock
        width: parent.width
        Repeater {
            model: pill.fontRows
            delegate: Column {
                id: frow
                required property var modelData
                readonly property string key: modelData.key
                readonly property string own: Theme.ownFont(key)          // config.json's, "" = the theme's
                readonly property string shown: own || modelData.theme
                readonly property bool picking: pill.fontPicking === key
                width: parent.width
                Item {
                    width: parent.width; height: pill.rowHeight
                    readonly property real labelWant: fname.implicitWidth + Theme.px(4)
                    Text {
                        id: fname
                        x: Theme.px(8); width: pill.formLabelWidth; anchors.verticalCenter: parent.verticalCenter
                        elide: Text.ElideRight
                        text: Language.t(frow.modelData.label)
                        color: frow.own ? Theme.text : Theme.textSoft
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    Rectangle {   // the font in use, in itself: a click opens the list
                        id: fontButton
                        x: Theme.px(12) + pill.formLabelWidth; width: parent.width - x - Theme.px(28); height: Theme.px(22); radius: Theme.px(6)
                        anchors.verticalCenter: parent.verticalCenter
                        color: fbm.containsMouse || frow.picking ? Theme.bgHigh : Theme.bgRaised
                        Text {
                            anchors.left: parent.left; anchors.leftMargin: Theme.space(2)
                            anchors.right: themesLabel.visible ? themesLabel.left : parent.right; anchors.rightMargin: Theme.space(2)
                            anchors.verticalCenter: parent.verticalCenter
                            elide: Text.ElideRight
                            text: frow.shown
                            color: Theme.text
                            font.family: frow.shown; font.pixelSize: Theme.fs("body")
                        }
                        Text {
                            id: themesLabel
                            visible: !frow.own
                            anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                            anchors.verticalCenter: parent.verticalCenter
                            text: Language.t("settings.the_theme_s")
                            color: Theme.textFaint
                            font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                        }
                        MouseArea {
                            id: fbm
                            anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                pill.pinForInput();
                                pill.fontPicking = frow.picking ? "" : frow.key;
                                if (pill.fontPicking) { search.text = ""; search.forceActiveFocus() }
                            }
                        }
                    }
                    Text {   // back to the theme's font
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(1.5)
                        anchors.verticalCenter: parent.verticalCenter
                        visible: frow.own !== ""
                        text: "↺"
                        color: frm.containsMouse ? Theme.accent : Theme.textDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                        MouseArea { id: frm; anchors.fill: parent; anchors.margins: -Theme.space(1); hoverEnabled: true
    readonly property bool a11ySpeaks: true; Accessible.role: Accessible.Button; Accessible.name: Language.t("settings.reset"); Accessible.ignored: !visible
                                    cursorShape: Qt.PointingHandCursor; onClicked: pill.setFont(frow.key, "") }
                    }
                }
                Item {   // the list: type to narrow it, ↑/↓ and Enter or a click to choose, Esc closes
                    id: picker
                    visible: frow.picking
                    width: parent.width; height: visible ? Theme.px(26) + list.height + (note.visible ? note.height + Theme.px(4) : 0) + Theme.px(6) : 0
                    readonly property var matches: {
                        const q = search.text.trim().toLowerCase();
                        const all = frow.key === "monospace" ? pill.monoFamilies : frow.key === "bar" ? pill.iconFamilies : pill.families;
                        return q ? all.filter(f => f.toLowerCase().includes(q)) : all;
                    }
                    Rectangle {
                        x: Theme.px(12) + pill.formLabelWidth; width: parent.width - x - Theme.px(28); height: Theme.px(22); radius: Theme.px(6)
                        color: Theme.bgRaised
                        border.width: Theme.px(1); border.color: search.activeFocus ? Theme.accent : "transparent"
                        TextInput {
                            id: search
                            Accessible.name: Language.t("settings.search_fonts", { count: picker.matches.length })
                            Accessible.ignored: !visible
                            anchors.fill: parent; anchors.leftMargin: Theme.space(2); anchors.rightMargin: Theme.space(2)
                            verticalAlignment: TextInput.AlignVCenter
                            color: Theme.text; selectionColor: Theme.bgSelect
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            Text {
                                anchors.verticalCenter: parent.verticalCenter
                                visible: !search.text && !search.preeditText
                                text: Language.t("settings.search_fonts", { count: picker.matches.length })
                                color: Theme.textFaint
                                font: search.font
                            }
                            onTextEdited: list.currentIndex = 0
                            Keys.onDownPressed: list.incrementCurrentIndex()
                            Keys.onUpPressed: list.decrementCurrentIndex()
                            Keys.onReturnPressed: { const f = list.model[list.currentIndex]; if (f) pill.setFont(frow.key, f) }
                            Keys.onEnterPressed: { const f = list.model[list.currentIndex]; if (f) pill.setFont(frow.key, f) }
                            Keys.onEscapePressed: { pill.fontPicking = ""; pill.focusCard() }
                        }
                    }
                    ListView {
                        id: list
                        x: Theme.px(12) + pill.formLabelWidth; y: Theme.px(26); width: parent.width - x - Theme.px(28)
                        height: Math.min(8, Math.max(1, count)) * Theme.px(22)
                        clip: true
                        model: parent.matches
                        boundsBehavior: Flickable.StopAtBounds
                        highlightMoveDuration: 0
                        delegate: Rectangle {
                            required property string modelData
                            required property int index
                            width: ListView.view.width; height: Theme.px(22); radius: Theme.px(4)
                            color: index === list.currentIndex || im.containsMouse ? Theme.bgHigh : "transparent"
                            Text {
                                anchors.fill: parent; anchors.leftMargin: Theme.space(2)
                                verticalAlignment: Text.AlignVCenter
                                elide: Text.ElideRight
                                text: modelData
                                color: modelData === frow.shown ? Theme.accent : Theme.text
                                font.family: modelData; font.pixelSize: Theme.fs("body")
                            }
                            MouseArea { id: im; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                        onClicked: pill.setFont(frow.key, modelData) }
                        }
                    }
                    Text {
                        id: note
                        visible: frow.key === "bar"
                        x: Theme.px(12) + pill.formLabelWidth; y: list.y + list.height + Theme.px(4); width: parent.width - x - Theme.px(28)
                        wrapMode: Text.WordWrap
                        text: Language.t("settings.only_fonts_with_the_bar_s")
                        color: Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    }
                }
            }
        }
    }
}
