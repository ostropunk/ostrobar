{
  # ostrobar on NixOS (or Nix anywhere): the bar and all its pills, laid out as the packages have them.
  #   nix profile install github:ostropunk/ostrobar          then: ostrobar setup
  # or in your configuration: inputs.ostrobar.url = "github:ostropunk/ostrobar";
  #   environment.systemPackages = [ inputs.ostrobar.packages.${pkgs.system}.default ];
  description = "A bar for Hyprland, written in Rust with GTK4: every pill its own program";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      each = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in {
      packages = each (pkgs: rec {
        default = ostrobar;
        ostrobar = pkgs.callPackage ./packaging/nix/package.nix { };
      });
    };
}
