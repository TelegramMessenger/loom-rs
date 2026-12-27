# The C# of a page

`windows/generator` writes half of a page's class, from the page's contract and the app's view model. This page is about pages of the new language, whose first line is `// converted`. Any other page is in the old language, and gets the same C# as before. The tests in `tests/generator` have an example of everything here.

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

## When the app's code throws

An exception in a function of the app goes to `LoomView.UnhandledException`, as in [pages of the old language](../manual/how-to/embed-from-csharp.md#when-the-apps-code-throws). The page goes on only if a handler sets `Handled`. An `extern func` then gives the empty value of its type:

| Type | What the page gets |
| --- | --- |
| `bool`, `int`, `number`, `length`, `string` | `false`, 0, 0, 0, `""` |
| `date` | The start of 1970 |
| `[T]`, `[string: T]` | An empty one |
| `T?` | `nil` |
| an `enum` | The first case that holds nothing. If every case holds something, the first one, with the empty value of that. |
| a `type` | One with every field empty, also a field with a default |
| `color`, `font`, `image` | Nothing: a text keeps its own color and font, and the image is empty. A border with a width is still drawn, in the default color, and a shadow with a radius is black. |
| `paint` | Nothing: no fill and no background |
| `material` | Nothing: the color after `else:` shows |
| `curve` | Nothing: the change comes at once, without an animation |

An exception of an `extern async func` goes to the page's `catch` instead, which gets its message. If the page has no `try` around the call, its action ends there, and the exception goes to `LoomView.UnhandledException` too. A call that the page has cancelled reports nothing.

A function that nobody implemented gives `nil`, whatever its type is.

## Names

A name starts with a capital in C#: `openChat` is `OpenChat`. The build says so where that name is taken, by `LoomView`, `object`, the page's class or another name of the page.

A file's name is taken where the app has a class or a namespace with it. `Parts.loom` beside a folder `Parts` is such a case if a file in the folder has a type or an `extern` outside of a library too, since the folder is a namespace then. A page's class can't be named `Types` if the page has types of its own.

A case that holds a value is a class with a `Value`. If a case itself is named `value`, that property is `Value_` in every case of the enum.

What mentions an `internal` class of the app is `internal` too.

A default is a constant in C#. If it has to be worked out, as `names.count()` does, the app always gives the parameter of a `public func`, and its own class can't lack such a field.
