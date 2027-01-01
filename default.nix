{
  pkgs ? import <nixpkgs> { },
  rustToolchain ? null,
}:

let
  manifest = (pkgs.lib.importTOML ./Cargo.toml).package;
  rustPlatform =
    if rustToolchain == null then
      pkgs.rustPlatform
    else
      pkgs.makeRustPlatform {
        cargo = rustToolchain;
        rustc = rustToolchain;
      };

  runtimeLibs = with pkgs; [
    stdenv.cc.cc.lib
    libGL
    libxkbcommon
    wayland
    libx11
    libxcursor
    libxrandr
    libxi
  ];
in

rustPlatform.buildRustPackage rec {
  pname = manifest.name;
  version = manifest.version;

  cargoLock.lockFile = ./Cargo.lock;

  src = pkgs.lib.cleanSource ./.;

  nativeBuildInputs = with pkgs; [
    pkg-config
    autoPatchelfHook
  ];

  buildInputs = runtimeLibs ++ [ pkgs.fontconfig ];

  runtimeDependencies = runtimeLibs;

  postInstall = ''
    install -Dm644 assets/com.rustboxer.manager.desktop $out/share/applications/rustboxer.desktop
    install -Dm644 assets/com.rustboxer.manager.svg $out/share/icons/hicolor/scalable/apps/com.rustboxer.manager.svg
    install -Dm644 assets/com.rustboxer.manager.metainfo.xml $out/share/metainfo/com.rustboxer.manager.metainfo.xml
  '';

  # Expose runtimeLibs for shell.nix to reuse
  passthru = {
    inherit runtimeLibs;
  };

  meta = with pkgs.lib; {
    homepage = "https://github.com/un1maginative/RustBoxer";
    description = "Utility for EVE Online multiboxing with real-time previews and hotkeys";
    license = licenses.mit;
    platforms = platforms.linux;
    mainProgram = "rustboxer";
  };

}
