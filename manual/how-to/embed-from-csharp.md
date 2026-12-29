<!-- verified=68e82b7 sources=windows/package.ps1 windows/generator windows/presenter/app/Loom windows/presenter/app/LoomApp.csproj windows/presenter/app/Views windows/presenter/app/MainWindow.cs windows/presenter/loom_presenter.h -->
# Put a page in a XAML app from C#

This guide puts a Loom page into a WinUI 3 app written in C#. The page's C# class is generated from the page and an ordinary view model, and a XAML element, the presenter, draws it. You write the page and a one-line class. The test app in [`windows/presenter/app`](../../windows/presenter/app) does everything below.

## How it fits together

| Part | What it is | Who writes it |
| --- | --- | --- |
| `Settings.loom` | The page | You |
| `Settings.loom.cs` | The page's class, a `partial class` with an attribute | You, usually one line |
| The rest of the class | Properties, events and handlers that connect the page to the view model | The build, from the page's [contract](../reference/contract.md) |
| `LoomPresenter` | The XAML element that shows a page: it updates, draws, measures text and handles input, in C++ | Loom |

Nothing runs in C# on each frame. C# runs only when the page needs the app: for a value, a string, a formatted number or date, one of the app's functions, rows of a long list, or a click. Every call between C# and the engine is a plain C call, with no WinRT objects and nothing allocated.

## 1. Make Loom's folder

From the top of Loom's repository, with the Rust target `aarch64-pc-windows-msvc` installed and these packages in the NuGet cache: `Microsoft.WindowsAppSDK.InteractiveExperiences`, `Microsoft.WindowsAppSDK.WinUI` and `Microsoft.WindowsAppSDK.Foundation`, each 2.7.0, and `Microsoft.Web.WebView2` 1.0.4129.50:

```powershell
pwsh windows/package.ps1 -Destination C:\deps\loom
```

The folder has everything an app's build needs:

| Path | What it is |
| --- | --- |
| `x64-windows`, `arm64-windows` | `loom_presenter.dll` and its symbols, for WinUI 3 |
| `x64-windows\debug`, `arm64-windows\debug` | The same with the compiler inside, so that a Debug build reloads pages as they are edited |
| `loom-compile.exe`, `Loom.Generator.dll` | What runs while the app builds |
| `Loom.targets`, `runtime` | What the app's project imports, and the C# classes it compiles |
| `VERSION` | The commit the folder was made from, and whether it had other changes |

The DLLs need nothing but Windows: the C++ runtime is inside them. The script empties a folder it made before, and refuses any other folder that has files in it.

To try a change in one flavour, `-Only` rebuilds the presenters it names and keeps the others from the folder's last package:

```powershell
pwsh windows/package.ps1 -Destination C:\deps\loom -Only x64-windows\debug
```

Each presenter it keeps gets a `STALE` file with the commit it came from, and `VERSION` names the ones it rebuilt. A build whose presenter has a `STALE` file fails, so a folder made this way only serves the flavours it rebuilt. A package without `-Only` takes the `STALE` files away.

## 2. Add it to the project

```xml
<PropertyGroup>
  <AllowUnsafeBlocks>true</AllowUnsafeBlocks>
  <LoomPrelude>Pages\app.prelude.loom</LoomPrelude>
  <LoomStrings>Strings\en\Resources.xml</LoomStrings>
</PropertyGroup>
<ItemGroup>
  <LoomPage Include="Views\Settings.loom" />
  <LoomLibrary Include="Libraries\chats.json" />
  <None Include="C:\deps\loom\x64-windows\loom_presenter.dll" Link="loom_presenter.dll" CopyToOutputDirectory="PreserveNewest" />
</ItemGroup>
<Import Project="C:\deps\loom\Loom.targets" />
```

