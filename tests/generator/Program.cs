using System;
using System.IO;
using System.Linq;
using Loom.Generator.Tests;

const string View = "[Loom.LoomPage(\"Page.loom\")] public sealed partial class Screen : Loom.LoomView<Model>";

Case[] cases =
[
    new("everything fits", """
        enum Kind { plain, topLevel }
        type Row { id: int, kind: Kind, note: string?, tags: [string] }
        state sounds = true
        state rows: [Row] = []
        state own = 0
        Text(l10n("Known", l10n("Chats", 2))).onTap { sounds = !sounds; own += 1; emit("open", 1, sounds) }
        """, $$"""
        public enum RowKind { Plain, TopLevel }
        public sealed class Row { public long Id => 1; public RowKind Kind => 0; public IReadOnlyList<string> Tags => null; }
        public class Base { public bool Sounds { get; set; } }
        public sealed class Model : Base { public ObservableCollection<Row> Rows => null; public void Open(int id, bool sounds, string more = null) { } }
        {{View}} { private string Note(Row row) => null; }
        """),

    new("C# has nothing for them", """
        type Row { id: int }
        state inAppSounds: bool = true
        state rows: [Row] = []
        Text("").onTap { emit("open", 1) }
        """, $$"""
        public sealed class Row { private int Id => 1; }
        public sealed class Model { public Row[] Rows => null; }
        {{View}};
        """,
        "Page.loom(1,6) LOOM0003: 'Row' has no property 'Id', for 'Row.id' of the page",
        "Page.loom(2,7) LOOM0001: 'Model' has no property 'InAppSounds', for the page's state 'inAppSounds'",
        "Page.loom(4,23) LOOM0002: 'Model' has no method 'Open(int)', for the page's event 'open'"),

    new("types that don't fit", """
        enum Kind { plain, secret }
        type Row { id: int }
        state sounds = true
        state count = 0
        state kind: Kind = .plain
        state rows: [Row] = []
        state maybe: int? = null
        Text("").onTap { emit("open", "a", 1) }
        """, $$"""
        public enum RowKind { Plain, Hidden }
        public sealed class Row { public string Id => null; }
        public sealed class Model
        {
            public string Sounds => null;
            public double Count => 0;
            public RowKind Kind => 0;
            public List<Row> Rows => null;
            public bool Maybe => false;
            public void Open(long id, int count) { }
            public void Open(string id) { }
        }
        {{View}};
        """,
        "Page.loom(1,6) LOOM0014: 'RowKind' and the page's 'Kind' have different cases: 'Hidden' is only in C#, 'secret' is only in the page",
        "Page.loom(2,6) LOOM0004: 'Row.Id' is 'string', and the page's 'Row.id' is 'int'",
        "Page.loom(3,7) LOOM0004: 'Model.Sounds' is 'string', and the page's 'sounds' is 'bool'",
        "Page.loom(4,7) LOOM0004: 'Model.Count' is 'double', and the page's 'count' is 'int'",
        "Page.loom(7,7) LOOM0004: 'Model.Maybe' is 'bool', and the page's 'maybe' is 'int?'",
        "Page.loom(8,23) LOOM0005: No method 'Open' takes what the page's event 'open' sends: (string, int)"),

    new("types that aren't known", """
        state rows = []
        state raw = []
        VStack { for row, i in slice(rows, 0, 3) key i { Text("").onTap { emit("open", row.id); emit("raw", row.id) } } }
        """, $$"""
        public sealed class Model
        {
            public List<int> Rows => null;
            public Loom.LoomValue Raw => default;
            public void Open(long id) { }
        }
        {{View}} { private void Raw(Loom.LoomValue row) { } }
        """,
        "Page.loom(1,7) LOOM0006: The type of 'rows' isn't known. Write it in the page, as in 'rows: [int]'",
        "Page.loom(3,72) LOOM0007: The type of something that the event 'open' sends isn't known. Write the type of the state it comes from in the page, or take it as a 'LoomValue'"),

    new("states that the page changes", """
        type Row { id: int }
        state sounds = true
        state secret = true
        state rows: [Row] = []
        state count = 0
        Text("").onTap { sounds = !sounds; secret = !secret; rows = []; count += 1 }
        """, $$"""
        public sealed class Row { public int Id => 1; }
        public sealed class Model { public bool Sounds => true; public bool Secret { get; private set; } public List<Row> Rows { get; set; } }
        {{View}};
        """,
        "Page.loom(2,7) LOOM0008: 'Model.Sounds' can't be set, and the page changes its state 'sounds'",
        "Page.loom(3,7) LOOM0008: 'Model.Secret' can't be set, and the page changes its state 'secret'",
        "Page.loom(4,7) LOOM0009: The page changes its state 'rows', and '[Row]' can't be given back to C#"),

    new("a long list", """
        type Chat { id: int, title: string }
        state chats: [Chat] = []
        ScrollView { List { for chat in chats key chat.id { Text(chat.title) } } }
        """, $$"""
        public sealed class Chat { public long Id => 1; public string Title => null; }
        public sealed class Model { public ObservableCollection<Chat> Chats { get; } = new(); }
        {{View}};
        """)
    {
        Writes =
        [
            "public bool ChatsHeld(int from, out int first, out int count) => RowsHeld(_chatsList.List, from, out first, out count);",
            "public bool ChatsRowHeld(int index) => RowHeld(_chatsList.List, index);",
            "public void ChatsRowChanged(int index) => RowChanged(ref _chatsList, index);"
        ]
    },

    new("the number of a long list for the app's own search", """
        type Chat { id: int }
        state chats: [Chat] = []
        state found: [Chat] = []
        ScrollView { List { for chat in chats key chat.id { Text("") } }; List { for chat in found key chat.id { Text("") } } }
        """, $$"""
        public sealed class Chat { public long Id => 1; }
        public sealed class Model { public ObservableCollection<Chat> Chats { get; } = new(); public ObservableCollection<Chat> Found { get; } = new(); }
        public sealed class Own(Model model) : Loom.LoomView<Model>(model)
        {
            protected override Loom.LoomPage Page => null!;
            protected override Loom.LoomRowPlace OnRowWithKey(ulong list, in Loom.LoomValue key, out ulong row) { row = list; return Loom.LoomRowPlace.Found; }
        }
        {{View}}
        {
            protected override Loom.LoomRowPlace OnRowWithKey(ulong list, in Loom.LoomValue key, out ulong row) { row = list; return Loom.LoomRowPlace.Found; }
            public string Numbers()
            {
                _foundList.Renew();
                _foundList.Renew();
                return $"{_foundList.List > uint.MaxValue} {Test.Asked(this, _chatsList.List)} {Test.Asked(this, _foundList.List)}";
            }
        }
        public static unsafe class Test
        {
            public static ulong Asked(Loom.LoomView view, ulong list)
            {
                var asked = (delegate* unmanaged[Cdecl]<void*, Loom.LoomCaller*, ulong, Loom.LoomValue*, ulong*, Loom.LoomRowPlace>)typeof(Loom.LoomView)
                    .GetMethod("RowWithKey", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static)!.MethodHandle.GetFunctionPointer();
                var handle = System.Runtime.InteropServices.GCHandle.Alloc(view);
                var key = Loom.LoomValue.From(1L);
                var caller = new Loom.LoomCaller { Tag = (ulong)System.Runtime.InteropServices.GCHandle.ToIntPtr(handle) };
                ulong row;
                asked(null, &caller, list, &key, &row);
                handle.Free();
                return row;
            }
            public static string Run() => $"{new Screen(new Model()).Numbers()} {Asked(new Own(new Model()), 5000000000)}";
        }
        """)
    {
        Says = "True 1 2 5000000000"
    },

    new("rows that the page writes", """
        enum Kind { plain, secret }
        enum Mood { calm, loud }
        type Chat { id: int, title: string, note: string?, unread: int?, muted: bool, share: double, kind: Kind, mood: Mood? }
        state chats: [Chat] = []
        state kind: Kind = .plain
        ScrollView { List { for chat in chats key chat.id { Text(chat.title) } } }
        """, $$"""
        public enum ChatKind { Plain, Secret }
        public sealed class Chat;
        public sealed class Model { public ObservableCollection<Chat> Chats { get; } = new(); public ChatKind Kind => 0; }
        {{View}} { private void Write(Chat chat, ref ChatRow row) { } }
        """)
    {
        Writes =
        [
            "public struct ChatRow",
            "public long Id;",
            "public string Title;",
            "public string? Note;",
            "public long? Unread;",
            "public bool Muted;",
            "public double Share;",
            "public global::ChatKind Kind;",
            "public global::Screen.Mood? Mood;",
            "public enum Mood",
            "var row = default(ChatRow);\r\n        Write(item, ref row);",
            "fields[1] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"kind\"u8), WriteKind(row.Kind));",
            "fields[2] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"mood\"u8), (row.Mood is { } v2 ? WriteMood(v2) : default));",
            "fields[4] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"note\"u8), (row.Note is { } v4 ? global::Loom.LoomValue.From(Arena.String(v4)) : default));",
            "fields[7] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"unread\"u8), (row.Unread is { } v7 ? global::Loom.LoomValue.From((long)v7) : default));"
        ]
    },

    new("rows from another assembly", """
        type Chat { id: int, title: string }
        type User { id: int, name: string }
        state chats: [Chat] = []
        state users: [User] = []
        Text("")
        """, $$"""
        public sealed class Model { public ObservableCollection<Td.Chat> Chats { get; } = new(); public ObservableCollection<Td.User> Users { get; } = new(); }
        {{View}} { private void Write(Td.Chat chat, ref ChatRow row) { row.Id = chat.Id; row.Title = chat.Title; } }
        """)
    {
        Library = "namespace Td { public sealed class Chat { public long Id { get; set; } public string Title { get; set; } } public sealed class User { public long Id { get; set; } public string Name { get; set; } } }",
        Writes =
        [
            "private global::Loom.LoomValue WriteChat(global::Td.Chat? item)",
            "var row = default(ChatRow);\r\n        Write(item, ref row);",
            "fields[0] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"id\"u8), global::Loom.LoomValue.From((long)row.Id));",
            "fields[0] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"id\"u8), global::Loom.LoomValue.From((long)item.Id));",
            "fields[1] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"name\"u8), global::Loom.LoomValue.From(Arena.String(item.Name)));"
        ]
    },

    new("rows that the page can't write", """
        type Person { name: string }
        type Chat { id: int, sender: Person, tags: [string] }
        type Message { id: int }
        type Topic { id: int }
        state chats: [Chat] = []
        state messages: [Message] = []
        state topics: [Topic] = []
        Text("")
        """, $$"""
        public sealed class Chat;
        public sealed class Model { public ObservableCollection<Chat> Chats { get; } = new(); public List<Chat> Messages => null; public Chat[] Topics => null; }
        {{View}}
        {
            private int Write(Chat chat, ref ChatRow row) => 0;
            private void Write(string message, ref MessageRow row) { }
            private void Write(Chat topic, TopicRow row) { }
        }
        """,
        "Page.loom(2,6) LOOM0015: 'int Screen.Write(Chat chat, ref ChatRow row)' can't write a 'Chat' of the page: it has to be 'void Write(Chat item, ref ChatRow row)'",
        "Page.loom(2,6) LOOM0016: 'Chat.sender' is 'Person', and a row that 'Write' fills holds only bool, int, double, string and enum fields, or optional ones",
        "Page.loom(2,6) LOOM0016: 'Chat.tags' is '[string]', and a row that 'Write' fills holds only bool, int, double, string and enum fields, or optional ones",
        "Page.loom(3,6) LOOM0015: 'void Screen.Write(string message, ref MessageRow row)' can't write a 'Message' of the page: it has to be 'void Write(Chat item, ref MessageRow row)'",
        "Page.loom(4,6) LOOM0015: 'void Screen.Write(Chat topic, TopicRow row)' can't write a 'Topic' of the page: it has to be 'void Write(Chat item, ref TopicRow row)'"),

    new("a view with nullable on", """
        type Chat { id: int, title: string, note: string?, tags: [string] }
        state chats: [Chat] = []
        state pinned: Chat? = null
        state name: string? = null
        state title = ""
        VStack { Text(title).onTap { name = "a"; emit("rename", name) }; ScrollView { List { for chat in chats key chat.id { Text(chat.title) } } } }
        """, $$"""
        public sealed class Chat { public long Id => 1; public string Title => ""; public string? Note => null; public IReadOnlyList<string?> Tags => []; }
        public sealed class Model { public ObservableCollection<Chat>? Chats { get; set; } public Chat? Pinned => null; public string? Name { get; set; } public string Title => ""; public void Rename(string? name) { } }
        {{View}};
        """)
    {
        Writes =
        [
            "#nullable enable",
            "private global::System.Collections.ObjectModel.ObservableCollection<global::Chat>? _chatsRows;",
            "private void ListenChats(global::System.Collections.ObjectModel.ObservableCollection<global::Chat>? rows)",
            "private void OnChatsChanged(object? sender, global::System.Collections.Specialized.NotifyCollectionChangedEventArgs e)",
            "RowsChanged(ref _chatsList, e, _chatsRows!.Count);",
            "protected override void Update(string? property)",
            "private global::Loom.LoomValue WriteChat(global::Chat? item)",
            "private global::Loom.LoomValue WriteStringList(global::System.Collections.Generic.IReadOnlyList<string?>? items, int first, int count)",
            "var item = items![first + i];",
            "ViewModel.Name = arguments[0].ToText();",
            "ViewModel.Rename(arguments[0].ToText());"
        ]
    },

    new("a view with nullable off", """
        type Chat { id: int, title: string }
        state chats: [Chat] = []
        state name: string? = null
        VStack { Text("").onTap { name = "a"; emit("rename", name) }; ScrollView { List { for chat in chats key chat.id { Text(chat.title) } } } }
        """, $$"""
        #nullable disable
        public sealed class Chat { public long Id => 1; public string Title => null; }
        public sealed class Model { public ObservableCollection<Chat> Chats { get; } = new(); public string Name { get; set; } public void Rename(string name) { } }
        {{View}};
        """)
    {
        Writes =
        [
            "private global::System.Collections.ObjectModel.ObservableCollection<global::Chat>? _chatsRows;",
            "ViewModel.Name = arguments[0].ToText();",
            "ViewModel.Rename(arguments[0].ToText());"
        ]
    },

    new("values that can be absent", """
        state name: string? = null
        state note: string? = null
        state title: string? = null
        Text("").onTap { name = "a"; note = "b"; title = "c"; emit("rename", name); emit("label", name) }
        """, $$"""
        public sealed class Model
        {
            public string Name { get; set; } = "";
            public string? Note { get; set; }
            [System.Diagnostics.CodeAnalysis.AllowNull] public string Title { get; set; } = "";
            public void Rename(string name) { }
        #nullable disable
            public void Label(string name) { }
        #nullable restore
        }
        {{View}};
        """,
        "Page.loom.cs(6,19) LOOM0017: 'Model.Name' can be absent: make it 'string?'",
        "Page.loom.cs(9,31) LOOM0017: 'Model.Rename(name)' can be absent: make it 'string?'")
    {
        Writes =
        [
            "ViewModel.Name = arguments[0].ToText()!;",
            "ViewModel.Note = arguments[0].ToText();",
            "ViewModel.Title = arguments[0].ToText();",
            "ViewModel.Rename(arguments[0].ToText()!);",
            "ViewModel.Label(arguments[0].ToText());"
        ]
    },

    new("a page that is its own model", """
        type Row { id: int }
        state sounds = true
        state rows: [Row] = []
        Text("").onTap { sounds = !sounds; emit("open", 1) }
        """, """
        public sealed class Row { public long Id => 1; }
        [Loom.LoomPage("Page.loom")] public sealed partial class Screen : Loom.LoomView { public bool Sounds { get; set; } public Row[] Rows => null; private void Open(int id) { } }
        """)
    {
        Writes =
        [
            "private void UpdateSounds() => Set(\"sounds\"u8, global::Loom.LoomValue.From(Sounds));",
            "private void UpdateRows() => Set(\"rows\"u8, WriteRowList(Rows));"
        ],
        Lacks = ["ViewModel", "base(viewModel)"]
    },

    new("a page that is its own model and lacks a state", """
        state sounds = true
        state volume = 0.5
        Text("").onTap { emit("open") }
        """, """
        [Loom.LoomPage("Page.loom")] public sealed partial class Screen : Loom.LoomView { public bool Sounds => true; }
        """,
        "Page.loom(2,7) LOOM0001: 'Screen' has no property 'Volume', for the page's state 'volume'",
        "Page.loom(3,23) LOOM0002: 'Screen' has no method 'Open()', for the page's event 'open'"),

    new("a string that isn't there", "Text(l10n(\"Unknown\"))", $$"""public sealed class Model; {{View}};""",
        "Page.loom(1,6) LOOM0010: There is no string 'Unknown'"),

    new("no such page", "Text(\"\")", """
        public sealed class Model;
        [Loom.LoomPage("Other.loom")] public sealed partial class Screen : Loom.LoomView<Model>;
        """,
        "Page.loom.cs(5,59) LOOM0011: There is no page 'Other.loom' beside this file, or it isn't a LoomPage item of the project"),

    new("classes of the wrong kind", "Text(\"\")", """
        public sealed class Model;
        [Loom.LoomPage("Page.loom")] public sealed class NotPartial : Loom.LoomView<Model>;
        [Loom.LoomPage("Page.loom")] public sealed partial class NoView;
        """,
        "Page.loom.cs(5,50) LOOM0012: 'NotPartial' has to be a partial class that inherits LoomView or LoomView<T>, and not be inside another class",
        "Page.loom.cs(6,58) LOOM0012: 'NoView' has to be a partial class that inherits LoomView or LoomView<T>, and not be inside another class"),

    new("parameters and the app's own classes", """
        enum Kind { plain, topLevel }
        type Row { id: int, kind: Kind, note: string?, tags: [string] = [], share: number = 0.5, mood: Kind = .topLevel }
        extern color accent
        component Page(rows: [Row], $sounds: bool, width: length = 4, tint: color = .accent, since: date?, $place: Frame) {
            event open(id: int, kind: Kind, note: string?)
            state open = false
            public func search(text: string, kind: Kind, limit: int = 3, all: [Row] = []) { open = true }
            Text("").onTap { sounds = !sounds; place = Frame(x: 1); emit open(1, .plain, nil) }
        }
        """, $$"""
        public enum RowKind { Plain, TopLevel }
        public sealed class Row { public int Id => 1; public RowKind Kind => 0; public string? Note => null; }
        public sealed class Model
        {
            public ObservableCollection<Row> Rows { get; } = new();
            public bool Sounds { get; set; }
            public float Width => 1;
            public string Tint => "accent";
            public DateTimeOffset? Since => null;
            public Loom.LoomArgument Place { get; set; }
            public void Open(int id, RowKind kind, string? note) { }
        }
        {{View}};
        """)
    {
        Component = "Page",
        Writes =
        [
            "fields[0] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"id\"u8), global::Loom.LoomValue.From((long)item.Id));",
            "fields[1] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"kind\"u8), WriteKind(item.Kind));",
            "fields[3] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"tags\"u8), (_default0).Write(Arena));",
            "private static readonly global::Loom.LoomArgument _default0 = global::Loom.LoomArgument.List();",
            "fields[4] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"share\"u8), ((global::Loom.LoomArgument)0.5d).Write(Arena));",
            "fields[5] = new global::Loom.LoomField(global::Loom.LoomString.Constant(\"mood\"u8), ((global::Loom.LoomArgument)\"topLevel\").Write(Arena));",
            "public void Search(string text, global::RowKind kind, long limit = 3L, global::System.Collections.Generic.IReadOnlyList<global::Row>? all = null)",
            "WriteRowList2((all ?? []))",
            "ViewModel.Open((int)arguments[0].ToInt64(), ReadKind(arguments[1]), arguments[2].ToText());"
        ],
        Lacks = ["class Row", "enum Kind", "UpdateOpen"]
    },

    new("classes that the generator writes", """
        enum Kind { plain, topLevel }
        enum Content { text(string), poll(Poll), title([int]), deleted }
        type Poll { question: string, votes: [int] = [], closes: date? }
        type Row { id: int, kind: Kind = .topLevel, content: Content, next: Row?, row: number = 2, counts: [string: int] = [:] }
        component Page(rows: [Row] = [], $row: Row, kinds: [Kind] = [], last: Kind? = nil) {
            event changed(row: Row, all: [Row], content: Content?)
            public func show(row: Row, content: Content = .deleted) { emit changed(row, [row], nil) }
            Text("").onTap { row = {...row, id: 2}; emit changed(row, rows, .text("a")) }
        }
        """, $$"""
        using static Screen.Types;
        public sealed class Model
        {
            public List<Screen.Types.Row> Rows { get; } = new();
            public Screen.Types.Row Row { get; set; } = null!;
            public Screen.Types.Kind[] Kinds => [];
            public Screen.Types.Kind? Last => Screen.Types.Kind.Plain;
            public void Changed(Screen.Types.Row row, IReadOnlyList<Screen.Types.Row> all, Screen.Types.Content? content) { }
        }
        {{View}}
        {
            public unsafe string Round()
            {
                var row = new Row { Id = 7, Content = new Content.Poll(new Poll { Question = "é?", Votes = [1, 2], Closes = DateTimeOffset.UnixEpoch.AddMilliseconds(1500) }), Counts = new Dictionary<string, long> { ["a"] = 3 }, Next = new Row { Id = 8, Kind = Kind.Plain, Content = new Content.Deleted() } };
                var again = ReadRow2(WriteRow(row));
                var poll = ((Content.Poll)again.Content).Value;
                var titled = (Content.Title)ReadContent2(WriteContent(new Content.Title([4, 5])));
                return $"{again.Id} {again.Kind} {again.RowValue} {again.Counts["a"]} {poll.Question} {poll.Votes.Count} {poll.Closes:HH:mm:ss.f} {again.Next!.Id} {again.Next.Kind} {again.Next.Content.GetType().Name} {again.Next.Next == null} {titled.Value[1]}";
            }
        }
        public static class Test { public static string Run() => new Screen(new Model()).Round(); }
        """)
    {
        Component = "Page",
        Says = "7 TopLevel 2 3 é? 2 00:00:01.5 8 Plain Deleted True 5",
        Writes =
        [
            "public required long Id { get; set; }",
            "public global::Screen.Types.Kind Kind { get; set; } = global::Screen.Types.Kind.TopLevel;",
            "public global::Screen.Types.Row? Next { get; set; }",
            "public double RowValue { get; set; } = 2d;",
            "public global::System.Collections.Generic.IReadOnlyList<long> Votes { get; set; } = [];",
            "public void Show(global::Screen.Types.Row row, global::Screen.Types.Content? content = null)",
            "(content ?? new global::Screen.Types.Content.Deleted())"
        ]
    },

    new("the app's own classes come back from the page", """
        type Spot { x: number, y: number, name: string? }
        type Size2 { w: int, h: int = 3 }
        component Page($spot: Spot) {
            event moved(spots: [Spot], size: Size2, names: [string: string], maybe: Spot?)
            Text("").onTap { spot = Spot(x: 1, y: 2); emit moved([spot], Size2(w: 1), ["a": "b"], nil) }
        }
        """, $$"""
        public readonly struct Spot(float x, double y, string? name) { public float X { get; } = x; public double Y { get; } = y; public string? Name { get; } = name; }
        public sealed record Measure { public int W { get; init; } public short H { get; init; } }
        public sealed class Model
        {
            public Spot Spot { get; set; }
            public void Moved(List<Spot> spots, Measure size, Dictionary<string, string> names, Spot? maybe) { }
        }
        {{View}};
        """)
    {
        Component = "Page",
        Writes =
        [
            "return new global::Spot((float)v0.ToDouble(), v1.ToDouble(), v2.ToText());",
            "return new global::Measure() { W = (int)v0.ToInt64(), H = (short)v1.ToInt64() };",
            "return new global::System.Collections.Generic.List<global::Spot>(items);"
        ],
        Lacks = ["class Spot"]
    },

    new("what C# lacks for a parameter", """
        type Row { id: int, name: string }
        component Page(title: string, count: int = 0, $open: bool, rows: [Row], brush: paint = #ff0000) {
            event done(count: int, name: string)
            Text(title).onTap { open = !open; emit done(1, "a") }
        }
        """, $$"""
        public sealed class Row { public int Id => 1; }
        public sealed class Model { public bool Open => true; public List<Row> Rows => null!; public string Brush => ""; public void Done(string count) { } }
        {{View}};
        """,
        "Page.loom(1,1) LOOM0001: 'Model' has no property 'Title', for the page's parameter 'title'",
        "Page.loom(1,1) LOOM0018: 'Model' has no property 'Count', so the page's parameter 'count' keeps its default",
        "Page.loom(1,1) LOOM0008: 'Model.Open' can't be set, and the page changes its parameter 'open'",
        "Page.loom(1,1) LOOM0019: 'brush' is 'paint', which has no type in C#: take it as a 'LoomArgument'",
        "Page.loom(2,1) LOOM0003: 'Row' has no property 'Name', for 'Row.name' of the page",
        "Page.loom(4,5) LOOM0005: No method 'Done' takes what the page's event 'done' sends: (count: int, name: string)")
    {
        Component = "Page"
    },

    new("the app's functions are an interface", """
        import parts from "./Shared/Parts.loom"
        enum Kind { plain, topLevel }
        type Poll { question: string, votes: [int] = [] }
        extern library people {
            func greet(name: string, kind: Kind = .plain) -> string
            func poll(id: int?, all: [string]) -> Poll?
            action note(text: string, push: date)
            source ticks(start: int, push: bool) -> int
            async func find(text: string) -> [Poll]
        }
        extern func alone(token: number) -> Kind
        component Page {
            state t = 0 from people.ticks(3, true)
            state found: [Poll] = []
            Text("\(people.greet("a")) \(t) \(people.poll(1, [])?.question ?? "") \(alone(1) == .plain) \(parts.shared.first().id) \(found.count())")
                .onTap { people.note("a", time.now()); found = await people.find("x") }
        }
        """, $$"""
        public sealed class Model;
        {{View}};
        public sealed class People : App.IPeople
        {
            public string Noted = "";
            public string Greet(string name, Screen.Types.Kind kind) => $"Hi {name} {kind}";
            public Screen.Types.Poll? Poll(long? id, IReadOnlyList<string> all) => id is { } some ? new Screen.Types.Poll { Question = $"{some} {all.Count}" } : null;
            public void Note(string text, DateTimeOffset push) => Noted = $"{text} {push:yyyy}";
            public Action? Ticks(long start, bool push, Action<long> push_) { push_(start + 1); return () => Noted += " ended"; }
            public System.Threading.Tasks.Task<IReadOnlyList<Screen.Types.Poll>> Find(string text, System.Threading.CancellationToken token)
            {
                token.Register(() => Noted += " cancelled " + text);
                return text switch
                {
                    "now" => throw new InvalidOperationException(),
                    "soon" => System.Threading.Tasks.Task.FromException<IReadOnlyList<Screen.Types.Poll>>(new InvalidOperationException()),
                    "unread" => System.Threading.Tasks.Task.FromResult<IReadOnlyList<Screen.Types.Poll>>([null!]),
                    "none" => System.Threading.Tasks.Task.FromResult<IReadOnlyList<Screen.Types.Poll>>([]),
                    _ => new System.Threading.Tasks.TaskCompletionSource<IReadOnlyList<Screen.Types.Poll>>().Task
                };
            }
        }
        public sealed class Rest : IScreen { public Screen.Types.Kind Alone(double token) => Screen.Types.Kind.TopLevel; }
        public sealed class Shared : App.IShared { public App.Shared.Parts.Types.Item First() => new() { Id = 4 }; }
        public static unsafe class Test
        {
            public static string Run()
            {
                var (libraries, people, arena) = (new Loom.LoomLibraries(), new People(), new Loom.LoomArena());
                App.PeopleLibrary.Implement(libraries, people);
                libraries.Implement(new Rest());
                App.SharedLibrary.Implement(libraries, new Shared());
                Loom.LoomArguments Given(params Loom.LoomArgument[] all)
                {
                    var values = arena.Values(all.Length);
                    for (int i = 0; i < all.Length; i++) { values[i] = all[i].Write(arena); }
                    return new Loom.LoomArguments(values, (nuint)all.Length, arena);
                }
                Loom.LoomImplementation Of(string name) { foreach (var one in libraries.Seal()) { if (System.Text.Encoding.UTF8.GetString(one.Name) == name) { return one; } } throw new Exception(name); }
                var greeting = Of("people.greet").Pure!(Given("Bo", "topLevel")).Write(arena).ToText();
                var poll = Of("people.poll").Pure!(Given(5, Loom.LoomArgument.List("a", "b"))).Write(arena)["question"u8].ToText();
                var none = Of("people.poll").Pure!(Given(default(Loom.LoomArgument), Loom.LoomArgument.List())).Write(arena).Kind;
                Of("people.note").Action!(Given("n", 0.0), null!);
                var ticked = 0L;
                var end = Of("people.ticks").Source!(Given(3, true), null!, x => ticked = x.Write(arena).ToInt64());
                end!();
                foreach (var text in new[] { "now", "soon", "unread", "none", "never" })
                {
                    var call = new Loom.LoomCall(new Screen(new Model()), 1, 0, 0);
                    Of("people.find").Async!(Given(text), call);
                    call.Cancel();
                    people.Noted += call.IsCancelled ? " open" : " answered";
                }
                return $"{greeting} {poll} {none} {people.Noted} {ticked} {Of("Page.loom.alone").Pure!(Given(1.0)).Write(arena).ToText()} {Of("shared.first").Pure!(Given()).Write(arena)["id"u8].ToInt64()}";
            }
        }
        """)
    {
        Component = "Page",
        Parts = """
            type Item { id: int }
            extern library shared { func first() -> Item }
            """,
        Says = "Hi Bo TopLevel 5 2 None n 1970 ended answered answered answered answered cancelled never open 4 topLevel 4",
        Writes =
        [
            "global::System.Threading.Tasks.Task<global::System.Collections.Generic.IReadOnlyList<global::Screen.Types.Poll>> Find(string text, global::System.Threading.CancellationToken token);"
        ]
    },

    new("the language's own records", """
        extern library app { func draw(of: Span) -> [Span]
        func unused(of: paint) -> int }
        component Page(spans: [Span], $place: Frame, $corner: Point, side: HorizontalAlignment = .leading) {
            event moved(to: Frame)
            Text("\(app.draw(Span(text: "a")).count())").onTap { place = Frame(x: 1); corner = Point(x: 1, y: 2); emit moved(place) }
        }
        """, $$"""
        public sealed record LoomSpan(string Text, int Weight, bool Italic, string? Link = null);
        public enum Side { Leading, Center, Trailing, Stretch }
        public sealed class Model
        {
            public IReadOnlyList<LoomSpan> Spans => [];
            public Loom.Types.Frame Place { get; set; } = new() { Width = 5 };
            public System.Drawing.PointF Corner { get; set; }
            public Side Side => Side.Center;
            public void Moved(Loom.Types.Frame to) { }
        }
        {{View}}
        {
            public unsafe string Round()
            {
                var place = ReadFrame2(WriteFrame(ViewModel.Place));
                return $"{place.X} {place.Width} {ReadPoint2(WritePoint(new(3, 4))).Y}";
            }
        }
        public static class Test { public static string Run() => new Screen(new Model()).Round(); }
        """)
    {
        Component = "Page",
        Says = "0 5 4",
        Writes =
        [
            "(\"weight\"u8), global::Loom.LoomValue.From((long)item.Weight))",
            "(\"bold\"u8), ((global::Loom.LoomArgument)false).Write(Arena))",
            "(\"size\"u8), default)",
            "public double Width { get; set; } = 0d;",
            "public global::Loom.LoomArgument Weight { get; set; }",
            "public global::Loom.LoomArgument Foreground { get; set; }",
            "long Unused(global::Loom.LoomArgument of);",
            "global::System.Collections.Generic.IReadOnlyList<global::Loom.Types.Span> Draw(global::Loom.Types.Span of);",
            "global::Side.Center =>"
        ],
        Lacks = ["class Point"]
    },

    new("an empty text for a color that may be missing is nil", """
        type Row { id: int, tint: color?, name: string? }
        type Look { tint: color? }
        extern library app { func tint() -> color?
        func tints() -> [color?]
        func rows() -> [Row] }
        component Page(accent: color?, plain: color, title: string?, rows: [Row], marks: [color?], $picked: color?, made: [Row], look: Look) {
            public func show(tint: color?) { picked = tint }
            Text("\(app.tints().count()) \(app.rows().count()) \(rows.count()) \(marks.count()) \(made.count()) \(title ?? "")").foreground(app.tint() ?? look.tint ?? accent ?? plain)
        }
        """, $$"""
        public sealed record Item(long Id, string? Tint, string? Name);
        public sealed class Model
        {
            public string Accent { get; set; } = "";
            public string Plain { get; set; } = "";
            public string Title => "";
            public Item[] Rows => [new(1, "", ""), new(2, "accent", null)];
            public string[] Marks => ["", "accent"];
            public string? Picked { get; set; } = "";
            public List<Screen.Types.Row> Made => [];
            public Version Look => new();
        }
        {{View}}
        {
            private static void Write(Version item, ref LookRow row) => row.Tint = "";

            public unsafe string Round()
            {
                var none = Loom.LoomValueKind.None;
                var first = WriteRow(ViewModel.Rows[0]);
                var second = WriteRow(ViewModel.Rows[1]);
                var marks = WriteColorList(ViewModel.Marks);
                var made = WriteRow2(new() { Id = 1, Tint = "", Name = "" });
                var libraries = new Loom.LoomLibraries();
                App.AppLibrary.Implement(libraries, new Colors());
                var said = "";
                foreach (var one in libraries.Seal())
                {
                    var given = one.Pure!(new Loom.LoomArguments(null, 0, Arena, this)).Write(Arena);
                    said += $" {(given.Count == 0 ? given : given[0].Count == 0 ? given[0] : given[0]["tint"u8]).Kind == none}";
                }
                return $"{WriteLook(ViewModel.Look)["tint"u8].Kind == none} {first["tint"u8].Kind == none} {first["name"u8].Kind == none} {second["tint"u8].ToText()} {marks[0].Kind == none} {marks[1].ToText()} {made["tint"u8].Kind == none} {made["name"u8].Kind == none}{said}";
            }
        }
        public sealed class Colors : App.IApp
        {
            public string? Tint() => "";
            public IReadOnlyList<string?> Tints() => [""];
            public IReadOnlyList<Screen.Types.Row> Rows() => [new() { Id = 1, Tint = "" }];
        }
        public static class Test { public static string Run() => new Screen(new Model()).Round(); }
        """)
    {
        Component = "Page",
        Says = "True True False accent True accent True False True True True"
    },

    new("a property that a type of the language lacks", """
        type Row { id: int }
        component Page(spans: [Span], marks: [Span], own: [Span], corner: Point, rows: [Row]) {
            event moved(to: Point)
            Text("\(spans.count()) \(marks.count()) \(own.count()) \(rows.count())").onTap { emit moved(corner) }
        }
        """, $$"""
        public abstract class Marked { public string Color => ""; }
        public sealed class Mark : Marked { public string Text => ""; public static string Known => ""; private string Hidden => ""; public string this[int index] => ""; }
        public sealed record LoomSpan(string Text)
        {
        #pragma warning disable LOOM0028
            public string Note => "";
        #pragma warning restore LOOM0028
            public string Tint { get; init; } = "";
        }
        public sealed class OwnSpan { public string Text => ""; public bool IsStrong => true; }
        public sealed class Row { public int Id => 1; public string Unused => ""; }
        public sealed class Model
        {
            public LoomSpan[] Spans => [];
            public Mark[] Marks => [];
            public OwnSpan[] Own => [];
            public System.Drawing.PointF Corner => default;
            public Row[] Rows => [];
            public void Moved(System.Drawing.PointF to) { }
        }
        {{View}}
        {
            private static Loom.LoomArgument Weight(OwnSpan item) => item.IsStrong ? "bold" : default;
        }
        public sealed class Other { public LoomSpan[] Spans => []; }
        [Loom.LoomPage("Second.loom")]
        public sealed partial class SecondScreen : Loom.LoomView<Other>;
        """,
        "Page.loom.cs(4,46) LOOM0028: The page never gets 'Marked.Color': the language's 'Span' has only Text, Font, Size, Weight, Bold, Italic, Design, Digits, Foreground, Underline, Strikethrough, Link, Spoiler, Image",
        "Page.loom.cs(11,19) LOOM0028: The page never gets 'LoomSpan.Tint': the language's 'Span' has only Text, Font, Size, Weight, Bold, Italic, Design, Digits, Foreground, Underline, Strikethrough, Link, Spoiler, Image")
    {
        Component = "Page",
        Second = """component Second(spans: [Span]) { Text("\(spans.count())") }"""
    },

    new("public fields hold a type of the language", """
        type Row { id: int }
        component Page($corner: Point, $place: Frame, $end: Point, rows: [Row]) {
            event moved(to: Point)
            Text("\(rows.count())").onTap { corner = Point(x: 1, y: 2); place = Frame(x: 1); end = Point(x: 1, y: 2); emit moved(corner) }
        }
        """, $$"""
        public struct Made(double x, double y) { public double X = x; public double Y = y; }
        public struct Bare { public double X; public double Y; public double Depth; private double Hidden; public static double Shared; public const double Most = 1; }
        public class Area { public float X, Y; public float Width; public float Height; }
        public sealed class Row { public int Id; }
        public sealed class Model
        {
            public Made Corner { get; set; } = new(3, 4);
            public Area Place { get; set; } = new() { X = 5, Height = 6 };
            public Bare End { get; set; } = new() { X = 7, Y = 8 };
            public Row[] Rows => [];
            public void Moved(Made to) { }
        }
        {{View}}
        {
            public unsafe string Round()
            {
                var corner = ReadPoint2(WritePoint(ViewModel.Corner));
                var place = ReadFrame2(WriteFrame(ViewModel.Place));
                var end = ReadPoint4(WritePoint3(ViewModel.End));
                return $"{corner.X} {corner.Y} {place.X} {place.Y} {place.Width} {place.Height} {end.X} {end.Y}";
            }
        }
        public static class Test { public static string Run() => new Screen(new Model()).Round(); }
        """,
        "Page.loom(2,1) LOOM0003: 'Row' has no property 'Id', for 'Row.id' of the page",
        "Page.loom.cs(5,70) LOOM0028: The page never gets 'Bare.Depth': the language's 'Point' has only X, Y")
    {
        Component = "Page",
        Says = "3 4 5 0 0 6 7 8"
    },

    new("two pages share a library and a page's type", """
        import parts from "./Shared/Parts.loom"
        type Row { id: int }
        component Page(row: Row, poll: parts.Poll) { Text("\(parts.people.greet("a")) \(row.id) \(poll.question)") }
        """, $$"""
        public sealed class Model { public Screen.Types.Row Row => null!; public App.Shared.Parts.Types.Poll Poll => null!; }
        {{View}};
        [Loom.LoomPage("Second.loom")]
        public sealed partial class SecondScreen : Loom.LoomView<Other>;
        public sealed class Other { public Screen.Types.Row Row => null!; public App.Shared.Parts.Types.Poll Poll => null!; }
        public sealed class People : App.IPeople
        {
            public string Greet(string name) => name;
            System.Threading.Tasks.Task<App.Shared.Parts.Types.Poll> App.IPeople.Find(App.Shared.Parts.Types.Kind kind, System.Threading.CancellationToken token) => null!;
        }
        public static class Test
        {
            public static string Run()
            {
                var libraries = new Loom.LoomLibraries();
                App.PeopleLibrary.Implement(libraries, new People());
                var names = new List<string>();
                foreach (var one in libraries.Seal()) { names.Add(System.Text.Encoding.UTF8.GetString(one.Name)); }
                return string.Join(" ", names);
            }
        }
        """)
    {
        Component = "Page",
        Parts = """
            enum Kind { plain, topLevel }
            type Poll { question: string }
            extern library people {
                func greet(name: string) -> string
                async func find(kind: Kind) -> Poll
            }
            """,
        Says = "people.greet people.find",
        Second = """
            import page from "./Page.loom"
            import parts from "./Shared/Parts.loom"
            component Second(row: page.Row, poll: parts.Poll) {
                state found: parts.Poll? = nil
                Text("\(row.id) \(poll.question) \(found?.question ?? "")").onTap { found = await parts.people.find(.plain) }
            }
            """
    },

    new("lists of what may be nil, of lists and of themselves", """
        enum Kind { a, b }
        type Row { id: int, tags: [string]? }
        type Comment { id: int, replies: [Comment] }
        type Mine { id: int, replies: [Mine] }
        enum Node { leaf(string), many([Node]) }
        extern library app { func all(of: [int?]) -> [Comment]
        func names(row: Row?) -> [string]?
        func counts() -> [string: int]?
        func row() -> Row }
        component Page(names: [string]?, long: [Mine]?, own: [Mine], empty: [string]) {
            event sent(ints: [int?], rows: [Row?], kinds: [Kind?], deep: [[Row]?], node: Node, mine: [Mine])
            public func ask(p: [string?], more: [string]? = nil) { emit sent([1, nil], [nil], [.a, nil], [nil, []], .many([.leaf("x")]), own) }
            Text("\(app.all([nil]).count()) \((app.names(nil) ?? []).count()) \(app.counts() == nil ? 0 : 1) \(app.row().id)")
        }
        """, $$"""
        using static Screen.Types;
        public sealed class Mine { public long Id { get; set; } public List<Mine> Replies { get; set; } = []; }
        public sealed class Model
        {
            public string Got = "";
            public string[]? Names => null;
            public ObservableCollection<Mine>? Long { get; set; }
            public List<Mine> Own => [];
            public List<string> Empty => null!;
            public void Sent(long?[] ints, IReadOnlyList<Screen.Types.Row?> rows, List<Screen.Types.Kind?> kinds, IReadOnlyList<Screen.Types.Row>?[] deep, Screen.Types.Node node, Mine[] mine) { }
        }
        {{View}}
        {
            public string Round()
            {
                var node = (Node.Many)ReadNode(WriteNode2(new Node.Many([new Node.Leaf("x"), new Node.Many([])])));
                var mine = ReadMine2(WriteMine(new Mine { Id = 1, Replies = [new Mine { Id = 2 }] }));
                var row = WriteRow2(new Row { Id = 1 })["tags"u8].Kind;
                return $"{node.Value.Count} {((Node.Leaf)node.Value[0]).Value} {mine.Replies[0].Id} {row}";
            }

            private Loom.LoomValue WriteNode2(Node node) => node switch
            {
                Node.Leaf one => Arena.Case("Node"u8, "leaf"u8, Loom.LoomValue.From(Arena.String(one.Value))),
                Node.Many one => Arena.Case("Node"u8, "many"u8, Listed(one.Value)),
                _ => default
            };

            private unsafe Loom.LoomValue Listed(IReadOnlyList<Node> all)
            {
                var values = Arena.Values(all.Count);
                for (int i = 0; i < all.Count; i++) { values[i] = WriteNode2(all[i]); }
                return Loom.LoomValue.List(values, all.Count);
            }

            private unsafe Loom.LoomValue WriteRow2(Row row)
            {
                var given = new Loom.LoomArguments(null, 0, Arena);
                return Loom.LoomArgument.Record(("id", row.Id), ("tags", row.Tags == null ? default(Loom.LoomArgument) : "")).Write(Arena);
            }
        }
        public sealed class Answers : App.IApp
        {
            public IReadOnlyList<Screen.Types.Comment> All(IReadOnlyList<long?> of) => [new() { Id = of.Count, Replies = [new() { Id = 5, Replies = [] }] }];
            public IReadOnlyList<string>? Names(Screen.Types.Row? row) => row == null ? null : [];
            public IReadOnlyDictionary<string, long>? Counts() => null;
            public Screen.Types.Row Row() => new() { Id = 1 };
        }
        public static unsafe class Test
        {
            public static string Run()
            {
                var (libraries, arena) = (new Loom.LoomLibraries(), new Loom.LoomArena());
                App.AppLibrary.Implement(libraries, new Answers());
                Loom.LoomValue Call(string name, params Loom.LoomArgument[] all)
                {
                    var values = arena.Values(all.Length);
                    for (int i = 0; i < all.Length; i++) { values[i] = all[i].Write(arena); }
                    foreach (var one in libraries.Seal()) { if (System.Text.Encoding.UTF8.GetString(one.Name) == name) { return one.Pure!(new Loom.LoomArguments(values, (nuint)all.Length, arena)).Write(arena); } }
                    throw new Exception(name);
                }
                var all = Call("app.all", Loom.LoomArgument.List(1, default(Loom.LoomArgument)))[0];
                return $"{new Screen(new Model()).Round()} {all["id"u8].ToInt64()} {all["replies"u8][0]["id"u8].ToInt64()} {Call("app.names", default(Loom.LoomArgument)).Kind} {Call("app.names", Loom.LoomArgument.Record(("id", 1))).Kind} {Call("app.counts").Kind} {Call("app.row")["tags"u8].Kind}";
            }
        }
        """)
    {
        Component = "Page",
        Says = "2 x 2 None 2 5 None Items None None",
        Writes =
        [
            "Set(\"names\"u8, (ViewModel.Names is { } v0 ? WriteStringList(v0) : default));",
            "Set(\"empty\"u8, WriteStringList2(ViewModel.Empty));",
            "Set(\"long\"u8, default(global::Loom.LoomValue));"
        ]
    },

    new("a failed function of the app gives the empty value of its type", """
        enum Kind { small, large }
        enum Content { words(string), many([int]) }
        enum Mixed { held(int), plain, other }
        enum Tree { two(Pair), leaf(int) }
        type Pair { a: Tree, b: Tree }
        type Note { id: int, title: string, size: Kind, look: color?, tags: [string], content: Content = .words("a") }
        extern library app {
            func on() -> bool
            func whole() -> int
            func part() -> number
            func title() -> string
            func at() -> date
            func tags() -> [string]
            func counts() -> [string: int]
            func size() -> Kind
            func content() -> Content
            func mixed() -> Mixed
            func tree() -> Tree
            func pair() -> Pair
            func note() -> Note
            func maybe() -> Note?
            func tint() -> color
            func shade() -> paint
            func frame() -> Frame
        }
        component Page { Text("") }
        """, $$"""
        public sealed class Model;
        {{View}};
        public static class Test
        {
            private static string Told(Loom.LoomValue value)
            {
                switch (value.Kind)
                {
                    case Loom.LoomValueKind.String:
                        return $"'{value.String}'";
                    case Loom.LoomValueKind.Items:
                        return $"[{value.Count}]";
                    case Loom.LoomValueKind.Record:
                        var fields = new List<string>();
                        for (int i = 0; i < value.Count; i++)
                        {
                            var held = value.At(i, out var name);
                            fields.Add($"{name}: {Told(held)}");
                        }
                        return $"({string.Join(", ", fields)})";
                    default:
                        return value.Kind == Loom.LoomValueKind.None ? "nil" : value.Kind == Loom.LoomValueKind.Bool ? $"{value.ToBoolean()}" : $"{value.ToDouble()}";
                }
            }
            public static string Run()
            {
                var (libraries, arena) = (new Loom.LoomLibraries(), new Loom.LoomArena());
                App.AppLibrary.Implement(libraries, null!);
                var all = new List<string>();
                foreach (var one in libraries.Seal())
                {
                    try { one.Pure!(default); all.Add("works"); }
                    catch (NullReferenceException) { all.Add($"{System.Text.Encoding.UTF8.GetString(one.Name)[4..]} {Told(one.Empty.Write(arena))}"); }
                }
                return string.Join("; ", all);
            }
        }
        """)
    {
        Component = "Page",
        Says = "on False; whole 0; part 0; title ''; at 0; tags [0]; counts (); size 'small'; content ($enum: 'Content', $case: 'words', $payload: ''); mixed 'plain'; tree ($enum: 'Tree', $case: 'leaf', $payload: 0); pair (a: ($enum: 'Tree', $case: 'leaf', $payload: 0), b: ($enum: 'Tree', $case: 'leaf', $payload: 0)); note (id: 0, title: '', size: 'small', look: nil, tags: [0], content: ($enum: 'Content', $case: 'words', $payload: '')); maybe nil; tint nil; shade nil; frame (x: 0, y: 0, width: 0, height: 0)"
    },

    new("a long list goes back to the app with its rows", """
        type Row { id: int }
        type Held { of: string, rows: [Row] }
        extern library app { func count(rows: [Row]) -> int }
        component Page(rows: [Row], $kept: [Row]) {
            event picked(all: [Row], held: Held, name: string)
            Text("\(app.count(rows))").onTap { kept = rows; emit picked(rows, Held(of: "a", rows: rows), "b") }
        }
        """, $$"""
        public sealed class Row { public long Id { get; set; } }
        public sealed class Model
        {
            public string Got = "";
            public ObservableCollection<Row> Rows { get; } = [new() { Id = 3 }, new() { Id = 4 }];
            public List<Row> Kept { get; set; } = [];
            public void Picked(List<Row> all, Screen.Types.Held held, string name) => Got = $"{all.Count} {all[1].Id} {held.Of} {held.Rows.Count} {name}";
        }
        {{View}}
        {
            public unsafe string Round()
            {
                UpdateRows();
                ViewModel.Rows.Add(new global::Row { Id = 9 });
                var long2 = Loom.LoomValue.Long(1, 2);
                var values = stackalloc Loom.LoomValue[3];
                var fields = stackalloc Loom.LoomField[2];
                fields[0] = new(Loom.LoomString.Constant("of"u8), Loom.LoomValue.From(Loom.LoomString.Constant("a"u8)));
                fields[1] = new(Loom.LoomString.Constant("rows"u8), long2);
                values[0] = long2;
                values[1] = Loom.LoomValue.Fields(fields, 2);
                values[2] = Loom.LoomValue.From(Loom.LoomString.Constant("b"u8));
                Handle(new Loom.LoomEvent { Kind = Loom.LoomEventKind.Named, Name = Loom.LoomString.Constant("picked"u8), Arguments = values, ArgumentCount = 3 });
                Handle(new Loom.LoomEvent { Kind = Loom.LoomEventKind.State, Name = Loom.LoomString.Constant("kept"u8), Arguments = values, ArgumentCount = 1 });
                var libraries = new Loom.LoomLibraries();
                App.AppLibrary.Implement(libraries, new Counts());
                var count = libraries.Seal()[0].Pure!(new Loom.LoomArguments(values, 1, Arena, this)).Write(Arena).ToInt64();
                return $"{ViewModel.Got} {ViewModel.Kept.Count} {count}";
            }
        }
        public sealed class Counts : App.IApp { public long Count(IReadOnlyList<Screen.Types.Row> rows) => rows.Count * 10 + rows[0].Id; }
        public static class Test { public static string Run() => new Screen(new Model()).Round(); }
        """)
    {
        Component = "Page",
        Says = "3 4 a 3 b 3 33",
        Writes =
        [
            "1 => _rowsRows?.Count ?? 0,",
            "arguments.Whole(0, static x => ReadRowList(x))"
        ]
    },

    new("what has no type in C# is carried as it is", """
        type Poll { id: int, look: paint, soft: paint? = nil }
        enum Look { plain, painted(paint) }
        extern library app { func turn(poll: Poll, look: Look, spans: [Span], own: paint) -> [Span] }
        component Page($poll: Poll, brush: paint = #ff0000) {
            event moved(poll: Poll, spans: [Span], look: Look)
            public func show(look: paint, other: paint? = nil) { emit moved(poll, [], .plain) }
            Text("\(app.turn(poll, .plain, [], brush).count())").onTap { poll = {...poll, id: 2} }
        }
        """, $$"""
        using static Screen.Types;
        public sealed class Model
        {
            public string Got = "";
            public Screen.Types.Poll Poll { get; set; } = new() { Id = 1, Look = "accent" };
            public Loom.LoomArgument Brush => "accent";
            public IReadOnlyList<Loom.Types.Span> Kept = [];
            public Screen.Types.Look Look = null!;
            public void Moved(Screen.Types.Poll poll, IReadOnlyList<Loom.Types.Span> spans, Screen.Types.Look look) => (Poll, Kept, Look) = (poll, spans, look);
        }
        {{View}}
        {
            public unsafe string Round()
            {
                var other = new Loom.LoomArena();
                Loom.LoomArgument linear = Loom.LoomArgument.Case("paint", "linear", Loom.LoomArgument.Record(("colors", Loom.LoomArgument.List("#ff0000", "accent")), ("angle", 0.5)));
                var poll = Loom.LoomArgument.Record(("id", 4), ("look", linear));
                var spans = Loom.LoomArgument.List(Loom.LoomArgument.Record(("text", "a"), ("weight", 600), ("foreground", linear), ("image", "star")));
                var values = other.Values(4);
                (values[0], values[1], values[2], values[3]) = (poll.Write(other), spans.Write(other), Loom.LoomArgument.Case("Look", "painted", linear).Write(other), linear.Write(other));
                Handle(new Loom.LoomEvent { Kind = Loom.LoomEventKind.Named, Name = Loom.LoomString.Constant("moved"u8), Arguments = values, ArgumentCount = 3 });
                var libraries = new Loom.LoomLibraries();
                App.AppLibrary.Implement(libraries, new Turns());
                var swapped = other.Values(4);
                (swapped[0], swapped[1], swapped[2], swapped[3]) = (values[0], values[2], values[1], values[3]);
                var turned = libraries.Seal()[0].Pure!(new Loom.LoomArguments(swapped, 4, other, this));
                Handle(new Loom.LoomEvent { Kind = Loom.LoomEventKind.State, Name = Loom.LoomString.Constant("poll"u8), Arguments = values, ArgumentCount = 1 });
                new Span<byte>(values, 4 * sizeof(Loom.LoomValue)).Fill(0xee);
                other.Dispose();
                var kept = ViewModel.Kept[0];
                var spare = turned.Write(Arena);
                return $"{Said(kept.Foreground)} {kept.Weight.Write(Arena).ToInt64()} {kept.Image} {Said(ViewModel.Poll.Look)} {Said(((Look.Painted)ViewModel.Look).Value)} {spare.Count} {Said(Loom.LoomArgument.Copy(spare[1]["foreground"u8]))} {spare[0]["weight"u8].ToText()} {ViewModel.Poll.Soft.Write(Arena).Kind}";
            }

            private string Said(Loom.LoomArgument paint)
            {
                var value = paint.Write(Arena);
                return $"{value["$case"u8].ToText()}:{value["$payload"u8]["colors"u8][1].ToText()}:{value["$payload"u8]["angle"u8].ToDouble() == 0.5}";
            }
        }
        public sealed class Turns : App.IApp
        {
            public IReadOnlyList<Loom.Types.Span> Turn(Screen.Types.Poll poll, Screen.Types.Look look, IReadOnlyList<Loom.Types.Span> spans, Loom.LoomArgument own)
                => [new() { Text = "new", Weight = "bold" }, new() { Text = "old", Foreground = own }];
        }
        public static class Test { public static string Run() => new Screen(new Model()).Round(); }
        """)
    {
        Component = "Page",
        Says = "linear:accent:True 600 star linear:accent:True linear:accent:True 2 linear:accent:True bold None",
        Writes =
        [
            "public required global::Loom.LoomArgument Look { get; set; }",
            "public void Show(global::Loom.LoomArgument look, global::Loom.LoomArgument other = default)"
        ]
    },

    new("functions with one name in two files", """
        import one from "./One/names.loom"
        import two from "./Two/names.loom"
        extern func title(name: string) -> string
        component Page { Text("\(title("a")) \(one.title(1)) \(two.title(true)) \(one.people.find(1)) \(two.people.ask(2))") }
        """, $$"""
        public sealed class Model;
        {{View}};
        [Loom.LoomPage("Second.loom")]
        public sealed partial class SecondScreen : Loom.LoomView<Model>;
        public sealed class Everything : IScreen, App.One.INames, App.Two.INames, App.IPeople, ISecondScreen
        {
            public string Title(string name) => "page " + name;
            public string Title(long id) => "one " + id;
            public string Title(bool on) => "two " + on;
            public long Find(long id) => id;
            public long Ask(long id) => -id;
        }
        public static class Test
        {
            public static string Run()
            {
                var (libraries, all) = (new Loom.LoomLibraries(), new Everything());
                libraries.Implement((IScreen)all);
                libraries.Implement((ISecondScreen)all);
                App.One.NamesLibrary.Implement(libraries, all);
                App.Two.NamesLibrary.Implement(libraries, all);
                App.PeopleLibrary.Implement(libraries, all);
                var names = new List<string>();
                foreach (var one in libraries.Seal()) { names.Add(System.Text.Encoding.UTF8.GetString(one.Name)); }
                return string.Join(" ", names);
            }
        }
        """)
    {
        Component = "Page",
        Others =
        [
            ("One/names.loom", "extern func title(id: int) -> string\nextern library people { func find(id: int) -> int }"),
            ("Two/names.loom", "extern func title(on: bool) -> string\nextern library people { func ask(id: int) -> int }")
        ],
        Second = """
            import one from "./One/names.loom"
            extern func title(id: int) -> string
            component Second { Text("\(title(1)) \(one.title(1))") }
            """,
        Says = "Page.loom.title Second.loom.title One/names.loom.title Two/names.loom.title people.find people.ask"
    },

    new("one function in two ways", """
        import one from "./One.loom"
        import two from "./Two.loom"
        component Page { Text("\(one.people.find(1)) \(two.people.find("a"))") }
        """, $$"""
        public sealed class Model;
        {{View}};
        """,
        "Two.loom(3,3) LOOM0022: The app's function 'people.find' is declared in two ways: 'func(int) -> int' and 'func(string) -> int'")
    {
        Component = "Page",
        Others =
        [
            ("One.loom", "extern library people { func find(id: int) -> int }"),
            ("Two.loom", "extern library people {\n  func find(id: string) -> int }")
        ]
    },

    new("what isn't public stays so", """
        type Row { id: int }
        type Held { rows: [Row] }
        type Poll { id: int }
        extern library app { func poll() -> Poll }
        component Page(row: Row) {
            event sent(held: Held)
            public func show(row: Row) {}
            public func open(poll: Poll) {}
            Text("\(app.poll().id)").onTap { emit sent(Held(rows: [])) }
        }
        """, $$"""
        internal sealed class Row { public long Id { get; set; } }
        internal sealed class Poll { public long Id { get; set; } }
        public sealed class Model
        {
            public string Got = "";
            internal Row Row { get; } = new();
            internal void Sent(Screen.Types.Held held) => Got = $"{held.Rows.Count}";
        }
        {{View}};
        """)
    {
        Component = "Page",
        Writes = ["internal void Show(global::Row row)", "public void Open(global::Screen.Types.Poll poll)", "public interface IApp"]
    },

    new("a class that isn't public has functions of its own", """
        type Poll { id: int }
        extern func one() -> Poll
        extern library app { func poll() -> Poll }
        component Page { Text("\(app.poll().id) \(one().id)") }
        """, """
        internal sealed class Model;
        [Loom.LoomPage("Page.loom")]
        internal sealed partial class Screen : Loom.LoomView<Model>;
        """)
    {
        Component = "Page",
        Writes = ["internal interface IApp", "internal static class AppLibrary", "internal interface IScreen", "internal static class ScreenLibrary"]
    },

    new("names that C# reads otherwise", """
        type User { userId: int, userid: int, _: int }
        component Page(title: string, count: int, हिन्दी: string, $user: User) {
            event sent(_: int)
            public func updateTitle() {}
            public func updateCount(values: int, v0: string) {}
            Text(title).onTap { emit sent(1); user = {...user, userid: 2} }
        }
        """, $$"""
        public sealed class User { public long UserId { get; set; } public long Userid { get; set; } public long _ { get; set; } }
        public sealed class Model
        {
            public string Title => "";
            public int Count => 1;
            public string हिन्दी => "";
            public User User { get; set; } = new();
            public void Sent(long id) { }
        }
        {{View}};
        """)
    {
        Component = "Page",
        Writes = ["private void UpdateTitle_() =>", "private void UpdateCount() =>", "public void UpdateCount(long values, string v0)", "var values_ = stackalloc", "ViewModel.हिन्दी"]
    },

    new("names that are taken in C#", """
        enum Mode { a, b }
        type Show { user_id: int, userId: int }
        type Sum { toString: int }
        component Page($mode: Mode, sum: Sum) {
            public func update() {}
            public func close() {}
            public func getType() {}
            public func open_it() {}
            public func openIt() {}
            public func show(what: Show) {}
            public func types() {}
            Text("")
        }
        """, $$"""
        public sealed class Model { public Screen.Types.Mode Mode { get; set; } public Screen.Types.Sum Sum => null!; }
        [Loom.LoomPage("Page.loom")]
        public sealed partial class Screen : Loom.LoomView<Model>;
        """,
        "Page.loom(3,1) LOOM0021: 'Show.userId' becomes 'UserId' in C#, which is the name of 'Show.user_id': give it another name",
        "Page.loom(4,1) LOOM0021: 'Sum.toString' becomes 'ToString' in C#, which is the name of 'object.ToString': give it another name",
        "Page.loom(6,5) LOOM0021: 'update' becomes 'Update' in C#, which is the name of 'LoomView.Update': give it another name",
        "Page.loom(7,5) LOOM0021: 'close' becomes 'Close' in C#, which is the name of 'LoomView.Close': give it another name",
        "Page.loom(8,5) LOOM0021: 'getType' becomes 'GetType' in C#, which is the name of 'object.GetType': give it another name",
        "Page.loom(10,5) LOOM0021: 'openIt' becomes 'OpenIt' in C#, which is the name of the page's 'open_it': give it another name",
        "Page.loom(12,5) LOOM0021: 'types' becomes 'Types' in C#, which is the name of the class for the page's types: give it another name")
    {
        Component = "Page",
        IsWrong = true
    },

    new("two classes for one page", """
        type Row { id: int }
        extern func turn(row: Row) -> Row
        component Page(row: Row) { event sent(row: Row)
            Text("\(turn(row).id)").onTap { emit sent(row) } }
        """, $$"""
        public sealed class Model { public Screen.Types.Row Row => new() { Id = 1 }; public void Sent(Screen.Types.Row row) { } }
        public sealed class Other { public OtherScreen.Types.Row Row => new() { Id = 1 }; public void Sent(OtherScreen.Types.Row row) { } }
        {{View}};
        [Loom.LoomPage("Page.loom")]
        public sealed partial class OtherScreen : Loom.LoomView<Other>;
        """)
    {
        Component = "Page",
        Writes = ["global::Screen.Types.Row Turn(global::Screen.Types.Row row);"],
        Lacks = ["IOtherScreen"]
    },

    new("a class that isn't found", """
        type Row { id: int }
        state row: Row? = nil
        Text("\(row?.id ?? 0)")
        """, $$"""
        public sealed class Model { public Row Row => null!; }
        {{View}};
        """,
        "Page.loom(2,7) LOOM0004: 'Model.Row' is 'Row', and the page's 'row' is 'Row?'"),

    new("a page with a warning is written once", """
        component Page(title: string = "a") { Text(title) }
        """, $$"""
        public sealed class Model;
        {{View}};
        """,
        "Page.loom(1,1) LOOM0018: 'Model' has no property 'Title', so the page's parameter 'title' keeps its default")
    {
        Component = "Page",
        IsCached = true
    },

    new("defaults that are worked out", """
        type Row { id: int, size: int = 2 + 3, wide: int = "abc".count() }
        component Page(row: Row) {
            public func show(size: int = 2 * 4) {}
            public func hide(size: int = "abc".count()) {}
            Text("")
        }
        """, $$"""
        public sealed class Row { public long Id { get; set; } }
        public sealed class Model { public Row Row => new(); }
        {{View}};
        """,
        "Page.loom(2,1) LOOM0023: 'Row' has no property 'Wide', and the default of 'Row.wide' has to be worked out, which C# can't do",
        "Page.loom(5,5) LOOM0024: The default of 'hide(size)' has to be worked out, which C# can't do, so the app always gives it")
    {
        Component = "Page",
        Writes = ["public void Show(long size = 8L)", "public void Hide(long size)"]
    },

    new("a file and a class of the app with one name", """
        import one from "./my-parts.loom"
        import two from "./myParts.loom"
        import chat from "./Chat.loom"
        component Page(first: one.Item, second: two.Other, third: chat.Item) { Text("") }
        """, $$"""
        public sealed class Model { public App.MyParts.Types.Item First => null!; public App.MyParts.Types.Other Second => null!; public App.Chat.Types.Item Third => null!; }
        {{View}};
        namespace App { public sealed class Chat; }
        """,
        "Chat.loom(2,1) LOOM0021: 'Chat.loom' becomes 'Chat' in C#, which is the name of the app's own 'Chat': give it another name",
        "myParts.loom(2,1) LOOM0021: 'myParts.loom' becomes 'MyParts' in C#, which is the name of the file 'my-parts.loom': give it another name")
    {
        Component = "Page",
        Others = [("my-parts.loom", "type Item { id: int }"), ("myParts.loom", "type Other { id: int }"), ("Chat.loom", "type Item { id: int }")],
        IsWrong = true
    },

    new("names that differ only in upper and lower case", """
        import parts from "./Parts.loom"
        extern library people { func one() -> parts.Row }
        extern library peoplE { func two() -> parts.ROW }
        component Page(row: parts.Row, other: parts.ROW) { Text("\(people.one().id) \(peoplE.two().id)") }
        """, $$"""
        public sealed class Model { public App.Parts.Types.Row Row => null!; public App.Parts.Types.ROW Other => null!; }
        {{View}};
        [Loom.LoomPage("Second.loom")]
        public sealed partial class SCREEN : Loom.LoomView<Empty>;
        public sealed class Empty;
        """)
    {
        Component = "Page",
        Others = [("Parts.loom", "type Row { id: int }\ntype ROW { id: int }")],
        Second = "component Second { Text(\"\") }",
        Writes = ["public sealed class Row", "public sealed class ROW", "interface IPeople", "interface IPeoplE", "partial class SCREEN"]
    },

    new("types beside what the page's class has", """
        enum Mode { a, b }
        enum Show { all, some }
        type Poll { id: int }
        type Screen { id: int }
        extern library app {
            func mode() -> Mode
            func show() -> Show
            func poll() -> Poll
            func screen() -> Screen
        }
        component Page(mode: string, poll: Poll) {
            public func show(id: int) {}
            Text("\(app.mode() == .a) \(app.show() == .all) \(app.poll().id) \(app.screen().id)")
        }
        """, """
        [Loom.LoomPage("Page.loom")]
        public sealed partial class Screen : Loom.LoomView
        {
            public string Mode => "";
            public Poll Poll { get; } = new() { Id = 5 };
        }
        public sealed class Poll { public long Id { get; set; } }
        public sealed class Answers : App.IApp
        {
            public Screen.Types.Mode Mode() => Screen.Types.Mode.B;
            public Screen.Types.Show Show() => default;
            public Screen.Types.Poll Poll() => new() { Id = 1 };
            public Screen.Types.Screen Screen() => new() { Id = 1 };
        }
        """)
    {
        Component = "Page",
        Writes = ["public void Show(long id)", "global::Screen.Types.Screen Screen();"]
    },

    new("the app's own class inside the page's, and one of a library", """
        type Poll { id: int }
        extern library app { func poll() -> Poll }
        component Page(poll: Poll) { Text("\(app.poll().id) \(poll.id)") }
        """, """
        public sealed class Model { public Screen.Poll Poll => new(); }
        [Loom.LoomPage("Page.loom")]
        public sealed partial class Screen : Loom.LoomView<Model>
        {
            public sealed class Poll { public long Id => 1; }
        }
        """)
    {
        Component = "Page",
        Writes = ["private global::Loom.LoomValue WritePoll(global::Screen.Poll? item)", "global::Screen.Types.Poll Poll();"]
    },

    new("a page's class that has its own Types", """
        type Poll { id: int }
        extern library app { func poll() -> Poll }
        component Page(types: int) { Text("\(app.poll().id)") }
        """, """
        [Loom.LoomPage("Page.loom")]
        public sealed partial class Screen : Loom.LoomView
        {
            public long Types => 1;
        }
        """,
        "Page.loom(2,1) LOOM0026: The types of 'Screen' go into the class 'Screen.Types', and that is the name of 'Screen.Types': give that another name")
    {
        Component = "Page",
        IsWrong = true
    },

    new("a file with a type of its own name, and one that the app adds to", """
        import poll from "./Poll.loom"
        import parts from "./Parts.loom"
        import taken from "./Taken.loom"
        component Page(first: poll.Poll, second: parts.Item, third: taken.Item) { Text("") }
        """, $$"""
        public sealed class Model { public App.Poll.Types.Poll First => null!; public App.Parts.Types.Item Second => null!; public App.Taken.Types.Item Third => null!; }
        {{View}};
        namespace App
        {
            public static partial class Parts
            {
                public static int Count => 1;
                public static partial class Types { public static Item Empty => new() { Id = Count }; }
            }
            public static partial class Taken { public static int Types => 1; }
        }
        """,
        "Taken.loom(2,1) LOOM0026: The types of 'Taken.loom' go into the class 'Taken.Types', and that is the name of 'App.Taken.Types': give that another name")
    {
        Component = "Page",
        Others = [("Poll.loom", "type Poll { id: int }"), ("Parts.loom", "type Item { id: int }"), ("Taken.loom", "type Item { id: int }")],
        Writes = ["public sealed class Poll", "public static partial class Poll"],
        IsWrong = true
    },

    new("the app adds to the page's Types", """
        type Poll { id: int }
        type Row { id: int }
        component Page(poll: Poll, row: Row) {
            public func types() {}
            Text("")
        }
        """, """
        public sealed class Model { public Screen.Types.Poll Poll => null!; public Screen.Types.Row Row => null!; }
        [Loom.LoomPage("Page.loom")]
        public sealed partial class Screen : Loom.LoomView<Model>
        {
            public static partial class Types { public sealed class Row { public long Id => 1; } }
            private Types.Poll? _poll;
            public object? Kept => _poll ??= null;
        }
        """,
        "Page.loom(5,5) LOOM0021: 'types' becomes 'Types' in C#, which is the name of 'Screen.Types': give it another name")
    {
        Component = "Page",
        IsWrong = true,
        Lacks = ["class Row"]
    },

    new("a file beside a folder or a namespace of its name", """
        import parts from "./Parts.loom"
        import names from "./Parts/Names.loom"
        import settings from "./Settings.loom"
        import inner from "./Chat/Inner.loom"
        component Page(first: parts.Item, second: names.Item, third: settings.Item, fourth: inner.Item) { Text("") }
        """, $$"""
        public sealed class Model { public App.Parts.Types.Item First => null!; public App.Parts.Names.Types.Item Second => null!; public App.Settings.Types.Item Third => null!; public App.Chat.Inner.Types.Item Fourth => null!; }
        {{View}};
        namespace App { public sealed class Chat; }
        namespace App.Settings { public sealed class Sounds; }
        """,
        "Settings.loom(2,1) LOOM0021: 'Settings.loom' becomes 'Settings' in C#, which is the name of the namespace 'App.Settings': give it another name",
        "Inner.loom(2,1) LOOM0021: 'Chat/' becomes 'App.Chat' in C#, which is the name of the app's own 'App.Chat': give it another name",
        "Parts.loom(2,1) LOOM0021: 'Parts.loom' becomes 'Parts' in C#, which is the name of the namespace 'App.Parts': give it another name")
    {
        Component = "Page",
        Others = [("Parts.loom", "type Item { id: int }"), ("Parts/Names.loom", "type Item { id: int }"), ("Settings.loom", "type Item { id: int }"), ("Chat/Inner.loom", "type Item { id: int }\nextern func title() -> string")],
        IsWrong = true
    },

    new("a file and a page's class named Types", """
        import types from "./types.loom"
        type Own { id: int }
        component Page(first: types.Item, second: Own) { Text("") }
        """, """
        public sealed class Model { public App.Types.Item First => App.Types.Empty; public Types.Types.Own Second => null!; }
        [Loom.LoomPage("Page.loom")]
        public sealed partial class Types : Loom.LoomView<Model>;
        namespace App { public static partial class Types { public static Item Empty => new() { Id = 1 }; } }
        """,
        "Page.loom(3,1) LOOM0026: The types of 'Types' go into the class 'Types.Types', and that is the name of 'Types': give that another name")
    {
        Component = "Page",
        Others = [("types.loom", "type Item { id: int }")],
        Writes = ["public static partial class Types\r\n    {\r\n        public sealed class Item"],
        IsWrong = true
    },

    new("a page without types of its own has a function types", """
        import parts from "./Parts.loom"
        component Page(first: parts.Item) {
            public func types() {}
            Text("")
        }
        """, $$"""
        public sealed class Model { public App.Parts.Types.Item First => null!; }
        {{View}};
        """)
    {
        Component = "Page",
        Others = [("Parts.loom", "type Item { id: int }")],
        Writes = ["public void Types()"]
    },

    new("a long list that the app takes as it is", """
        type Row { id: int }
        type Held { of: string, rows: [Row] }
        component Page(rows: [Row], $kept: [Row]) {
            event picked(all: [Row], held: Held, own: Held)
            Text("").onTap { kept = rows; emit picked(rows, Held(of: "a", rows: rows), Held(of: "b", rows: [])) }
        }
        """, $$"""
        public sealed class Row { public long Id { get; set; } }
        public sealed class Own { public string Of { get; set; } = ""; public Loom.LoomArgument Rows { get; set; } }
        public sealed class Model
        {
            public Loom.LoomArgument[] Got = [];
            public ObservableCollection<Row> Rows { get; } = [new() { Id = 3 }, new() { Id = 4 }];
            public Loom.LoomArgument Kept { get; set; }
            public void Picked(Loom.LoomArgument all, Own held, Loom.LoomArgument own) => Got = [all, held.Rows, own];
        }
        {{View}}
        {
            public unsafe string Round()
            {
                UpdateRows();
                var values = stackalloc Loom.LoomValue[3];
                var fields = stackalloc Loom.LoomField[2];
                fields[0] = new(Loom.LoomString.Constant("of"u8), Loom.LoomValue.From(Loom.LoomString.Constant("a"u8)));
                fields[1] = new(Loom.LoomString.Constant("rows"u8), Loom.LoomValue.Long(1, 2));
                values[0] = Loom.LoomValue.Long(1, 2);
                values[1] = values[2] = Loom.LoomValue.Fields(fields, 2);
                Handle(new Loom.LoomEvent { Kind = Loom.LoomEventKind.Named, Name = Loom.LoomString.Constant("picked"u8), Arguments = values, ArgumentCount = 3 });
                Handle(new Loom.LoomEvent { Kind = Loom.LoomEventKind.State, Name = Loom.LoomString.Constant("kept"u8), Arguments = values, ArgumentCount = 1 });
                ViewModel.Rows.Clear();
                Loom.LoomValue[] all = [ViewModel.Got[0].Write(Arena), ViewModel.Got[1].Write(Arena), ViewModel.Got[2].Write(Arena)["rows"u8], ViewModel.Kept.Write(Arena)];
                return string.Join(" ", Array.ConvertAll(all, x => $"{x.Kind} {x[1]["id"u8].ToInt64()}"));
            }
        }
        public static class Test { public static string Run() => new Screen(new Model()).Round(); }
        """)
    {
        Component = "Page",
        Says = "Items 4 Items 4 Items 4 Items 4"
    },

    new("arguments are equal when what they hold is", """
        component Page { Text("") }
        """, $$"""
        public sealed class Model;
        {{View}};
        public static class Test
        {
            private static Loom.LoomArgument Made(string color, double angle) => Loom.LoomArgument.Case("paint", "linear", Loom.LoomArgument.Record(("colors", Loom.LoomArgument.List(color, true, 1L)), ("angle", angle)));

            public static unsafe string Run()
            {
                var arena = new Loom.LoomArena();
                var (one, other, turned) = (Made("accent", 0.5), Made("accent", 0.5), Made("accent", 0.6));
                object[] same = [one.Equals(other), one.GetHashCode() == other.GetHashCode(), one.Equals(Loom.LoomArgument.Copy(other.Write(arena))), Loom.LoomArgument.None.Equals(default), ((Loom.LoomArgument)"").Equals("")];
                object[] apart = [one.Equals(turned), one.Equals(Made("red", 0.5)), one.Equals(default), Loom.LoomArgument.List().Equals(default), Loom.LoomArgument.List().Equals(Loom.LoomArgument.Record()), ((Loom.LoomArgument)"").Equals(default)];
                return $"{string.Join(" ", same)} | {string.Join(" ", apart)}";
            }
        }
        """)
    {
        Component = "Page",
        Says = "True True True True True | False False False False False False"
    },

    new("values that are gone after the event", """
        type Row { id: int }
        type Held { of: string, rows: [Row] }
        type Look { looks: [paint] }
        component Page($kept: [Row], $place: Frame?, $looks: [paint]) {
            event picked(rows: [Row])
            event held(held: Held)
            event raw(rows: [Row])
            event painted(looks: [paint])
            event look(look: Look)
            Text("").onTap { kept = []; place = nil; looks = []; emit picked([]); emit held(Held(of: "", rows: [])); emit raw([]); emit painted([]); emit look(Look(looks: [])) }
        }
        """, $$"""
        public sealed class Own { public string Of { get; set; } = ""; public Loom.LoomValue Rows { get; set; } }
        public sealed class OwnLook { public IReadOnlyList<Loom.LoomValue> Looks { get; set; } = []; }
        public sealed class Model
        {
            public IReadOnlyList<Loom.LoomValue> Looks { get; set; } = [];
            public void Painted(IReadOnlyList<Loom.LoomValue> looks) { }
            public void Look(OwnLook look) { }
            public Loom.LoomValue Kept { get; set; }
            public Loom.LoomValue? Place { get; set; }
            public void Picked(IReadOnlyList<Loom.LoomValue> rows) { }
            public void Held(Own held) { }
            public void Raw(Loom.LoomValue rows) { }
        }
        {{View}};
        """,
        "Page.loom(1,1) LOOM0027: 'Model.Kept' holds a 'LoomValue', which is gone when the event is over: make it a 'LoomArgument'",
        "Page.loom(1,1) LOOM0027: 'Model.Place' holds a 'LoomValue', which is gone when the event is over: make it a 'LoomArgument'",
        "Page.loom(1,1) LOOM0027: 'Model.Looks' holds a 'LoomValue', which is gone when the event is over: make it a 'LoomArgument'",
        "Page.loom(3,1) LOOM0027: 'Own.Rows' holds a 'LoomValue', which is gone when the event is over: make it a 'LoomArgument'",
        "Page.loom(4,1) LOOM0027: 'OwnLook.Looks' holds a 'LoomValue', which is gone when the event is over: make it a 'LoomArgument'",
        "Page.loom(6,5) LOOM0027: 'Model.Picked(rows)' holds a 'LoomValue', which is gone when the event is over: make it a 'LoomArgument'",
        "Page.loom(9,5) LOOM0027: 'Model.Painted(looks)' holds a 'LoomValue', which is gone when the event is over: make it a 'LoomArgument'")
    {
        Component = "Page"
    },

    new("cases with the names of what they hold", """
        enum C { value(int), held, words(string) }
        enum D { value(int), other(int) }
        component Page(c: C, d: D) { Text("") }
        """, """
        using static Screen.Types;
        public sealed class Model { public C C => new C.Value(1); public D D => new D.Other(2); }
        [Loom.LoomPage("Page.loom")]
        public sealed partial class Screen : Loom.LoomView<Model>;
        """)
    {
        Component = "Page",
        Writes = ["public string Value_ { get; } = value;", "public long Value_ { get; } = value;"]
    },

    new("one function with types of one name from two files", """
        import one from "./One.loom"
        import two from "./Two.loom"
        component Page { Text("\(one.people.find(one.Row(id: 1))) \(two.people.find(two.Row(id: 1)))") }
        """, $$"""
        public sealed class Model;
        {{View}};
        """,
        "Two.loom(3,25) LOOM0022: The app's function 'people.find' is declared in two ways: 'func(Row of One.loom) -> int' and 'func(Row of Two.loom) -> int'")
    {
        Component = "Page",
        Others =
        [
            ("One.loom", "type Row { id: int }\nextern library people { func find(row: Row) -> int }"),
            ("Two.loom", "type Row { id: int }\nextern library people { func find(row: Row) -> int }")
        ]
    }
];

var compiler = args.Length > 0 ? args[0] : Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "release", "loom-compile.exe");
var runtime = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "windows", "presenter", "app", "Loom");
var wrong = cases.Select(x => (x.Name, Wrong: x.Run(Path.GetFullPath(compiler), Path.GetFullPath(runtime)))).Where(x => x.Wrong != null).ToList();
wrong.ForEach(x => Console.WriteLine($"{x.Name}\n{x.Wrong}"));
Console.WriteLine($"{cases.Length - wrong.Count} of {cases.Length} right");
return wrong.Count;
