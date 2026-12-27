using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Linq;

namespace Loom.Views
{
    public enum PersonKind
    {
        Plain,
        Secret,
        TopLevel
    }

    public readonly struct Home(string city, int? floor)
    {
        public string City { get; } = city;

        public int? Floor { get; } = floor;
    }

    public sealed class Work
    {
        public string City => "Work";

        public short? Floor => null;
    }

    public sealed class Person
    {
        public string Name { get; set; }

        public byte Age { get; set; }

        public PersonKind Kind { get; set; }

        public Home Home { get; set; }

        public Work Work { get; set; }
    }

    public sealed class KindsViewModel : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler PropertyChanged;

        public string Name { get; set; } = "Ann \"é\" 😀";

        public string Note { get; set; }

        public int Count { get; set; } = -3;

        public float Share { get; set; } = 1.5f;

        public int? Small { get; set; } = 4;

        public PersonKind Kind { get; set; } = PersonKind.Secret;

        public double Level { get; set; } = 0.75;

        public string[] Tags { get; set; } = ["one", "two", null];

        public Dictionary<string, double> Weights { get; } = new() { ["a"] = 1, ["b"] = 2.5 };

        public List<Person> People { get; } = [new Person { Name = "Bo", Age = 33, Kind = PersonKind.TopLevel, Home = new Home("Rome", 3) }, null];

        public ObservableCollection<string> Lines { get; set; } = new(Enumerable.Range(1, 100).Select(x => $"line {x}"));

        public string Heard { get; private set; }

        public void Said(string text) => Heard = text;

        public bool Sent(PersonKind kind, int? small, double level, string note)
        {
            Heard += $" | {kind} {small?.ToString() ?? "none"} {level} {note ?? "none"}";
            return true;
        }

        public void Change(string property) => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(property));
    }

    [LoomPage("Kinds.loom")]
    public sealed partial class KindsLoom : LoomView<KindsViewModel>
    {
        public bool Shows(string line) => Bounds(System.Text.Encoding.UTF8.GetBytes(line), out _);
    }
}
