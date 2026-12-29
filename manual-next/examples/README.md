# Examples

Small whole pages to copy from. A test compiles them with every change. Their colors, fonts and pictures are those of [app.loom](../app.loom), so compile them [with it](../reference/language/files.md#compile-and-look). The first line, `// converted`, has to stay. Four of them have several components, so name the page: `--component PhotoPage` for the menu, `SearchPage` for the search, `SettingsPage` for the settings and `SharedMedia` for the tabs.

| Page | Shows |
| --- | --- |
| [settings.loom](settings.loom) | Sections and rows as components, a control that the app decides about, one that needs another |
| [search.loom](search.loom) | A field that filters a list, a row with its own look under the pointer, a page with no results |
| [form.loom](form.loom) | Fields with a limit, a question to the app, what happens when it fails, a button that waits |
| [undo.loom](undo.loom) | A row that leaves, five seconds to bring it back, and only then an event to the app. If the page closes in between, the app isn't told, and the row stays. |
| [menu.loom](menu.loom) | A menu where the user clicked, that closes on a click beside it and on Escape |
| [tabs.loom](tabs.loom) | Tabs that the page draws, what they show fading from one to the other, and which one a screen reader hears as chosen |

<!-- settings.loom
given sounds true
given vibration false
given theme "light"
given textSize 14
shows Notifications
change 0 false
tells emit setSounds[false]
change 1 true
tells emit setVibration[true]
change 2 1
tells emit setTheme["dark"]
change 3 18
tells emit setTextSize[18.0]
-->

<!-- search.loom
given people [{"id": 1, "name": "Ann", "isOnline": true}, {"id": 2, "name": "Ben", "isOnline": false}]
shows Ben
change 0 "an"
hides Ben
tap Ann
tells emit open[1]
change 0 "x"
shows Nobody found
key Mod+F
-->

<!-- form.loom
shows 200 left
change 0 "Tea lovers"
change 1 "Hello"
shows 195 left
tap Create
tells await isFree["Tea lovers"]
answers false
shows Somebody has this name already.
change 0 "Tea friends"
wait 1
hides Somebody has this name already.
tap Create
answers true
tells await isFree["Tea friends"]; emit create["Tea friends", "Hello"]
tap Create
fails "No network"
shows This couldn't be checked. Try again.
-->

<!-- undo.loom
given notes [{"id": 1, "title": "Bread"}, {"id": 2, "title": "Salt"}]
hides Deleted
tapAt 378 22
wait 1
shows Deleted
hides Bread
tap Undo
wait 1
shows Bread
tapAt 378 66
shows Deleted
wait 5
tells emit delete[2]
-->

<!-- menu.loom
given photo "cat"
hides Copy
menuAt 100 80
shows Copy
key Escape
wait 1
hides Copy
menuAt 100 80
wait 1
tapAt 130 138
tells emit delete[]
-->

<!-- tabs.loom
given media 12
given files 3
given links 0
shows Media 12
shows No media yet
tap Files 3
shows No files yet
wait 1
hides No media yet
rests
-->
