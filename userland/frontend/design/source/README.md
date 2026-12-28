# Emulator Front End — entire project

This project’s pages, files, and uploads as this browser tab had them at export.
Anything left out is listed below.

## Contents

### Games

- `Main.dc.html` — 1.1 Pick a console
- `Console.dc.html` — 1.2 Pick a game
- `ConsoleFilter.dc.html` — 1.3 Filter by letter
- `Library.dc.html` — 1.4 Every PlayStation game
- `Search.dc.html` — 1.5 Search by name
- `Game.dc.html` — 2.1 Game that needs unpacking
- `GameNoCover.dc.html` — 2.2 No cover art found
- `Unpacking.dc.html` — 2.3 Unpacking
- `ReadyNotice.dc.html` — 2.4 Ready notice while browsing
- `MakeRoom.dc.html` — 2.5 Asking before clearing games
- `Storage.dc.html` — 2.6 Storage
- `RemoveGame.dc.html` — 2.7 Removing a game
- `ChooseRemove.dc.html` — 2.8 Choosing what to remove
- `PlaysAsIs.dc.html` — 2.9 Game that needs no unpacking
- `CheckingCopy.dc.html` — 2.10 Checking a game
- `PickVersion.dc.html` — 3.1 Official releases
- `PickTranslation.dc.html` — 3.2 Fan translation as best match
- `PickModified.dc.html` — 3.3 Hacks, cheats and fixes
- `ReplaceVersion.dc.html` — 3.4 Warning before replacing a version
- `PickDisc.dc.html` — 4.1 Choosing a disc
- `Discs.dc.html` — 4.2 Unpacking the next disc
- `RemoveDisc.dc.html` — 4.3 Removing a single disc
- `Emulator.dc.html` — 4.4 Emulator for one game
- `EmulatorDefault.dc.html` — 4.5 Making an emulator the default
- `ReadyGame.dc.html` — 5.1 Game that is ready
- `Paused.dc.html` — 5.2 Pause menu
- `LoadState.dc.html` — 5.3 Loading a save state
- `LoadStateOther.dc.html` — 5.4 A state on a disc that isn’t unpacked
- `Volume.dc.html` — 5.5 Volume while playing
- `LowBattery.dc.html` — 5.6 Battery at 5% while playing
- `Continue.dc.html` — 6.1 Game with saves
- `Saves.dc.html` — 6.2 Choosing a save
- `ContinueCleared.dc.html` — 6.3 Continue a cleared game
- `GamesLeaving.dc.html` — 6.4 Games that make room
- `ContinueNoRoom.dc.html` — 6.5 No room for the disc
- `MakingRoom.dc.html` — 6.6 Making room for it
- `SaveNoPicture.dc.html` — 6.7 Save without a picture
- `DeleteSave.dc.html` — 6.8 Deleting a save

### Settings, Wi-Fi, Bluetooth, problems and power

- `VersionSettings.dc.html` — 7.1 Settings
- `SpaceSizes.dc.html` — 7.2 Choosing the space for unpacked games
- `LessSpace.dc.html` — 7.3 Less space for unpacked games
- `Languages.dc.html` — 7.4 Languages, from a game list or Settings
- `Clock.dc.html` — 7.5 Date and time
- `ClockByHand.dc.html` — 7.6 Setting the clock by hand
- `TimeZone.dc.html` — 7.7 Time zone
- `Resting.dc.html` — 7.8 Resting
- `SystemInfo.dc.html` — 7.9 System information
- `SystemInfoOther.dc.html` — 7.10 The same, on another handheld
- `Wifi.dc.html` — 8.1 Choosing a network
- `WifiPassword.dc.html` — 8.2 Typing the password
- `WifiJoining.dc.html` — 8.3 Joining
- `WifiWrong.dc.html` — 8.4 Wrong password
- `WifiFailed.dc.html` — 8.5 Network that doesn’t answer
- `WifiTour.dc.html` — 8.6 The whole flow, playing by itself
- `Bluetooth.dc.html` — 9.1 Finding a device
- `BluetoothPairing.dc.html` — 9.2 Pairing
- `BluetoothDevices.dc.html` — 9.3 Your devices
- `BluetoothController.dc.html` — 9.4 A connected controller
- `BluetoothFailed.dc.html` — 9.5 Device that doesn’t answer
- `BluetoothLost.dc.html` — 9.6 Controller lost while playing
- `BluetoothVolume.dc.html` — 9.7 Volume on headphones
- `NoGames.dc.html` — 10.1 No games yet
- `ComputerHasGames.dc.html` — 10.2 A computer is using the games
- `NoGamesDrive.dc.html` — 10.3 Games can’t be read
- `DamagedArchive.dc.html` — 10.4 Damaged archive
- `NoRoom.dc.html` — 10.5 Not enough room
- `UnpackFailed.dc.html` — 10.6 Failure notice while browsing
- `NeedsFile.dc.html` — 10.7 Game that needs a BIOS file
- `GameStopped.dc.html` — 10.8 Game that stopped by itself
- `PowerMenu.dc.html` — 11.1 Power button during a game
- `PowerElsewhere.dc.html` — 11.2 Power button in the menus
- `SwitchingOff.dc.html` — 11.3 Hibernating
- `BatteryEmpty.dc.html` — 11.4 Battery empty

### Other files

- `canvas.json` — the canvas: its pages, where each artboard sits, its notes and shapes
- `_runtime/` — what runs the pages in a browser; not part of the design

## Viewing

To view a page, start a local web server in this folder (for example `python3 -I -m http.server`), then open an artboard’s `.dc.html` file through it. Opening the file directly may not work, because some browsers block its scripts.

## Left out of this export

The export never includes hidden files (files whose names start with a dot) or
files the editor keeps for its own use.
