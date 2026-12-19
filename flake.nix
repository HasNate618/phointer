{
  description = "Phointer — phone as desktop input device";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    android-nixpkgs = {
      url = "github:tadfisher/android-nixpkgs/stable";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, rust-overlay, android-nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ (import rust-overlay) ];
        config.allowUnfree = true;
      };
      androidSdk = android-nixpkgs.sdk.${system} (sdkPkgs: with sdkPkgs; [
        cmdline-tools-latest
        build-tools-35-0-0
        platform-tools
        platforms-android-35
      ]);
      # gradle dependency cache (modules-2), fetched as a fixed-output
      # derivation from the release assets so the build is reproducible and
      # needs no --impure / local nix store path
      gradleCache = pkgs.stdenvNoCC.mkDerivation {
        pname = "phointer-gradle-cache";
        version = "1";
        src = pkgs.fetchurl {
          url = "https://github.com/HasNate618/phointer/releases/download/v0.1.0/gradle-cache.tar.zst";
          hash = "sha256-ZCBvX/4CQ+FX1voim+WJGEokTihoEmXrj0Ar08fUZS0=";
        };
        nativeBuildInputs = [ pkgs.zstd ];
        dontConfigure = true;
        dontBuild = true;
        dontFixup = true;
        unpackPhase = ''
          tar --zstd -xf $src
        '';
        installPhase = ''
          mkdir -p $out
          cp -r phointer-gradle-cache/caches $out/
        '';
      };
    in
    {
      nixosModules.phointer = import ./desktop/module.nix;

      packages.${system} = {
        default = self.packages.${system}.phointerd;

        phointerd = pkgs.callPackage ./desktop/package.nix { src = ./desktop/daemon; };

        inherit androidSdk;

        phointer-apk = pkgs.stdenvNoCC.mkDerivation {
          pname = "phointer-apk";
          version = "0.1.0";
          src = ./android;
          outputHash = "sha256-tnTDBA2Vylii4ahWkGWcxC9VRUGzQTOb9PcrHSboyz8=";
          outputHashAlgo = "sha256";
          outputHashMode = "recursive";

          nativeBuildInputs = [ pkgs.gradle pkgs.jdk17 gradleCache ];

          env = {
            ANDROID_HOME = "${androidSdk}/share/android-sdk";
            ANDROID_SDK_ROOT = "${androidSdk}/share/android-sdk";
            JAVA_HOME = "${pkgs.jdk17.home}";
          };

          buildPhase = ''
            runHook preBuild
            export GRADLE_USER_HOME="$PWD/gh"
            export HOME="$PWD"
            export TMPDIR="$PWD/tmp"
            mkdir -p "$PWD/tmp"
            mkdir -p "$GRADLE_USER_HOME"
            cp -rL ${gradleCache}/. "$GRADLE_USER_HOME/"
            chmod -R u+w "$GRADLE_USER_HOME"
            # let gradle re-extract native libs (seed lacks libnative-platform.so)
            rm -rf "$GRADLE_USER_HOME/native"
            cat > local.properties <<EOF
sdk.dir=${androidSdk}/share/android-sdk
android.aapt2FromMavenOverride=${androidSdk}/share/android-sdk/build-tools/35.0.0/aapt2
EOF
            gradle :app:assembleDebug --no-daemon --offline --no-build-cache \
              -Pandroid.aapt2FromMavenOverride=${androidSdk}/share/android-sdk/build-tools/35.0.0/aapt2
            runHook postBuild
          '';

          installPhase = ''
            runHook preInstall
            mkdir -p $out/apk
            cp app/build/outputs/apk/debug/app-debug.apk $out/apk/
            runHook postInstall
          '';
        };
      };

      devShells.${system} = {
        default = pkgs.mkShell {
          packages = [
            pkgs.rust-bin.stable.latest.default
            pkgs.pkg-config
            pkgs.systemd # libudev
            androidSdk
            pkgs.gradle
            pkgs.jdk17
          ];
          env = {
            ANDROID_HOME = "${androidSdk}/share/android-sdk";
            ANDROID_SDK_ROOT = "${androidSdk}/share/android-sdk";
            JAVA_HOME = "${pkgs.jdk17.home}";
          };
        };
      };
    };
}