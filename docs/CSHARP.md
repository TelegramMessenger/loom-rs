# The C# of a page

`windows/generator` writes half of a page's class, from the page's contract and the app's view model. It reads version 2 of the contract, which a page gets if its first line is `// converted`. For any other page the build stops with `LOOM0013`. The tests in `tests/generator` have an example of everything here.

The app's half names the page's file, which lies beside it:

```csharp
[Loom.LoomPage("ChatPage.loom")]
public sealed partial class ChatPage : LoomView<ChatViewModel>;
```

A class that inherits `LoomView`, without a view model, has the properties and methods itself.

## How types cross

| In the page | In C# |
| --- | --- |
| `bool`, `string` | the same |
| `int` | `long`; the app's own property or method may take any whole number but a `ulong`, an `nint` or an `nuint` |
| `number`, `length` | `double`; the app's own may be a `float` |
| `date` | `DateTimeOffset`; the app's own may be a number of seconds |
| `color`, `image`, `font`, `material` | `string` |
| `T?` | `T?`, where `null` is `nil`, also for a list; an empty string for a `color?` is `nil` too |
| `[T]`, `[string: T]` | `IReadOnlyList<T>`, `IReadOnlyDictionary<string, T>`; the app's own may be an array, a `List` or another list with an index, or a `Dictionary`, but not a `HashSet` |
| an `enum` | an enum, or an abstract class with a class for each case if a case holds a value |
| a `type`, `Span`, `Frame` | a class |
| `paint` and others without a type in C# | `LoomArgument`, a copy that the app may keep, also of a long list: `Weight = 600`, `Foreground = "accent"` |

The app's own class or enum is used where the view model has one. The others are written:

- **A type of the page** in the class `Types` of the page's class: `ChatPage.Types.Chat`. `using static App.ChatPage.Types;` makes it `Chat`.
- **A type of an imported file** by the same rule, in a class named after the file: `Parts.Types.Item` for `Parts.loom`, in the namespace of its folder. It stays there when the file becomes a page of its own. The types of a file `types.loom` are directly in its class: `Types.Item`, without a second `Types`.
- **A type of the language** in `Loom.Types`: `Loom.Types.Frame`.

The app can add its own members to these classes with a `public static partial class` of the same name.

**A `LoomArgument`** is equal to another one with the same content. C# can keep it, compare it and give it back, but not look into it.

**A `LoomValue`** is gone when the event is over. A method may take one as its parameter, but not in a list or in a class, and a `$parameter` can't be one. The build says so, and `LoomArgument` is right there.

**An app's own class may lack a field** that has a default or may be `nil`. The page then gets the default. A value that goes both ways loses the field: if the page gives `Poll(id: 1, look: .red)` to the app, whose `Poll` has no `Look`, and the app changes the `Id` and gives it back, the page gets the default of `look` and not `.red`. Give the class a `LoomArgument Look` to keep it.

**An app's own class for a type of the language** may have public fields instead of properties, as `Windows.Foundation.Point` has with CsWinRT 3. It may also have a property that the type lacks, such as a `Color` where `Span` has `Foreground`. The page never gets it, and the build warns with `LOOM0028`, at the property. `#pragma warning disable LOOM0028` before the property and `#pragma warning restore LOOM0028` after it turn that off for one place. There is no warning if the page's class writes the type itself, in a method such as `Weight(MySpan item)`.

## Long lists

A list from an `ObservableCollection` stays in the app, and the page asks for the rows that it shows. When the page sends such a list back, in an event, a `$parameter` or an argument of a function, the app gets all its rows, as they are at that moment. That reads every row, so send an id instead where that is enough.

## The app's functions

An `extern library people` becomes the interface `IPeople`, in the app's root namespace. It has the functions of every file that declares a library of that name. Two files may declare the same function only with the same types. An `extern` outside of a library goes into an interface named after its file, and belongs to that file: two files may each have a `title`.

`LoomLibraries.Shared.Implement(new People())` hands them over, before the first page opens; after that it throws. One object can implement several of the interfaces; then name the one that is meant, as in `LoomLibraries.Shared.Implement((IPeople)app)`.

## The app's graphics device

A graphics device takes about 15 MB. An app that has one can let the pages draw on it:

```csharp
[ThreadStatic]
private static CanvasDevice _device;

[ThreadStatic]
private static CompositionGraphicsDevice _graphics;

LoomView.GraphicsDevice = () =>
{
    if (_device == null)
    {
        _device = new CanvasDevice();
        _graphics = CanvasComposition.CreateCompositionGraphicsDevice(CompositionTarget.GetCompositorForCurrentThread(), _device);
    }
    else if (_device.IsDeviceLost())
    {
        _device = new CanvasDevice();
        CanvasComposition.SetCanvasDevice(_graphics, _device);
    }

    return _graphics;
};
```

Set it before the first page opens. The `CompositionGraphicsDevice` is for the pages alone: what the app draws itself goes on another one, which can be made on the same `CanvasDevice`. The function is called once on each UI thread that shows pages. After the device was lost, or a drawing on it failed, it is called every half second until the app has put a working one into the same `CompositionGraphicsDevice`, as the second branch does. An app that keeps the lost device has empty pages. If making the new one throws, `LoomView.UnhandledException` gets the exception, and the function is called again. Null at the first call means that the app has none, and the pages make their own. What later calls return isn't read. Without `GraphicsDevice`, the pages make their own too. [What the app has to keep to](WINDOWS.md#devices).

## When the app's code throws

An exception in a function of the app goes to `LoomView.UnhandledException`, as an exception in a method of the view model does ([when the app's code throws](../manual/how-to/embed-from-csharp.md#when-the-apps-code-throws)). The app goes on only if a handler sets `Handled`.

An `extern func` or an `extern source` that throws then stops what asked for it, like a mistake of the page's own: the rest of an action, a row, or the page. A row or a page comes back when something that it reads changes. `LoomView.PageFault` says where it was, with the exception's message in `Details`: [when the page makes a mistake](../manual/how-to/embed-from-csharp.md#when-the-page-makes-a-mistake).

An exception of an `extern async func` goes to the page's `catch` instead, which gets its message. If the page has no `try` around the call, its action ends there, and the exception goes to `LoomView.UnhandledException` too. A call that the page has cancelled reports nothing.

A function that nobody implemented gives `nil`, whatever its type is.

## Names

A name starts with a capital in C#: `openChat` is `OpenChat`. The build says so where that name is taken, by `LoomView`, `object`, the page's class or another name of the page.

A file's name is taken where the app has a class or a namespace with it. `Parts.loom` beside a folder `Parts` is such a case if a file in the folder has a type or an `extern` outside of a library too, since the folder is a namespace then. A page's class can't be named `Types` if the page has types of its own.

A case that holds a value is a class with a `Value`. If a case itself is named `value`, that property is `Value_` in every case of the enum.

What mentions an `internal` class of the app is `internal` too.

A default is a constant in C#. If it has to be worked out, as `names.count()` does, the app always gives the parameter of a `public func`, and its own class can't lack such a field.
