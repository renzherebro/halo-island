# 🏝️ Halo Island

### A little island. A better desktop experience.

**A smooth, modern Dynamic Island experience for Windows 10 & 11, built with Rust.**

Bring a little more life to your Windows desktop with Halo Island. Access your music, focus timer, system controls and PC information through one compact, beautifully animated interface.

Halo Island stays hidden at the top of your screen until you need it. Simply move your cursor to the top centre to reveal it, then click to expand.

> 🚧 **Early Test Version** — Halo Island is still under development. You may encounter bugs or unfinished features. Feedback and bug reports are always welcome!

---

## 📸 Screenshots

Take a closer look at Halo Island and its different interfaces.

<table>
  <tr>
    <td align="center" width="50%">
      <img width="100%" alt="Halo Island - Music Interface" src="https://github.com/user-attachments/assets/af8fa051-4335-4a0e-aeda-5c3ffe9153c4" />
      <br>
      <sub>🎵 <b>Music</b></sub>
    </td>
    <td align="center" width="50%">
      <img width="100%" alt="Halo Island - Focus Interface" src="https://github.com/user-attachments/assets/54bf615d-fa3e-4c2d-a454-3e77fc4e0f6f" />
      <br>
      <sub>🎯 <b>Focus</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img width="100%" alt="Halo Island - Controls Interface" src="https://github.com/user-attachments/assets/4666db45-57b3-4a16-b5ce-6e8062d29b3b" />
      <br>
      <sub>🎛️ <b>Controls</b></sub>
    </td>
    <td align="center" width="50%">
      <img width="100%" alt="Halo Island - Dynamic Island Preview" src="https://github.com/user-attachments/assets/444566a0-390c-4445-bc85-460973a736bf" />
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
| ⚙️ **Settings** | Four panel sizes, customisation options and Windows startup integration. |

---

## 📥 Download & Install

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

## 💜 Credits

The idea behind Halo Island was inspired by the Dynamic Island experience in **[Lite Wallpaper](https://github.com/HM-dev3/lite-wallpaper)** by HM-dev3.

Special thanks to the developers and projects that inspire better desktop experiences.

---

<p align="center">
  🏝️ <b>Halo Island</b><br>
  <i>A little island. A better desktop experience.</i><br><br>
  ⭐ If you enjoy Halo Island, consider starring the repository!
</p>
