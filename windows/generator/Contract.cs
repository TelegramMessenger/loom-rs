using System;
using System.Collections.Generic;
using System.Linq;

namespace Loom.Generator
{
    internal sealed class Contract
    {
        public const int Version = 1;

        private Contract(Dictionary<string, object> json)
        {
            Page = (string)json["page"];
            States = Each(json, "states", x => new State((string)x["name"], LoomType.Read(x["type"]), (bool)x["changedByPage"], Place.Read(x)));
            Types = Each(json, "types", x => new Shape((string)x["name"], Members(x, "fields"), Members(x, "cases"), Place.Read(x))).ToDictionary(x => x.Name);
            Events = Each(json, "events", x => new Event((string)x["name"], ((List<object>)x["arguments"]).Select(LoomType.Read).ToList(), Place.Read(x)));
            Handlers = Each(json, "handlers", x => new Handler((string)x["name"], ((List<object>)x["parameters"]).Cast<string>().ToList(), Place.Read(x)));
            Strings = Each(json, "strings", x => new Text((string)x["key"], Place.Read(x)));
        }

        public string Page { get; }

        public List<State> States { get; }

        public Dictionary<string, Shape> Types { get; }

        public List<Event> Events { get; }

        public List<Handler> Handlers { get; }

        public List<Text> Strings { get; }

        public static Contract Read(string text)
        {
            var json = (Dictionary<string, object>)Json.Parse(text);
            return (double)json["version"] == Version ? new Contract(json) : throw new FormatException($"The contract has version {json["version"]}, and this generator reads {Version}.");
        }

        private static List<T> Each<T>(Dictionary<string, object> json, string name, Func<Dictionary<string, object>, T> read)
        {
            return ((List<object>)json[name]).Select(x => read((Dictionary<string, object>)x)).ToList();
        }

        private static List<Member> Members(Dictionary<string, object> json, string name)
        {
            return json.ContainsKey(name) ? Each(json, name, x => new Member((string)x["name"], x.TryGetValue("type", out var type) ? LoomType.Read(type) : null)) : null;
        }
    }

    internal sealed class State(string name, LoomType type, bool changedByPage, Place place)
    {
        public string Name { get; } = name;

        public LoomType Type { get; } = type;

        public bool ChangedByPage { get; } = changedByPage;

        public Place Place { get; } = place;
    }

    internal sealed class Shape(string name, List<Member> fields, List<Member> cases, Place place)
    {
        public string Name { get; } = name;

        public List<Member> Fields { get; } = fields;

        public List<Member> Cases { get; } = cases;

        public Place Place { get; } = place;
    }

    internal sealed class Member(string name, LoomType type)
    {
        public string Name { get; } = name;

        public LoomType Type { get; } = type;
    }

    internal sealed class Event(string name, List<LoomType> arguments, Place place)
    {
        public string Name { get; } = name;

        public List<LoomType> Arguments { get; } = arguments;

        public Place Place { get; } = place;
    }

    internal sealed class Handler(string name, List<string> parameters, Place place)
    {
        public string Name { get; } = name;

        public List<string> Parameters { get; } = parameters;

        public Place Place { get; } = place;
    }

    internal sealed class Text(string key, Place place)
    {
        public string Key { get; } = key;

        public Place Place { get; } = place;
    }

    internal readonly struct Place(int line, int column)
    {
        public int Line { get; } = line;

        public int Column { get; } = column;

        public static Place Read(Dictionary<string, object> json) => new((int)(double)json["line"], (int)(double)json["column"]);
    }

    internal enum LoomKind
    {
        Unknown,
        Bool,
        Int,
        Double,
        String,
        List,
        Dictionary,
        Optional,
        Declared
    }

    internal sealed class LoomType(LoomKind kind, string name, LoomType inner = null)
    {
        public LoomKind Kind { get; } = kind;

        public string Name { get; } = name;

        public LoomType Inner { get; } = inner;

        public static LoomType Read(object json)
        {
            if (json is string name)
            {
                return new LoomType(name switch
                {
                    "bool" => LoomKind.Bool,
                    "int" => LoomKind.Int,
                    "double" or "number" or "px" or "date" => LoomKind.Double,
                    "string" => LoomKind.String,
                    "unknown" or "any" or "value" or "record" or "fn" => LoomKind.Unknown,
                    _ => LoomKind.Declared
                }, name);
            }

            var pair = ((Dictionary<string, object>)json).Single();
            var inner = Read(pair.Value);
            return pair.Key switch
            {
                "list" => new LoomType(LoomKind.List, $"[{inner.Name}]", inner),
                "dictionary" => new LoomType(LoomKind.Dictionary, $"[string: {inner.Name}]", inner),
                _ => new LoomType(LoomKind.Optional, $"{inner.Name}?", inner)
            };
        }
    }
}
