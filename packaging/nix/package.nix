# The bar and all its pills, as one package: the programs beside each other in lib/ostrobar, the rest in share/ostrobar
# (as the Arch packages and install.sh have them). Every pill is in it, so the set-up only installs what the pills need.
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
  # (they need a desktop session: tests/vm)
  doCheck = false;

  dontWrapGApps = true;
  installPhase = ''
    runHook preInstall
    # (where cargo put them: target/<the platform>/release)
    out_=$(dirname "$(find target -path '*/release/ostrobar' -type f | head -1)")
    python3 packaging/pills.py catalogue --built >$out_/pills.json
    python3 packaging/licences.py >$out_/crates.txt
    bash packaging/lay-out.sh $out_ $out
    runHook postInstall
  '';

  # Each program, the pills' too: GTK's settings and icons, and the tools they call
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
