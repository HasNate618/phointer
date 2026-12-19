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
    token = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Shared secret; clients must send it in hello.";
    };
  };

  config = lib.mkIf cfg.enable {
    # User service: runs inside the desktop session so notify-send reaches
    # the session D-Bus, and /dev/uinput is accessible via logind's uaccess ACL.
    systemd.user.services.phointerd = {
      description = "Phointer input daemon (phone as touchpad/keyboard)";
      wantedBy = [ "default.target" ];
      serviceConfig = {
        ExecStart = "${cfg.package}/bin/phointerd";
        Restart = "on-failure";
        RestartSec = 2;
        Environment = [
          "RUST_LOG=info"
          "PHOINTER_PORT=${toString cfg.port}"
        ] ++ lib.optional (cfg.token != null) "PHOINTER_TOKEN=${cfg.token}";
      };
      path = [ cfg.package pkgs.libnotify ];
    };
  };
}
