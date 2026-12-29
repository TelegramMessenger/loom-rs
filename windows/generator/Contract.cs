using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace Loom.Generator
{
    internal sealed class Contract
    {
        public const int Version = 2;

        private Contract(Dictionary<string, object> json)
        {
            Files = ((List<object>)json["files"]).Cast<string>().ToList();
            Page = Files[0];
            States = Members(json, "parameters").Select(x => new State(x, x.IsBinding)).ToList();
            Types = Each(json, "types", ShapeOf).ToDictionary(x => x.Key);
            Events = Each(json, "events", x => new Event((string)x["name"], Members(x, "parameters"), Place.Read(x)));
            Handlers = Each(json, "handlers", x => new Handler((string)x["name"], Members(x, "parameters"), Place.Read(x)));
            Strings = Each(json, "texts", x => new Text((string)x["key"], Place.Read(x)));
            Functions = Each(json, "functions", Function.Read);
        }

        public string Page { get; }

        public List<string> Files { get; }

        public List<State> States { get; }

        public Dictionary<string, Shape> Types { get; }

        public List<Event> Events { get; }

        public List<Handler> Handlers { get; }

        public List<Text> Strings { get; }

        public List<Function> Functions { get; }

        public static Contract Read(string text)
        {
            var json = (Dictionary<string, object>)Json.Parse(text);
            return json["version"] is (long)Version ? new Contract(json) : throw new FormatException($"The contract has version {json["version"]}, and this generator reads {Version}.");
        }

        public static List<T> Each<T>(Dictionary<string, object> json, string name, Func<Dictionary<string, object>, T> read)
        {
            return ((List<object>)json[name]).Select(x => read((Dictionary<string, object>)x)).ToList();
        }

        public static List<Member> Members(Dictionary<string, object> json, string name)
        {
            return json.ContainsKey(name) ? Each(json, name, Member.Read) : null;
        }

        private static Shape ShapeOf(Dictionary<string, object> json)
        {
            var file = json.TryGetValue("file", out var found) ? (string)found : null;
            return new Shape((string)json["name"], file, Members(json, "fields"), Members(json, "cases"), !json.ContainsKey("line"), Place.Read(json));
        }
    }

    internal sealed class State(Member member, bool changedByPage)
    {
        public string Name => member.Name;

        public LoomType Type => member.Type;

        public Place Place => member.Place;

        public bool IsNeeded => member.IsNeeded;

        public bool ChangedByPage { get; } = changedByPage;
    }

    internal sealed class Shape(string name, string file, List<Member> fields, List<Member> cases, bool isOfLanguage, Place place)
    {
        public string Name { get; } = name;

        public string File { get; } = file;

        public string Key { get; } = LoomType.KeyOf(name, file);

        public List<Member> Fields { get; } = fields;

        public List<Member> Cases { get; } = cases;

        public bool IsOfLanguage { get; } = isOfLanguage;

        public Place Place { get; } = place;

        public bool HoldsValues => Cases != null && Cases.Any(x => x.Type != null);
    }

    internal sealed class Member(string name, LoomType type, Place place)
    {
        public string Name { get; } = name;

        public LoomType Type { get; } = type;

        public Place Place { get; } = place;

        public bool IsNeeded { get; private set; } = true;

        public bool IsBinding { get; private set; }

        public bool HasDefault { get; private set; }

        public object Default { get; private set; }

        public static Member Read(Dictionary<string, object> json)
        {
            var type = json.TryGetValue("type", out var found) ? LoomType.Read(found) : null;
            return new Member((string)json["name"], type, json.ContainsKey("line") ? Place.Read(json) : default)
            {
                IsNeeded = !json.ContainsKey("needed"),
                IsBinding = json.ContainsKey("binding"),
                HasDefault = json.TryGetValue("default", out var value),
                Default = value
            };
        }
    }

    internal sealed class Event(string name, List<Member> parameters, Place place)
    {
        public string Name { get; } = name;

        public List<Member> Parameters { get; } = parameters;

        public List<LoomType> Arguments { get; } = parameters.Select(x => x.Type).ToList();

        public Place Place { get; } = place;
    }

    internal sealed class Handler(string name, List<Member> parameters, Place place)
    {
        public string Name { get; } = name;

        public List<Member> Parameters { get; } = parameters;

        public Place Place { get; } = place;
    }

    internal enum FunctionKind
    {
        Other,
        Value,
        Action,
        Source,
        Async
    }

    internal sealed class Function(FunctionKind kind, string library, string path, string name, List<Member> parameters, LoomType result, bool isUsed, Place place)
    {
        public FunctionKind Kind { get; } = kind;

        public string Library { get; } = library;

        public string Name { get; } = name;

        public List<Member> Parameters { get; } = parameters;

        public LoomType Result { get; } = result;

        public bool IsUsed { get; } = isUsed;

        public Place Place { get; } = place;

        public string Path { get; } = path;

        public string Signature => Written(x => x.Key);

        public string Shown => Written(x => x.Name);

        public IEnumerable<string> Shapes => [Shown, Written(x => x.InFile), Signature];

        private string Written(Func<LoomType, string> type)
        {
            var word = Kind switch { FunctionKind.Value => "func", FunctionKind.Async => "async func", FunctionKind.Source => "source", _ => "action" };
            return $"{word}({string.Join(", ", Parameters.Select(x => type(x.Type)))}){(Result == null ? string.Empty : $" -> {type(Result)}")}";
        }

        public static Function Read(Dictionary<string, object> json)
        {
            var kind = (string)json["kind"] switch
            {
                "func" => FunctionKind.Value,
                "action" => FunctionKind.Action,
                "source" => FunctionKind.Source,
                "async" => FunctionKind.Async,
                _ => FunctionKind.Other
            };
            var library = json.TryGetValue("library", out var found) ? (string)found : null;
            var result = json.TryGetValue("result", out var type) ? LoomType.Read(type) : null;
            return new Function(kind, library, (string)json["path"], (string)json["name"], Contract.Members(json, "parameters"), result, !json.ContainsKey("used"), Place.Read(json));
        }
    }

    internal sealed class Text(string key, Place place)
    {
        public string Key { get; } = key;

        public Place Place { get; } = place;
    }

    internal readonly struct Place(string file, int line, int column)
    {
        public string File { get; } = file;

        public int Line { get; } = line;

        public int Column { get; } = column;

        public static Place Read(Dictionary<string, object> json) => json.TryGetValue("line", out var line)
            ? new(json.TryGetValue("file", out var file) ? (string)file : null, (int)(long)line, (int)(long)json["column"])
            : default;
    }

    internal enum LoomKind
    {
        Bool,
        Int,
        Double,
        Date,
        String,
        List,
        Dictionary,
        Optional,
        Any,
        Declared
    }

    internal sealed class LoomType(LoomKind kind, string name, string key, LoomType inner = null, List<LoomType> options = null)
    {
        private static readonly string[] _kept = ["Timer", "Document", "look", "nil", "?"];

        public LoomKind Kind { get; } = kind;

        public string Name { get; } = name;

        public string Key { get; } = key;

        public string InFile => Regex.Replace(Key, @" of [^\]|]*[/\\]", " of ");

        public LoomType Inner { get; } = inner;

        public List<LoomType> Options { get; } = options;

        public bool IsCarried => Kind == LoomKind.Any || Kind == LoomKind.Declared && !Key.Contains("=>") && !_kept.Contains(Key);

        public bool IsColor => Kind == LoomKind.String && Name == "color";

        public bool MayHoldList => Kind == LoomKind.List || Inner?.MayHoldList == true || Options?.Any(x => x.MayHoldList) == true || Kind == LoomKind.Declared && Key != Name;

        public static string KeyOf(string name, string file) => file == null ? name : $"{name} of {file}";

        public static LoomType Read(object json)
        {
            if (json is string name)
            {
                return new LoomType(name switch
                {
                    "bool" => LoomKind.Bool,
                    "int" => LoomKind.Int,
                    "date" => LoomKind.Date,
                    "number" or "px" or "length" => LoomKind.Double,
                    "string" or "color" or "image" or "font" or "material" => LoomKind.String,
                    _ => LoomKind.Declared
                }, name, name);
            }

            var pairs = (Dictionary<string, object>)json;
            if (pairs.TryGetValue("declared", out var declared))
            {
                return new LoomType(LoomKind.Declared, (string)declared, KeyOf((string)declared, (string)pairs["file"]));
            }

            if (pairs.TryGetValue("any", out var any))
            {
                var all = ((List<object>)any).Select(Read).ToList();
                return new LoomType(LoomKind.Any, string.Join(" | ", all.Select(x => x.Name)), string.Join(" | ", all.Select(x => x.Key)), null, all);
            }

            var pair = pairs.Single();
            var inner = Read(pair.Value);
            return pair.Key switch
            {
                "list" => new LoomType(LoomKind.List, $"[{inner.Name}]", $"[{inner.Key}]", inner),
                "dictionary" => new LoomType(LoomKind.Dictionary, $"[string: {inner.Name}]", $"[string: {inner.Key}]", inner),
                _ => new LoomType(LoomKind.Optional, $"{inner.Name}?", $"{inner.Key}?", inner)
            };
        }
    }
}