- **`LoomPage`**: each page. Its compiled `.loomp` is copied to the output, under the same path.
- **`LoomPrelude`**: the app's components, which every page can use. Optional.
- **`LoomStrings`**: the app's strings, so that the build checks each key a page uses. Optional.
- **`LoomLibrary`**: each [library manifest](../reference/library-manifest.md) of the app's own functions, which pages `import`. It goes to `loom-compile --library`, and a Debug build copies it to the output to compile pages with. Optional.
- **`LoomRoot`**: the folder that pages and their modules are under. The project's folder if not set.
- **The DLL**: copy the one for the app's processor. Take the one from `debug` for a Debug build to have pages reload.

`Loom.targets` runs `loom-compile` on the pages that changed before C# compiles, adds the generator, and adds the C# runtime from `runtime`. Visual Studio runs the same step in the background when a page is saved, so the generated names are there before a build. A mistake in a page fails the build and is listed in the error list, at its line.

Loom doesn't support UWP any more. An app on UWP can stay on the last commit that has `windows/presenter/app-uwp`, and take nothing newer.

## 3. Write the page

`Views\Settings.loom`:

```loom
title "Settings"

state sounds = true
state preview = true
state volume = 0.5

VStack(alignment: .leading, spacing: 12) {
    HStack(spacing: 8) { CheckBox(isOn: $sounds); Text(l10n("InAppSounds")) }
    HStack(spacing: 8) { CheckBox(isOn: $preview); Text(l10n("InAppPreview")) }
    Slider(value: $volume, min: 0, max: 1).disabled(!sounds)
    Button(l10n("ResetAll")) { emit("reset") }
}.padding(16)
```

## 4. Write the class

The generator takes pages of the new language only, whose first line is `// converted`. The pages in this guide are still in the old one: a state that C# gives is a parameter there, as in `component Settings($sounds: bool)`, and an event is declared, as in `event open(id: int)`. [The C# of a page](../../docs/CSHARP.md) says how each type crosses.

`Views\Settings.loom.cs`:

```csharp
[LoomPage("Settings.loom")]
public sealed partial class SettingsLoom : LoomView<SettingsViewModel>;
```

That is all of it. The generator writes the other half of the class from the page, the view model and this class, by name: `sounds` in the page is `Sounds` in C#. It looks in the class first, then in the view model.

