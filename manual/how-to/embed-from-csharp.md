# Put a page in a XAML app from C#

You put a Loom page into a WinUI 3 app written in C#. You write the page, an ordinary view model, and a class of one line. The build writes the rest of the class, and a XAML element, the presenter, draws the page. The test app in [`windows/presenter/app`](../../windows/presenter/app) does most of what is below.

If you have never written a page, start with [your first page](../tutorials/first-page.md).

## How it fits together

| Part | What it is | Who writes it |
| --- | --- | --- |
| `Settings.loom` | The page | You |
| `Settings.loom.cs` | The page's class, a `partial class` with an attribute | You, usually one line |
| The rest of the class | What connects the page's parameters and events to the view model | The build |
| `LoomPresenter` | The XAML element that shows a page. It draws, measures text and handles input. | Loom |

No C# runs on each frame. It runs when the page needs the app: for a value, a text, a formatted number, one of the app's functions, rows of a long list, or a click.

## 1. Make Loom's folder

You need Rust with the target `aarch64-pc-windows-msvc`, and these packages in the NuGet cache: `Microsoft.WindowsAppSDK.InteractiveExperiences`, `Microsoft.WindowsAppSDK.WinUI` and `Microsoft.WindowsAppSDK.Foundation`, each 2.7.0, and `Microsoft.Web.WebView2` 1.0.4129.50. Then, from the top of Loom's repository:

```powershell
pwsh windows/package.ps1 -Destination C:\deps\loom
```

The folder has everything that the app's build needs:

| Path | What it is |
| --- | --- |
| `x64-windows`, `arm64-windows` | `loom_presenter.dll` and its symbols |
| `x64-windows\debug`, `arm64-windows\debug` | The same with the compiler inside, for Debug builds |
| `loom-compile.exe`, `Loom.Generator.dll` | What runs while the app builds |
| `Loom.targets`, `runtime` | What the project imports, and the C# classes that it compiles |
| `VERSION` | The commit that the folder was made from, and whether there were other changes |

The DLLs need nothing but Windows. The script empties a folder that it made before, and refuses any other folder with files in it.

`-Only x64-windows\debug` makes only that presenter again and keeps the others. Each one that it keeps gets a file `STALE`, and an app that takes such a presenter doesn't build. A run without `-Only` makes them all again.

## 2. Add it to the project

```xml
<PropertyGroup>
  <AllowUnsafeBlocks>true</AllowUnsafeBlocks>
  <LoomPrelude>Views\app.loom</LoomPrelude>
  <LoomStrings>Strings\en\Resources.xml</LoomStrings>
</PropertyGroup>
<ItemGroup>
  <LoomPage Include="Views\Settings.loom" />
  <None Include="C:\deps\loom\x64-windows\loom_presenter.dll" Link="loom_presenter.dll" CopyToOutputDirectory="PreserveNewest" />
</ItemGroup>
<Import Project="C:\deps\loom\Loom.targets" />
```

