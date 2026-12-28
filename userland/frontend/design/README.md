# Design

What the menus were made from: the owner's mockups and the photos of the consoles. [`docs/DESIGN.md`](../docs/DESIGN.md) says where the menus differ from the mockups. How the menus really look is in [`approved-screens/`](../approved-screens).

| Folder | What it holds |
|---|---|
| `mockups/` | A picture of every mockup, 720x480 like the screen. Below, too |
| `source/` | The design itself, clickable: "Emulator Front End" on claude.ai, version 1798484225-cc03 of 2026-12-27, as Claude exports it |
| `photos/` | The photos of the consoles, in the public domain. `SOURCES.txt` says where each is from |
| `tiles/` | The consoles as they are in the design, 320x176 |

## Click through the design

In this folder:

```sh
python3 -I -m http.server --bind 127.0.0.1 --directory source
```

Then open <http://127.0.0.1:8000/Main.dc.html>, or another file that [`source/README.md`](source/README.md) lists. Opened straight from the folder, or on GitHub, they look empty: `Main.dc.html` holds every screen, the others only say at which one to start, and a script in `source/_runtime/` draws them. That script is Claude's, and React; Claude puts both in the export.

`source/` is what **Share › Export › ZIP** ("Entire project") makes. When the design changes on claude.ai, replace it with a new export, and `mockups/` and the version above too.

## From photo to console tile

Needs Python with Pillow. In this folder:

```sh
./cut.py /tmp/consoles                                       # cut out of the photo
./art.py /tmp/consoles                                       # reduced to a few tones and coloured
python3 ../src/draw/consoles/make.py /tmp/consoles/tiles     # the pictures that go into the menus
```

The last step replaces the pictures in `src/draw/consoles/`. `tiles/` came from slightly different copies of the photos, so what the scripts make differs from it a little.

## Mockups

### Games

| | | |
|---|---|---|
| <img src="mockups/Main.png" width="260" alt=""><br>1.1 Pick a console<br>`Main` | <img src="mockups/Console.png" width="260" alt=""><br>1.2 Pick a game<br>`Console` | <img src="mockups/ConsoleFilter.png" width="260" alt=""><br>1.3 Filter by letter<br>`ConsoleFilter` |
| <img src="mockups/Library.png" width="260" alt=""><br>1.4 Every PlayStation game<br>`Library` | <img src="mockups/Search.png" width="260" alt=""><br>1.5 Search by name<br>`Search` | <img src="mockups/Game.png" width="260" alt=""><br>2.1 Game that needs unpacking<br>`Game` |
| <img src="mockups/GameNoCover.png" width="260" alt=""><br>2.2 No cover art found<br>`GameNoCover` | <img src="mockups/Unpacking.png" width="260" alt=""><br>2.3 Unpacking<br>`Unpacking` | <img src="mockups/ReadyNotice.png" width="260" alt=""><br>2.4 Ready notice while browsing<br>`ReadyNotice` |
| <img src="mockups/MakeRoom.png" width="260" alt=""><br>2.5 Asking before clearing games<br>`MakeRoom` | <img src="mockups/Storage.png" width="260" alt=""><br>2.6 Storage<br>`Storage` | <img src="mockups/RemoveGame.png" width="260" alt=""><br>2.7 Removing a game<br>`RemoveGame` |
| <img src="mockups/ChooseRemove.png" width="260" alt=""><br>2.8 Choosing what to remove<br>`ChooseRemove` | <img src="mockups/PlaysAsIs.png" width="260" alt=""><br>2.9 Game that needs no unpacking<br>`PlaysAsIs` | <img src="mockups/CheckingCopy.png" width="260" alt=""><br>2.10 Checking a game<br>`CheckingCopy` |
| <img src="mockups/PickVersion.png" width="260" alt=""><br>3.1 Official releases<br>`PickVersion` | <img src="mockups/PickTranslation.png" width="260" alt=""><br>3.2 Fan translation as best match<br>`PickTranslation` | <img src="mockups/PickModified.png" width="260" alt=""><br>3.3 Hacks, cheats and fixes<br>`PickModified` |
| <img src="mockups/ReplaceVersion.png" width="260" alt=""><br>3.4 Warning before replacing a version<br>`ReplaceVersion` | <img src="mockups/PickDisc.png" width="260" alt=""><br>4.1 Choosing a disc<br>`PickDisc` | <img src="mockups/Discs.png" width="260" alt=""><br>4.2 Unpacking the next disc<br>`Discs` |
| <img src="mockups/RemoveDisc.png" width="260" alt=""><br>4.3 Removing a single disc<br>`RemoveDisc` | <img src="mockups/Emulator.png" width="260" alt=""><br>4.4 Emulator for one game<br>`Emulator` | <img src="mockups/EmulatorDefault.png" width="260" alt=""><br>4.5 Making an emulator the default<br>`EmulatorDefault` |
| <img src="mockups/ReadyGame.png" width="260" alt=""><br>5.1 Game that is ready<br>`ReadyGame` | <img src="mockups/Paused.png" width="260" alt=""><br>5.2 Pause menu<br>`Paused` | <img src="mockups/LoadState.png" width="260" alt=""><br>5.3 Loading a save state<br>`LoadState` |
| <img src="mockups/LoadStateOther.png" width="260" alt=""><br>5.4 A state on a disc that isn’t unpacked<br>`LoadStateOther` | <img src="mockups/Volume.png" width="260" alt=""><br>5.5 Volume while playing<br>`Volume` | <img src="mockups/LowBattery.png" width="260" alt=""><br>5.6 Battery at 5% while playing<br>`LowBattery` |
| <img src="mockups/Continue.png" width="260" alt=""><br>6.1 Game with saves<br>`Continue` | <img src="mockups/Saves.png" width="260" alt=""><br>6.2 Choosing a save<br>`Saves` | <img src="mockups/ContinueCleared.png" width="260" alt=""><br>6.3 Continue a cleared game<br>`ContinueCleared` |
| <img src="mockups/GamesLeaving.png" width="260" alt=""><br>6.4 Games that make room<br>`GamesLeaving` | <img src="mockups/ContinueNoRoom.png" width="260" alt=""><br>6.5 No room for the disc<br>`ContinueNoRoom` | <img src="mockups/MakingRoom.png" width="260" alt=""><br>6.6 Making room for it<br>`MakingRoom` |
| <img src="mockups/SaveNoPicture.png" width="260" alt=""><br>6.7 Save without a picture<br>`SaveNoPicture` | <img src="mockups/DeleteSave.png" width="260" alt=""><br>6.8 Deleting a save<br>`DeleteSave` |  |

