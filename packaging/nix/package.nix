# The bar and all its pills in one package. The programs are in lib/ostrobar and the rest in share/ostrobar, as in the Arch
# packages and with install.sh. Since every pill is included, the set-up only installs what the pills need.
{ lib, rustPlatform, pkg-config, python3, wrapGAppsHook4, gtk4, gtk4-layer-shell, glib, curl, libnotify, libsecret
, util-linux, wl-clipboard, xdg-utils }:

let
  cargo = lib.importTOML ../../Cargo.toml;
in
rustPlatform.buildRustPackage {
  pname = "ostrobar";
  version = cargo.workspace.package.version;
  src = lib.cleanSource ../..;
  cargoLock.lockFile = ../../Cargo.lock;

  nativeBuildInputs = [ pkg-config python3 wrapGAppsHook4 ];
  buildInputs = [ gtk4 gtk4-layer-shell glib ];
  # The tests in tests/vm need a desktop session.
  doCheck = false;

  dontWrapGApps = true;
  installPhase = ''
    runHook preInstall
    # cargo puts the programs in target/<platform>/release.
    out_=$(dirname "$(find target -path '*/release/ostrobar' -type f | head -1)")
    python3 packaging/pills.py catalogue --without-packages >$out_/pills.json
    python3 packaging/licences.py >$out_/crates.txt
    bash packaging/lay-out.sh $out_ $out
    runHook postInstall
  '';

  # Wrap every program, so that it finds GTK's settings and icons, and the tools that it runs.
  postFixup = ''
    for program in $out/lib/ostrobar/*; do
      wrapGApp "$program" --prefix PATH : ${lib.makeBinPath [ curl libnotify libsecret util-linux wl-clipboard xdg-utils ]}
    done
  '';

  meta = {
    description = "A bar for Hyprland, written in Rust with GTK4: every pill its own program";
    homepage = "https://github.com/ostropunk/ostrobar";
    license = lib.licenses.mit;
    mainProgram = "ostrobar";
    platforms = lib.platforms.linux;
  };
}
