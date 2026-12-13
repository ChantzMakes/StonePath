# Installing StonePath

StonePath runs on Windows 10 and 11 (64-bit). macOS and Linux versions are coming; the
steps for them are below, ready for when they appear on the release page. After you
install StonePath once, it keeps itself up to date.

**Download it from the [latest release](https://github.com/ChantzMakes/StonePath/releases/latest).**
Under **Assets**, pick the file for your computer:

| Your computer | Download |
|---|---|
| Windows | `StonePath_…_x64-setup.exe` |
| Mac with Apple silicon (M1, M2, M3, M4…) | `StonePath_…_aarch64.dmg` (coming) |
| Mac with an Intel processor | `StonePath_…_x64.dmg` (coming) |
| Linux | `StonePath_…_amd64.AppImage` or `StonePath_…_amd64.deb` (coming) |

Not sure which Mac you have? Open the Apple menu ▸ **About This Mac**. "Chip: Apple M…"
means Apple silicon; "Processor: Intel…" means Intel.

> **Why does my computer warn me?** StonePath isn't signed with a paid Microsoft or
> Apple developer certificate yet, so Windows and macOS don't know who made it and ask
> you to confirm the first time. The steps below are the normal way past that warning.
> Only download StonePath from the GitHub page above.

## Windows

1. Open the downloaded `StonePath_…_x64-setup.exe`.
2. If a blue box says **"Windows protected your PC"**, click **More info**, then
   **Run anyway**.
3. Click through the installer. It installs just for you, so it doesn't ask for an
   administrator password.
4. Start StonePath from the Start menu.

## macOS

1. Open the downloaded `.dmg` and drag **StonePath** onto the **Applications** folder.
2. Open StonePath from Applications. macOS says it **"could not verify"** StonePath;
   click **Done** (not Move to Trash).
3. Open **System Settings ▸ Privacy & Security**, scroll down to the message about
   StonePath, and click **Open Anyway**. Enter your Mac password if asked.
4. Click **Open** in the box that follows. macOS remembers this; StonePath opens
   normally from now on.

## Linux

**AppImage** (works on most distributions, and updates itself):

1. Right-click the downloaded `.AppImage` ▸ **Properties ▸ Permissions** and tick
   **Allow executing file as program**. (In a terminal: `chmod +x StonePath_*.AppImage`.)
2. Double-click it to start StonePath.
3. If nothing happens on Ubuntu 22.04 or later, install FUSE once:
   `sudo apt install libfuse2` (Ubuntu 24.04: `sudo apt install libfuse2t64`).

**.deb** (Debian, Ubuntu, Mint): open it with your software installer, or run
`sudo apt install ./StonePath_*.deb`. StonePath tells you when a new version is out; if
**Install and restart** doesn't work with the `.deb`, download the new `.deb` from the
latest release and install it the same way.

## Updates

StonePath checks for a new version each time it starts (you can turn that off in the
update dialog). When there is one, **Update available** appears at the top of the window.
Click it to see what's new, then **Install and restart**. StonePath asks you to save
first if you have unsaved changes. To check by hand: **File ▸ Check for updates…**

Updates are signed: StonePath only installs an update that was signed by its own release
key, and refuses anything else.

## Something went wrong?

Open an issue at [github.com/ChantzMakes/StonePath/issues](https://github.com/ChantzMakes/StonePath/issues)
with what you clicked, what you saw, and your operating system.
