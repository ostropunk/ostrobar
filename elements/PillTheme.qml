import QtQuick
import Quickshell
import Quickshell.Io

// A pill's own look: colours (and icons) that aren't the theme's, like the yellow music pill or
// SL's departure board. They're in the pill's folder, not in the code:
//
//   pills/<name>/themes/default.json      its look, whatever the theme
//   pills/<name>/themes/light.json        optional: changes for every light theme ("light": true)
//   pills/<name>/themes/<scheme>/<variant>.json   optional: changes for one theme (gruvbox/dark.json)
//
// each  { "colors": { "pill": "#d79921", "text": "bg" }, "icons": { "play": "…" } }. Each file wins
// key by key over the ones above it. A colour is a colour ("#d79921"), one of the theme's colour
// names ("bg", "text": then it follows the theme), or one of the theme's palette names, or a mix of
// two of these: "yellow 40% bg" (yellow at 40 % over bg: a pale yellow; "text 50% #000000": darker
// text). Icons fall
// back to Theme.icon(). Edit a file and the pill follows straight away. In the pill:
//
//   PillTheme { id: look; name: "music" }        // its folder in pills/
//   color: look.color("pill")             text: look.icon("play")
QtObject {
    id: look
    required property string name

    // what the files say: default.json, light.json on a light theme, the current theme's file on top
    property var base: ({})
    property var lightened: ({})
    property var themed: ({})
    readonly property var values: Theme.merge(Theme.merge(base, Theme.light ? lightened : ({})), themed)
    property bool ready: false              // default.json read (until then: nothing to warn about)

    // (BarFile: read at once, so its look is there from the first frame; again when it changes)
    property BarFile baseFile: BarFile {
        path: Quickshell.shellPath(`pills/${look.name}/themes/default.json`)
        onLoaded: { look.base = Config.parse(text(), look.base, `pills/${look.name}/themes/default.json`, this); look.ready = true }
        onFailed: { look.base = ({}); look.ready = true }
    }
    property BarFile lightFile: BarFile {      // (most pills look the same on a light theme: none)
        path: Quickshell.shellPath(`pills/${look.name}/themes/light.json`)
        onLoaded: look.lightened = Config.parse(text(), look.lightened, `pills/${look.name}/themes/light.json`, this)
        onFailed: look.lightened = ({})
    }
    property BarFile themeFile: BarFile {      // (most pills have no file for most themes)
        path: Quickshell.shellPath(`pills/${look.name}/themes/${Theme.name}.json`)
        onLoaded: look.themed = Config.parse(text(), look.themed, `pills/${look.name}/themes/${Theme.name}.json`, this)
        onFailed: look.themed = ({})
    }

    function color(key) {
        if (!ready) return "transparent";
        const v = values.colors?.[key];
        if (v === undefined) {
            console.warn(`${look.name}: no colour "${key}" in pills/${look.name}/themes/`);
            return "#ff00ff";
        }
        // "a N% b": a at N % over b
        const m = /^\s*(\S+)\s+(\d{1,3})%\s+(\S+)\s*$/.exec(v);
        if (m) {
            const top = Qt.color(resolve(m[1]));
            return Qt.tint(resolve(m[3]), Qt.rgba(top.r, top.g, top.b, Math.min(100, +m[2]) / 100));
        }
        return resolve(v);
    }
    readonly property var readableRoles: ["text", "textSoft", "textDim", "textFaint", "red", "orange", "yellow", "green",
        "aqua", "blue", "purple", "accent", "highlight", "success", "warning", "error"]
    // a theme colour or role ("accent"), a palette name, else a colour as it is
    function resolve(v) {
        const t = Theme.theme;
        // a text role or hue the way the bar draws it (Theme.text …: moved to read with "contrast": "readable")
        if (readableRoles.includes(v)) return Theme[v];
        if (t.colors?.[v] !== undefined) return Theme.pick(v);
        return t.palette?.[v] ?? v;
    }
    function icon(key, fallback) {
        if (!ready) return fallback ?? "";
        return values.icons?.[key] ?? Theme.icon(key, fallback);
    }
}
