<div align="center">

<img src="assets/icon.svg" alt="myshared logo" width="112" height="112" />

# myshared

**Private chat & file sharing, with no servers in between.**<br/>
**Chat y archivos en privado, sin servidores de por medio.**

<p>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-7c5cff.svg"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-22d3ee.svg">
  <img alt="Rust" src="https://img.shields.io/badge/core-Rust-orange.svg">
  <img alt="Tauri" src="https://img.shields.io/badge/app-Tauri%20v2-24c8db.svg">
  <img alt="P2P" src="https://img.shields.io/badge/network-peer--to--peer-10b981.svg">
</p>

[**English**](#-english) · [**Español**](#-español)

</div>

> [!NOTE]
> 🚧 **v2 under construction / v2 en construcción.** The app described here is
> being built following [`docs/TASKS.md`](docs/TASKS.md). Progress:
> [`docs/PROGRESS.md`](docs/PROGRESS.md).

---

## 🇬🇧 English

### What is myshared?

**myshared is a desktop messenger where your conversation lives on your
friends' computers and nowhere else.**

Most chat and file-sharing apps work the same way: you send a message or a
file to *their* servers, the company stores it, and your friends download it
from there. Even when the content is encrypted, a third party still holds
your data, knows who you talk to and when, and decides how long everything is
kept.

myshared takes a different path. **There is no myshared server. There are no
accounts. There is no database. There is no cloud.** One person opens a room
on their own computer and becomes its temporary *host*. They get an
**invite code**, send it to whoever they want by any channel, and those
people join. From that moment everyone sees one shared conversation — just
like a WhatsApp or Telegram group — with text, emoji and files of any size.

Every message and every file travels **directly between the members' computers**,
encrypted end to end. And when the host closes the room, **the room simply
ceases to exist**: the messages, the member list and the shared files vanish.
Nothing is left behind on any server, because there never was one.

It is built for the moments when you just want to talk and pass files around
without leaving traces:

- 📁 Sending a 40 GB video folder (zipped) to a friend without uploading it anywhere.
- 🧑‍🤝‍🧑 A quick private group with your team, a family, or a study group.
- 🔒 Sharing sensitive documents that you don't want stored by a third party.
- 🏠 Passing files between your own computers at home, at full LAN speed.

### ✨ Features

| | |
|---|---|
| 💬 **Messenger-style chat** | Bubbles, grouping, dates, links, multi-line messages, jumbo emoji. |
| 😀 **Emoji picker** | Hundreds of emoji with search in English and Spanish. |
| 📎 **Files of any size** | Up to 2 TiB per file, drag & drop or attach button, progress, speed and ETA. |
| ✅ **Verified transfers** | Every 1 MiB chunk is checked with a BLAKE3 Merkle tree before it touches your disk. |
| 🔐 **End-to-end encryption** | QUIC + TLS 1.3 between peers, identities are public keys. |
| 🕳️ **Ephemeral by design** | No history on disk. Close the room and everything is gone. |
| 🚫 **No accounts, no servers** | No sign-up, no phone number, no e-mail. Just an invite code. |
| 🖥️ **Cross-platform** | Windows 10/11, macOS 12+, Linux. Light and dark themes. English and Spanish UI. |
| 🧰 **Headless CLI** | `myshared-cli` for servers and scripts. |

### 🧭 How it works

```mermaid
flowchart LR
    H["🖥️ Host<br/>(creates the room)"]
    A["💻 Guest A"]
    B["💻 Guest B"]
    C["💻 Guest C"]
    A <-- "encrypted QUIC" --> H
    B <-- "encrypted QUIC" --> H
    C <-- "encrypted QUIC" --> H
```

1. **Create** — the host presses *Create a room*. Their app starts a tiny,
   temporary "room" in memory and produces an invite code that contains the
   host's public key, how to reach it, and a 256-bit random secret.
2. **Invite** — the host copies the code and sends it to people they trust.
3. **Join** — guests paste the code. Their app connects straight to the host
   (with NAT hole punching) and proves it knows the secret.
4. **Talk & share** — messages and files flow through the host to everyone.
   Files stay on the sender's disk until someone presses *Download*; then they
   are streamed chunk by chunk and verified on arrival.
5. **Vanish** — when the host leaves, the room ends for everybody. Nothing to
   delete, nothing to leak later.

### 🔒 Privacy and security — the honest version

We want you to understand exactly what myshared does and does not protect:

- **No myshared server exists.** We don't run any infrastructure. Nobody can
  hand over your chats because nobody has them.
- **Encryption:** all traffic is encrypted with TLS 1.3 over QUIC (via
  [iroh](https://iroh.computer)). Each computer is identified by an Ed25519
  public key; the invite code pins the host's key, so you can't be redirected
  to an impostor.
- **When a direct connection is impossible** (some strict home or office
  networks), the encrypted packets are forwarded by public *relay* servers
  operated by the iroh project. They only see encrypted bytes — they **cannot
  read, modify or store** your messages or files. iroh also uses a public
  lookup service to find the host's current network address from its public
  key. No content is ever sent there.
- **The host routes everything in their room**, so they could see it. Only
  join rooms hosted by people you trust — exactly like you would only join a
  group chat run by someone you know.
- **The invite code is the key to the room.** Anyone who has it can join while
  the room is open. Share it privately.
- **Integrity:** every piece of every file is verified against a cryptographic
  fingerprint before being written. A tampered file is rejected.
- **Nothing is persisted** except files you explicitly download (saved to
  `Downloads/myshared/`, never overwriting existing files) and your last
  nickname and language preference.
- **Not provided:** anonymity (peers connected directly can see each other's IP
  address), malware scanning of received files, or protection if your computer
  is already compromised.

### 📦 Install a ready-made build

Download the installer for your system from the
[**Releases**](https://github.com/OWNER/myshared/releases) page:

| System | File |
|---|---|
| Windows | `myshared_x.y.z_x64-setup.exe` or `.msi` |
| macOS (Apple Silicon & Intel) | `myshared_x.y.z_universal.dmg` |
| Linux | `.AppImage`, `.deb` (Debian/Ubuntu) or `.rpm` (Fedora/openSUSE) |

> Builds may be unsigned. **Windows:** if SmartScreen appears, click *More
> info → Run anyway*. **macOS:** the first time, right-click the app →
> *Open*, or run `xattr -dr com.apple.quarantine /Applications/myshared.app`.

### 🛠️ Run from source

#### 1. Install the prerequisites

Everyone needs **[Git](https://git-scm.com/downloads)**, **[Rust](https://rustup.rs)**
(stable, installed with `rustup`) and **[Node.js](https://nodejs.org) LTS (20 or newer)**.

<details>
<summary><b>🪟 Windows 10 / 11</b></summary>

1. Install **Microsoft C++ Build Tools**: download
   [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
   and select the workload **"Desktop development with C++"**.
2. **WebView2** is already included in Windows 10 (1803+) and 11.
3. Install Rust from [rustup.rs](https://rustup.rs) (choose the default
   `x86_64-pc-windows-msvc` toolchain).
4. Install Node.js LTS from [nodejs.org](https://nodejs.org).
5. Restart your terminal (PowerShell) so `cargo` and `npm` are on the PATH.

</details>

<details>
<summary><b>🍎 macOS 12+</b></summary>

```bash
xcode-select --install                                   # Apple command line tools
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# Node.js LTS from https://nodejs.org or: brew install node
```

</details>

<details>
<summary><b>🐧 Linux</b></summary>

Install Rust with `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`,
Node.js LTS from [nodejs.org](https://nodejs.org) (or your package manager),
then the system libraries:

**Debian / Ubuntu / Mint / Pop!_OS**
```bash
sudo apt update
sudo apt install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev fonts-noto-color-emoji
```

**Fedora**
```bash
sudo dnf check-update
sudo dnf install -y webkit2gtk4.1-devel openssl-devel curl wget file \
  libappindicator-gtk3-devel librsvg2-devel libxdo-devel google-noto-emoji-color-fonts
sudo dnf group install -y "c-development"
```

**Arch / Manjaro**
```bash
sudo pacman -Syu --needed webkit2gtk-4.1 base-devel curl wget file openssl \
  appmenu-gtk-module libappindicator-gtk3 librsvg xdotool noto-fonts-emoji
```

</details>

#### 2. Get the code and run it

```bash
git clone https://github.com/OWNER/myshared.git
cd myshared/app
npm install
npm run tauri dev
```

The first build compiles everything and can take a few minutes. After that the
myshared window opens.

#### 3. Build an installer for your system (optional)

```bash
cd myshared/app
npm run tauri build
```

Installers appear in `myshared/target/release/bundle/` (`msi`/`nsis` on
Windows, `dmg`/`macos` on macOS, `deb`/`rpm`/`appimage` on Linux).

### 🚀 Using myshared

1. **Pick a nickname** on the welcome screen.
2. **Host:** press **Create a room**, then **Invite** (👤+) → **Copy** and send
   the code to your friends.
3. **Guests:** paste the code in **Invite code** and press **Join**.
4. **Chat:** type and press <kbd>Enter</kbd> (<kbd>Shift</kbd>+<kbd>Enter</kbd> for a new line).
   Click 😊 for emoji.
5. **Share files:** click 📎 or drag files onto the window. Others press
   **Download**; files are saved in `Downloads/myshared/`.
6. **Leave:** guests can leave anytime. When the **host** closes the room or the
   app, the room ends for everyone and all messages disappear.

> 🔥 **Firewall:** the first time you host, Windows or macOS may ask whether
> myshared can accept connections. Allow it, otherwise guests may only be able
> to connect through relays (slower).

### 🧰 Command-line client

```bash
cargo run -p myshared-cli -- host --nick Ana
cargo run -p myshared-cli -- join "myshared:v2:…" --nick Luis
```

Type text to chat. Commands: `/share <path>`, `/get <file_id>`,
`/cancel <download_id>`, `/nick <name>`, `/members`, `/invite`, `/quit`.

### 👩‍💻 Development

```
crates/core   Rust core: networking (iroh), protocol, rooms, file transfer
crates/cli    Headless terminal client
app/          Desktop app: React + TypeScript UI (src/) and Tauri v2 shell (src-tauri/)
docs/         Specification, architecture, protocol, UI spec, tasks
```

- Full check (lint, tests, build): `./scripts/verify.sh` (Linux/macOS) or
  `pwsh -File scripts/verify.ps1` (Windows).
- Two instances on one machine without internet:
  `MYSHARED_NETWORK=local npm run tauri dev` (PowerShell:
  `$env:MYSHARED_NETWORK="local"; npm run tauri dev`).
- Start reading at [`docs/SPEC.md`](docs/SPEC.md) and
  [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md). Coding agents: see
  [`AGENTS.md`](AGENTS.md).

### ❓ FAQ

<details>
<summary><b>Guests can't connect.</b></summary>

Make sure the host's app is still open and the code was copied completely.
Strict corporate networks can block UDP entirely; try another network. If the
connection works but is slow, it is probably going through a relay — allowing
myshared in the host's firewall usually enables a direct connection.
</details>

<details>
<summary><b>Emoji look like empty boxes on Linux.</b></summary>

Install a colour emoji font: `fonts-noto-color-emoji` (Debian/Ubuntu),
`google-noto-emoji-color-fonts` (Fedora) or `noto-fonts-emoji` (Arch).
</details>

<details>
<summary><b>Can I get my messages back after the room closed?</b></summary>

No. That is the point: nothing is stored anywhere. Downloaded files stay in
your `Downloads/myshared/` folder.
</details>

<details>
<summary><b>Is there a size limit?</b></summary>

2 TiB per file and 32 people per room. Folders must be zipped first.
</details>

---

## 🇪🇸 Español

### ¿Qué es myshared?

**myshared es una aplicación de mensajería de escritorio en la que tu
conversación vive en los ordenadores de tus amigos y en ningún otro sitio.**

Casi todas las apps de chat y de envío de archivos funcionan igual: mandas un
mensaje o un archivo a *sus* servidores, la empresa lo guarda y tus amigos lo
descargan desde allí. Aunque el contenido vaya cifrado, un tercero sigue
teniendo tus datos, sabe con quién hablas y cuándo, y decide cuánto tiempo se
conserva todo.

myshared toma otro camino. **No existe ningún servidor de myshared. No hay
cuentas. No hay base de datos. No hay nube.** Una persona abre una sala en su
propio ordenador y se convierte en su *anfitrión* temporal. Recibe un
**código de invitación**, lo envía a quien quiera por el medio que prefiera, y
esas personas se unen. Desde ese momento todos ven una única conversación
compartida —igual que un grupo de WhatsApp o Telegram— con texto, emojis y
archivos de cualquier tamaño.

Cada mensaje y cada archivo viaja **directamente entre los ordenadores de los
miembros**, cifrado de extremo a extremo. Y cuando el anfitrión cierra la sala,
**la sala simplemente deja de existir**: los mensajes, la lista de miembros y
los archivos compartidos desaparecen. No queda nada en ningún servidor,
porque nunca lo hubo.

Está pensada para esos momentos en los que solo quieres hablar y pasar
archivos sin dejar rastro:

- 📁 Enviar una carpeta de vídeos de 40 GB (comprimida) a un amigo sin subirla a ninguna parte.
- 🧑‍🤝‍🧑 Un grupo privado rápido con tu equipo, tu familia o tus compañeros de estudio.
- 🔒 Compartir documentos sensibles que no quieres que guarde un tercero.
- 🏠 Pasar archivos entre tus propios equipos en casa, a toda la velocidad de tu red.

### ✨ Funciones

| | |
|---|---|
| 💬 **Chat tipo mensajería** | Burbujas, agrupación, fechas, enlaces, mensajes de varias líneas, emojis grandes. |
| 😀 **Selector de emojis** | Cientos de emojis con búsqueda en español e inglés. |
| 📎 **Archivos de cualquier tamaño** | Hasta 2 TiB por archivo, arrastrar y soltar o botón de adjuntar, progreso, velocidad y tiempo restante. |
| ✅ **Transferencias verificadas** | Cada fragmento de 1 MiB se comprueba con un árbol de Merkle BLAKE3 antes de tocar tu disco. |
| 🔐 **Cifrado de extremo a extremo** | QUIC + TLS 1.3 entre equipos; las identidades son claves públicas. |
| 🕳️ **Efímero por diseño** | Sin historial en disco. Cierras la sala y todo desaparece. |
| 🚫 **Sin cuentas ni servidores** | Sin registro, sin teléfono, sin correo. Solo un código de invitación. |
| 🖥️ **Multiplataforma** | Windows 10/11, macOS 12+, Linux. Tema claro y oscuro. Interfaz en español e inglés. |
| 🧰 **Cliente de terminal** | `myshared-cli` para servidores y scripts. |

### 🧭 Cómo funciona

```mermaid
flowchart LR
    H["🖥️ Anfitrión<br/>(crea la sala)"]
    A["💻 Invitado A"]
    B["💻 Invitado B"]
    C["💻 Invitado C"]
    A <-- "QUIC cifrado" --> H
    B <-- "QUIC cifrado" --> H
    C <-- "QUIC cifrado" --> H
```

1. **Crear** — el anfitrión pulsa *Crear una sala*. Su app arranca una
   pequeña "sala" temporal en memoria y genera un código de invitación que
   contiene la clave pública del anfitrión, cómo llegar a él y un secreto
   aleatorio de 256 bits.
2. **Invitar** — el anfitrión copia el código y lo envía a gente de confianza.
3. **Unirse** — los invitados pegan el código. Su app se conecta directamente
   con el anfitrión (atravesando el NAT) y demuestra que conoce el secreto.
4. **Hablar y compartir** — los mensajes y archivos pasan por el anfitrión
   hacia todos. Los archivos se quedan en el disco de quien los envía hasta que
   alguien pulsa *Descargar*; entonces se transmiten fragmento a fragmento y se
   verifican al llegar.
5. **Desaparecer** — cuando el anfitrión se va, la sala termina para todos.
   Nada que borrar, nada que se pueda filtrar después.

### 🔒 Privacidad y seguridad, sin letra pequeña

Queremos que entiendas exactamente qué protege myshared y qué no:

- **No existe ningún servidor de myshared.** No operamos infraestructura.
  Nadie puede entregar tus chats porque nadie los tiene.
- **Cifrado:** todo el tráfico va cifrado con TLS 1.3 sobre QUIC (mediante
  [iroh](https://iroh.computer)). Cada equipo se identifica con una clave
  pública Ed25519; el código de invitación fija la clave del anfitrión, así que
  no pueden redirigirte a un impostor.
- **Cuando una conexión directa es imposible** (algunas redes domésticas o de
  oficina muy restrictivas), los paquetes cifrados se reenvían a través de
  servidores *relay* públicos del proyecto iroh. Solo ven bytes cifrados:
  **no pueden leer, modificar ni guardar** tus mensajes o archivos. iroh también
  usa un servicio público de búsqueda para encontrar la dirección de red actual
  del anfitrión a partir de su clave pública. Nunca se envía contenido allí.
- **El anfitrión enruta todo lo de su sala**, así que podría verlo. Únete solo a
  salas de personas en las que confíes, igual que solo entrarías en un grupo
  creado por alguien que conoces.
- **El código de invitación es la llave de la sala.** Quien lo tenga puede
  entrar mientras la sala esté abierta. Compártelo en privado.
- **Integridad:** cada parte de cada archivo se verifica contra una huella
  criptográfica antes de escribirse. Un archivo manipulado se rechaza.
- **No se guarda nada** salvo los archivos que tú descargas (en
  `Descargas/myshared/`, sin sobrescribir nunca archivos existentes) y tu último
  apodo e idioma.
- **No ofrece:** anonimato (los equipos conectados directamente pueden ver la
  IP del otro), análisis antivirus de los archivos recibidos, ni protección si
  tu ordenador ya está comprometido.

### 📦 Instalar una versión lista para usar

Descarga el instalador para tu sistema desde la página de
[**Releases**](https://github.com/OWNER/myshared/releases):

| Sistema | Archivo |
|---|---|
| Windows | `myshared_x.y.z_x64-setup.exe` o `.msi` |
| macOS (Apple Silicon e Intel) | `myshared_x.y.z_universal.dmg` |
| Linux | `.AppImage`, `.deb` (Debian/Ubuntu) o `.rpm` (Fedora/openSUSE) |

> Puede que las versiones no estén firmadas. **Windows:** si aparece
> SmartScreen, pulsa *Más información → Ejecutar de todas formas*. **macOS:** la
> primera vez, clic derecho sobre la app → *Abrir*, o ejecuta
> `xattr -dr com.apple.quarantine /Applications/myshared.app`.

### 🛠️ Ejecutar desde el código fuente

#### 1. Instala los requisitos

Todos necesitan **[Git](https://git-scm.com/downloads)**, **[Rust](https://rustup.rs)**
(estable, instalado con `rustup`) y **[Node.js](https://nodejs.org) LTS (20 o superior)**.

<details>
<summary><b>🪟 Windows 10 / 11</b></summary>

1. Instala **Microsoft C++ Build Tools**: descarga
   [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
   y marca la carga de trabajo **"Desarrollo para el escritorio con C++"**.
2. **WebView2** ya viene incluido en Windows 10 (1803+) y 11.
3. Instala Rust desde [rustup.rs](https://rustup.rs) (elige la opción por
   defecto, `x86_64-pc-windows-msvc`).
4. Instala Node.js LTS desde [nodejs.org](https://nodejs.org).
5. Reinicia la terminal (PowerShell) para que `cargo` y `npm` estén en el PATH.

</details>

<details>
<summary><b>🍎 macOS 12+</b></summary>

```bash
xcode-select --install                                   # herramientas de línea de comandos de Apple
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# Node.js LTS desde https://nodejs.org o: brew install node
```

</details>

<details>
<summary><b>🐧 Linux</b></summary>

Instala Rust con `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`,
Node.js LTS desde [nodejs.org](https://nodejs.org) (o tu gestor de paquetes)
y después las bibliotecas del sistema:

**Debian / Ubuntu / Mint / Pop!_OS**
```bash
sudo apt update
sudo apt install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev fonts-noto-color-emoji
```

**Fedora**
```bash
sudo dnf check-update
sudo dnf install -y webkit2gtk4.1-devel openssl-devel curl wget file \
  libappindicator-gtk3-devel librsvg2-devel libxdo-devel google-noto-emoji-color-fonts
sudo dnf group install -y "c-development"
```

**Arch / Manjaro**
```bash
sudo pacman -Syu --needed webkit2gtk-4.1 base-devel curl wget file openssl \
  appmenu-gtk-module libappindicator-gtk3 librsvg xdotool noto-fonts-emoji
```

</details>

#### 2. Descarga el código y ejecútalo

```bash
git clone https://github.com/OWNER/myshared.git
cd myshared/app
npm install
npm run tauri dev
```

La primera compilación construye todo y puede tardar unos minutos. Después se
abre la ventana de myshared.

#### 3. Genera un instalador para tu sistema (opcional)

```bash
cd myshared/app
npm run tauri build
```

Los instaladores aparecen en `myshared/target/release/bundle/` (`msi`/`nsis`
en Windows, `dmg`/`macos` en macOS, `deb`/`rpm`/`appimage` en Linux).

### 🚀 Cómo se usa

1. **Elige un apodo** en la pantalla de bienvenida.
2. **Anfitrión:** pulsa **Crear una sala**, luego **Invitar** (👤+) → **Copiar**
   y envía el código a tus amigos.
3. **Invitados:** pegad el código en **Código de invitación** y pulsad **Unirme**.
4. **Chatear:** escribe y pulsa <kbd>Intro</kbd> (<kbd>Mayús</kbd>+<kbd>Intro</kbd>
   para una línea nueva). Pulsa 😊 para los emojis.
5. **Compartir archivos:** pulsa 📎 o arrastra archivos a la ventana. Los demás
   pulsan **Descargar**; los archivos se guardan en `Descargas/myshared/`.
6. **Salir:** los invitados pueden salir cuando quieran. Cuando el
   **anfitrión** cierra la sala o la app, la sala termina para todos y todos los
   mensajes desaparecen.

> 🔥 **Cortafuegos:** la primera vez que crees una sala, Windows o macOS pueden
> preguntar si myshared puede aceptar conexiones. Permítelo; si no, los
> invitados quizá solo puedan conectarse a través de relays (más lento).

### 🧰 Cliente de terminal

```bash
cargo run -p myshared-cli -- host --nick Ana
cargo run -p myshared-cli -- join "myshared:v2:…" --nick Luis
```

Escribe texto para chatear. Comandos: `/share <ruta>`, `/get <file_id>`,
`/cancel <download_id>`, `/nick <nombre>`, `/members`, `/invite`, `/quit`.

### 👩‍💻 Desarrollo

```
crates/core   Núcleo en Rust: red (iroh), protocolo, salas, transferencia de archivos
crates/cli    Cliente de terminal
app/          App de escritorio: interfaz React + TypeScript (src/) y Tauri v2 (src-tauri/)
docs/         Especificación, arquitectura, protocolo, interfaz, tareas
```

- Verificación completa (lint, tests, build): `./scripts/verify.sh`
  (Linux/macOS) o `pwsh -File scripts/verify.ps1` (Windows).
- Dos instancias en el mismo equipo sin internet:
  `MYSHARED_NETWORK=local npm run tauri dev` (PowerShell:
  `$env:MYSHARED_NETWORK="local"; npm run tauri dev`).
- Empieza leyendo [`docs/SPEC.md`](docs/SPEC.md) y
  [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md). Agentes de código: ver
  [`AGENTS.md`](AGENTS.md).

### ❓ Preguntas frecuentes

<details>
<summary><b>Los invitados no pueden conectarse.</b></summary>

Comprueba que la app del anfitrión sigue abierta y que el código se copió
entero. Algunas redes corporativas bloquean UDP por completo; prueba con otra
red. Si la conexión funciona pero va lenta, probablemente pasa por un relay:
permitir myshared en el cortafuegos del anfitrión suele habilitar la conexión
directa.
</details>

<details>
<summary><b>En Linux los emojis salen como cuadrados vacíos.</b></summary>

Instala una fuente de emojis a color: `fonts-noto-color-emoji`
(Debian/Ubuntu), `google-noto-emoji-color-fonts` (Fedora) o `noto-fonts-emoji` (Arch).
</details>

<details>
<summary><b>¿Puedo recuperar los mensajes después de cerrar la sala?</b></summary>

No. Esa es la idea: no se guarda nada en ningún sitio. Los archivos que
descargaste siguen en tu carpeta `Descargas/myshared/`.
</details>

<details>
<summary><b>¿Hay límite de tamaño?</b></summary>

2 TiB por archivo y 32 personas por sala. Las carpetas hay que comprimirlas antes.
</details>

---

<div align="center">

**MIT License** · Made with 🦀 Rust, ⚡ Tauri and 💜 for privacy.<br/>
**Licencia MIT** · Hecho con 🦀 Rust, ⚡ Tauri y 💜 por la privacidad.

</div>
