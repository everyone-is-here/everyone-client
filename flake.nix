{
  description = "Everyone client development environment";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];

      mkI686Toolchain =
        pkgs:
        let
          lib = pkgs.lib;
          i686 = pkgs.pkgsi686Linux;
          i686Libs = with i686; [
            alsa-lib
            libglvnd
            libx11
            libxrandr
            libxinerama
            libxcursor
            libxi
            libxext
            libxau
            libxfixes
            libxrender
          ];
          includePkgs = i686Libs ++ [ pkgs.xorgproto ];
          includeFlags = lib.concatStringsSep " " (
            map (p: "-isystem ${lib.getDev p}/include") includePkgs
          );
          libFlags = lib.concatStringsSep " " (map (p: "-L ${lib.getLib p}/lib") i686Libs);
          pkgConfigDirs = lib.concatStringsSep ":" (
            map (p: "${lib.getDev p}/lib/pkgconfig") i686Libs
          );
          mkCompiler =
            name: compiler:
            pkgs.writeShellScriptBin name ''
              export NIX_CFLAGS_COMPILE="${includeFlags}"
              export NIX_LDFLAGS="${libFlags}"
              exec ${compiler} "$@"
            '';
          cc = mkCompiler "everyone-i686-cc" "${i686.stdenv.cc}/bin/cc";
          cxx = mkCompiler "everyone-i686-cxx" "${i686.stdenv.cc}/bin/c++";
        in
        {
          packages = [ i686.stdenv.cc ];
          env = {
            EVERYONE_I686_CC = "${cc}/bin/everyone-i686-cc";
            EVERYONE_I686_CXX = "${cxx}/bin/everyone-i686-cxx";
            EVERYONE_I686_PKG_CONFIG_LIBDIR = pkgConfigDirs;
          };
        };
    in
    {
      devShells = nixpkgs.lib.genAttrs systems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          i686 = pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isx86_64 (mkI686Toolchain pkgs);
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo
              rustc
              rustfmt
              clippy
              rust-analyzer

              dotnet-sdk_9
              zip

              gcc
              cmake
              gnumake
              pkg-config
              llvmPackages.libclang
              alsa-lib
              libglvnd
              libx11
              libxrandr
              libxinerama
              libxcursor
              libxi
            ] ++ (i686.packages or []);

            env = (i686.env or { }) // {
              LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
            };
          };
        }
      );
    };
}
