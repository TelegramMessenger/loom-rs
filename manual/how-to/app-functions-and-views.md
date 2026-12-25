<!-- verified=68e82b7 sources=include/loom.h compiler/src/libraries.rs page/src/view.rs page/src/awaits.rs windows/presenter/loom_presenter.h windows/presenter/Overlay.cpp windows/presenter/app/Loom/LoomView.cs windows/presenter/app/Contents.cs windows/presenter/app/Pages/contents.loom -->
# Give a page the app's own functions and views

A page reaches what only the app has in four ways: functions it calls, live values it follows, modifiers of the app's own, and boxes the app fills with its own drawing or controls. This guide shows each from both sides: what the page writes, and what the app does. The calls are in [`loom.h`](../../include/loom.h), and the format of a library in [library manifests](../reference/library-manifest.md).

## Declare a library

Every function the page calls is in a library the app declares in a JSON manifest:

```json
{
  "name": "chats",
  "functions": [
    { "name": "title", "parameters": ["id"] },
    { "name": "open", "parameters": ["id"], "kind": "action" },
    { "name": "unread", "parameters": ["id"], "kind": "source" },
    { "name": "search", "parameters": ["text"], "kind": "async" }
  ],
  "modifiers": [
    { "name": "sheen", "parameters": ["color"], "optional": 1 }
  ]
}
```

Give it to `loom-compile --library chats.json` when the app builds, and list it in [`loom.json`](../reference/loom-json.md) for the editor. The app lists the same functions by their full names in `LoomApp.functions`; a page that calls one that isn't there doesn't load. In `call` and `subscribe`, the engine names a function by its index in that list.

## A function that returns a value

<!-- fragment -->
```loom
import chats

state chatId = 0

Text(chats.title(chatId))
```

The engine calls `call` whenever the page needs the value, and the app answers at once:

```c
static void call(void* context, uint32_t function, const LoomValue* arguments, size_t count, LoomAnswer* answer)
{
    if (function == TITLE && count == 1) {
        LoomValue title = { .kind = LOOM_VALUE_STRING, .as.string = title_of(arguments[0].as.integer) };
        loom_answer(answer, &title);
    }
}
```

It may be asked again for the same arguments at any update, so it must be quick and change nothing. When what it returns changes for a reason the page can't see, give the page a state that changes with it, or make it a source.

## An action

<!-- fragment -->
```loom
import chats

state chatId = 0

Text("Open").onTap { chats.open(chatId) }
```

An action doesn't call the app at once. When the page's action is done, the call waits in the queue, and `loom_view_next_event` gives a `LOOM_EVENT_CALL` with the function's index in `function`, its `arguments`, and `call` 0. The app does it then. The queue is in the order the page made its calls and emits.

## A live value: a source

<!-- fragment -->
```loom
import chats

state chatId = 0
state unread = 0 from chats.unread(chatId)

Text("\(unread) unread")
```

The state starts at 0. When the page opens, and again whenever `chatId` changes, the engine calls `subscribe` with a new subscription id:

1. The app may answer with the first value at once, with `loom_answer`.
2. Each later value goes to `loom_view_deliver(view, now, subscription, &value)`.
3. When the arguments change, or the page closes, the engine calls `unsubscribe` with the id. A value delivered after that is dropped.

A source needs no `wake` of its own: `loom_view_deliver` runs the page, and it calls `wake` if anything changed.

## A function the page waits for

<!-- fragment -->
```loom
import chats

state query = ""
state found = []
state failed = ""

func search() {
    try {
        found = await chats.search(query)
    } catch error {
        failed = "\(error)"
    }
}

Text("Search").onTap { search() }
```

1. The page's action stops at `await`, and the rest of the page goes on.
2. The app gets a `LOOM_EVENT_CALL` with a `call` id other than 0.
3. The app answers later, on the view's thread, with `loom_view_answer(view, now, call, &value, false)`, and the action goes on from the `await`. With `true` in place of `false`, the value is the error that the page's `catch` gets.
4. If the page stops waiting first, because of a timeout, a reload or `time.cancelAwaits()`, the app gets `LOOM_EVENT_CANCEL` with the same `call`, and may stop what it started. An answer after that is dropped.

A call waits 60 seconds unless the page gives its own timeout. A function declared with `"timeout": null` waits as long as the view lives. An error that no `catch` takes ends the action, and the app gets `LOOM_EVENT_FAILED`, for its log.

## The app's own modifiers

<!-- fragment -->
```loom
import chats

Text("Hello").padding(12).sheen(.accent)
```

The compiler checks the name and the number of arguments against the manifest. The engine does nothing else with it: the item has the app's modifiers in `modifiers`, a list of `[name, arguments...]` in the page's order, and their values follow the states they read, like any other property. When they change, the item's change says `LOOM_CHANGE_CONTENT`. What a sheen is, and when it plays, is the app's.

