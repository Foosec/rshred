FROM opensuse/tumbleweed:latest


# Install Tauri / build dependencies (package names differ from Debian)
RUN zypper --non-interactive in webkit2gtk3-devel \
libopenssl-devel \
curl \
wget \
file \
libappindicator3-1 \
fish \
rustup \
xorg-x11-fonts \
patterns-fonts-fonts \
sudo \
sudo-policy-sudo-auth-self \
xdg-utils \
libcap-progs \
librsvg-devel


# Create vscode user
RUN useradd -m -s /usr/bin/fish vscode
RUN chsh -s /usr/bin/fish vscode

RUN usermod -aG sudo vscode
RUN echo "vscode ALL=(ALL) NOPASSWD: ALL" >> /etc/sudoers

USER vscode
# Install trunk and wasm target
RUN rustup default stable
RUN rustup target add wasm32-unknown-unknown
RUN cargo install trunk -j 64
RUN cargo install create-tauri-app --locked && cargo install tauri-cli
