// The cava pill's players (pills/cava/players.js): only players on this computer count; KDE Connect's
// mirrors of another device's players don't (the bars moved to YouTube playing on a phone, 2026-12-12).
//   node tests/cavaplayers_test.js      (exit 1 on a failure)
const fs = require("fs");
const path = require("path");
const src = fs.readFileSync(path.join(__dirname, "../pills/cava/players.js"), "utf8").replace(".pragma library", "");
const P = new Function(src + "return { playsHere };")();
let bad = 0;
function check(name, ok) { console.log(`${ok ? "ok  " : "FAIL"} ${name}`); if (!ok) bad++; }
for (const here of ["org.mpris.MediaPlayer2.mpd", "org.mpris.MediaPlayer2.firefox.instance_1_4570", "org.mpris.MediaPlayer2.spotify"])
    check(`${here}: plays here`, P.playsHere(here));
for (const away of ["org.mpris.MediaPlayer2.kdeconnect.mpris_5a160ba4f8da4797ac67abe1232b8a54", "org.mpris.MediaPlayer2.kdeconnect.mpris_b10a7a20ae6d405bbf7e0f86310026ec"])
    check(`${away}: another device's (KDE Connect)`, !P.playsHere(away));
check("no name: counted as here (nothing to tell it by)", P.playsHere(undefined) && P.playsHere(""));
process.exit(bad ? 1 : 0);
