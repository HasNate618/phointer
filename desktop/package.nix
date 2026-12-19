# phointerd daemon package. CallPackage-style: takes `src` so both the project
# flake and the desktop subflake (consumed by a NixOS host with `?dir=desktop`)
# can point at the daemon crate.
{ rustPlatform, pkg-config, systemd, src }:

rustPlatform.buildRustPackage {
  pname = "phointerd";
  version = "0.1.0";
  inherit src;
  cargoHash = "sha256-ZdESkUMXSB/fFop0ZLZ8boMMG0J+lfbR3OxrvTgF3aY=";
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ systemd ]; # libudev
}
