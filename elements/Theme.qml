pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// The bar's look, from a theme file: themes/<scheme>/<variant>.json (JSON, // comments allowed),
// named "<scheme>/<variant>" ("gruvbox/light"), on top of the theme it inherits (normally
// themes/base.json: icons, font, sizes). The code only
// uses the names below; a theme gives each one a colour, either directly ("#83C092") or by naming
// one of its own palette colours ("aqua"), and every icon by name (Theme.icon("bell")).
// Edit the file and the bar follows straight away.
// What each colour is for: themes/everforest/dark.json and docs/reference/theme-files.md, "Colours".
// A pill's own look (the yellow music pill) is in its folder, pills/<name>/themes/ (PillTheme).
// A colour missing from the theme shows up magenta (and is logged), so it's easy to spot.
Singleton {
    id: root

    // writes wait for the next turn: changes in a row on a file not read yet (a first start) made
    // each write read the one before back in, and the last change was lost
    // which theme: config.json's "theme"; `qs -p … ipc call theme set gruvbox/light` switches for now and
    // is remembered across restarts, until config.json's "theme" changes, which then wins again
    StateFile {
        id: chosen
        name: "theme.json"
        blockLoading: true
        // follow config.json only once this is read: before that fromConfig is still empty, and
        // the config would win over a theme switched with ipc at every start
        onLoaded: { root.stateRead = true; root.followConfig() }
        onLoadFailed: { root.stateRead = true; root.followConfig() }
        JsonAdapter {
            id: cfg
            property string theme: "everforest/dark"
            property string fromConfig: ""      // config.json's "theme" when it was last followed
            property var lastVariants: ({})         // scheme → { dark, light }: the variant last on (light/dark switch)
            property string automationStamp: ""     // the theme automation whose time it last was (Automations.qml)
        }
    }
    readonly property string name: cfg.theme
    property bool stateRead: false
    function followConfig() {
        if (stateRead && Config.theme && Config.theme !== cfg.fromConfig) { cfg.fromConfig = Config.theme; cfg.theme = Config.theme }
    }
    Connections { target: Config; function onThemeChanged() { root.followConfig() } }
    property string lastGood: ""            // a theme that can't be read leaves the bar on this one
    IpcHandler {
        target: "theme"
        // a theme by its name ("nord/dark"), or a scheme alone ("nord": its variant last on, light or
        // dark as now, else its first) → the theme now on, or what there is
        function set(name: string): string { return root.setByName(name) }
        function get(): string { return root.name }
        // the current scheme's light or dark variant (the one last on, else the first); → what's on
        function light(): string { return root.toVariant("light") }
        function dark(): string { return root.toVariant("dark") }
        function toggle(): string { return root.toVariant(root.light ? "dark" : "light") }
        // the apps' theme files again (theming/apply.py): after an app is installed or hooked up
        function apply(): void { applyLater.restart() }
    }
    function setTheme(name) { cfg.theme = name }
    function setByName(name) {
        name = String(name ?? "").trim();
        if (!Catalog.ready) { cfg.theme = name; return name }      // (not listed yet: as given)
        if (Catalog.themes.includes(name)) { cfg.theme = name; return name }
        const variants = Catalog.variantsOf(name);
        if (!variants.length) return `no theme "${name}" (${Catalog.themes.join(", ")})`;
        const same = variants.filter(v => (v.spec.light === true) === light).map(v => v.variant);
        const last = cfg.lastVariants?.[name]?.[light ? "light" : "dark"];
        cfg.theme = `${name}/${same.includes(last) ? last : (same[0] ?? variants[0].variant)}`;
        return cfg.theme;
    }
    property alias automationStamp: cfg.automationStamp

    // ── light and dark within a scheme: its variants (Catalog.qml lists them) and which are light ──
    readonly property string scheme: name.split("/")[0]
    readonly property string variant: name.split("/")[1] ?? ""
    // "light" or "dark": that variant of the current scheme, the one last on if there's one. → the
    // theme now on, or why not (no such variant; the variants not read yet: then "")
    function toVariant(want) {
        if (want !== "light" && want !== "dark") return `"${want}": light or dark`;
        if ((want === "light") === light) return name;
        if (!Catalog.ready) return "";
        const other = variantOf(want);
        if (!other) return `${scheme} has no ${want} variant`;
        cfg.theme = other;
        return cfg.theme;
    }
    // the same, switching nothing: that variant's name, "" when the scheme has none (or not listed yet)
    function variantOf(want) {
        if ((want === "light") === light) return name;
        const options = Catalog.variantsOf(scheme).filter(v => (v.spec.light === true) === (want === "light")).map(v => v.variant);
        if (!options.length) return "";
        const last = cfg.lastVariants?.[scheme]?.[want];
        return `${scheme}/${options.includes(last) ? last : options[0]}`;
    }
    // a colour of another theme, as its own file gives it (Catalog's, nothing inherited): "" when it doesn't
    // (the map in the scheme's other variant: pills/atlas)
    function colourIn(other, key, depth) {
        const t = Catalog.specs[other] ?? {};
        const v = t.colors?.[key];
        if (v === undefined) return "";
        if (t.palette?.[v] !== undefined) return t.palette[v];
        if (v !== key && t.colors?.[v] !== undefined && (depth ?? 0) < 4) return colourIn(other, v, (depth ?? 0) + 1);
        return /^#[0-9a-fA-F]{6}$/.test(v) ? v : "";
    }
    // remember the variant on now, as the scheme's light or dark one
    onLightChanged: rememberVariant()
    onNameChanged: Catalog.refresh()        // (a theme added meanwhile; the variant: once it's read, loadOwn)
    property string inheritedFrom: ""       // what `inherited` was read from
    function themeRead() { if (lastGood === name && (own.inherits ?? "") === inheritedFrom) rememberVariant() }
    function rememberVariant() {
        if (!theme.colors || !variant) return;
        const kind = light ? "light" : "dark";
        if (cfg.lastVariants?.[scheme]?.[kind] === variant) return;
        const all = Object.assign({}, cfg.lastVariants);
        all[scheme] = Object.assign({}, all[scheme], { [kind]: variant });
        cfg.lastVariants = all;
    }

    // the theme as written, and the one it inherits ("inherits": "base"); theme = both merged
    property var own: ({})
    property var inherited: ({})
    // the theme editor's colours over it while you edit (⚙ → Theme: { light, colors }): the bar shows
    // them at once, the other apps a moment after you stop changing them. null: none
    property var preview: null
    // the editor's colours kept as your theme "Current" (current/<variant>, elements/scripts/themesave.py)
    // and switched to; the preview stays over it until that file is read (no flash of the old colours)
    function keepEdit(spec) {
        keeper.command = ["python3", "-I", Quickshell.shellPath("elements/scripts/themesave.py"),
                          JSON.stringify(Object.assign({}, spec, { name: "Current" }))];
        keeper.running = true;
    }
    property string keeping: ""             // the theme being kept, until its file is read
    Process {
        id: keeper
        stdout: StdioCollector {
            onStreamFinished: {
                let r = {};
                try { r = JSON.parse(text) } catch (e) {}
                if (!r.ok) { console.warn(`theme editor: not kept (${r.why || text.trim()})`); root.preview = null; return }
                root.keeping = r.theme;
                keptFallback.restart();
                Catalog.refresh();
                if (root.name === r.theme) userFile.reload();
                else { Config.setValue("theme", r.theme); root.setTheme(r.theme) }
            }
        }
    }
    Timer { id: keptFallback; interval: 3000; onTriggered: if (root.keeping) { root.keeping = ""; root.preview = null } }
    readonly property var theme: preview ? merge(merge(inherited, own), preview) : merge(inherited, own)
    // A theme's file: yours (~/.config/ostrobar/themes/<scheme>/<variant>.json) wins over the bar's
    // (themes/…), so a theme of the bar's can be changed without touching it. Both are read at once
    // (blockLoading: themed from the first frame), before Catalog has listed anything.
    component ThemeFile: BarFile {     // read at once, again when it changes; then `then` (once for both files)
        required property var then
        onLoaded: Qt.callLater(then)
        onFailed: Qt.callLater(then)
    }
    ThemeFile { id: userFile; path: `${Catalog.userThemesDir}/${root.name}.json`; then: root.loadOwn }
    ThemeFile { id: file; path: Quickshell.shellPath(`themes/${root.name}.json`); then: root.loadOwn }
    // a theme of yours added or removed (Catalog lists again when the ⚙ card opens or the theme
    // switches): read again, since a file watch can't see one whose folder wasn't there yet
    Connections {
        target: Catalog
        function onUserThemesChanged() { userFile.reload(); file.reload(); userParent.reload(); parentFile.reload() }
    }
    function loadOwn() {
        const f = userFile.loaded ? userFile : file.loaded ? file : null;
        if (f) {
            own = Config.parse(f.text(), own, `theme "${name}"`, f); lastGood = name;
            themeRead();
            if (keeping === name && userFile.loaded) { keeping = ""; preview = null }
            return;
        }
        console.warn(`theme "${name}": no file for it, in ${Catalog.userThemesDir} or themes/${name.includes("/") ? "" : "; a theme is <scheme>/<variant>, e.g. gruvbox/light"}`);
        if (lastGood && lastGood !== name) cfg.theme = lastGood;
    }
    // the one it inherits ("inherits": "base" or another theme): yours first too
    ThemeFile { id: userParent; path: root.own.inherits ? `${Catalog.userThemesDir}/${root.own.inherits}.json` : ""; then: root.loadInherited }
    ThemeFile {
        id: parentFile
        path: root.own.inherits ? Quickshell.shellPath(`themes/${root.own.inherits}.json`) : ""
        onPathChanged: if (!path) { root.inherited = ({}); root.inheritedFrom = "" }
        then: root.loadInherited
    }
    function loadInherited() {
        if (!own.inherits) { inherited = {}; inheritedFrom = ""; themeRead(); return }
        const f = userParent.loaded ? userParent : parentFile.loaded ? parentFile : null;
        if (f) { inherited = Config.parse(f.text(), inherited, `theme "${own.inherits}"`, f); inheritedFrom = own.inherits; themeRead() }
        else console.warn(`theme "${name}": can't find what it inherits, "${own.inherits}"`);
    }
    Component.onCompleted: {     // at once when there (themed from the first frame); else once both have tried
        if (userFile.loaded || file.loaded) loadOwn(); else Qt.callLater(loadOwn);
        if (userParent.loaded || parentFile.loaded) loadInherited(); else Qt.callLater(loadInherited);
    }
    // objects merge key by key (palette, colors, icons…); anything else: b wins (PillTheme uses it too)
    function merge(a, b) {
        if (!isObject(a) || !isObject(b)) return b === undefined ? a : b;
        const out = Object.assign({}, a);
        for (const k in b) out[k] = merge(a[k], b[k]);
        return out;
    }
    function isObject(v) { return v !== null && typeof v === "object" && !Array.isArray(v) }

    function parse(src, previous) { return Config.parse(src, previous, `theme "${name}"`) }

    // a light variant ("light": true in its file): pills can look different on it
    // (pills/<name>/themes/light.json), and apps that follow the theme can switch to light
    readonly property bool light: theme.light === true

    // a colour: its value in "colors" is a palette name, another colour's name ("accent": "aqua",
    // the roles in base.json) or a colour itself
    function pick(key, depth) {
        const v = theme.colors?.[key];
        if (v === undefined) {
            // (not while what it inherits is still being read: the roles come from there)
            if (theme.colors && (!parentFile.path || Object.keys(inherited).length)) console.warn(`theme "${name}": no colour for "${key}"`);
            return "#ff00ff";
        }
        if (theme.palette?.[v] !== undefined) return theme.palette[v];
        if (v !== key && theme.colors?.[v] !== undefined && (depth ?? 0) < 4) return pick(v, (depth ?? 0) + 1);
        return v;
    }

    // ── colours ──
    // surfaces
    // pills and cards; config.json's look "opacity" (%) makes them see-through (text and icons stay solid)
    readonly property color bgSolid: pick("bg")            // the same, never see-through (a cover over a card's content)
    readonly property real opacity: size("opacity", 100) / 100
    readonly property color bg: see(bgSolid)
    // a background as see-through as the look's "opacity" (a box's or card's own colour, a tint)
    function see(c) { return Qt.rgba(c.r, c.g, c.b, c.a * opacity) }
    readonly property color bgRaised: pick("bgRaised")     // rows, tabs, fields on a card
    readonly property color bgHigh: pick("bgHigh")         // hover on raised things, chips, separators
    readonly property color border: pick("border")         // card borders, selected chips
    readonly property color bgSelect: pick("bgSelect")     // text selection
    // ── readable text (config.json "contrast": "readable") ──
    // each colour drawn as text below WCAG AA (4.5:1) on bg, bgRaised or bgHigh is moved, in small
    // steps, towards black (a light theme) or white (a dark one) until it reads on all three; the
    // hue stays, and colours that read already don't change. devtools/contrast.py --readable does the same.
    readonly property bool readable: Config.data.contrast === "readable"
    function luminance(c) {
        const lin = v => v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
        return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
    }
    function contrast(a, b) {
        const x = luminance(a), y = luminance(b);
        return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
    }
    function legible(v, onBorder) {
        if (!readable) return v;
        const c = Qt.color(v);      // pick() gives the theme's text ("#83c092")
        // (the accent is also drawn on border: a selected chip)
        const surfaces = [bgSolid, bgRaised, bgHigh].concat(onBorder ? [border] : []).map(x => Qt.color(x));
        const to = luminance(surfaces[0]) > 0.4 ? 0 : 1;
        for (let i = 0; i <= 20; i++) {
            const t = i / 20, m = Qt.rgba(c.r + (to - c.r) * t, c.g + (to - c.g) * t, c.b + (to - c.b) * t, c.a);
            if (surfaces.every(s => contrast(m, s) >= 4.5)) return m;
        }
        return Qt.rgba(to, to, to, c.a);
    }
    // text
    readonly property color text: legible(pick("text"))
    readonly property color textSoft: legible(pick("textSoft"))
    readonly property color textDim: legible(pick("textDim"))
    readonly property color textFaint: legible(pick("textFaint"))
    // hues, for whatever is told apart by colour
    readonly property color red: legible(pick("red"))
    readonly property color orange: legible(pick("orange"))
    readonly property color yellow: legible(pick("yellow"))
    readonly property color green: legible(pick("green"))
    readonly property color aqua: legible(pick("aqua"))
    readonly property color blue: legible(pick("blue"))
    readonly property color purple: legible(pick("purple"))
    // what colours mean (base.json gives each a hue; a theme can choose another): use these for a
    // meaning, the hues above for things told apart by colour (weather, calendars, power actions)
    readonly property color accent: legible(pick("accent"), true)         // focus, links, hover, what's open or selected
    readonly property color highlight: legible(pick("highlight"))   // the current one: today, the playing track, a toggle that's on
    readonly property color success: legible(pick("success"))       // running, done, fine
    readonly property color warning: legible(pick("warning"))       // needs a look: new, paused, snoozed, limited
    readonly property color error: legible(pick("error"))           // errors, critical, ringing, offline, muted
    readonly property color textOnAccent: pick("textOnAccent")     // text on an accent- or hue-coloured background
    // buttons and states
    readonly property color buttonText: pick("buttonText")     // workspace names, a hovered icon
    readonly property color buttonHover: pick("buttonHover")
    readonly property color focused: pick("focused")           // the focused workspace, a shown special workspace
    readonly property color urgent: pick("urgent")
    readonly property color muted: pick("muted")               // do not disturb, muted sound

    // ── the rest of the desktop in the same colours ──
    // theming/apply.py fills the templates of the apps that follow the theme (config.json's "themeApps") with this
    // theme's colours and reloads them: at start and whenever the theme changes (a switch, an edit
    // of its file). An app whose colours come out the same is left alone. docs/developing.md, "The apps in the theme".
    onThemeChanged: applyLater.restart()
    // a wallpaper the automations (Automations.qml) choose now, over the theme's own; "" = none
    property string automationWallpaper: ""
    onAutomationWallpaperChanged: applyLater.restart()
    // config.json "cursorColor": the cursor's body (themeApps "cursor", theming/apply.py), else the
    // theme's ("cursor": { "color" }), else its accent
    readonly property string cursorColor: Config.data.cursorColor || theme.cursor?.color || "accent"
    // config.json "cursorOutline": its outline, the same kinds (else the theme's "outline", its text colour)
    readonly property string cursorOutline: Config.data.cursorOutline || theme.cursor?.outline || "text"
    // config.json "cursorTheme": an installed cursor theme, as it is, over the theme's ("cursor": { "theme" })
    readonly property string cursorTheme: Config.data.cursorTheme || ""
    onCursorColorChanged: applyLater.restart()
    onCursorOutlineChanged: applyLater.restart()
    onCursorThemeChanged: applyLater.restart()
    Connections {
        target: Config
        function onThemeAppsChanged() { applyLater.restart() }
        function onWallpaperChanged() { applyLater.restart() }
        function onFontsChanged() { applyLater.restart() }
    }
    // the apps' words in the bar's language too (the login and lock screens' "Password")
    Connections { target: Language; function onLangChanged() { applyLater.restart() } }
    Timer {
        id: applyLater
        // a theme loads in two steps (its file, then what it inherits); the editor's colours change
        // as a slider moves: the apps once it rests
        interval: root.preview ? 700 : 300
        onTriggered: {
            if (!root.theme.colors || (parentFile.path && !Object.keys(root.inherited).length)) return;
            if (applier.running) { restart(); return }
            const hex = c => "#" + [c.r, c.g, c.b].map(v => Math.round(v * 255).toString(16).padStart(2, "0")).join("");
            const colors = {};
            for (const k in root.theme.colors) colors[k] = hex(Qt.color(root.pick(k)));
            // the apps' fonts: the theme's "desktop", with config.json's "fonts" over it
            const desktop = Object.assign({}, root.theme.desktop ?? {});
            desktop.font = Object.assign({}, desktop.font ?? {});
            if (root.ownFont("desktop")) desktop.font.family = root.ownFont("desktop");
            if (root.ownFont("monospace")) desktop.font.monospace = root.ownFont("monospace");
            applier.command = ["python3", Quickshell.shellPath("theming/apply.py"),
                               JSON.stringify({ theme: root.name, light: root.light, colors, desktop,
                                               barFont: root.font, apps: Config.themeApps, wallpaperConf: Config.wallpaper,
                                               wallpaperAutomation: root.automationWallpaper, lang: Language.lang, dateLong: Language.locale.dateFormat(Locale.LongFormat), loginScreen: Config.data.loginScreen ?? {}, cursorColor: root.cursorColor, cursorOutline: root.cursorOutline,
                                               cursorTheme: root.cursorTheme, themeCursor: root.theme.cursor ?? {}, themeWallpaper: root.theme.wallpaper ?? null,
                                               look: { radius: root.radius, cardRadius: root.cardRadius, opacity: root.opacity } })];
            applier.running = true;
        }
    }
    property int applied: 0         // counts the runs of it done (⚙'s wallpaper preview reads the new one)
    Process {
        id: applier
        onExited: root.applied++
        stdout: SplitParser { onRead: line => console.log(`theme → ${line}`) }
        stderr: SplitParser { onRead: line => console.warn(`theme → ${line}`) }
    }

    // ── icons ──
    // icon("bell") → the theme's glyph (or emoji, or text) for it. With a fallback, a name the theme
    // doesn't have gives the fallback quietly (icon("workspace.steam", icon("workspace"))); without
    // one, it's logged and shows as "?". A list ("battery": empty … full) comes back as the list.
    readonly property var icons: theme.icons ?? ({})
    function icon(name, fallback) {
        const v = theme.icons?.[name];   // not `icons`: that binding can lag behind `theme` while loading
        if (v !== undefined) return v;
        if (fallback !== undefined) return fallback;
        if (theme.icons) console.warn(`theme "${root.name}": no icon "${name}"`);
        return "?";
    }

    // ── type, sizes, motion ──
    // a font from config.json's "fonts" ("" or not text: the theme's)
    function ownFont(key) { const f = Config.fonts[key]; return typeof f === "string" ? f.trim() : "" }
    readonly property string font: ownFont("bar") || (theme.font?.family ?? "monospace")
    // ── sizes ──
    // config.json's look "scale" (%) makes the whole bar bigger or smaller: every size goes
    // through px(), text through fs() (the theme's named text sizes) or fontSize
    readonly property real scale: size("scale", 100) / 100
    function px(n) { return Math.round(n * scale) }
    readonly property var textSizes: ({ tiny: 10, small: 11, body: 12, medium: 13, title: 16 })
    function fs(name) { return px(theme.font?.sizes?.[name] ?? textSizes[name] ?? 12) }
    readonly property int fontSize: px(theme.font?.size ?? 14)
    // a pill's icon, a little bigger than its text (themes' font "sizes": "icon")
    readonly property int iconSize: theme.font?.sizes?.icon ? px(theme.font.sizes.icon) : fontSize + px(1)
    // ── standard sizes: everything is a step of these (themes' "sizes": "unit", "column") ──
    // space(k): gaps, margins, padding, row heights: k = ½, 1, 1½, 2, 3, 4, 6, 8 units (4 px: 2 … 32)
    readonly property int unit: theme.sizes?.unit ?? 4
    readonly property int column: theme.sizes?.column ?? 200
    function space(k) { return px(unit * k) }
    // a card's or panel's width: XS 300, S 400 (most cards), M 600, L 800, XL 1000 (at 100 %);
    // cols(k) for anything else that's columns wide (a field: cols(0.5) or cols(1))
    readonly property var cardColumns: ({ XS: 1.5, S: 2, M: 3, L: 4, XL: 5 })
    function cols(k) { return px(column * k) }
    function card(name) { return cols(cardColumns[name] ?? 2) }
    // the height of a control: chips, fields, small buttons
    readonly property int control: space(6)
    // a size: config.json's "look" if it sets it (the settings card's sliders), else the theme's.
    // lookPreview: what a slider shows while it's being dragged, before it's written to config.json
    property var lookPreview: ({})
    readonly property var look: Object.assign({}, Config.look, lookPreview)
    function themeSize(key, fallback) { return key === "animation" ? (theme.animation?.duration ?? fallback) : key === "opacity" ? (theme.opacity ?? fallback) : key === "scale" ? fallback : (theme.sizes?.[key] ?? fallback) }
    // what a size in "look" may be: anything outside is clamped (and logged), so a hand-edited
    // config.json can't turn the bar inside out. The settings card's sliders use the same ranges.
    readonly property var lookRanges: ({
        animation: [0, 1000], radius: [0, Math.floor(themeSize("pillHeight", 24) / 2)], cardRadius: [0, 30],
        tabRadius: [0, 30], boxGap: [0, 24], panelGap: [6, 60], flareTop: [0, 20], flareBottom: [0, 30],
        panelMargin: [0, 200], barHeight: [20, 80], pillHeight: [16, 60], opacity: [30, 100], scale: [75, 200]
    })
    function clampSize(key, v) {
        const r = lookRanges[key];
        return r ? Math.max(r[0], Math.min(r[1], Math.round(v))) : Math.round(v);
    }
    function size(key, fallback) {
        const v = look[key];
        return typeof v === "number" && isFinite(v) ? clampSize(key, v) : themeSize(key, fallback);
    }
    // say once per edit what in config.json's "look" isn't used as written
    Connections {
        target: Config
        function onLookChanged() {
            for (const [k, v] of Object.entries(Config.look)) {
                if (typeof v !== "number" || !isFinite(v)) console.warn(`config.json: look.${k} isn't a number (${JSON.stringify(v)}), the theme's is used`);
                else if (root.clampSize(k, v) !== v) console.warn(`config.json: look.${k} ${v} is outside ${root.lookRanges[k]?.join("–") ?? "whole numbers"}, ${root.clampSize(k, v)} is used`);
                if (k !== "animation" && !(k in root.lookRanges)) console.warn(`config.json: look.${k} isn't a size the bar has`);
            }
        }
    }
    // (scaled: size() itself gives the number as set, for the settings' sliders)
    readonly property int barHeight: px(size("barHeight", 34))
    readonly property int pillHeight: px(size("pillHeight", 24))
    // a panel's top row (its title, its buttons: CardHeading, CardHeaderRow): where it is, how high
    readonly property int panelRowY: px(8)
    readonly property int panelRow: px(26)
    readonly property int radius: px(size("radius", 5))
    readonly property int cardRadius: px(size("cardRadius", 12))
    readonly property int tabRadius: px(size("tabRadius", 8))
    // the room between a pill's tab and its content, at each end (a pill may have its own: CardPill
    // tabInset; a side bar's thickness counts it too)
    readonly property int tabInset: px(9)
    readonly property int boxGap: px(size("boxGap", 4))
    readonly property int panelGap: px(size("panelGap", 14))
    readonly property int flareTop: px(size("flareTop", 5))
    readonly property int flareBottom: px(size("flareBottom", 9))
    readonly property int panelMargin: px(size("panelMargin", 12))
    // config.json "reduceMotion": true → no animation anywhere: every duration through ms() is 0,
    // and nothing blinks, breathes or scrolls by itself
    readonly property bool reduceMotion: Config.data.reduceMotion === true
    function ms(v) { return reduceMotion ? 0 : v }
    readonly property int anim: reduceMotion ? 0 : size("animation", 280)
}
