{ moduleWithSystem, ... }:
{
  flake.nixosModules.default = moduleWithSystem (
    perSystem@{ config, pkgs, ... }:
    nixosArgs@{ lib, ... }:
    let
      cfg = nixosArgs.config.services.kairi;
      settingsFormat = pkgs.formats.toml { };

      tomlSettings = {
        discord = {
          token = cfg.settings.discord.token;
          token_path = cfg.settings.discord.tokenPath;
        };
        typesafe = {
          token = cfg.settings.typesafe.token;
          token_path = cfg.settings.typesafe.tokenPath;
        };
        github = {
          app_id = cfg.settings.github.appId;
          pem_path = cfg.settings.github.pemPath;
        };
        github_trigger = {
          inherit (cfg.settings.githubTrigger) listen triggers;
        };
        voting = {
          members_path = cfg.settings.voting.membersPath;
          groups_path = cfg.settings.voting.groupsPath;
          internal_quorum = cfg.settings.voting.internalQuorum;
          coalition_quorum = cfg.settings.voting.coalitionQuorum;
          window_hours = cfg.settings.voting.windowHours;
        };
      };

      command = "${cfg.package}/bin/kairi --config ${cfg.tomlFile} --data-dir ${cfg.dataDir}";
      testCommand = "${command} --test";

    in
    {
      options.services.kairi = {
        enable = lib.mkEnableOption "the kairi bot service";

        package = lib.mkOption {
          type = lib.types.package;
          default = config.packages.default;
          description = "The kairi package to use.";
        };

        user = lib.mkOption {
          type = lib.types.str;
          default = "kairi";
          description = ''
            User under which the kairi service runs
          '';
        };

        group = lib.mkOption {
          type = lib.types.str;
          default = "kairi";
          description = ''
            Group under which the kairi service runs
          '';
        };

        dataDir = lib.mkOption {
          type = lib.types.path;
          default = "/var/lib/kairi";
          description = "State directory for the kairi service";
        };
        settings = lib.mkOption {
          default = { };
          type = lib.types.submodule {
            freeformType = settingsFormat.type;
            options = {
              default = { };
              discord = lib.mkOption {
                type = lib.types.submodule {
                  options = {
                    token = lib.mkOption {
                      type = lib.types.str;
                      default = "";
                    };
                    tokenPath = lib.mkOption {
                      type = lib.types.oneOf [
                        lib.types.str
                        lib.types.path
                      ];
                      default = "";
                    };
                  };
                };
              };
              typesafe = lib.mkOption {
                type = lib.types.submodule {
                  options = {
                    token = lib.mkOption {
                      type = lib.types.str;
                      default = "";
                    };
                    tokenPath = lib.mkOption {
                      type = lib.types.oneOf [
                        lib.types.str
                        lib.types.path
                      ];
                      default = "";
                    };
                  };
                };
              };
              github = lib.mkOption {
                type = lib.types.submodule {
                  options = {
                    appId = lib.mkOption {
                      type = lib.types.int;
                      default = 0;
                    };
                    pemPath = lib.mkOption {
                      type = lib.types.oneOf [
                        lib.types.str
                        lib.types.path
                      ];
                      default = "";
                    };
                  };
                };
              };
              githubTrigger = lib.mkOption {
                default = { };
                type = lib.types.submodule {
                  options = {
                    listen = lib.mkOption {
                      type = lib.types.str;
                      default = "";
                      example = "127.0.0.1:8090";
                      description = "Address of `POST /trigger`, empty disables it";
                    };
                    triggers = lib.mkOption {
                      default = [ ];
                      type = lib.types.listOf (
                        lib.types.submodule {
                          options = {
                            sources = lib.mkOption {
                              type = lib.types.listOf lib.types.str;
                              example = [
                                "OpenGamingCollective/organization-governance/.github/workflows/notify-website.yaml@refs/heads/main"
                              ];
                            };
                            repository = lib.mkOption {
                              type = lib.types.str;
                              example = "OpenGamingCollective/opengamingcollective.org";
                              description = "The GitHub App needs Actions: write on it";
                            };
                            workflow = lib.mkOption {
                              type = lib.types.str;
                              example = "deploy.yml";
                            };
                            branch = lib.mkOption {
                              type = lib.types.str;
                              default = "main";
                            };
                          };
                        }
                      );
                    };
                  };
                };
              };
              voting = lib.mkOption {
                default = { };
                type = lib.types.submodule {
                  options = {
                    membersPath = lib.mkOption {
                      type = lib.types.oneOf [
                        lib.types.str
                        lib.types.path
                      ];
                      default = "";
                      description = ''
                        JSON of the members of the inventory.
                        Votes can't be counted without it
                      '';
                    };
                    groupsPath = lib.mkOption {
                      type = lib.types.oneOf [
                        lib.types.str
                        lib.types.path
                      ];
                      default = "";
                      description = ''
                        JSON of the groups of the inventory.
                        Votes can't be counted without it
                      '';
                    };
                    internalQuorum = lib.mkOption {
                      type = lib.types.numbers.between 0 1;
                      default = 0.5;
                      description = "Share of an organisation's roster that has to vote for it to count";
                    };
                    coalitionQuorum = lib.mkOption {
                      type = lib.types.numbers.between 0 1;
                      default = 0.5;
                      description = "Share of the organisations that have to count for a vote to stand";
                    };
                    windowHours = lib.mkOption {
                      type = lib.types.ints.positive;
                      default = 24;
                      description = "How long a vote lasts when its first mail doesn't say";
                    };
                  };
                };
              };
            };
          };
        };

        tomlFile = lib.mkOption {
          type = lib.types.path;
          internal = true;
          defaultText = lib.literalMD "generated `kairi.toml`";
          description = ''
            Kairi config file
          '';
        };
      };

      config = lib.mkIf cfg.enable {
        services.kairi.tomlFile = lib.mkDefault (settingsFormat.generate "kairi.toml" tomlSettings);

        users.groups.${cfg.group} = { };
        users.users.${cfg.user} = {
          description = "Kairi service user";
          group = cfg.group;
          home = cfg.dataDir;
          createHome = true;
          isSystemUser = true;
        };

        systemd.services.kairi = {
          description = "Kairi service";

          wantedBy = [ "multi-user.target" ];
          wants = [ "network-online.target" ];
          after = [ "network-online.target" ];

          serviceConfig = {
            ExecStart = command;
            ExecStartPre = testCommand;
            Restart = "on-failure";
            RestartSec = 5;
            User = cfg.user;
            Group = cfg.group;
            UMask = "0077";
            NoNewPrivileges = true;
            WorkingDirectory = cfg.dataDir;
            ReadWritePaths = [ cfg.dataDir ];
            RestrictAddressFamilies = [
              "AF_INET"
              "AF_INET6"
            ];
            PrivateTmp = true;
            PrivateDevices = true;
            ProtectSystem = "strict";
            ProtectHome = "true";
            ProtectClock = true;
            ProtectControlGroups = true;
            ProtectKernelModules = true;
            ProtectKernelTunables = true;
            ProtectKernelLogs = true;
            ProtectProc = "invisible";
            RestrictNamespaces = true;
            RestrictRealtime = true;
            RestrictSUIDSGID = true;
            LockPersonality = true;
            MemoryDenyWriteExecute = true;
          };
        };
      };

    }
  );
}
