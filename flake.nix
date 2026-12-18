{
  inputs = {
    flake-rs.url = "github:mkxl/flake-rs";
  };
  outputs =
    {
      self,
      flake-rs,
    }:
    flake-rs.lib.mk {
      src-dirpath = ./.;
      get-extra-crane-lib-build-package-args = pkgs: {
        # Root Cargo.toml is a workspace without a [package] section, so crane
        # cannot infer a package name/version from it automatically.
        pname = "mkl";
        version = "0.1.1";
        # crane's cleanCargoSource strips non-Rust files, which would drop the
        # .mkl/.json fixtures in serde-mkl/tests/fixtures/ needed by cargo test.
        src = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            ./Cargo.toml
            ./Cargo.lock
            ./README.md
            ./serde-mkl
            ./mkl-cli
          ];
        };
      };
    };
}
