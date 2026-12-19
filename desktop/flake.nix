{
  description = "Phointer desktop side: phointerd package + NixOS module";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
    in {
      nixosModules.phointer = import ./module.nix;
      nixosModules.default = self.nixosModules.phointer;

      packages.${system} = {
        phointerd = pkgs.callPackage ./package.nix { src = ./daemon; };
        default = self.packages.${system}.phointerd;
      };
    };
}