| In the page | What C# needs | What happens |
| --- | --- | --- |
| `state sounds = true` | A property `Sounds` | It is given when the page opens, and again when `PropertyChanged` names it |
| The same, changed by the page, as `$sounds` does | A property with a setter | It is set when the page changes it |
| A state the page changes, with no property in C# | Nothing | It is the page's own |
| `state accounts: [Account] = []` | An array or a list | Each item is written into the engine's memory, field by field |
| `state chats: [Chat] = []` | A list that reports its changes, such as `ObservableCollection` | A long list: the engine reads the rows it needs, and the changes are passed on |
| A field of `type Account` | A property of the item, or a method of the page's class that takes the item | |
| `enum Kind { plain, secret }` | An `enum` with the same cases | Both ways |
| `string?`, `int?` | A nullable type | `null` both ways: see [what can be null](#what-can-be-null) |
| `emit("reset")` | A method `Reset()` | It is called |
| `on refresh(count)` | | A method `Refresh(count)` that C# calls to run it |

The view model is an ordinary one, with `INotifyPropertyChanged`. `PropertyChanged` must come on the UI thread, as for XAML. A whole number fits any integer type, and a `double` state takes an integer.

The class subscribes to the view model and to long lists when the page opens, and unsubscribes when it closes. For anything else, override `OnOpened`, `OnClosing` and `OnEvent`.

`Bounds("menu"u8, out var bounds)` gives where the view with `.id("menu")` is in the presenter's element now, scrolling and animations included, for a flyout to open beside it; it is `false` when no such view is shown.

A class can be its own view model: derive it from `LoomView`, with no type, and the generator looks only in the class. Nothing is subscribed to then, so call `Update("Sounds")` when `Sounds` changes.

### What can be null

The generated half is written with `#nullable enable`, whatever the project says, and its types say what the page can give. A class compiled with nullable off sees them as before, and nothing changes for it.

- **An optional value can be null.** A state, an event's argument or a row's field that the page declares `string?`, `int?` or `Chat?` takes a nullable type in C#, and `null` is none, both ways.
- **A value that isn't optional is not nullable, but the class may still give null.** A `string` is then given as `""`, and a record or a list as none. Nothing warns about it.
- **A row's string field that isn't optional is `string`.** A row that `Write` leaves alone holds null there, and the page gets `""`.

The generator tells a class with nullable on where it takes a value that can be absent into a member that can't hold null. For this page:

```loom
state name: string? = nil

VStack(spacing: 8) {
    TextField(text: $name)
    Button(l10n("Clear")) { name = nil }
    Button(l10n("Done")) { emit("rename", name) }
}
```

a view model with `public string Name { get; set; }` and `void Rename(string name)` gets two warnings, one at the property and one at the parameter:

```
LOOM0017: 'RenameViewModel.Name' can be absent: make it 'string?'
LOOM0017: 'RenameViewModel.Rename(name)' can be absent: make it 'string?'
```

Make both `string?`:

```csharp
public sealed class RenameViewModel
{
    public string? Name { get; set; }

    public void Rename(string? name) { … }
}
```

A property with `[AllowNull]`, which turns null into a value of its own, gets no warning, and nor does a member compiled with nullable off. `LOOM0017` is a warning, as C#'s own nullable warnings are, so it fails the build only where warnings are errors.

## 5. Show it

```csharp
var window = new LoomWindow();
var presenter = new LoomPresenter(window);
root.Children.Add(presenter.Element);
presenter.Theme(dark: false, colors, fonts);
presenter.Open(new SettingsLoom(viewModel));
```

- Make one `LoomWindow` for each window of the app, and give it to every presenter in that window. The pages of a window are updated together, once a frame, and share what one page alone would have for itself. `Dispose` it when the window closes: its presenters go on, but no more can be made for it.
- `new LoomPresenter()` makes a `LoomWindow` of its own, for an app that shows a single page.
- `presenter.Element` is the XAML `Panel` to put in the tree.
- `Theme` gives the colors and fonts by name; give it again when the user changes the theme. See [theme, fonts and strings](theme-fonts-and-strings.md).
- `Open` shows a page. A presenter shows one page at a time, and `Open` closes the one before, also from inside a click on it.
- The presenter can take the keyboard focus once it is loaded: on `presenter.Element.Loaded`, find what to focus with `FocusManager.FindFirstFocusableElement(presenter.Element)`, and call `Focus` on it. The page's first events can come during that call or right after it.
- `Close` closes the page, and `Dispose` the presenter. Dispose it: its handle keeps it alive until then.

A page in a `StackPanel` or a `ScrollViewer` takes the height of its content. With a fixed size, it takes all of it.

`ScrollPosition` and `ScrollTo` read and set where the page's first list is scrolled to, and `Scroll` is a property set whose `Translation` follows it on the compositor, as `GetScrollViewerManipulationPropertySet` does for a `ScrollViewer`. Call `ScrollTo` after `Open`.

## Mistakes the generator finds

All but `LOOM0017` are errors, which fail the build, at the line in the page. `LOOM0017` is a warning, at the C# member, or at the line in the page for a member of another assembly:

| Code | Why |
| --- | --- |
| `LOOM0001` | C# has no property for a state that the page never changes. |
| `LOOM0002` | C# has no method for an event the page emits. |
| `LOOM0003` | An item has no property for a field of its type. |
| `LOOM0004`, `LOOM0005` | A type doesn't fit: of a property, or of what an event sends. |
| `LOOM0008`, `LOOM0009` | The page changes a state that C# can't take: the property has no setter, or it is a list or a record. |
| `LOOM0010` | A string key that isn't in `LoomStrings`. |
| `LOOM0011`, `LOOM0012` | The attribute names no page, or the class isn't a `partial` `LoomView` or `LoomView<T>`. |
| `LOOM0013` | The contract can't be read: the generator and `loom-compile` come from different versions. |
| `LOOM0014` | An `enum` has other cases in the page than in C#. |
| `LOOM0015` | A `Write` method for a row has the wrong shape: it has to be `void Write(T item, ref ChatRow row)`. |
| `LOOM0016` | A row that `Write` fills has a field it can't hold: a record or a list. |
| `LOOM0017` | A warning: a value the page can give as none goes into a member that can't hold null, such as a `string` that has to be a `string?`. See [what can be null](#what-can-be-null). |

## Strings

`LoomView.Localize` is a function from a key, and a count for a plural, to the string. Set it once, before the first page:

```csharp
LoomView.Localize = (key, count) => count is long n ? Strings.GetPlural(key, n) : Strings.Get(key);
```

## Icons

`LoomView.Glyph` gives the glyph of the app's icon font that an `Image` of that name draws, or null for a name that isn't an icon. Set it once, before the first page:

```csharp
LoomView.Glyph = name => Icons.Glyph(name) is string text ? new LoomGlyph(text, "Segoe Fluent Icons", 24) : null;
```

## Fonts and files

`LoomPages.Folder` is the folder where the compiled pages are, the app's own folder unless it is set. `LoomPages.UseFonts(files)` gives the presenter font files of the app's own, by path. Set both before the first page opens.

When pictures, icons or font files change under the same names, call `LoomView.AssetsChanged()`. All open pages then ask for their pictures again and draw their texts with the files that `UseFonts` got last.

## Numbers, dates and sizes

The runtime answers `format.number`, `format.date` and the rest of the [`format` library](../reference/language/functions.md) itself, in the user's language and time zone. Each answer is asked once and kept, so a page that shows a formatted value on every update costs nothing in C#.

| In the page | `LoomView.Formatter` | In English |
| --- | --- | --- |
| `format.number(1234.5678, 2)` | `Number(value, digits)`: at most 3 digits after the point unless the page says, rounding half to even | 1,234.57 |
| `format.percent(0.256, 1)` | `Percent(fraction, digits)`: no digits unless the page says | 25.6% |
| `format.currency(1999, "USD")` | `Currency(amount, code)`, the amount in the currency's smallest unit | $19.99 |
| `format.date(seconds, "medium")` | `Date(seconds, style)`: short, medium, long, the time, a medium date and a short time, or that with "Today" or "Yesterday" | Jan 5, 2026 |
| `format.relativeDate(seconds, now)` | `RelativeDate(seconds, reference)` | 2 hours ago |
| `format.fileSize(1500000)` | `FileSize(bytes)`, in powers of 1000 | 1.5 MB |
| `format.duration(65, "clock")` | `Duration(seconds, style)`: two units, or a clock | 1m 5s, 1:05 |
| `time.tzOffset()` | `UtcOffset(seconds)`, the offset at that time, or now, in seconds | 3600 |

`LoomView.Culture` and `LoomView.TimeZone` are the language and the time zone, the user's own while they are null. After the user changes either, call `LocaleChanged()` on one open view: all pages of the thread ask again. The answers follow .NET's data for the culture, which writes dates and numbers the way Windows does.

.NET has no words for some of it: a relative date and a duration's units are in English, and only English `"relative"` dates say "Today" or "Yesterday". An app with its own strings for them derives from `LoomFormatter` and overrides those:

```csharp
sealed class Formats : LoomFormatter
{
    public override string RelativeDate(double seconds, double reference) => Strings.RelativeDate(seconds - reference);
}

LoomView.Formatter = new Formats();
```

A method that returns null gives the page no answer, which is `nil`.

## What pages know of their surroundings

A page of the new language reads these as `env.`:

| Value | Where it comes from |
| --- | --- |
| `dark`, `rightToLeft` | `Theme(…)` of the presenter or the window |
| `textScale`, `reducedMotion`, `highContrast` | The user's settings in Windows |
| `powerSaving` | Energy saver in Windows, unless the app sets `LoomView.PowerSaving` to `true` or `false`; null follows Windows again |
| `active` | Whether the window is in front |
| `scale` | The display that the window is on |

A page can also declare values of the app's own, `environment bubbleRadius: number = 12`. `window.Values` gives them to all pages of a window:

```csharp
window.Values(("bubbleRadius", 16L), ("isCompact", true));
```

Each call gives all of them: a name that it leaves out has the page's default again. Pages that are open follow, with no entrance or exit. The same values again cost nothing. When an open page declares a value of another type, such as a number where the app gives a text, the call throws, says which, and changes nothing. A page that opens after such a value doesn't open. Values that are given while a page waits for one of the app's functions arrive when it has its answer, and a wrong type isn't told then.

## Items that fly from page to page

An item with [`matchedGeometry`](../reference/language/animation.md#views-that-fly) flies from one page to another when both have the same `LoomWindow`. The app does nothing for it, but the two have to change together:

- **Take the old page out and put the new one in, in one handler.** The new one needs its states and its size by then: set the states before the handler ends, and don't wait for something first. A page that comes a frame later just appears.
- **Both can also stay.** Change their states in one handler.
- **Neither page may be inside a `ScrollViewer` or a `ScrollView` of XAML.** A `ContentDialog` and a `Flyout` have one inside, so it holds there too. The item doesn't fly then and comes as any other. A page that scrolls by itself is fine.
- **Round corners or a `Clip` above the new page would cut the item.** It flies only if the old page is inside them too.
- During the flight, Loom raises the new page's branch over the old page's with `Canvas.ZIndex`, if it isn't above already.

## The app's own functions

A page calls the app's functions through a library it imports. The manifest, given as a `LoomLibrary`, says what the page may call:

```json
{
  "name": "chats",
  "functions": [
    { "name": "title", "parameters": ["id"] },
    { "name": "open", "parameters": ["id"], "kind": "action" },
    { "name": "unread", "parameters": ["id"], "kind": "source" },
    { "name": "search", "parameters": ["text"], "kind": "async" }
  ]
}
```

and `LoomLibraries` holds what C# does for each, by its full name. `LoomLibraries.Shared` is what every page has, unless its window was made with others, as `new LoomWindow(libraries)`. Implement all functions before the first page opens:

```csharp
var chats = LoomLibraries.Shared;

chats.Implement("chats.title", arguments => store.Title(arguments[0].ToInt64()));

chats.ImplementAction("chats.open", (arguments, call) => navigation.OpenChat(arguments[0].ToInt64()));

chats.ImplementSource("chats.unread", (arguments, call, push) =>
{
    var chat = arguments[0].ToInt64();
    push(store.Unread(chat));
    return store.FollowUnread(chat, push);
});

chats.ImplementAsync("chats.search", async (arguments, call) =>
{
    var text = arguments[0].ToText();
    try
    {
        var found = await store.SearchAsync(text);
        call.Reply(LoomArgument.List(found.Select(x => (LoomArgument)x.Title).ToArray()));
    }
    catch (Exception error)
    {
        call.Fail(error.Message);
    }
});
```

| Kind | Method | When it runs | What it gives back |
| --- | --- | --- | --- |
| `pure` | `Implement(name, arguments => value)` | Whenever the page needs the value, inside an update | The value, at once. It must be quick and change nothing. |
| `action` | `ImplementAction(name, (arguments, call) => …)` | After the page's action, in the order the page made its calls | Nothing |
| `source` | `ImplementSource(name, (arguments, call, push) => cancel)` | When the page opens, and again when the arguments change | Values through `push`, and a cancel that runs when the page stops following it |
| `async` | `ImplementAsync(name, (arguments, call) => …)` | When the page reaches `await` | `call.Reply(value)` or `call.Fail(error)`, now or later |

The functions are fixed when the first page opens. `Implement` and the others throw after that. A page that calls a function that isn't there doesn't open: `Open` throws, and the message says which function, and whether it was implemented too late.

`LoomArguments` reads the arguments as `LoomValue`s, and an argument past the end is none. They live only while the body runs: take what you need out of them, such as `ToText()`, before an `await`, and before the body closes the page or opens another in its place. `ToText()` is a `string?`: null when the argument isn't a string. A value back is a `LoomArgument`: a `bool`, `long`, `double` or `string` converts to one, and `LoomArgument.List(…)` and `LoomArgument.Record((name, value), …)` build the others.

### Threads, and a page that closes

`push`, `Reply`, `Fail` and `call.Send` may be called from any thread. What they give reaches the page on the UI thread, in the order they were called:

- A `push` on the UI thread is delivered at once; from another thread, at the UI thread's next turn. A `push` during the source's own body is its first value.
- `Reply` and `Fail` always reach the page at the UI thread's next turn, even when called from the body. The first of them wins, and the rest do nothing.
- A `push` after the cancel, and an answer after the page stopped waiting, are dropped.
- When the page stops waiting, because of its timeout, a reload or `time.cancelAwaits()`, `call.IsCancelled` turns true and the handlers given to `call.OnCancel` run, on the UI thread. A handler given after that runs at once.
- Closing the page runs every source's cancel and cancels every call it was waiting for. Nothing given after that reaches it.

`call.Send(name, values)` runs one of the page's handlers, `on name(…)`, the way a call from C# would: a long call can report how far it got. `call.View` is the view that made the call.

An exception an `async` body throws before it returns fails the call with its message. An `async` lambda doesn't throw to its caller, so catch inside it, as above. In the other kinds an exception goes [to the app](#when-the-apps-code-throws), as in any callback.

## When the app's code throws

An exception in C# code that Loom calls goes to `LoomView.UnhandledException`, a static event for every page. Subscribe once, before the first page opens, from the app's class: a static event keeps what subscribes to it alive, so a page or a window that did would stay in memory.

```csharp
LoomView.UnhandledException += (sender, args) =>
{
    Log.Error(args.Exception);
    args.Handled = true;
};
```

`sender` is the page's `LoomView`, or null for `Localize`, `Formatter` and `Glyph`, which the pages of all windows share. The event comes on the page's UI thread, after the code that threw has ended. If nobody sets `Handled`, or nobody subscribes, the exception goes on as if Loom hadn't caught it, and so does one that the handler itself throws. In an app built as NativeAOT that ends the app. On the ordinary .NET runtime, as in a Debug build, `AppDomain.UnhandledException` hears of it, but don't count on the app ending at once, or on it going on (tried with .NET 9 and 10). With `Handled` set nothing else hears of the exception, so the handler must write the report itself.

The handler may close a page. The page is closed for the app at once, and the engine lets go of it when the update is over. The handler may also write to a page: that arrives after the update, in order. It can't open a page, because the engine may be in the middle of an update. `Open` throws then, and that is an exception of the handler's own. Post it instead:

```csharp
LoomView.UnhandledException += (sender, args) =>
{
    Log.Error(args.Exception);
    args.Handled = true;
    queue.TryEnqueue(() => presenter.Open(new ErrorLoom(args.Exception.Message)));
};
```

`queue` is the page's `DispatcherQueue`. One update can report several exceptions, so an app that opens an error page does so for the first one only.

With `Handled` set, the page goes on:

| What threw | What the page has |
| --- | --- |
| The method of an event, or an `action` | The events after it still come |
| The property of a row in a long list | That row is left out until it changes or is read again, and `PageFault` comes too. The others stay. |
| A `pure` function | What asked for it stops, as after [a mistake of the page](#when-the-page-makes-a-mistake), and `PageFault` comes too |
| A `source` | The same for the page, until the arguments change. A value that it pushed before it threw doesn't count. |
| The cancel of a source | The source has ended |
| `LoomView.Localize` | The key, until `LocaleChanged()` |
| `LoomView.Formatter` | `nil`, until `LocaleChanged()`; 0 for `time.tzOffset()` |
| `LoomView.Glyph` | No picture of that name, until the page opens again |
| `ILoomContents.Make` | An empty place, until its name changes |
| `ILoomContents.Change` | A content whose name changed is dropped and made again; another stays as it is |
| `ILoomContents.Measure` | The size it has with no answer |

When a row throws, Loom reads the rows it had asked for once more, one at a time, to find it. The event comes for each row that throws, and it can come twice for the same row and change.

These exceptions don't come here:

- **In an `async void` method**, before or after its first `await`, an exception goes where any such method's goes in a WinUI app. With CsWinRT 3 that is XAML's `Application.UnhandledException`. With CsWinRT 2 nothing hears of it and the app ends, so catch it inside the method (both tried with Windows App SDK 2.7).
- **In C# code that Loom didn't call**, an exception goes to whoever called it. Setting a property whose `PropertyChanged` makes the page read a state is one example, and `Open` and `Close` are others. After an exception out of either, the page is closed.

## When the page makes a mistake

An index outside its list, a function that calls itself too deep, an expression or a loop that runs out of steps, and a size that isn't a number stop the smallest part of the page around them:

| Where the mistake is | What stops |
| --- | --- |
| In an action | The rest of the action. What it changed before stays, and so does what the page shows. It runs again the next time. |
| In a row, or in its key | That row is left out, and the others stay |
| Anywhere else | The page shows nothing, and has the height 0 where its height is free. It is still open, and its states stay. |

A row or a page comes back by itself when something that it reads changes. `LoomView.PageFault`, a static event for every page, says where the mistake is:

```csharp
LoomView.PageFault += (sender, args) => Log.Warning($"{args.File}:{args.Line} in {args.Component}: {args.Message}");
```

- `sender` is the page's `LoomView`, and `args.Page` is the name of the compiled page, such as `Faults.loomp`. `args.Component` is empty when the mistake isn't in a component.
- `args.Kind` is `Index`, `Number`, `Recursion` or `Steps`. It is `App` for an exception in the app's own code, which `UnhandledException` has heard of too, and `Engine` for a mistake in Loom's engine.
- `args.Stops` says what stopped: `Action`, the rest of an action; `Boundary`, a row or the page, until something that it reads changes; `Port`, the page for good; `Root`, every page of the window for good.
- `args.Message` is the same text for every fault of its kind. `args.Details` is such as `index 7, 3 items`, or `index a text, 3 items` for an index that isn't a number, and for `App` the exception's message. It can quote what a user wrote, so it stays on the device: leave it out of a report that leaves it. `args.ToString()` leaves it out too.
- For a loop, `args.Line` is that of the loop that last went round, which can have ended since.
- A row or a page tells its first mistake once, and again if it has come back and stops again. With several mistakes it tells the next one when the first is repaired. An action tells each kind once for each line, until the page is reloaded or opened again.
- The event comes in the middle of what the page is doing. As in [the other handler](#when-the-apps-code-throws), you may close a page in it, but not open one: post that.
- An exception in the handler goes to `LoomView.UnhandledException` if anybody subscribes to that, and to the debugger's output otherwise. It never ends the app.
- With no subscriber, the mistake is written to the debugger's output in a Debug build.

This needs a compiled file that says where such mistakes can be. The compiler writes one for a page of the new language, but not for one of the old. Without it an index outside its list gives `nil`, the page goes on, and nothing is told. An exception in the app's code stops the same part with or without such a file, and is told.

## While you develop

A Debug build copies the `.loom` files to the output as well, and compiles them when a page opens, so that an edited page reloads while the app runs: its states keep their values when the new page has states of the same name and kind. That takes the DLL from a `debug` folder. A Release build loads only the compiled pages.

## Things to know

- **A C# exception in a callback ends an app built as NativeAOT, unless the app handles it.** See [when the app's code throws](#when-the-apps-code-throws). The callbacks only read what the app already has, so they shouldn't throw.
- **An event may close the page.** Navigating away from a click is normal.
- **Every callback may write to a page and close it.** That goes for `Localize`, a row's property and a `pure` function too. While the engine waits for the answer, writes are kept and arrive after it, in order. `Open` throws in these callbacks, except in `ILoomContents.Measure`, for another presenter.
- **Values are written, not shared.** The page never holds a C# object. Data that changes is given again, and the engine compares it with what it had.
- **Images by name aren't given from C# yet**: an `Image` the app should fill draws nothing.

## A long list

A page that shows every chat gets only the number of them. The engine asks for the rows it needs, about a screen and a half ahead, and nothing exists for the others:

```loom
type Chat { id: int, title: string }

state chats: [Chat] = []

ScrollView {
    List {
        for chat in chats key chat.id {
            Text(chat.title).padding(h: 16, v: 8).onTap { emit("open", chat.id) }
        }
    }
}
```

```csharp
[LoomPage("Chats.loom")]
public sealed partial class ChatsLoom : LoomView<ChatsViewModel>;
```

with `Chats` an `ObservableCollection<Chat>` in the view model, and a method `Open(long id)`. Rows that are added, removed or moved are passed on from `CollectionChanged`. Writing rows allocates nothing.

**Writing a row yourself.** By default each field of a row is read from a property of the item, or from a method of the page that takes the item. When the items are the app's own objects, such as TDLib's `Chat`, a page can fill the whole row in one method instead. For `type Chat` the generator then writes a struct `ChatRow` into the page's class, with a field for each field of the type, and calls the method each time the engine reads a row:

```csharp
[LoomPage("Chats.loom")]
public sealed partial class ChatsLoom : LoomView<ChatsViewModel>
{
    private void Write(Td.Chat chat, ref ChatRow row)
    {
        row.Id = chat.Id;
        row.Title = chat.Title;
    }
}
```

The struct lives on the stack, so a row costs no object, and nothing is read from an item before the engine asks for its row. A field the method leaves alone is 0, `false` or `null`. An `int` is a `long`, a `double` a `double`, an optional field is nullable, a string that isn't optional is `string`, and an `enum` is the C# `enum` the page already maps to it, or one the generator writes beside `ChatRow` if there is none. A row that `Write` fills can't hold a record or a list.

**A row whose content changes.** The engine holds only some of the rows: those on the screen, about a screen and a half around them, and those it needs for a sticky header. For each long list the class has three methods, named after the state:

| Method | What it does |
| --- | --- |
| `ChatsRowHeld(index)` | Whether the engine holds the row |
| `ChatsHeld(from, out first, out count)` | The first row it holds from `from` on, and how many follow it with no gap |
| `ChatsRowChanged(index)` | Tells the engine the row changed, so that it reads it again |

When a chat's title changes, tell the engine only if it holds the row: it reads any other row when it next needs it.

```csharp
if (page.ChatsRowHeld(index))
{
    page.ChatsRowChanged(index);
}
```

None of them allocate. Rows that come and go still go through `CollectionChanged`.

**Where a row is.** `scroll.toRow` in a page looks for a row by its key. For a row that isn't built, the engine reads the rows from the first on, at most 10,000 of them, and doesn't find one further down. An app that knows where its rows are says so instead:

```csharp
protected override LoomRowPlace OnRowWithKey(ulong list, in LoomValue key, out ulong row)
{
    if (list != 1 || key.Kind != LoomValueKind.Int)
    {
        row = 0;
        return LoomRowPlace.Unknown;
    }

    var index = ViewModel.IndexOfChat(key.ToInt64());
    row = (ulong)Math.Max(index, 0);
    return index < 0 ? LoomRowPlace.Nowhere : LoomRowPlace.Found;
}
```

`list` is 1 for the page's first long list, 2 for the second. The key is what the page writes after `key`. The engine compares the key of the row at that place, so a wrong place never scrolls to a wrong row: it looks as if there had been no answer. `LoomRowPlace.Nowhere` is believed: nothing is read, and the page doesn't scroll. So check the list and the kind of the key first, because `ToInt64` is 0 for a text or `nil`. `LoomRowPlace.Unknown` says that the app doesn't know, as the method does when a page leaves it out.

The engine calls `OnRowWithKey` and `OnRows` in the middle of an update, as it does a `pure` function. They must be quick and change nothing: no state, no collection that the page shows, and not the page itself.
