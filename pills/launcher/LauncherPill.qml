import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Widgets
import qs.elements
import qs.pills.launcher

// Launcher as a pill for any PillBox (Launcher.qml is the backend). Opens a panel
// under the bar, joined to its pill by a bridge.
//   hover               : a small search field under the pill, ready for typing; typing (or ↓ / Tab)
//                         grows it into the full view, which then stays until Esc / click outside;
//                         leaving it empty closes it again
//   click / Super+Space  : the full view on Apps, field focused · right click: on Emoji
//   Apps    : start an app · type maths ("1 + 1", "20% of 80", "10 kg to lb") → Enter copies
//             the answer · type a website ("svt.se", "https://…") → Enter opens it in your browser ·
//             anything else can be searched on the web (the last row; the settings `browser`, `search`)
//   Emoji · Symbols · Kaomoji : search by name, Enter / click copies (recently used first)
//   ":" first in Apps jumps to Emoji (":heart")
// Keys: ↑↓ (and ←→ in the grids) move · Enter take · Tab / Shift+Tab switch tab · Esc close
CardPill {
    id: root
    accessibleName: Language.t("launcher.launcher")      // for screen readers

    // ───────── state: hover = the small field, click / typing = the full view (CardPill) ─────────
    peekStyle: "panel"; fullStyle: "panel"     // one view: the field, growing into the full launcher
    peekKeyboard: true                         // the small field takes the keyboard (no grab)
    focusItem: peek ? peek.inputItem : null
    // (as a card, opensAs "card": everything below the box's tabs, the card that much taller)
    peekWidth: Theme.card("S"); peekHeight: Theme.px(60) + topFor(1)             // compact: just the search field
    fullWidth: Theme.card("M"); fullHeight: Theme.px(470) + topFor(2)
    acceptedButtons: Qt.LeftButton | Qt.RightButton
    // click: the full view on Apps (right click: Emoji); again on the same tab closes it
    onClicked: m => {
        const t = m.button === Qt.RightButton ? "emoji" : "apps";
        if (root.mode === 2 && root.category === t) root.close();
        else { root.category = t; root.pin() }
        m.accepted = true;
    }

    // the small (hover) field: shown as it was while fading out
    // just the search field (its peek); not `compact`, the bar's short form for a narrow screen
    readonly property bool searchOnly: (mode !== 0 ? mode : shownMode) === 1
    // (not `tab`: that's the pill's own content in the box, see CardPill)
    // ── settings: defaults in LauncherConfig.json, your own in config.json ──
    property string browser: ""                                 // "" = your default browser
    property string search: "https://duckduckgo.com/?q=%s"      // "" = the browser's own engine

    property string category: "apps"    // apps · emoji · symbols · kaomoji · clipboard
    readonly property var categories: ["apps", "emoji", "symbols", "kaomoji", "clipboard"]
    function categoryLabel(c) { return Language.t("launcher.category." + c) }     // launcher.category.apps …
    readonly property bool symbolTab: category === "emoji" || category === "symbols" || category === "kaomoji"
    // this tab's list isn't there yet: "Loading…" (in the count's place and, while empty, in the list)
    readonly property bool loading: symbolTab && !Launcher.symbolsLoaded || category === "clipboard" && !Launcher.clipsLoaded
    property int sel: 0
    // in a grid tab (emoji, symbols): the keys are in the grid (↓ from the text) or in the text, where
    // ←/→ move the cursor (↑ from the grid's top row goes back); typing or another tab: the text again
    property bool inGrid: false

    onOpenChanged: if (open) {
        query = ""; sel = 0; inGrid = false; if (peek) peek.footerItem.hovered = null;
    } else { Launcher.release(); Launcher.dropClips() }   // the symbol helper stops a while after it closes; the history isn't kept
    // the clipboard history: read each time its tab shows (it changes all the time)
    readonly property bool clipTab: open && category === "clipboard"
    onClipTabChanged: if (clipTab) Launcher.loadClips()
    // a hover always starts on Apps; picking another tab in the small field opens the full view
    property bool categoryQuiet: false
    onModeChanged: if (mode === 1 && category !== "apps") { categoryQuiet = true; category = "apps"; categoryQuiet = false }
    onCategoryChanged: {
        sel = 0; inGrid = false; if (peek) peek.footerItem.hovered = null;
        if (mode === 1 && !categoryQuiet) pin();
    }
    Connections {
        target: Launcher
        function onToggleRequested(mode) {
            if (!root.here) return;
            if (root.mode === 2 && (mode === "" || mode === root.category)) { root.close(); return }
            root.category = root.categories.includes(mode) ? mode : root.open ? root.category : "apps";
            root.pin();
        }
        function onSearchRequested(text) {
            if (!root.here) return;
            if (!root.open) root.category = "apps";
            root.pin();
            root.query = text;
        }
        function onCopied(text) { flash.restart() }
    }
    function switchTab(step) { category = categories[(categories.indexOf(category) + step + categories.length) % categories.length] }


    // ───────── results ─────────
    property string query: ""                  // what's typed (here: the field is made as the card opens)
    onQueryChanged: {
        sel = 0; inGrid = false;
        if (query !== "" && mode === 1) pin();    // typing in the small field: show the results
        if (category === "apps" && query.startsWith(":")) { category = "emoji"; Qt.callLater(() => root.query = root.query.replace(/^:/, "")); return }
        // not `mathy`: that binding may not have caught up with the new text yet
        if (category === "apps" && Launcher.looksLikeMath(query)) calcDelay.restart();
    }
    readonly property bool grid: category === "emoji" || category === "symbols"

    // apps tab: answer · website · apps
    readonly property bool mathy: category === "apps" && Launcher.looksLikeMath(query)
    readonly property string calcExpr: query.trim().replace(/^=\s*/, "")
    readonly property bool calcStale: Launcher.calcFor !== calcExpr
    readonly property string answer: mathy && Launcher.calcResult !== "" && !(Launcher.calcFor === calcExpr && Launcher.calcResult === "") ? Launcher.calcResult : ""
    Timer { id: calcDelay; interval: 80; onTriggered: Launcher.calc(root.query) }
    readonly property string url: category === "apps" ? Launcher.urlFor(query) : ""

    function appScore(e, q) {
        const n = e.name.toLowerCase();
        let s;
        if (n === q) s = 120;
        else if (n.startsWith(q)) s = 100;
        else if (n.split(/[\s\-_.]+/).some(w => w.startsWith(q))) s = 80;
        else if (n.includes(q)) s = 60;
        else if ((e.genericName ?? "").toLowerCase().includes(q)) s = 45;
        else if ((e.keywords ?? []).some(k => k.toLowerCase().startsWith(q))) s = 40;
        else if ((e.execString ?? "").toLowerCase().includes(q)) s = 25;
        else {   // letters in order: "lbo" → LibreOffice
            let i = 0;
            for (const ch of n) if (ch === q[i]) i++;
            if (i < q.length) return 0;
            s = 10;
        }
        return s + Math.min(30, Launcher.launchCount(e.id) * 2);
    }
    function matchApps(q) {
        q = q.trim().toLowerCase();
        // ties by name (the JS sort here isn't stable)
        if (q === "") return Launcher.apps.slice().sort((a, b) => Launcher.launchCount(b.id) - Launcher.launchCount(a.id) || a.name.localeCompare(b.name));
        return Launcher.apps.map(e => ({ e: e, s: appScore(e, q) })).filter(x => x.s > 0)
                            .sort((a, b) => b.s - a.s || a.e.name.localeCompare(b.e.name)).map(x => x.e);
    }
    readonly property var appRows: !open || category !== "apps" ? [] : [].concat(
        answer !== "" ? [{ kind: "calc" }] : [],
        url !== "" ? [{ kind: "url" }] : [],
        matchApps(query).map(e => ({ kind: "app", e: e })),
        query.trim() !== "" && url === "" ? [{ kind: "web" }] : [])
    readonly property var symRows: !open || !symbolTab ? [] : Launcher.symResults
    // a search for the helper (Launcher.qml) whenever the tab or the text changes
    readonly property string symSearch: open && symbolTab ? category + "\n" + query : ""
    onSymSearchChanged: if (symSearch) Launcher.searchSymbols(category, query, 1500)
    // clipboard: the history, newest first, the words typed all in it (any order)
    readonly property var clipRows: {
        if (!clipTab) return [];
        const words = query.toLowerCase().split(/\s+/).filter(w => w);
        // (a hidden one isn't searched: typing would tell what's in it)
        return Launcher.clips.filter(c => !words.length || !c.secret && words.every(w => c.text.toLowerCase().includes(w)));
    }
    readonly property int count: category === "apps" ? appRows.length : category === "clipboard" ? clipRows.length : symRows.length
    readonly property var current: category === "apps" ? appRows[sel] : category === "clipboard" ? clipRows[sel] : symRows[sel]

    function activate(i) {
        if (category === "apps") {
            const r = appRows[i];
            if (!r) return;
            if (r.kind === "calc") Launcher.copy(answer, false);
            else if (r.kind === "url") Launcher.openUrl(url, root.browser);
            else if (r.kind === "web") Launcher.searchWeb(query, root.browser, root.search);
            else Launcher.launch(r.e);
        } else if (category === "clipboard") {
            const c = clipRows[i];
            if (!c) return;
            Launcher.pasteClip(c);
        } else {
            const s = symRows[i];
            if (!s) return;
            Launcher.copy(s.c, true);
        }
        close();
    }
    onSelChanged: if (peek) (grid ? peek.symGridItem : category === "kaomoji" ? peek.kaoListItem : category === "clipboard" ? peek.clipViewItem : peek.appListItem).positionViewAtIndex(sel, ListView.Contain)

    // ───────── the pill ─────────
    tab: Glyph {
        id: pillIcon
        y: Math.round((parent.height - implicitHeight) / 2)
        text: flash.running ? Theme.icon("copied") : Theme.icon("search")
        color: flash.running ? Theme.success : root.tabHovered ? Theme.buttonText : root.open ? Theme.yellow : Theme.text
        icon: true
        Behavior on color { ColorAnimation { duration: Theme.ms(150) } }
    }
    Timer { id: flash; interval: 1400 }   // ✓ after copying


    // ───────── the panel ─────────
    component Badge: Rectangle {   // the square icon on a result row
        property alias glyph: bg.text
        property color tint: Theme.text
        width: Theme.px(30); height: Theme.px(30); radius: Theme.px(8)
        color: Theme.bgHigh
        Text { id: bg; anchors.centerIn: parent; color: parent.tint; font.family: Theme.font; font.pixelSize: Theme.fs("title") }
    }

    peekView: Component { Item {
        readonly property Item inputItem: input     // (the pill reaches it)
        readonly property Item footerItem: footer     // (the pill reaches it)
        readonly property Item symGridItem: symGrid     // (the pill reaches it)
        readonly property Item kaoListItem: kaoList     // (the pill reaches it)
        readonly property Item clipViewItem: clipView     // (the pill reaches it)
        readonly property Item appListItem: appList     // (the pill reaches it)
        id: pane
        width: parent ? parent.width : 0
        height: parent ? parent.height : 0
        // everything below the field fades out in the small (hover) view
        property real more: root.searchOnly ? 0 : 1
        // the keyboard (elements/CardNavigation.js), pinned: the field, the tabs, the results
        readonly property string cardLayout: "list"
        Behavior on more { enabled: pane.visible; NumberAnimation { duration: Theme.ms(root.searchOnly ? 80 : 200) } }
        MouseArea { anchors.fill: parent; onClicked: input.forceActiveFocus() }

        // search
        Rectangle {
            id: field
            x: Theme.px(12); y: Theme.px(12) + root.topFor(root.mode !== 0 ? root.mode : 1)
            width: parent.width - Theme.px(24); height: Theme.px(36); radius: Theme.px(8)
            color: Theme.bgRaised
            border.width: Theme.px(1)
            border.color: input.activeFocus ? Theme.accent : Theme.border
            Behavior on border.color { ColorAnimation { duration: Theme.ms(120) } }
            Text {
                id: fieldIcon
                x: Theme.px(12); anchors.verticalCenter: parent.verticalCenter
                text: root.category === "apps" ? Theme.icon("search") : root.category === "emoji" ? Theme.icon("emoji") : root.category === "kaomoji" ? Theme.icon("kaomoji")
                    : root.category === "clipboard" ? Theme.icon("clipboard") : Theme.icon("symbols")
                color: input.activeFocus ? Theme.accent : Theme.textDim
                font.family: Theme.font; font.pixelSize: Theme.px(15)
            }
            TextInput {
                id: input
                // the pill keeps what's typed (the view comes and goes), both ways: typing would break a binding
                Component.onCompleted: text = root.query
                onTextChanged: if (text !== root.query) root.query = text
                Connections { target: root; function onQueryChanged() { if (input.text !== root.query) input.text = root.query } }
                Accessible.name: root.category === "apps" ? Language.t("launcher.apps_maths_or_a_website") : Language.t("launcher.search", { category: root.categoryLabel(root.category).toLowerCase() })
                Accessible.ignored: !visible
                x: Theme.px(38)
                width: parent.width - x - Theme.px(12)
                anchors.verticalCenter: parent.verticalCenter
                clip: true
                color: Theme.text
                selectionColor: Theme.bgSelect
                selectByMouse: true
                font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                Keys.onPressed: e => {
                    const step = root.grid ? symGrid.cols : 1;
                    const page = root.grid ? symGrid.cols * 4 : 8;
                    if (root.searchOnly && [Qt.Key_Down, Qt.Key_Tab, Qt.Key_Backtab, Qt.Key_PageDown].includes(e.key)) {
                        root.pin(); e.accepted = true; return    // the small field → full view
                    }
                    if (e.key === Qt.Key_Escape) root.close();
                    else if (e.key === Qt.Key_Tab) root.switchTab(1);
                    else if (e.key === Qt.Key_Backtab) root.switchTab(-1);
                    else if (root.grid && !root.inGrid && (e.key === Qt.Key_Down || e.key === Qt.Key_PageDown)) root.inGrid = true;   // into the grid, at the lit one
                    else if (root.grid && e.key === Qt.Key_Up && root.inGrid && root.sel < step) root.inGrid = false;           // back to the text
                    else if (e.key === Qt.Key_Down) root.sel = Math.min(root.count - 1, root.sel + step);
                    else if (e.key === Qt.Key_Up) root.sel = Math.max(0, root.sel - step);
                    else if (e.key === Qt.Key_PageDown) root.sel = Math.min(root.count - 1, root.sel + page);
                    else if (e.key === Qt.Key_PageUp) root.sel = Math.max(0, root.sel - page);
                    else if (root.grid && root.inGrid && e.key === Qt.Key_Right) root.sel = Math.min(root.count - 1, root.sel + 1);
                    else if (root.grid && root.inGrid && e.key === Qt.Key_Left) root.sel = Math.max(0, root.sel - 1);
                    else if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) root.activate(root.sel);
                    else if (root.category === "clipboard" && KeyMap.is(e, "launcher.removeClip") && root.current) {    // (keys.json "launcher")
                        Launcher.deleteClip(root.current); root.sel = Math.min(root.sel, root.count - 2);   // Shift+Del: out of the history
                    }
                    else return;
                    e.accepted = true;
                }
            }
            Text {
                x: input.x; anchors.verticalCenter: parent.verticalCenter
                visible: input.text === "" && !input.preeditText   // (and nothing being composed: an input method)
                text: root.category === "apps" ? Language.t("launcher.apps_maths_or_a_website")
                    : root.category === "kaomoji" ? Language.t("launcher.search_kaomoji") : Language.t("launcher.search", { category: root.categoryLabel(root.category).toLowerCase() })
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("medium")
            }
        }

        // tabs
        CardRow {
            id: tabRow
            opacity: pane.more; visible: opacity > 0
            x: Theme.px(12); y: field.y + field.height + Theme.px(10)
            Repeater {
                model: root.categories
                delegate: Chip {
                    required property string modelData
                    text: root.categoryLabel(modelData)
                    selected: root.category === modelData
                    accent: Theme.yellow
                    onClicked: { root.category = modelData; input.forceActiveFocus() }
                }
            }
        }
        Text {
            opacity: pane.more; visible: opacity > 0
            anchors.right: parent.right; anchors.rightMargin: Theme.space(4)
            anchors.verticalCenter: tabRow.verticalCenter
            text: root.loading ? Language.t("launcher.loading") : Language.t("launcher.hits", { count: root.count })
            color: Theme.textFaint
            font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
        }
        Rectangle { opacity: pane.more; x: Theme.px(12); y: tabRow.y + tabRow.height + Theme.px(10); width: parent.width - Theme.px(24); height: Theme.px(1); color: Theme.bgHigh }

        Item {
            id: results
            readonly property string cardLayout: "list"     // the one list (or grid) of this tab
            opacity: pane.more; visible: opacity > 0
            x: Theme.px(8); y: tabRow.y + tabRow.height + Theme.px(16)
            width: parent.width - Theme.px(16)
            height: parent.height - y - footer.height - Theme.px(8)

            Text {      // (a loaded clipboard says it its own way, below)
                visible: root.count === 0 && (root.loading || root.category !== "clipboard")
                Accessible.role: Accessible.StaticText; Accessible.name: text; Accessible.ignored: !visible
                anchors.centerIn: parent
                text: root.loading ? Language.t("launcher.loading") : Language.t("launcher.no_matches")
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }

            // ── apps · answer · website ──
            ListView {
                id: appList
                readonly property string cardLayout: "list"
                readonly property bool announcePosition: true
                visible: root.category === "apps"
                anchors.fill: parent
                clip: true
                spacing: Theme.space(0.5)
                boundsBehavior: Flickable.StopAtBounds
                model: root.appRows
                delegate: Rectangle {
                    id: row
                    required property var modelData
                    required property int index
                    readonly property bool cur: index === root.sel
                    readonly property var e: modelData.e ?? null
                    width: appList.width; height: Theme.px(44); radius: Theme.px(8)
                    color: cur ? Theme.bgHigh : rowMa.containsMouse ? Theme.bgRaised : "transparent"
                    Behavior on color { ColorAnimation { duration: Theme.ms(80) } }

                    Badge {
                        visible: row.modelData.kind !== "app"
                        x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                        glyph: row.modelData.kind === "calc" ? Theme.icon("calculator") : row.modelData.kind === "web" ? Theme.icon("search") : Theme.icon("web")
                        tint: row.modelData.kind === "calc" ? Theme.aqua : row.modelData.kind === "web" ? Theme.yellow : Theme.blue
                    }
                    IconImage {
                        id: appIcon
                        visible: row.e !== null && status === Image.Ready
                        x: Theme.px(9); anchors.verticalCenter: parent.verticalCenter
                        width: Theme.px(28); height: Theme.px(28)
                        source: row.e ? Quickshell.iconPath(row.e.icon, true) : ""
                        asynchronous: true
                    }
                    Badge {   // app without an icon
                        visible: row.e !== null && !appIcon.visible
                        x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                        glyph: Theme.icon("app"); tint: Theme.textDim
                    }
                    Text {
                        x: Theme.px(48); y: row.modelData.kind === "calc" ? Theme.px(4) : Theme.px(6)
                        width: parent.width - x - Theme.px(12); elide: Text.ElideRight
                        text: row.modelData.kind === "calc" ? "= " + root.answer
                            : row.modelData.kind === "url" ? Language.t("launcher.open_in_the_browser")
                            : row.modelData.kind === "web" ? Language.t("launcher.search_the_web")
                            : row.e?.name ?? ""
                        color: row.modelData.kind === "calc" ? Theme.aqua : Theme.text
                        opacity: row.modelData.kind === "calc" && root.calcStale ? 0.5 : 1
                        font.family: Theme.font; font.bold: true
                        font.pixelSize: row.modelData.kind === "calc" ? Theme.px(15) : Theme.px(12)
                    }
                    Text {
                        x: Theme.px(48); y: Theme.px(25)
                        width: parent.width - x - Theme.px(12); elide: Text.ElideRight
                        text: row.modelData.kind === "calc" ? Language.t("launcher.enter_copies", { calc_expr: root.calcExpr })
                            : row.modelData.kind === "url" ? root.url
                            : row.modelData.kind === "web" ? root.query.trim()
                            : row.e?.genericName || row.e?.comment || ""
                        color: row.modelData.kind === "url" ? Theme.accent : Theme.textDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    }
                    RowArea {
                        id: rowMa
                        onClicked: root.activate(row.index)
                    }
                }
            }

            // ── emoji / symbols ──
            GridView {
                id: symGrid
                visible: root.grid
                anchors.fill: parent
                readonly property int cols: Math.max(1, Math.floor(width / Theme.px(48)))
                readonly property string cardLayout: "grid"     // ↑/↓ keep the column
                readonly property int columns: cols
                cellWidth: Math.floor(width / cols)
                cellHeight: Theme.px(48)
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: root.grid ? root.symRows : []
                delegate: Item {
                    id: tile
                    required property var modelData
                    required property int index
                    width: symGrid.cellWidth; height: symGrid.cellHeight
                    // a screen reader: the character and its name (the footer shows the name)
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.Button
                    Accessible.name: tile.modelData.c + " " + tile.modelData.n
                    Accessible.ignored: !visible
                    Rectangle {
                        anchors.fill: parent; anchors.margins: Theme.space(0.5)
                        radius: Theme.px(8)
                        color: tile.index === root.sel ? Theme.bgHigh : tileMa.containsMouse ? Theme.bgRaised : "transparent"
                        border.width: tile.index === root.sel ? 1 : 0
                        border.color: root.inGrid ? Theme.accent : Theme.bgSelect     // the keys are in the grid
                        Text {
                            anchors.centerIn: parent
                            text: tile.modelData.c
                            color: Theme.text
                            font.family: Theme.font; font.pixelSize: tile.modelData.g === "emoji" ? Theme.px(24) : Theme.px(20)
                        }
                    }
                    MouseArea {
                        id: tileMa
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onContainsMouseChanged: if (containsMouse) footer.hovered = tile.modelData; else if (footer.hovered === tile.modelData) footer.hovered = null
                        onClicked: root.activate(tile.index)
                    }
                }
            }

            // ── clipboard history ──
            ListView {
                id: clipView
                readonly property string cardLayout: "list"
                readonly property bool announcePosition: true
                visible: root.category === "clipboard"
                anchors.fill: parent
                clip: true
                spacing: Theme.space(0.5)
                boundsBehavior: Flickable.StopAtBounds
                model: root.clipRows
                delegate: Rectangle {
                    id: clipRow
                    required property var modelData
                    required property int index
                    width: clipView.width; height: modelData.image ? Theme.px(64) : Theme.px(34); radius: Theme.px(8)
                    color: index === root.sel ? Theme.bgHigh : clipMa.containsMouse ? Theme.bgRaised : "transparent"
                    Image {
                        id: thumb
                        visible: clipRow.modelData.image !== ""
                        x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                        height: Theme.px(52); width: visible ? Theme.px(92) : 0
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true; cache: false
                        sourceSize.height: Theme.px(104)
                        // only once its file is written (Launcher.thumbsReady)
                        source: clipRow.modelData.image && Launcher.thumbsReady[clipRow.modelData.image] ? "file://" + clipRow.modelData.image : ""
                    }
                    Text {
                        x: thumb.visible ? thumb.x + thumb.width + Theme.px(12) : Theme.px(12)
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - x - Theme.px(12); elide: Text.ElideRight
                        maximumLineCount: 1
                        text: clipRow.modelData.secret ? "••••••••  " + Language.t("launcher.hidden_looks_like_a_password_characters", { count: clipRow.modelData.text.length })
                            : clipRow.modelData.text.replace(/\s*\n\s*/g, "  ⏎  ")
                        color: clipRow.modelData.image ? Theme.textDim : Theme.text
                        font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                    }
                    RowArea {
                        id: clipMa
                        onClicked: root.activate(clipRow.index)
                    }
                }
            }
            Text {
                visible: root.category === "clipboard" && Launcher.clipsLoaded && root.count === 0
                Accessible.role: Accessible.StaticText; Accessible.name: text; Accessible.ignored: !visible
                anchors.centerIn: parent
                text: Launcher.clips.length ? Language.t("launcher.nothing_matches") : Language.t("launcher.nothing_copied_yet")
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }

            // ── kaomoji ──
            ListView {
                id: kaoList
                readonly property string cardLayout: "list"
                readonly property bool announcePosition: true
                visible: root.category === "kaomoji"
                anchors.fill: parent
                clip: true
                spacing: Theme.space(0.5)
                boundsBehavior: Flickable.StopAtBounds
                model: root.category === "kaomoji" ? root.symRows : []
                delegate: Rectangle {
                    id: kao
                    required property var modelData
                    required property int index
                    width: kaoList.width; height: Theme.px(34); radius: Theme.px(8)
                    color: index === root.sel ? Theme.bgHigh : kaoMa.containsMouse ? Theme.bgRaised : "transparent"
                    Text {
                        x: Theme.px(12); anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - x - kaoName.width - Theme.px(24); elide: Text.ElideRight
                        text: kao.modelData.c
                        color: Theme.text
                        font.family: Theme.font; font.pixelSize: Theme.px(14)
                    }
                    Text {
                        id: kaoName
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(3)
                        anchors.verticalCenter: parent.verticalCenter
                        text: kao.modelData.n
                        color: Theme.textDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    RowArea {
                        id: kaoMa
                        onClicked: root.activate(kao.index)
                    }
                }
            }
        }

        // footer: what's selected / hovered · keys
        Item {
            id: footer
            opacity: pane.more; visible: opacity > 0
            property var hovered: null
            readonly property var sym: !root.symbolTab ? null : (hovered ?? root.current ?? null)
            x: Theme.px(12); width: parent.width - Theme.px(24)
            height: Theme.px(30)
            anchors.bottom: parent.bottom
            Rectangle { width: parent.width; height: Theme.px(1); color: Theme.bgHigh }
            Text {
                visible: footer.sym !== null
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - keys.width - Theme.px(16); elide: Text.ElideRight
                text: footer.sym ? (footer.sym.g === "kaomoji" ? footer.sym.n
                    : footer.sym.c + "   " + footer.sym.n + "   U+" + footer.sym.c.codePointAt(0).toString(16).toUpperCase()) : ""
                color: Theme.textSoft
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            Text {
                id: keys
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                text: (root.category === "clipboard" ? Language.t("launcher.enter_copies_2") + " · " + Language.t("launcher.shift_del_removes")
                       : root.category !== "apps" || root.current?.kind === "calc" ? Language.t("launcher.enter_copies_2")
                       : root.current?.kind === "url" ? Language.t("launcher.enter_opens_in_the_browser")
                       : root.current?.kind === "web" ? Language.t("launcher.enter_searches") : Language.t("launcher.enter_starts"))
                      + " · " + Language.t("launcher.tab_switches") + " · " + Language.t("launcher.esc_closes")
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
            }
        }
    } }
}
