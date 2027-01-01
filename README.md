 <p align="center">
  <img
    src="https://github.com/user-attachments/assets/02fe48ea-6b91-41a0-8768-f2e0b7965792"
    width="220"
    alt="Halo Island Logo"
  >
</p>

<h1 align="center">Halo Island</h1>

<p align="center">
  A little island. A better desktop experience.
  <br>
  <strong>Music. Focus. Controls. All in one place.</strong>
</p>

<p align="center">
  Halo Island brings a modern Dynamic Island experience to Windows 10 and 11. A sleek, floating interface that puts useful desktop features right at your fingertips, wrapped in smooth animations and a clean design.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%26%2011-blue?logo=windows&logoColor=white">
  <img src="https://img.shields.io/badge/Language-Rust-orange?logo=rust&logoColor=white">
  <img src="https://img.shields.io/badge/License-GPL--3.0-blue?logo=gnu&logoColor=white">
</p>

<p align="center">
  <a href="https://github.com/renzherebro/halo-island/releases">Download</a>
  ·
  <a href="https://github.com/renzherebro/halo-island/issues">Support</a>
  ·
  <a href="https://github.com/renzherebro/halo-island">Source Code</a>
</p>

---

## 🏝️ About

Halo Island is a lightweight desktop application designed to make everyday Windows interactions feel a little more seamless.

It stays hidden at the top of your screen until you need it. Simply move your cursor to the top centre to reveal the island, then click to expand and access its different features.

Whether you're listening to music, keeping track of your focus sessions or adjusting system settings, everything is just a glance away.

> 🚧 **Work in Progress:** Halo Island is still under development. You may encounter bugs or unfinished features. Feedback and bug reports are always welcome!

---

## 🎬 Showcase

See Halo Island in action.

<p align="center">
  <img
    src="./assets/Halo-Island-Showcase-Short.gif"
    width="100%"
    alt="Halo Island Showcase"
  >
</p>

---

## 📸 Screenshots

Take a closer look at Halo Island and explore its different interfaces.

<table>
  <tr>
    <td align="center" width="50%">
      <img width="100%" alt="Halo Island - Music Interface" src="https://github.com/user-attachments/assets/af8fa051-4335-4a0e-aeda-5c3ffe9153c4">
      <br>
      <sub>🎵 <b>Music</b></sub>
    </td>
    <td align="center" width="50%">
      <img width="100%" alt="Halo Island - Focus Interface" src="https://github.com/user-attachments/assets/54bf615d-fa3e-4c2d-a454-3e77fc4e0f6f">
      <br>
      <sub>🎯 <b>Focus</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img width="100%" alt="Halo Island - Controls Interface" src="https://github.com/user-attachments/assets/4666db45-57b3-4a16-b5ce-6e8062d29b3b">
      <br>
      <sub>🎛️ <b>Controls</b></sub>
    </td>
    <td align="center" width="50%">
      <img width="100%" alt="Halo Island - Compact Interface" src="https://github.com/user-attachments/assets/444566a0-390c-4445-bc85-460973a736bf">
      <br>
      <sub>🏝️ <b>Dynamic Island</b></sub>
    </td>
  </tr>
</table>

---

## ✨ Features

Everything you need, packed into one floating island.

| Feature | Description |
|---|---|
| 🎵 **Music** | Track title, artist, album artwork, playback progress, seeking and media controls. |
| 🎯 **Focus** | Built-in focus timer and daily goals to help you stay productive. |
| 🎛️ **Controls** | Quick-access volume and brightness sliders, plus shortcuts like Lock and Screenshot. |
| 📊 **PC Stats** | A quick overview of your computer's performance. |
| 🕒 **Time & Date** | Keep track of the current time and date. |
| ⚙️ **Settings** | Four panel sizes, customization options and Windows startup integration. |

---

## 📥 Download & Install

Getting started with Halo Island is simple.

1. Visit the **[Releases](../../releases)** page.
2. Download `halo-island.exe` from the latest release.
3. Move it into a folder where you want to keep it.
4. Double-click the executable to launch Halo Island.

**Requirements:** 64-bit Windows 10 or Windows 11.

### 🛡️ Windows Security Notice

Halo Island is currently not code-signed, so Windows SmartScreen may display a **"Windows protected your PC"** warning.

If you trust the download, click **More info → Run anyway**.

> 💡 **Start with Windows is enabled by default.** Halo Island automatically launches when you sign in to Windows. You can disable this anytime in Settings.

---

## 🖱️ How to Use

| Action | Result |
|---|---|
| Move your cursor to the top centre of your main screen | The island smoothly slides down. |
| Click the island | Expands the interface. |
| Scroll or use the bottom navigation icons | Switch between sections. |
| Click the date | Opens the Time & Date section. |
| Right-click the island | Quits Halo Island. |
| `Ctrl` + `Alt` + `Shift` + `D` | Removes software screen dimming. |

### 📁 Configuration

Your settings are stored locally in:

`%APPDATA%\HaloIsland`

---

## ⚠️ Known Limitations

Halo Island is still evolving. Here are some current limitations:

- 🎵 **Media Detection:** Music information comes from Windows. Some browsers expose limited or shared media-session information, which can occasionally cause incorrect track details or delayed updates.
- 🌗 **Brightness:** Some monitors don't support hardware brightness adjustment. In these cases, Halo Island uses a software dimming overlay instead.
- 🖥️ **Multi-Monitor Support:** Currently, Halo Island appears on the primary monitor only.

---

## 💖 Support the Project

Enjoying Halo Island? Here are a few ways you can help it grow!

- ⭐ **Star this repository** if you like the project. It helps more people discover Halo Island.
- 🐛 **Report bugs** through [GitHub Issues](../../issues).
- 💡 **Suggest features** and share ideas for future updates.
- 📢 **Spread the word** by sharing Halo Island with others.

Every star, suggestion and contribution is appreciated. Thanks for supporting Halo Island! 💜

---

## 🛠️ Build From Source

Want to build Halo Island yourself?

### Requirements

- [Rust](https://rustup.rs/)
- Visual Studio C++ Build Tools

### Build

Clone the repository and navigate to its directory, then run:

```bash
cargo build --release
```

Once compilation finishes, the executable will be available at:

```text
target\release\halo-island.exe
```

---

## 📄 License

Halo Island is licensed under the **GNU General Public License v3.0**.

See the [LICENSE](LICENSE) file for details.

---

## 💜 Credits

The idea behind Halo Island was inspired by the Dynamic Island experience in **[Lite Wallpaper](https://github.com/HM-dev3/lite-wallpaper)** by HM-dev3.

Special thanks to the developers and projects that inspire better desktop experiences.

---

<p align="center">
  🏝️ <b>Halo Island</b>
  <br>
  <i>A little island. A better desktop experience.</i>
  <br><br>
  ⭐ If you enjoy Halo Island, consider starring the repository!
</p>