### Settings, Wi-Fi, Bluetooth, problems and power

| | | |
|---|---|---|
| <img src="mockups/VersionSettings.png" width="260" alt=""><br>7.1 Settings<br>`VersionSettings` | <img src="mockups/SpaceSizes.png" width="260" alt=""><br>7.2 Choosing the space for unpacked games<br>`SpaceSizes` | <img src="mockups/LessSpace.png" width="260" alt=""><br>7.3 Less space for unpacked games<br>`LessSpace` |
| <img src="mockups/Languages.png" width="260" alt=""><br>7.4 Languages, from a game list or Settings<br>`Languages` | <img src="mockups/Clock.png" width="260" alt=""><br>7.5 Date and time<br>`Clock` | <img src="mockups/ClockByHand.png" width="260" alt=""><br>7.6 Setting the clock by hand<br>`ClockByHand` |
| <img src="mockups/TimeZone.png" width="260" alt=""><br>7.7 Time zone<br>`TimeZone` | <img src="mockups/Resting.png" width="260" alt=""><br>7.8 Resting<br>`Resting` | <img src="mockups/SystemInfo.png" width="260" alt=""><br>7.9 System information<br>`SystemInfo` |
| <img src="mockups/SystemInfoOther.png" width="260" alt=""><br>7.10 The same, on another handheld<br>`SystemInfoOther` | <img src="mockups/Wifi.png" width="260" alt=""><br>8.1 Choosing a network<br>`Wifi` | <img src="mockups/WifiPassword.png" width="260" alt=""><br>8.2 Typing the password<br>`WifiPassword` |
| <img src="mockups/WifiJoining.png" width="260" alt=""><br>8.3 Joining<br>`WifiJoining` | <img src="mockups/WifiWrong.png" width="260" alt=""><br>8.4 Wrong password<br>`WifiWrong` | <img src="mockups/WifiFailed.png" width="260" alt=""><br>8.5 Network that doesn’t answer<br>`WifiFailed` |
| <img src="mockups/WifiTour.png" width="260" alt=""><br>8.6 The whole flow, playing by itself<br>`WifiTour` | <img src="mockups/Bluetooth.png" width="260" alt=""><br>9.1 Finding a device<br>`Bluetooth` | <img src="mockups/BluetoothPairing.png" width="260" alt=""><br>9.2 Pairing<br>`BluetoothPairing` |
| <img src="mockups/BluetoothDevices.png" width="260" alt=""><br>9.3 Your devices<br>`BluetoothDevices` | <img src="mockups/BluetoothController.png" width="260" alt=""><br>9.4 A connected controller<br>`BluetoothController` | <img src="mockups/BluetoothFailed.png" width="260" alt=""><br>9.5 Device that doesn’t answer<br>`BluetoothFailed` |
| <img src="mockups/BluetoothLost.png" width="260" alt=""><br>9.6 Controller lost while playing<br>`BluetoothLost` | <img src="mockups/BluetoothVolume.png" width="260" alt=""><br>9.7 Volume on headphones<br>`BluetoothVolume` | <img src="mockups/NoGames.png" width="260" alt=""><br>10.1 No games yet<br>`NoGames` |
| <img src="mockups/ComputerHasGames.png" width="260" alt=""><br>10.2 A computer is using the games<br>`ComputerHasGames` | <img src="mockups/NoGamesDrive.png" width="260" alt=""><br>10.3 Games can’t be read<br>`NoGamesDrive` | <img src="mockups/DamagedArchive.png" width="260" alt=""><br>10.4 Damaged archive<br>`DamagedArchive` |
| <img src="mockups/NoRoom.png" width="260" alt=""><br>10.5 Not enough room<br>`NoRoom` | <img src="mockups/UnpackFailed.png" width="260" alt=""><br>10.6 Failure notice while browsing<br>`UnpackFailed` | <img src="mockups/NeedsFile.png" width="260" alt=""><br>10.7 Game that needs a BIOS file<br>`NeedsFile` |
| <img src="mockups/GameStopped.png" width="260" alt=""><br>10.8 Game that stopped by itself<br>`GameStopped` | <img src="mockups/PowerMenu.png" width="260" alt=""><br>11.1 Power button during a game<br>`PowerMenu` | <img src="mockups/PowerElsewhere.png" width="260" alt=""><br>11.2 Power button in the menus<br>`PowerElsewhere` |
| <img src="mockups/SwitchingOff.png" width="260" alt=""><br>11.3 Hibernating<br>`SwitchingOff` | <img src="mockups/BatteryEmpty.png" width="260" alt=""><br>11.4 Battery empty<br>`BatteryEmpty` |  |
