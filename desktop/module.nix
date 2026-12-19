{ config, lib, pkgs, ... }:

let
  cfg = config.services.phointer;
in
{
  options.services.phointer = {
    enable = lib.mkEnableOption "phointerd (phone→desktop touchpad/keyboard daemon)";
    package = lib.mkOption {
      type = lib.types.package;
      description = "The phointerd package (from the phointer flake).";
    };
    port = lib.mkOption {
      type = lib.types.port;
      default = 8765;
      description = "WebSocket port.";
    };
    bind = lib.mkOption {
      type = lib.types.str;
      default = "0.0.0.0";
      description = ''
        IP address to listen on (PHOINTER_BIND). Restrict to `127.0.0.1` or
        your tailscale address to limit exposure.
      '';
    };
    token = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = ''
        Shared secret; clients must send it in `hello`. Note this ends up in
        the world-readable systemd unit; use `environmentFile` for a 0600 file.
      '';
    };
    environmentFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = ''
        File containing `PHOINTER_TOKEN=...` (e.g. a sops-nix secret or a 0600
        file), so the token never appears in the unit file.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    warnings =
      lib.optional (cfg.token == null && cfg.environmentFile == null)
        "services.phointer: no token configured — anything that can reach ${cfg.bind}:${toString cfg.port} can inject input; set services.phointer.token or environmentFile."
      ++ lib.optional (cfg.token != null)
        "services.phointer.token is stored world-readable in the systemd unit; prefer services.phointer.environmentFile with a 0600 secret file.";

    # User service: runs inside the desktop session so notify-send reaches
    # the session D-Bus, and /dev/uinput is accessible via logind's uaccess ACL.
    systemd.user.services.phointerd = {
      description = "Phointer input daemon (phone as touchpad/keyboard)";
      wantedBy = [ "default.target" ];
      serviceConfig = {
        ExecStart = "${cfg.package}/bin/phointerd";
        Restart = "always";
        RestartSec = 2;
        Environment = [
          "RUST_LOG=info"
          "PHOINTER_PORT=${toString cfg.port}"
          "PHOINTER_BIND=${cfg.bind}"
        ] ++ lib.optional (cfg.token != null) "PHOINTER_TOKEN=${cfg.token}";
      } // lib.optionalAttrs (cfg.environmentFile != null) {
        EnvironmentFile = cfg.environmentFile;
      };
      path = [ cfg.package pkgs.libnotify ];
    };
  };
}
