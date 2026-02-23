#
# openSUSE spec file for rshred (Tauri + Leptos)
#
# This spec is intended for OBS with rust/cargo vendoring via obs-service-cargo_vendor.
# See: https://en.opensuse.org/openSUSE:Packaging_Rust_Software
#
Name:           rshred
Version:        0.1.0
Release:        0
Summary:        Disk erasure utility (Tauri + Leptos)
License:        Unknown
# TODO: Set to your upstream project URL
URL:            https://example.invalid/rshred
Group:          System/Utilities
Source0:        %{name}-%{version}.tar.zst
Source1:        registry.tar.zst

BuildRequires:  cargo
BuildRequires:  cargo-packaging
BuildRequires:  rust
BuildRequires:  pkgconfig

# Tauri/Wry/WebKitGTK build deps (may need adjustments per distro/OBS image)
BuildRequires:  webkit2gtk3-soup2-devel
BuildRequires:  gtk3-devel
BuildRequires:  cairo-devel
BuildRequires:  gdk-pixbuf-devel
BuildRequires:  pango-devel
BuildRequires:  libopenssl-devel

# Frontend build (trunk + wasm-bindgen-cli)
BuildRequires:  trunk
BuildRequires:  wasm-bindgen-cli

# If you only support tier1 arches, uncomment:
# ExclusiveArch:  %{rust_tier1_arches}

%description
rshred is a desktop disk erasure tool built with Tauri (Rust backend) and Leptos (WASM frontend).

%prep
# -a1 extracts Source1 (vendored cargo registry) next to the source tree
%autosetup -p1 -a1

%build
export CARGO_HOME=%{_builddir}/%{name}-%{version}/.cargo

# Build frontend into dist/ (as used by src-tauri/tauri.conf.json)
trunk build --release

# Build backend (Tauri) crate
pushd src-tauri
%{cargo_build}
popd

%install
export CARGO_HOME=%{_builddir}/%{name}-%{version}/.cargo

# Install backend binary
pushd src-tauri
%{cargo_install}
popd

# Desktop entry + icons (keep minimal; adjust as you add upstream assets)
install -D -m 0644 src-tauri/icons/icon.png %{buildroot}%{_datadir}/pixmaps/%{name}.png

# If you ship a .desktop file in-tree, install it here.
# The current Tauri bundle generates one during tauri-cli bundling, but in RPM we install our own.
cat > %{buildroot}%{_datadir}/applications/%{name}.desktop <<'EOF'
[Desktop Entry]
Type=Application
Name=rshred
Exec=%{_bindir}/rshred
Icon=rshred
Categories=System;Utility;
Terminal=false
EOF

%files
# TODO: Add a real license file to the repo and switch this to %license.
%{_bindir}/%{name}
%{_datadir}/applications/%{name}.desktop
%{_datadir}/pixmaps/%{name}.png

%changelog
