.pragma library
// Which media players (MPRIS) play on THIS computer: the cava pill draws bars only while one of them
// plays. KDE Connect's mirrors of another device's players (org.mpris.MediaPlayer2.kdeconnect.mpris_…:
// YouTube on your phone) say "playing" too, but their sound doesn't come through here: the bars would
// move to nothing (2026-12-12). tests/cavaplayers_test.js.
// playsHere("org.mpris.MediaPlayer2.mpd") → true; playsHere("org.mpris.MediaPlayer2.kdeconnect.mpris_5a16…") → false
var ELSEWHERE = [/^org\.mpris\.MediaPlayer2\.kdeconnect\./]

function playsHere(dbusName) {
    var n = String(dbusName || "");
    return !ELSEWHERE.some(function (re) { return re.test(n) });
}
