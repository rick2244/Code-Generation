let
  pkgs = import <nixpkgs> {
    crossSystem = let lib = import <nixpkgs/lib>;
                  in lib.systems.examples.riscv64;
  };
in pkgs.mkShell {
    nativeBuildInputs = with pkgs.buildPackages; [
      buildPackages.qemu
      buildPackages.gdb
    ];
}