## A box the app fills: `Media`

<!-- fragment -->
```loom
Media("map").frame(width: 300, height: 200).cornerRadius(12).clip().foreground(.accent)
```

`Media(name)` is an item of the kind `LOOM_ITEM_CONTENT`, with the name, the tint from `.foreground`, and `bounds`, the box inside its padding where the content goes. The page lays it out, styles it, clips it, moves it and animates it like any other item. The app puts its own drawing there, such as a video, a map or a Direct3D surface, or one of its own controls.

When the page gives the box no size, the engine asks the app's `measure` for one. When the content would now like another size, the app calls `loom_view_size_changed(view, item)`, and the next update measures it again.

### With the presenter for XAML

The presenter asks the app for each `Media` through an `ILoomContents`, which the page's class returns from `Contents`:

| Method | When | What the app does |
| --- | --- | --- |
| `Make(view, item)` | The item is new | Returns a XAML element or a compositor visual, with `LoomView.ToNative(…)`, or 0 for nothing. A XAML element goes over the page, inside the item's padding. A visual goes into the item's own visual. |
| `Change(view, item)` | Its name, size, tint or something else changed | Returns whether what it made can show the item now. If not, the presenter calls `Drop` and then `Make`. |
| `Playable(view, item, playable)` | It came on screen, or left it | Starts or stops what moves by itself, such as a video. It stays playable until it is half a screen away, at least 200 points, so that scrolling back and forth doesn't stop and start it. |
| `Drop(view, item)` | It is gone | Lets go of what it made. In an update, every `Drop` comes before any `Make`. |
| `Measure(what, out size)` | The page gave it no size | Answers its size, or `false`. It is also asked about the page's own controls and fields: answer `false` for those. |

[`windows/presenter/app/Contents.cs`](../../windows/presenter/app/Contents.cs) does all five, with a drawn visual, a XAML button, a slider and a text field of the app's own, and [`Pages/contents.loom`](../../windows/presenter/app/Pages/contents.loom) is its page.

`Make` is also asked about each `TextField` and `SearchField`: an app that returns its own text box replaces the presenter's.

**Put the element into a container if you use its transform or its visual.** The presenter animates the `TransformMatrix` and `Opacity` of the element that `Make` returns, so that it moves and fades with its item. XAML refuses that while one of these is in use on the same element, set in code, in XAML or by a style:

- `ElementCompositionPreview.GetElementVisual`, even if only for its `Compositor`, or `SetIsTranslationEnabled`
- `RenderTransform`, `RenderTransformOrigin`, `Projection` or `Transform3D`

The app then crashes with an `UnauthorizedAccessException`. The page may open and look right first: the crash can wait for the first animation of the item, or of something around it. An element at rest isn't safe either: after an animation, the app's own call of `GetElementVisual` on it can throw, and where it works, the next animation crashes the app. Some of XAML's own controls use these on themselves: `AnimatedVisualPlayer`, `AnimatedIcon`, `RatingControl`, `ScrollPresenter`, and `NavigationView` with its items. A control from a library may too.

Return a `Grid` with the element inside:

```csharp
return LoomView.ToNative(new Grid { Children = { player } });
```

The presenter then moves the `Grid`, and the element inside is the app's alone. It fills the `Grid` while its `HorizontalAlignment` and `VerticalAlignment` are `Stretch`, which a `Button`'s aren't unless the app sets them.

An app on WinUI that only needs a `Compositor` can take `CompositionTarget.GetCompositorForCurrentThread()` instead. `SetElementChildVisual` is safe on the element itself. `Opacity`, `Scale` and `Rotation` belong inside the container: the presenter sets `Opacity` to 1 when the item comes to rest, and the other two would change the page's own movement. The presenter also sets the element's place, `Width`, `Height`, `FlowDirection`, `Clip` and `IsHitTestVisible`.

An app may keep the element and give it again. When the page lets it go, the presenter sets `TransformMatrix`, `Opacity`, `Clip` and `IsHitTestVisible` to XAML's defaults if it had changed them; place, size and `FlowDirection` stay as the page last set them.

## From C#

The C# runtime gives pages all four. A project lists its manifests as `LoomLibrary` items, and `LoomLibraries` holds a C# body for each function, by its full name:

```csharp
LoomLibraries.Shared.Implement("chats.title", arguments => store.Title(arguments[0].ToInt64()));
LoomLibraries.Shared.ImplementSource("chats.unread", (arguments, call, push) => store.FollowUnread(arguments[0].ToInt64(), push));
```

`ImplementAction` and `ImplementAsync` take the others. An `async` body answers with `call.Reply` or `call.Fail`, from any thread, and the answer reaches the page on the UI thread. A page that closes cancels what it waits for and ends its sources. The whole of it, with threads, is in [embedding from C#](embed-from-csharp.md#the-apps-own-functions).
