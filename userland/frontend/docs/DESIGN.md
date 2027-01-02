# Where the menus differ from the design

The menus follow the mockups in the owner's design "Emulator Front End" on claude.ai, of which [`design/`](../design/README.md) has a copy. They were last compared with its
version 1798403077-8327, of 2026-12-27, all 72 mockups. This page holds what still differs, and why. The copy
in `design/` is newer, 1798484225-cc03 with 73 mockups, and was not compared yet.
"Share games over USB" (`ShareUsb`, `UsbFat`), the first start with a new card and "No games yet" (`NoGames`, `NoGamesFat`) follow a newer one
still, 1798876858-b275, which has yet to be exported to `design/`.

When the design or the menus change: compare them, bring the menus up to date or add the difference here, and change the
version above, all in the commit that changes the menus.

## Not built

- **Switching off when the battery is empty** (`BatteryEmpty`). The mockup shows 1 %: the handheld has saved the game and
  switches itself off. Ours only shows the battery in a game from 5 % on, and then runs out; only the cartridge's own
  memory has been written by then. How well the level can be trusted that low was never measured, and one wrong reading
  would switch the handheld off.

## Different on purpose

| Where | In the design | In the menus | Why |
|---|---|---|---|
| Everywhere | The computer's own font | Noto Sans | Its licence lets us include it. Its letters are a little wider, so some lines break elsewhere |
| Tags of versions, Wi-Fi passwords | A font with letters of one width | Noto Sans | It would take another font file |
| Versions | Releases, Translations, Modified | also Problems | Bad and outdated copies need a place once they are shown |
| Time zones | One short list | A region, then a city | The owner wanted all of them, 418 |
| Date and time in the settings | "December 24 at 2:30 PM" | "December 24, 2:30 PM" | Like the dates of the saves |
| System information | Linux "7.4.0" | "7.4.0-rg34xxsp" | What the kernel says of itself |
| Power menu | Also Sleep | Hibernate and Shut down | The handheld starts so fast that hibernating does as well. Closing the lid and leaving it alone still sleep |
| After hibernating | A game goes on as it was left | It waits in its pause menu | The owner wants to choose when it goes on |
| Resting screen | Dark | Also with less light | It saves battery |
| Home screen | Also pictures of a Nintendo DS and an arcade machine | Left out | There are no emulators for them |

## Different because of how it works

- The program of a game does not know what is being unpacked. So a paused game that rests does not show it, and the saves in
  the pause menu say that a disc "isn't unpacked" also while it is being unpacked.
- The picture of a save appears at once, not over a moment.

## Which screen is which mockup

The mockups are in `design/source/`, a file for each; ours are the numbers in `approved-screens/`. Where there is none, only the text was looked up in the code.

| Mockup | Ours |
|---|---|
| FirstDrive, FirstDriveMaking, FirstDriveFailed | 230, 233, 234 |
| FirstDriveFat | 232 |
| Main, NoGames, NoGamesFat | 73, 235, 91 |
| Console, Library, ConsoleFilter, Languages, Search | 85, 84, 13, 82, 08 |
| Game, GameNoCover, ReadyGame, Continue, Unpacking, Discs | 14, 40, 16, 39, 15, 43 |
| GameStopped, DamagedArchive | 107, 62 |
| PickVersion, PickTranslation, ReplaceVersion | 22, 26, 28 |
| Emulator, EmulatorDefault, PickDisc | 30, 31, 42 |
| MakeRoom, ChooseRemove, GamesLeaving | 50, 51, 52 |
| Storage, RemoveGame, RemoveDisc, SpaceSizes, LessSpace | 70, 71, 46, 86, 88 |
| Saves, ContinueCleared, DeleteSave | 219, 219, 213 (in the pause menu) |
| Paused, LoadState, LoadStateOther | 210, 211, 218 |
| ReadyNotice, UnpackFailed | 209, 61 |
| VersionSettings, Clock, ClockByHand, TimeZone | 05, 173, 176, 174 |
| ShareUsb | 04, the row only |
| SystemInfo, SystemInfoOther | 178 |
| PowerMenu, PowerElsewhere, SwitchingOff | 116, 110, 120 |
| Resting, LowBattery, Volume | 132, 102, 179 |
| Wifi, WifiPassword, WifiJoining, WifiWrong, WifiFailed | 152, 153, 155, 157, 162 |
| Bluetooth, BluetoothDevices, BluetoothController | 184, 190, 191 |
| BluetoothPairing, BluetoothFailed, BluetoothLost | 185, 195, 198 |
| WifiTour | The Wi-Fi screens above, one after the other |
| No picture | BluetoothVolume, CheckingCopy, ComputerHasGames, ContinueNoRoom, MakingRoom, NeedsFile, NoGamesDrive, NoRoom, PickModified, PlaysAsIs, SaveNoPicture |
