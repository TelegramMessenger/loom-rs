using System;
using System.IO;
using System.Linq;
using Loom.Generator.Tests;

const string View = "[Loom.LoomPage(\"Page.loom\")] public sealed partial class Page : Loom.LoomView<Model>";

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

    new("a string that isn't there", "Text(l10n(\"Unknown\"))", $$"""public sealed class Model; {{View}};""",
        "Page.loom(1,6) LOOM0010: There is no string 'Unknown'"),

    new("no such page", "Text(\"\")", """
        public sealed class Model;
        [Loom.LoomPage("Other.loom")] public sealed partial class Page : Loom.LoomView<Model>;
        """,
        "Page.loom.cs(13,59) LOOM0011: There is no page 'Other.loom' beside this file, or it isn't a LoomPage item of the project"),

    new("classes of the wrong kind", "Text(\"\")", """
        public sealed class Model;
        [Loom.LoomPage("Page.loom")] public sealed class NotPartial : Loom.LoomView<Model>;
        [Loom.LoomPage("Page.loom")] public sealed partial class NoView;
        """,
        "Page.loom.cs(13,50) LOOM0012: 'NotPartial' has to be a partial class that inherits LoomView<T>, and not be inside another class",
        "Page.loom.cs(14,58) LOOM0012: 'NoView' has to be a partial class that inherits LoomView<T>, and not be inside another class")
];

var compiler = args.Length > 0 ? args[0] : Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "release", "loom-compile.exe");
var wrong = cases.Select(x => (x.Name, Wrong: x.Run(Path.GetFullPath(compiler)))).Where(x => x.Wrong != null).ToList();
wrong.ForEach(x => Console.WriteLine($"{x.Name}\n{x.Wrong}"));
Console.WriteLine($"{cases.Length - wrong.Count} of {cases.Length} right");
return wrong.Count;
