<div align="center">

<img src="assets/icons/icon.png" alt="" width="128">

# Tachy

**Clipboard history for text, images and files.**

</div>

[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Colony app](https://img.shields.io/badge/Colony-Utilities-purple)](https://github.com/Project-Colony/Colony)
[![Platforms](https://img.shields.io/badge/platforms-linux%20%7C%20windows%20%7C%20macOS-lightgrey)](#installation)

Tachy keeps the text, images and files you copy on a Wayland desktop. `tachy`
shows them as a hand of cards at the bottom of the screen, over the other
windows. One key puts a card back on the clipboard. Copies that a password
manager marks as secret are not read.

> **Status:** 0.1.0 is the first release. At each change, the tests draw every state
> of the window without a screen, on Linux and Windows. On macOS they run after each
> merge. On Linux they also run the program on a small Wayland desktop made for the
> tests: it copies, opens the hand, presses keys, clicks beside it and reads what comes
> back on the clipboard. Hyprland, systemd, logind and the notifications are simulated
> there. One more test does a complete trip on a real Sway without a screen. The
> service has run in a real Hyprland session since 23 December 2026. There is no
> report yet from niri, KDE Plasma or COSMIC, from a screen with fractional scaling, or
> of tesseract, Photogenic and Tetrapod started by Tachy (scripts play them in the
> tests). An [issue](https://github.com/Project-Colony/Tachy/issues) with what you see
> there helps.

![Five cards at the bottom of the screen: a text, a raised picture, a link, a colour and three files](assets/screenshots/hand.png)

The pictures on this page were drawn by the tests, with an invented desktop
behind the hand.

## Why Tachy

On a wlroots desktop, a clipboard history is often
[cliphist](https://github.com/sentriz/cliphist) with a menu such as rofi or
fuzzel, where each copy is a line of text.

- A card shows what was copied: the picture itself, the colour, the site of a
  link, the names of the files.
- When the last copy has no card, a dashed outline takes the first place and
  says why: marked secret, too large, made during a pause, made by a program of
  your list, sent too late by its program, taken back by it, or Tachy itself was
  stopped.
- The history has a limit of age, number and size. A pinned card is outside all
  of them, in a file of its own that a backup can keep.

## What it does

`tachy` opens the hand and the same command closes it. A click beside it closes
it too.

| Key | What it does |
|---|---|
| Letters | search, without case or accents. What is found is marked on the cards |
| `/image`, `/link`, `/file`, `/colour`, `/pinned` | show one kind of card, alone or with other words. The French words work too: `/lien`, `/fichier`, `/couleur`, `/épinglée` |
| Left, Right, wheel | raise the next card; Page Up and Page Down move by five. The pinned cards are on the left of the last copy |
| Home, End | the last copy, the oldest one |
| Enter | put the raised card on the clipboard and close |
| Shift+Enter | the same, then paste it in the window below (Hyprland only) |
| Ctrl+Enter | copy the text without its formatting. Ctrl+Shift+Enter pastes it that way |
| Shift+Left, Shift+Right | select the raised card and the next one, to take them together. Going back takes them out |
| Ctrl+Space, Ctrl+click | select one card, or take it out of the selection |
| Ctrl+J | separate the selected texts differently |
| Ctrl+N | paste the next card of the pile |
| 1 to 9 | take that card. The place of the key counts, so an AZERTY keyboard needs no Shift |
| Alt+1 to Alt+9 | the same during a search |
| Ctrl+F | write the next key in the search, even a digit |
| Up, Down | bring the raised card closer, put it back. A right click does both |
| Ctrl+E | edit a text |
| Ctrl+S | save the card as a file |
| Ctrl+O | open the link, or the page that the copy comes from |
| Ctrl+T | make a card of the text in a picture (needs tesseract) |
| Ctrl+A | annotate a picture in Photogenic |
| Ctrl+D | send to another device with Tetrapod |
| Ctrl+R | show copied files in the file manager |
| Ctrl+P | pin the raised card or the selected ones, or unpin them |
| Ctrl+Shift+Left, Ctrl+Shift+Right | move a pinned card among the others |
| F2 | name the raised card. Seen from close, a card has buttons for its name and its place |
| Shift+Delete | delete the raised card or the selected ones; a pinned card asks for the keys twice |
| Ctrl+Z | bring back what was deleted last, for 10 seconds |
| Ctrl+H | erase the last minutes for good |
| Ctrl+, | open Preferences, as a click on the program's name does |
| Escape | put the card back, then end the search, then clear the selection, then close |

On Hyprland, "Enter pastes" in the Shortcuts category of Preferences swaps Enter
and Shift+Enter. A digit and a click then paste too. The lines of the hand name
the new keys.

The hand opens on the second card, because the first one is what a paste gives
already. It needs the `wlr-layer-shell` protocol to stand over the windows.
Without it, the hand is an ordinary window.

The search looks at the texts, the names of the files, the words of a link, the
address of the page a copy comes from, the name of the program and the name that
you gave to a card. All the words
have to be there, in any order. The first Escape brings all the cards back around
the one that was found, so that you see what you copied before and after it.

### A card from close

![A text seen from close, with its actions under it](assets/screenshots/close-text.png)

Up makes the raised card grow to 70 % of the height of the screen. Left and Right
then go from one card to the next.

- A text is shown whole and scrolls with the wheel, Page Up, Page Down, Home and
  End. It opens where the searched word is.
- A picture is shown whole, or at one pixel for one. The wheel zooms, the pointer
  drags. Ctrl with +, - and 0 does the same. Ctrl with the arrows moves it.
- Files are listed with their size. Those that are gone are crossed out.
- A colour is written in five ways: hexadecimal, `rgb()`, `hsl()`, `oklch()` and
  `Color::from_rgb8` of iced.
- The page that a browser gave with the copy is named under it.

Small changes make a new card on the clipboard and leave the first one as it
is: a text on one line, without blanks at its ends, or quoted for a shell, a link
without its tracking parameters (a fixed list, such as `utm_source` and
`fbclid`), a colour in another notation. Editing does the same: Ctrl+Enter makes
the card. Escape asks once before it drops what you wrote. The wheel or a
click on another card never drops it. A click beside the hand asks nothing and
makes the card. Undo and redo are there. A text over 1 MB
can be read and not edited.

Saving writes in a `Tachy` folder of your pictures or your documents. It never writes
over a file that exists.

### Several cards at once

![Three selected cards, numbered in the order in which they were chosen](assets/screenshots/lifted.png)

Selected cards stand out and carry the order in which you chose them. A search
hides some of them and keeps them selected. Enter then takes them all:

- Texts, links and colours become one text, which has a card of its own. Ctrl+J
  changes what stands between them: a new line, a space, a comma or a tab. Tachy
  remembers the choice. The fifth choice keeps them apart and makes a pile.
- Lists of files become one list. Files that are gone are counted and left out.
- Anything else, two pictures for example, becomes a pile. The first card goes on the
  clipboard and the others wait. If a pile is open already, they all join it.

While a card outside the selection is seen from close, its buttons and their keys act
on that card alone.

### A pile, to paste one by one

![The tab of a pile: three cards are left and the next one is shown](assets/screenshots/pile.png)

`tachy collect` opens a pile and every copy joins it, in order, a text copied twice
included. `tachy next` pastes the next one in the window that has the keyboard. It
is made for a form with several fields: copy five times, then paste five times.
Preferences show the lines that bind both commands to Super+Ctrl+B and
Super+Ctrl+N. Without them, Ctrl+N in the hand pastes the next card.
`tachy next --plain` leaves the formatting out. So does a pile made with
Ctrl+Enter.

When you press `next` several times in a row, each card waits until the window has
read the one before, for 4 seconds at most.

A tab at the bottom of the screen shows the next card, the keys that paste it and how
many are left. It takes neither the keyboard nor clicks. It also counts the copies that could not join the
pile, such as a secret. The tab needs `wlr-layer-shell`, as the hand does.

If the window closes before the card is there, the pile does not move on. `tachy
back` goes one step back, after the last card too. The pile ends when it is empty,
after 5 minutes without use, when the session is locked or with `tachy collect
--stop`. The last card stays on the clipboard. Tachy pastes by itself on Hyprland
only; elsewhere `next` puts the card on the clipboard and you paste it.

### With other programs

These actions are buttons on a card seen from close and keys everywhere else.

- The text of a picture: [tesseract](https://github.com/tesseract-ocr/tesseract)
  reads it with the languages you have installed, five at most, yours first. It has
  20 seconds and a low priority. Escape stops it. The result is a new card. When
  tesseract is missing, Tachy shows the command that installs it on Arch, Debian,
  Ubuntu or Fedora.
- Annotate: the picture opens in
  [Photogenic](https://github.com/Project-Colony/Photogenic). What you make of it
  comes back as an ordinary copy.
- Send: [Tetrapod](https://github.com/Project-Colony/Tetrapod) opens with the files of
  the card. A text or a picture is written in a file first, in the folder of the
  session.
- Show in its folder: the file manager of the desktop opens with the copied files
  selected.

Photogenic and Tetrapod are found in `PATH` or where Colony installs them. Their
buttons are not there without them.

### Pinned cards

![Five pinned cards, folded into their edges on the left of the last copy](assets/screenshots/pinned.png)

A pinned card has no limit of age. Pinned cards stand on the left of the last
copy and show only their edges, with their number, so that the hand still opens on
what you copied last. They fan out when you reach them with Left, click on them or
search. Their order is yours. The digits always take the last copies.

F2 gives a name to any card, pinned or not. When you type words of a name, that
card rises before the others that are found.

### Deleting and forgetting

Shift+Delete hides a card at once. Ctrl+Z brings it back for 10 seconds, on the
clipboard too if it was there; then it is erased from the file. Closing the hand
does not shorten this. A daemon that starts and a lock of the
session erase what was waiting.

![The line of Ctrl+H: the three cards of the last hour have a red edge](assets/screenshots/forget.png)

Ctrl+H erases what was copied, or taken from the hand, in the last 5 minutes, 15
minutes or hour, or everything. The cards that would go are marked and counted
first. There is no undo. A copy that is still arriving goes too. So do the
cards that Ctrl+Z could bring back. The clipboard is emptied when its copy is of that
time. Pinned cards stay unless you answer otherwise. When the service is stopped
nobody knows how old the copy on the clipboard is, so it stays there and Tachy
says so. A second clipboard history that runs beside Tachy keeps its own copies.

### First launch

On the first launch three cards come before the history. The first one starts the
service, the second one copies the line that binds a key, for Hyprland, Sway or
niri. Tachy proposes Super+Shift+V and never changes the configuration of the
desktop itself. If a press on Super alone opens a launcher on your desktop, write the
line the way your other Super shortcuts are written. Otherwise the launcher can open
over the hand when you release Super. A line in the window mentions the shortcut until
you have copied it, or until `tachy toggle` has opened the hand once.

![The first launch: start the service, copy the line of the shortcut, read about passwords](assets/screenshots/first-launch.png)

If the service is stopped when you take a card, Tachy starts it first.

### Following the clipboard

`tachy daemon` follows the clipboard on Wayland desktops that have the
`ext-data-control` or `wlr-data-control` protocol. Hyprland, Sway, niri, KDE
Plasma and COSMIC list one of them; GNOME has neither and Tachy says so there.
Preferences can start it with the session through a systemd user service. A
desktop that does not reach `graphical-session.target`, such as Hyprland without
uwsm, needs a line in its own configuration instead. Preferences show it.

- On Hyprland a card names the window that had the keyboard when you copied. That
  is a guess, so the card says "probably from". A picture offered under a single
  type, as `wl-copy` does for a screenshot, names no program: the window behind
  did not make it.
- The same content copied twice is one card, moved to the front.
- The formatting of a text (`text/html` and `text/rtf`) is kept beside it, up to 1 MB
  each. It is given back with the text. A small letter near the number of the card says so.
  Tachy never draws the HTML.
- A copy that carries `x-kde-passwordManagerHint` is not read at all. KeePassXC
  sets this mark. So do the private windows of Firefox. A program that does
  not mark its secrets cannot be told from another one: its copies are kept.
- A picture or a list of files stays on the clipboard after its program has
  closed, because Tachy offers it again. It does not after a secret.
- A text comes back only when Tachy sees that the program behind it has closed,
  within two seconds. This needs Hyprland, which tells the window that had the
  keyboard. If that program still runs, or had closed while the copy was still
  there, the text was taken away on purpose, as password managers do. On other
  desktops a text never comes back by itself. Its card is in the history.
- Some programs, Bitwarden for one, clear the clipboard by copying an empty text.
  If the copy before it was one line shorter than 1 KB, less than 5 minutes old,
  neither pinned nor taken from the hand, Tachy hides its card and erases it 10
  seconds later. Until then a dashed outline counts the seconds in its first
  place and a button keeps the card.
- A copy that was left out, or whose card you deleted, is still on the clipboard.
  Tachy remembers that until the next copy, so that it does not record it when
  the service starts again.
- Programs can be put on a list, in Preferences, among those that have a window
  open and the password managers found on the computer (KeePassXC, Bitwarden,
  Lilypad). While a window of theirs has the keyboard, nothing of a copy is read.
  This needs Hyprland. It follows the window, so it does not replace the mark
  that a program sets on its secrets. A service that has no
  `HYPRLAND_INSTANCE_SIGNATURE`, or an old one, finds Hyprland by the display. If
  Hyprland cannot be reached or does not answer, no copy is read as long as a
  program is on the list. Preferences say so.
- By default the history keeps 200 cards for one day, 20 MB each and 200 MB in
  all. Texts, pictures and lists of files can each have their own duration.
  Pinned cards are outside these limits and have their own: 100 cards or
  500 MB.
- When the disk is full, or refuses for another reason, new cards stay in memory
  (`$XDG_RUNTIME_DIR/tachy`) and go to the disk as soon as it takes them. They are
  lost if the session ends before that.
- The history can stay in memory only, in `$XDG_RUNTIME_DIR/tachy`. It is lost
  when the session ends, or at shutdown for a user who lingers. Pinned cards stay
  on the disk. A change of mode copies the cards, checks them, then erases the old
  file. If Tachy is stopped halfway, the next start keeps the whole file and
  finishes erasing the other one.
- When the session is locked the hand closes and nothing is pasted. Preferences
  can also have the history cleared then.
- A damaged database is renamed. The cards that can still be read go into a
  new one.

### Command line

| Command | What it does |
|---|---|
| `tachy`, `tachy toggle` | open the hand, or close it |
| `tachy daemon` | follow the clipboard until the session ends |
| `tachy pause`, `tachy pause 10m` | stop recording, until `resume` or for a time (`30s`, `10m`, `2h`, `1d`). A pause outlives a restart |
| `tachy skip` | leave the next copy out and no other. An empty copy counts too: some programs make one to clear the clipboard |
| `tachy resume` | record again |
| `tachy status` | what is followed, what became of the last copy, the space used, how long the last 20 openings took |
| `tachy list` | the cards with their number, age, size, kind and program. What they hold is left out unless you add `--content` |
| `tachy show ID` | write what a card holds, byte for byte; a terminal gets a text without its control characters |
| `tachy take ID` | put a card on the clipboard. `--plain` leaves the formatting of the text out |
| `tachy collect`, `tachy collect --stop` | open a pile that every copy joins, or end it |
| `tachy next`, `tachy next --plain` | paste the next card of the pile, with or without its formatting |
| `tachy back` | go one step back in the pile |
| `tachy clear` | delete everything but the pinned cards. The clipboard keeps its copy if another program made it |
| `tachy forget 15m` | erase what was copied in that time. The clipboard is emptied if its copy is of that time. `--pins` takes the pinned cards of that time too. Without the daemon the clipboard stays as it is and the answer says so |

`pause`, `skip`, `resume` and `forget` also answer with a notification when you add
`--notify`, for a shortcut that has no terminal. `collect`, `next` and `back` do it only
when they fail, since the tab shows the rest. Preferences show the lines that
bind Super+Ctrl+V to `skip` and Super+Alt+V to `pause 10m`.

`status` and `list` write JSON with `--json`. `status` exits with code 1 when
nothing follows the clipboard.

Preferences also have the Colony themes and accent colours, text size, high
contrast, a dyslexia-friendly font, reduced motion and the interface language
(English, French or the system's).

`tachy --version` and `--help` print and exit. A wrong argument exits with code
2, a command that fails with code 1. `tachy daemon` exits with code 3 when a new
start would change nothing: another one runs already, or the desktop has no
protocol for it.

Limits:

- The processor draws the hand, not the graphics card. On a screen of 2560 by 1440
  each picture of a movement took about 30 ms on the computer of the tests. A
  larger screen needs more.
- On Windows and macOS the program starts and says that it does not follow the
  clipboard there yet.
- Of the formatting, only HTML and RTF are kept. The own types of an office program
  are not, so a range of cells comes back as a table and not as a formula.
- Texts that are joined lose their formatting.
- A text goes to Tetrapod as a `.txt` file.
- The search reads texts to their end up to 20 MB of long texts in all, the last
  copied first. After that it reads the first 100 000 bytes of each one. When it
  finds nothing and left something out, it says so.
- A deleted card can be brought back for 10 seconds and not after that.

## Installation

### Via Colony (recommended)

Install [Colony](https://github.com/Project-Colony/Colony), open the **Utilities**
category and install Tachy. Colony checks the signature before it installs, then brings
the updates.

### Direct download

Take the file for your system from the
[latest release](https://github.com/Project-Colony/Tachy/releases/latest). Each one
comes with a `.sig`, a `.meta` and a `.meta.sig`.

| System | File |
|---|---|
| Linux (x86_64) | `tachy-linux` |
| Windows (x86_64) | `tachy-windows.exe` |
| macOS (Apple Silicon) | `tachy-macos` |
| macOS (Intel) | `tachy-macos-x86` |

There is no installer. The file for Linux needs glibc 2.39 or newer, as in Ubuntu 24.04
and Debian 13. It also needs libxkbcommon. Put it where it will stay before you start the
service, which keeps its path. The clipboard is followed on Linux only for now.

The files are not signed by Apple or Microsoft, so both systems warn at the first start.

- Linux: `chmod +x tachy-linux && ./tachy-linux`
- macOS: `chmod +x tachy-macos`, then `xattr -d com.apple.quarantine tachy-macos` and
  `./tachy-macos`. Without the second command, macOS 15 blocks the first start until you
  allow it in **System Settings > Privacy & Security > Open Anyway**.
- Windows: if SmartScreen shows "Windows protected your PC", click **More info > Run
  anyway**.

### Build from source

```bash
git clone https://github.com/Project-Colony/Tachy
cd Tachy
cargo build --release
```

Requires Rust 1.100 or newer. The binary is `target/release/tachy`
(`tachy.exe` on Windows).

You also need a C compiler, which builds the SQLite inside the program. On
Linux you need the development files of libxkbcommon too (`libxkbcommon-dev` on Debian and
Ubuntu, `libxkbcommon` on Arch). Wayland, X11 and the graphics drivers are loaded
when the program starts.

Before you open a pull request, run what CI runs:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

`tests/sway.sh target/debug/tachy` does a complete trip on a Sway without a
screen, in a folder of its own. It needs sway, wl-clipboard, wtype, grim and jq.

The tests draw every state of the hand without a display. To look at them, give
the name of an existing folder:

```bash
TACHY_PICTURES=/tmp/pictures cargo test --locked
```

The rest is in the
[contributing guide](https://github.com/Project-Colony/.github/blob/main/CONTRIBUTING.md)
that every Project Colony repository shares.

## Code signing policy

Every asset of a release is signed by the Project Colony organisation in CI, never on
a developer machine. It comes with three more files:

| File | What it is |
|---|---|
| `<asset>.sig` | an ed25519 signature over the asset, made with the organisation's release key |
| `<asset>.meta` | three lines binding the asset to its file name, its sha256 and the release version |
| `<asset>.meta.sig` | an ed25519 signature over the `.meta` |

The private key is an organisation secret, used only by the shared
[sign-and-publish workflow](https://github.com/Project-Colony/Project-Colony-Resources/blob/main/.github/workflows/sign-and-publish.yml)
in a job that builds nothing; the jobs that compile Tachy never see it.
Colony checks all three files before it installs or updates Tachy. It
refuses a release older than the one installed. To check a download yourself
with OpenSSL 3 (the same commands work for every asset):

```bash
cat > colony-release.pub <<'EOF'
-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEARNjg3Nn8H6/aBg1unwGjkUTcrdTxERNefVaqU8cFu0s=
-----END PUBLIC KEY-----
EOF
a=tachy-linux
openssl pkeyutl -verify -pubin -inkey colony-release.pub -rawin -in "$a" -sigfile "$a.sig"
openssl pkeyutl -verify -pubin -inkey colony-release.pub -rawin -in "$a.meta" -sigfile "$a.meta.sig"
cat "$a.meta"     # version=<tag>, asset=<file name>, sha256=<digest>
sha256sum "$a"    # the digest must equal the sha256 line
```

How releases are built, signed and published:
[design/releases.md](https://github.com/Project-Colony/Project-Colony-Resources/blob/main/design/releases.md#5-signing).

## Privacy

Tachy sends no telemetry, no analytics and no crash reports. It has no
network code and connects to no server. Ctrl+O gives an address to `xdg-open` and
your browser does the rest. Ctrl+D gives files to Tetrapod, which sends them to the
device that you choose there.

| Data | Stored or sent | Where and why |
|---|---|---|
| What you copy | stored on this computer | `history/history.db` in the data folder, until it passes the limits or you delete it. With "in memory only": `$XDG_RUNTIME_DIR/tachy/history.db`, until the session ends |
| The formatting of a text | stored on this computer | with the card. The HTML of a web page can hold things that the page does not show |
| Pinned cards | stored on this computer | `pins.db` in the data folder, until you delete them. The names that you give to cards are stored with them |
| The program that had the keyboard when you copied | stored on this computer | with the card, on Hyprland only: its name and the class of its window, never its title |
| The page of a browser | stored on this computer | with the card, when the browser gives it: its full address and the words of a copied link. The card shows it from close. Your browser opens it when you press Ctrl+O |
| Your preferences | stored on this computer | `preferences/preferences.json` in the config folder, written when you change one and read at launch |
| A pause, whether you know the shortcuts and the selection of several cards, how long the last 20 openings took | stored on this computer | small files named `paused`, `shortcut`, `next-shortcut`, `several` and `openings` in the data folder |
| Why the present copy must not be read | stored in memory | `$XDG_RUNTIME_DIR/tachy/left-out`, until the next copy: one word such as `"skipped"` |
| A pile | stored in memory | `$XDG_RUNTIME_DIR/tachy/pile`, until it ends: the numbers of its cards |
| A text or a picture that you send with Tetrapod | stored in memory | a file in `$XDG_RUNTIME_DIR/tachy/outbox` that only you can read. It is removed when Tetrapod ends, or after an hour when Tetrapod was running already (by the daemon, or by the next hand that closes when no daemon runs), or when you clear or forget cards |
| A card that you save | stored on this computer | in the `Tachy` folder of your pictures or documents, until you delete it |
| The service | stored on this computer | `~/.config/systemd/user/tachy.service`, written when you start it from Tachy and removed when you turn it off |
| Logs | stored on this computer | `tachy.log` and `daemon.log` in the data folder: the version, then warnings and errors. What you copy is never written there. Each launch starts its file over |

| Platform | Config folder | Data folder |
|---|---|---|
| Linux | `~/.config/Colony/Tachy/` | `~/.local/share/Colony/Tachy/` |
| Windows | `%LOCALAPPDATA%\Colony\Tachy\` | the same |
| macOS | `~/Library/Application Support/Colony/Tachy/` | the same |

The databases are not encrypted. Other users of the computer cannot read them;
a program that runs under your account can. Deleted cards are overwritten in the
file, but a file system that never writes in place, such as btrfs, can keep the
old blocks until it needs the room. A snapshot keeps them until it is deleted.
Memory can go to the swap, which is on the disk unless it is zram. A damaged history file stays beside the new
one for as long as the cards in it would have, or until you clear the history; a
damaged file of pinned cards stays until you delete it. The `history` folder has a `CACHEDIR.TAG`, so
that backup programs that know it, restic with `--exclude-caches` for one, leave
the history out.

The About category of Preferences shows both paths. Delete the preferences file
to go back to the defaults.

This program will not transfer any information to other networked systems
unless specifically requested by the user or the person installing or operating
it.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
