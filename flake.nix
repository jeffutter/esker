{
  description = "esker: narrated, timed, animated videos from seek-only HTML scenes";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
    # The same tag as the belay crates in crates/esker/Cargo.toml.
    belay.url = "github:jeffutter/belay/v0.2.0";
  };

  outputs = { self, nixpkgs, flake-utils, rust-overlay, crane, belay }:
    flake-utils.lib.eachSystem [ "aarch64-darwin" "x86_64-darwin" "x86_64-linux" "aarch64-linux" ] (system:
      let
        pkgs = import nixpkgs { inherit system; overlays = [ (import rust-overlay) ]; };
        craneLib = (crane.mkLib pkgs).overrideToolchain (p: p.rust-bin.stable.latest.default);

        # Playwright's build of chrome-headless-shell, the same one the probes were measured with.
        # The revision directory is not stable, so the path is a shell glob resolved at build or
        # shell-entry time, never at eval time.
        browserGlob =
          "${pkgs.playwright-driver.browsers}/chromium_headless_shell-*/chrome-headless-shell-*/chrome-headless-shell";

        tool = belay.lib.mkTool {
          inherit pkgs craneLib;
          src = pkgs.lib.fileset.toSource { root = ./.; fileset = ./.; };
          pname = "esker";
          clippyToml = ./clippy.toml;
          commonArgs = {
            version = (builtins.fromTOML (builtins.readFile ./crates/esker/Cargo.toml)).package.version;
            cargoExtraArgs = "-p esker";
            nativeBuildInputs = [ pkgs.makeWrapper ];
            # nixpkgs defaults aws-lc-sys to a system AWS-LC that is not provided; build it from source.
            preBuild = "unset AWS_LC_SYS_USE_SYSTEM";
            # Tests that build an HTTP client need CA roots; the Linux build sandbox has none.
            SSL_CERT_FILE = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
            # ffmpeg and ffprobe come from PATH, the browser from ESKER_BROWSER (--set-default so
            # a user override wins). typescript is included, as in the devShell, so `check`
            # type-checks scenes. mkTool appends the shell completions after this block.
            # crane runs postInstall for the deps-only build too, which has no binary to wrap.
            postInstall = ''
              if [ -e $out/bin/esker ]; then
              browser=$(echo ${browserGlob})
              test -x "$browser" || { echo "browser not found: $browser" >&2; exit 1; }
              wrapProgram $out/bin/esker \
                --prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.ffmpeg-headless pkgs.typescript ]} \
                --set-default ESKER_BROWSER "$browser"
              fi
            '';
          };
          # Chrome does not run in the Darwin build sandbox: every test that launches it hangs
          # until its 30 s timeout. ESKER_BROWSER is left unset in the check, so the unit tests
          # that need a browser skip themselves, and the integration binaries that drive one are
          # excluded. They run in the devShell (cargo test).
          nextestExtraArgs = "-E 'not (binary(init) | binary(layout) | binary(still) | binary(preview) | binary(verify))'";
          nativeCheckInputs = [ pkgs.ffmpeg-headless pkgs.typescript pkgs.git ];
        };
      in
      {
        packages = {
          esker = tool.package;
          default = tool.package;
          inherit (tool) skill;
        };

        inherit (tool) checks;

        apps.default = {
          type = "app";
          program = "${tool.package}/bin/esker";
        };

        devShells.default = pkgs.mkShell {
          packages = with pkgs; [
            rustc cargo clippy rustfmt rust-analyzer lefthook cargo-nextest
            ffmpeg-headless
            # tsc 7 (the native compiler); `esker check` runs it when found, to type-check scenes
            typescript
          ];
          shellHook = ''
            export ESKER_BROWSER="$(echo ${browserGlob})"
          '';
        };
      });
}
