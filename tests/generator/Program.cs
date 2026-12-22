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
            "public bool ChatsHeld(int from, out int first, out int count) => RowsHeld(1, from, out first, out count);",
            "public bool ChatsRowHeld(int index) => RowHeld(1, index);",
            "public void ChatsRowChanged(int index) => RowChanged(1, index);"
        ]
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
            "RowsChanged(1, e, ref _chatsSize, _chatsRows!.Count);",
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
        "Page.loom.cs(6,58) LOOM0012: 'NoView' has to be a partial class that inherits LoomView or LoomView<T>, and not be inside another class")
];

var compiler = args.Length > 0 ? args[0] : Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "release", "loom-compile.exe");
var runtime = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "windows", "presenter", "app", "Loom");
var wrong = cases.Select(x => (x.Name, Wrong: x.Run(Path.GetFullPath(compiler), Path.GetFullPath(runtime)))).Where(x => x.Wrong != null).ToList();
wrong.ForEach(x => Console.WriteLine($"{x.Name}\n{x.Wrong}"));
Console.WriteLine($"{cases.Length - wrong.Count} of {cases.Length} right");
return wrong.Count;