- **`LoomPage`** is each page. The compiled page goes to the output, under the same path, as a `.loomp`.
- **`LoomPrelude`** is the app's shared file, which every page sees without an import. It holds the names of the app's [colors, fonts and materials](#colors-fonts-and-materials), and components that all pages use. Optional.
- **`LoomStrings`** is the app's [texts](#texts-in-the-users-language). With it, the build checks each key that a page uses. Optional.
- **`LoomRoot`** is the folder that pages and their imports are under. Without it, that is the project's folder.
- **`LoomModule`** is each file that pages import. With it, a change to that file compiles the pages again.
- **The DLL** is the one for the app's processor. A Debug build needs the one from the `debug` folder, because it [compiles the pages itself](#while-you-develop).

`Loom.targets` compiles the pages that changed before C# is compiled. Visual Studio does the same in the background when you save a page, so the names from the page are there before a build. A mistake in a page fails the build and is in the error list, at its line.

## 3. Write the page

What the app keeps is a [parameter](../reference/language/components.md#parameters) of the page. A `$` says that the page changes it. What the app should do is an [event](../reference/language/actions.md#events-of-the-page). `Views\Settings.loom`:

<!--
given sounds true
given preview false
given volume 0.5
shows In-app sounds
tap Reset
tells emit reset[]
-->
```loom
component Settings($sounds: bool, $preview: bool, $volume: number) {
    event reset()

    VStack(spacing: 12, alignment: .leading) {
        CheckBox($sounds) { Text("In-app sounds") }
        CheckBox($preview) { Text("In-app preview") }
        Slider($volume).disabled(!sounds)
        Button("Reset").onTap { emit reset() }
    }
    .padding(16)
}
```

## 4. Write the class

`Views\Settings.loom.cs`:

```csharp
[LoomPage("Settings.loom")]
public sealed partial class SettingsLoom : LoomView<SettingsViewModel>;
```

That is all of it. The build finds what the page needs by its name: `sounds` in the page is `Sounds` in C#. It looks in this class first, then in the view model.

```csharp
public sealed class SettingsViewModel : INotifyPropertyChanged
{
    private bool _sounds = true;

    public event PropertyChangedEventHandler? PropertyChanged;

    public bool Sounds
    {
        get => _sounds;
        set
        {
            _sounds = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Sounds)));
        }
    }

    public bool Preview { get; set; }

    public double Volume { get; set; } = 0.5;

    public void Reset() => Sounds = true;
}
```

| In the page | What C# needs | What happens |
| --- | --- | --- |
| A parameter `sounds: bool` | A property `Sounds` | The page gets it when it opens, and again when `PropertyChanged` names it |
| A parameter `$sounds: bool` | A property with a setter | It is also set when the page changes it |
| A parameter `accounts: [Account]` | An array or a list | The page gets a copy of its items |
| The same | A list that reports its changes, such as an `ObservableCollection` | It is a [long list](#a-long-list): the page reads only the rows that it needs |
| A field of `type Account` | A property of the item, or a method of the page's class that takes the item | |
| `event reset()` | A method `Reset()` | It is called |
| `public func search()` | Nothing | The class gets a method `Search()`, and calling it runs the function |
| `state` | Nothing | It is the page's own |

[The C# of a page](../../docs/CSHARP.md#how-types-cross) says which type in C# each type of a page has.

- `PropertyChanged` has to come on the UI thread, as for XAML.
- The class listens to the view model while the page is open.
- For anything else, override `OnOpened`, `OnClosing` and `OnEvent`.
- **A class can be its own view model.** Derive it from `LoomView`, without a type. Nothing is listened to then, so call `Update("Sounds")` when `Sounds` changes.
- **Where a view is:** `Bounds("menu"u8, out var bounds)` gives the place of the view with `.id("menu")` in the presenter's element, with scrolling and animations. That is for a flyout beside it. It gives `false` when no such view is shown.

### What can be null

`string?`, `int?` and other optional types of a page are nullable in C#, and `null` is `nil`. For this page:

<!--
given name "Ann"
shows Ann
tap Done
tells emit rename["Ann"]
-->
```loom
component Rename($name: string?) {
    event rename(name: string?)

    VStack(spacing: 8) {
        Text(name ?? "No name")
        Button("Clear").onTap { name = nil }
        Button("Done").onTap { emit rename(name) }
    }
}
```

a view model with a `string Name` and a `void Rename(string name)` gets two warnings:

```text
LOOM0017: 'RenameViewModel.Name' can be absent: make it 'string?'
LOOM0017: 'RenameViewModel.Rename(name)' can be absent: make it 'string?'
```

- Only a class that is compiled with nullable on gets them. A property with `[AllowNull]` gets none.
- If the app gives `null` for a `string` that isn't optional, the page gets `""`. Nothing warns about that.

## 5. Show it

```csharp
var window = new LoomWindow();
window.Theme(dark: false, colors, fonts);

var presenter = new LoomPresenter(window);
root.Children.Add(presenter.Element);
presenter.Open(new SettingsLoom(viewModel));
```

- **Make one `LoomWindow` for each window of the app**, and give it to every presenter in that window. Its pages are updated together, once a frame. Dispose it when the window closes.
- `new LoomPresenter()` makes a `LoomWindow` of its own. That is for an app with a single page.
- `presenter.Element` is the XAML `Panel` to put into the tree. In a `StackPanel` or a `ScrollViewer` it is as high as the page's content, but a list makes it at most as high as the window, and then scrolls. `presenter.Largest` sets another limit. With a fixed size, the page takes all of it.
- `Open` shows a page and closes the one before, also from inside a click on it. `Close` closes it. **Close or dispose every presenter**: an open page stays in memory until then.
- For the keyboard focus, wait for `presenter.Element.Loaded`. Then find what to focus with `FocusManager.FindFirstFocusableElement(presenter.Element)`, and call `Focus` on it.
- `ScrollPosition` and `ScrollTo` read and set how far the page's first list is scrolled. Call `ScrollTo` after `Open`. `Scroll` is a property set whose `Translation` follows the list on the compositor, as `GetScrollViewerManipulationPropertySet` does for a `ScrollViewer`.

## Colors, fonts and materials

The shared file names what the app has, so that a misspelled name in a page is a mistake. It can also hold components for all pages:

<!--
given title "Settings"
shows Settings
-->
```loom
extern color text, secondary, accent, card
extern font body, caption
extern material header

component Header(title: string) {
    Text(title).padding(12).background(.material(.header, else: .card))
}
```

The app gives each name its look:

```csharp
LoomThemeColor[] colors =
[
    ("text", dark ? 0xffffffff : 0xff111111),
    ("secondary", dark ? 0xff9d9d9d : 0xff666666),
    ("accent", 0xff2080f0),
    ("card", dark ? 0xff2c2c2c : 0xfffcfcfc),
    new("header", 0xfff9f9f9, material: new LoomMaterial(0xfffcfcfc, tintOpacity: 0, luminosityOpacity: 1)),
];

LoomTextStyle[] fonts =
[
    new("body", "Segoe UI Variable Text", 14),
    new("caption", "Segoe UI Variable Small", 12),
];
```

Nothing compares the two lists, so change both together.

**Colors**

- They are `0xAARRGGBB`.
- **`text` is required**: a text without a color of its own takes it. A theme without it is refused.
- `background` is the color behind the page. A row that is dragged is drawn on it.
- A background whose name the theme doesn't have isn't drawn, and a text with such a name takes `text`.
- `LoomThemeColor.From(name, brush)` reads a XAML brush: a solid color, a linear gradient from one edge to the other, or an `AcrylicBrush`. A gradient shows only in borders, and everything else with the name takes the plain color.

**Fonts**

- A text without a font takes `body`, and so does one whose font the theme doesn't have.
- A `LoomTextStyle` has a name, a family, a size, a weight from 100 to 900, and a line height. Without a line height, the font's own counts.
- A family can be a list: `"Loom Icons, Segoe UI"`.
- `LoomPages.UseFonts(files)` adds font files of the app's own. Call it before the first page opens.

**Materials**

- `new LoomMaterial(tint, tintOpacity, luminosityOpacity)` is XAML's in-app acrylic.
- `LoomMaterial.Blur(tint, saturation)` blurs what is behind the view and lays the tint over it. The saturation goes from 0 for gray to 2, and 1 leaves the colors as they are.
- The page says which color to draw [while there is no material](../reference/language/drawing.md#paints), after `else:`.

**When the theme changes**, call `Theme` again. A presenter has a `Theme` too: what it names wins for that page, and the other names are the window's. `dark` and `rightToLeft` are always the page's own then.

## Texts in the user's language

A page asks for a text by its key, with [`l10n`](../reference/language/app.md#texts-in-the-users-language). `LoomView.Localize` answers. Set it once, before the first page opens:

```csharp
LoomView.Localize = (key, count) => count is long n ? Strings.GetPlural(key, n) : Strings.Get(key);
```

| In the page | `key` | `count` |
| --- | --- | --- |
| `l10n("Send")` | `Send` | `null` |
| `l10n("Files", count: 3)` | `Files_other` | 3 |
| `l10n("Files", 3)` | `Files` | 3 |

- **With `count:`, the key ends in `_other`.** Take that off, and choose the form for the number yourself.
- **Only a single whole number reaches `Localize`.** A name doesn't, and neither does a number beside another value. So put a name in on the page: `l10n("Hello").replace("%1$s", name)`.
- For `null`, the page shows the key.
- Each text is asked for once. When the user changes the language, call `LocaleChanged()` on one open page. All pages of the thread then ask again.

`LoomStrings` is an XML file with a `<string name="Send">` for each key. The build then checks every key that a page writes out: `LOOM0010` is one that isn't in the file. For a key with `count:`, either `Files` or `Files_other` will do.

## Icons

`LoomView.Glyph` says which letter of an icon font an `Image` draws. Set it once, before the first page opens:

```csharp
LoomView.Glyph = name => Icons.Glyph(name) is string text ? new LoomGlyph(text, "Segoe Fluent Icons", 24) : null;
```

- `Image(.star)` asks for `star`. The page colors it with `.foreground`, and gives it another size with `.frame`.
- **Only icons can be given from C# yet.** An `Image` whose name `Glyph` doesn't know draws nothing. For a photo, use a [`Surface`](#the-apps-own-controls-and-drawings).
- When a name stands for another icon than before, or a font file has changed, call `LoomView.AssetsChanged()`. All open pages ask again.

## Numbers, dates and sizes

The runtime answers the page's [`format` functions](../reference/language/functions.md#written-for-people) itself, in the user's language and time zone:

| In the page | `LoomView.Formatter` | In English |
| --- | --- | --- |
| `format.number(1234.5678, 2)` | `Number(value, digits)`, with at most 3 digits after the point unless the page says | 1,234.57 |
| `format.percent(0.256, 1)` | `Percent(fraction, digits)`, with none unless the page says | 25.6% |
| `format.currency(1999, "USD")` | `Currency(amount, code)` | $19.99 |
| `format.date(day, .medium)` | `Date(seconds, style)` | Jan 5, 2026 |
| `format.relativeDate(day, now)` | `RelativeDate(seconds, reference)` | 2 hours ago |
| `format.fileSize(1500000)` | `FileSize(bytes)`, in powers of 1000 | 1.5 MB |
| `format.duration(65, .clock)` | `Duration(seconds, style)` | 1:05 |

- `LoomView.Culture` and `LoomView.TimeZone` are the language and the time zone. While they are `null`, they are the user's own. Call `LocaleChanged()` on an open page after a change.
- **A relative date and the units of a duration are in English**, since .NET has no words for them. Only English says "Today" and "Yesterday". An app with its own words overrides those methods:

```csharp
public sealed class Formats : LoomFormatter
{
    public override string RelativeDate(double seconds, double reference) => Strings.RelativeDate(seconds - reference);
}
```

```csharp
LoomView.Formatter = new Formats();
```

## What the page knows of its surroundings

| [`env.`](../reference/language/app.md#what-the-system-says) | Where it comes from |
| --- | --- |
| `dark`, `rightToLeft` | `Theme(…)` of the presenter or the window |
| `textScale`, `reducedMotion`, `highContrast` | The user's settings in Windows |
| `powerSaving` | Energy saver in Windows, unless the app sets `LoomView.PowerSaving` to `true` or `false` |
| `active` | Whether the window is in front |
| `scale` | The display that the window is on |

[Values of the app's own](../reference/language/app.md#values-that-the-app-sets) go to all pages of a window:

<!--
shows Hello
-->
```loom
environment bubbleRadius: number = 12
environment isCompact: bool = false

component Bubble {
    Text("Hello").padding(env.isCompact ? 4 : 8).background(.card).cornerRadius(env.bubbleRadius)
}
```

```csharp
window.Values(("bubbleRadius", 16L), ("isCompact", true));
```

- Each call gives all of them. A name that it leaves out has the page's default again.
- If an open page declares a value of another type, such as a number where the app gives a text, the call throws and changes nothing. A page that is opened later with such a value doesn't open.

## The app's own functions

A page declares [what it asks of the app](../reference/language/app.md#functions), in the page or in the shared file:

<!--
delivers 3
shows 3 unread
tap Search
answers ["Tea"]
shows 1 found
-->
```loom
extern library chats {
    func title(id: int) -> string
    action open(id: int)
    source unread(id: int) -> int
    async func search(text: string) -> [string]
}

component ChatPage(id: int) {
    state unread = 0 from chats.unread(id)
    state found: [string] = []

    VStack(spacing: 8) {
        Text(chats.title(id)).onTap { chats.open(id) }
        Text("\(unread) unread")
        Button("Search").onTap { found = await chats.search("tea") }
        Text("\(found.count()) found")
    }
}
```

The build writes an interface from that, `IChats`, in the app's root namespace. The app implements it:

```csharp
public sealed class Chats(ChatStore store) : IChats
{
    public string Title(long id) => store.Title(id);

    public void Open(long id) => store.Open(id);

    public Action? Unread(long id, Action<long> push)
    {
        push(store.Unread(id));
        return store.FollowUnread(id, push);
    }

    public Task<IReadOnlyList<string>> Search(string text, CancellationToken token) => store.SearchAsync(text, token);
}
```

and gives it to all pages, before the first one opens:

```csharp
LoomLibraries.Shared.Implement(new Chats(store));
```

| In the page | When C# runs | What it gives back |
| --- | --- | --- |
| `func` | Whenever the page needs the value, in the middle of an update | The value. It has to be quick and change nothing. |
| `action` | After the page's action, in the order that the page made its calls | Nothing |
| `source` | When the page opens, and again when an argument changes | Values, through `push`. What it returns runs when the page stops following it. |
| `async func` | When the page reaches the `await` | A `Task` |

- Implementing something after the first page has opened throws. A page that calls a function that nobody implemented doesn't open: `Open` throws and names the function.
- `new LoomWindow(libraries)` gives the pages of one window other functions than `LoomLibraries.Shared`.
- An `extern` outside of a library goes into [an interface of its page](../../docs/CSHARP.md#the-apps-functions).

**Threads.** Everything starts on the UI thread. `push` may be called from any thread, and a `Task` may end on any. What they give reaches the page on the UI thread:

- A `push` inside the source's own method is its first value. Later, one on the UI thread arrives at once, and one from another thread at the UI thread's next turn.
- A `push` after the source has ended is dropped, and so is an answer that the page no longer waits for.
- The `token` is cancelled when the page stops waiting: it closes, or [its time is over](../reference/language/time.md#waiting).

## A long list

A page that shows every chat gets only the number of them. It asks for the rows it needs, about a screen and a half ahead, and nothing exists for the others:

<!--
given chats [{"id": 7, "title": "Ann"}, {"id": 8, "title": "Ben"}]
tap Ann
tells emit open[7]
-->
```loom
type Chat { id: int, title: string }

component ChatList(chats: [Chat]) {
    event open(id: int)

    List {
        for chat in chats key chat.id {
            Text(chat.title).padding(h: 16, v: 8).onTap { emit open(chat.id) }
        }
    }
}
```

```csharp
[LoomPage("ChatList.loom")]
public sealed partial class ChatListLoom : LoomView<ChatListViewModel>;
```

`Chats` is an `ObservableCollection<Chat>` in the view model. Rows that come, go or move are passed on by themselves.

**One method for a whole row.** By default each field is read from a property of the item. When the items are objects that you can't change, the page's class can fill the row itself. The build writes the struct `ChatRow`, with a field for each field of `type Chat`:

```csharp
[LoomPage("ChatList.loom")]
public sealed partial class ChatListLoom : LoomView<ChatListViewModel>
{
    private void Write(Chat chat, ref ChatRow row)
    {
        row.Id = chat.Id;
        row.Title = chat.Title;
    }
}
```

- The struct lives on the stack, so a row costs no object.
- A field that the method leaves alone is 0, `false` or `null`.
- Such a row holds only `bool`, `int`, `double`, `string` and enums, or optional ones.

**A row whose content changes.** The page holds the rows on the screen, about a screen and a half around them, and those of a sticky header. The class has three methods for each long list, named after the parameter:

| Method | What it does |
| --- | --- |
| `ChatsRowHeld(index)` | Whether the page holds the row |
| `ChatsHeld(from, out first, out count)` | The first row that it holds from `from` on, and how many follow without a gap |
| `ChatsRowChanged(index)` | Says that the row changed, so that the page reads it again |

Tell the page only of rows that it holds. It reads any other row when it needs it:

```csharp
if (page.ChatsRowHeld(index))
{
    page.ChatsRowChanged(index);
}
```

**Where a row is.** [`scroll.to("chats", row: 7)`](../reference/language/lists.md#scrollto) looks for a row by its key. For one that isn't built, it reads the rows from the first on, 10,000 at most. An app that knows the place says it in the page's class:

```csharp
protected override LoomRowPlace OnRowWithKey(ulong list, in LoomValue key, out ulong row)
{
    row = 0;
    if (list != 1 || key.Kind != LoomValueKind.Int)
    {
        return LoomRowPlace.Unknown;
    }

    var index = ViewModel.IndexOfChat(key.ToInt64());
    row = (ulong)Math.Max(index, 0);
    return index < 0 ? LoomRowPlace.Nowhere : LoomRowPlace.Found;
}
```

- `list` is 1 for the page's first long list, 2 for the second. The key is what the page writes after `key`.
- `Nowhere` is believed, and the page doesn't scroll. `Unknown` lets the page look itself. A wrong place does the same.
- The method runs in the middle of an update. It has to be quick and change nothing.

## The app's own controls and drawings

[`Surface`](../reference/language/drawing.md#surface) and [`Port`](../reference/language/drawing.md#port) are places in a page that the app fills, such as a video or a map. The page lays them out, clips them and moves them like any other view:

<!--
draws map
-->
```loom
Port("map").frame(width: 300, height: 200).cornerRadius(12).clip()
```

The page's class returns an `ILoomContents` from `Contents`, and the presenter asks it for each of them:

| Method | When | What the app does |
| --- | --- | --- |
| `Make(view, item)` | The view is new | Returns `LoomView.ToNative(…)` of a XAML element or of a compositor visual, or 0 for nothing. `item->Content->Name` is the text from the page. |
| `Change(view, item)` | Its name, its size or its color changed | Returns whether what it made can still show it. If not, `Drop` and `Make` follow. |
| `Playable(view, item, playable)` | It comes near the screen, or leaves it | Starts or stops what moves by itself |
| `Drop(view, item)` | It is gone | Lets go of what it made |
| `Measure(what, out size)` | The page gave it no size | Answers its size, or `false`. The presenter also asks about the page's own controls and fields: answer `false` for those. |

- [`Contents.cs`](../../windows/presenter/app/Contents.cs) of the test app does all five.
- **`Make` is also asked about each `TextField`**, where `item->Content` is null. Return 0 to keep the presenter's own field.
- The presenter puts an element into a `Canvas` and moves that. Leave the `Canvas` alone, and use the element's own transform and opacity as you like.
- **Give an element again only after its `Drop`.** A view that comes back while it fades out is a new one, and its `Make` comes before the old one's `Drop`. Without another element, the app ends.
- Each element costs about 1.2 kB for its `Canvas`, and 30 to 50 µs when it is made, besides what it costs itself (25 December 2026, Windows 11 x64 in Windows Sandbox).

## Views that fly from page to page

A view with [`.matchedGeometry`](../reference/language/motion.md#matchedgeometry) also flies from one page to another, if both have the same `LoomWindow`:

- **Take the old page out and put the new one in, in one handler.** Give the new one its values before the handler ends. A page that comes a frame later just appears.
- Both can also stay. Then change what they show in one handler.
- **Neither page may be inside a `ScrollViewer` or a `ScrollView` of XAML**, and a `ContentDialog` and a `Flyout` have one inside. The view then comes as any other. A page that scrolls by itself is fine.
- Round corners or a `Clip` above the new page would cut the view. It flies only if the old page is inside them too.

## When the app's code throws

An exception in C# code that Loom calls goes to `LoomView.UnhandledException`. That is one static event for all pages. Subscribe once, before the first page opens, from the app's class:

```csharp
LoomView.UnhandledException += (sender, args) =>
{
    Log.Error(args.Exception);
    args.Handled = true;
};
```

- `sender` is the page, or `null` for `Localize`, `Formatter` and `Glyph`.
- **Without `Handled`, the exception goes on** as if Loom hadn't caught it, and that ends an app built as NativeAOT. With it, nothing else hears of the exception, so write the report here.
- The handler may close a page, but not open one: `Open` throws there. Post that with `DispatcherQueue.TryEnqueue`.

With `Handled` set, the page goes on:

| What threw | What the page has |
| --- | --- |
| The method of an event, or an `action` | The events after it still come |
| The property of a row in a long list | That row is left out until it changes or is read again |
| A `func` or a `source` | What asked for it stops, as after [a mistake of the page](#when-the-page-makes-a-mistake) |
| `LoomView.Localize` | The key, until `LocaleChanged()` |
| `LoomView.Formatter` | `nil`, until `LocaleChanged()` |
| `LoomView.Glyph` | No picture of that name, until the page opens again |
| `Make` of the app's contents | An empty place, until its name changes |

- **An `async func` that throws** fails the page's `await`, and [`catch`](../reference/language/time.md) gets the message. If the page has no `try` around it, the exception comes to this event too.
- **An `async void` method** isn't Loom's to catch. With CsWinRT 3 its exception goes to XAML's `Application.UnhandledException`. With CsWinRT 2 the app ends (both tried with Windows App SDK 2.7). So catch it inside the method.
- **C# code that Loom didn't call**, such as a setter, throws to whoever called it.

## When the page makes a mistake

An index outside its list, or a loop that runs out of steps, [stops the smallest part of the page around it](../reference/language/files.md#mistakes-while-a-page-runs). `LoomView.PageFault`, a static event for all pages, says where:

```csharp
LoomView.PageFault += (sender, args) => Log.Warning($"{args.File}:{args.Line} in {args.Component}: {args.Message}");
```

- `args.Kind` is `Index`, `Number`, `Recursion` or `Steps`. It is `App` when the app's own code threw, which `UnhandledException` has heard of too, and `Engine` for a mistake of Loom.
- `args.Stops` says what stopped: `Action`, the rest of an action; `Boundary`, a row or the page, until something that it reads changes; `Port`, the page for good; `Root`, all pages of the window for good.
- **`args.Details` can quote what a user wrote**, so leave it out of a report that leaves the device. `args.Message` and `args.ToString()` never do.
- As in the other handler, you may close a page here, but not open one.
- Without a subscriber, a Debug build writes the mistake to the debugger's output.

## What the build finds

These are at the line in the page, or at the member in C#:

| Code | Why |
| --- | --- |
| `LOOM0001`, `LOOM0002`, `LOOM0003` | C# has nothing for a parameter, an event, or a field of a type. |
| `LOOM0004`, `LOOM0005` | A type doesn't fit, of a property or of what an event sends. |
| `LOOM0008`, `LOOM0009` | The page changes a parameter, and the property has no setter, or C# can't make a value of its class. |
| `LOOM0010` | A key isn't in `LoomStrings`. |
| `LOOM0011`, `LOOM0012` | The attribute names no page, or the class isn't a `partial` one that inherits `LoomView` or `LoomView<T>`. |
| `LOOM0013` | The generator and `loom-compile` come from different versions. |
| `LOOM0014` | An enum has other cases in the page than in C#. |
| `LOOM0015`, `LOOM0016` | A `Write` method has the wrong shape, or its row has a field that it can't hold. |
| `LOOM0017` | A warning: a value that can be `nil` goes into a member that can't be null. |
| `LOOM0018` | A warning: C# has no property for a parameter with a default, so the page keeps the default. |

The others are rare, and their messages say what to do.

## While you develop

A Debug build copies the `.loom` files to the output and compiles each one when its page opens. When you save a page or the shared file, the page reloads while the app runs, and its states keep their values. A Release build has only the compiled pages.

**A page that imports another file doesn't open in a Debug build**: `Open` throws, with `Files can't be imported here`. A Release build opens it. Until that is repaired, put what several pages use into the shared file.

## Things to know

- **An event may close the page.** Navigating away from a click is normal.
- **Every callback may write to a page and close it**, also `Localize`, a row's property and a `func`. While the page waits for the answer, writes are kept, and arrive after it in order. `Open` throws in these.
- **Values are copied.** A page never holds a C# object. Give data again when it has changed, and the page compares it with what it had.
