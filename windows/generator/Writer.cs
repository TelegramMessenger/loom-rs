using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.CodeAnalysis;

namespace Loom.Generator
{
    internal sealed class Writer(Matcher page, Defaults defaults, string path, string prelude) : Code(defaults)
    {
        private readonly Matcher _page = page;

        private IEnumerable<StateMatch> Lists => _page.States.Where(x => x.IsLong);

        private IEnumerable<StateMatch> Watched => _page.States.Where(x => x.IsWatched);

        public string Write()
        {
            var name = _page.Page.ContainingNamespace;
            Start(name.IsGlobalNamespace ? string.Empty : name.ToDisplayString());

            Line($"unsafe partial class {CSharp.Escape(_page.Page.Name)}");
            Open();

            foreach (var list in Lists)
            {
                Line($"private {Absent(list.Fit)} {Field(list)}Rows;");
                Line($"private global::Loom.LoomRows {Field(list)}List = new({Lists.TakeWhile(x => x != list).Count() + 1});");
                Line();
            }

            foreach (var fit in _page.Fits.Where(x => x.Row != null).GroupBy(x => x.Row).Select(x => x.First()))
            {
                Line($"{Word(fit.Fields)} struct {fit.Row}");
                Open();
                foreach (var field in fit.Fields)
                {
                    Line($"public {field.Fit.Full} {CSharp.Escape(CSharp.Pascal(field.Name))};");
                }
                Close();
                Line();
            }

            if (!_page.IsTyped)
            {
                WriteAll(_page.Made);
            }
            else if (_page.Made.Any())
            {
                WriteTypes(_page.Made);
            }

            foreach (var (constant, value) in _page.Constants)
            {
                Line($"private static readonly global::Loom.LoomArgument {constant} = {value};");
                Line();
            }

            if (!_page.IsOwnModel && _page.Page.InstanceConstructors.All(x => x.IsImplicitlyDeclared))
            {
                Line($"public {CSharp.Escape(_page.Page.Name)}({CSharp.Exact(_page.Model)} viewModel) : base(viewModel)");
                Open();
                Close();
                Line();
            }

            var common = prelude == null ? string.Empty : $", {CSharp.Literal(prelude)}";
            Line($"protected override global::Loom.LoomPage Page => global::Loom.LoomPages.Get({CSharp.Literal(path)}{common});");

            WriteUpdate();
            WriteWatch();
            WriteLists();
            WriteEvents();

            foreach (var handler in _page.Handlers)
            {
                WriteHandler(handler);
            }

            foreach (var fit in _page.Fits)
            {
                WriteFit(fit);
            }

            return Finish();
        }

        private void WriteUpdate()
        {
            Line();
            Line("protected override void Update()");
            Open();
            foreach (var state in _page.States)
            {
                Line($"{Update(state)}();");
            }
            Close();

            Line();
            Line("protected override void Update(string? property)");
            Open();
            Line("switch (property)");
            Open();
            foreach (var state in _page.States)
            {
                Line($"case {CSharp.Literal(state.Name)}:");
                Line($"    {Update(state)}();");
                Line("    break;");
            }
            Line("case null:");
            Line("case \"\":");
            Line("    Update();");
            Line("    break;");
            Close();
            Close();

            foreach (var state in _page.States.Where(x => !x.IsLong))
            {
                Line();
                Line($"private void {Update(state)}() => Set({CSharp.Utf8(state.State)}, {Give(state.Fit, state.Value, "v0")});");
            }
        }

        private void WriteWatch()
        {
            var names = Watched.ToList();
            if (names.Count == 0)
            {
                return;
            }

            Line();
            Line("protected override void Watch()");
            Open();
            Line($"var names = stackalloc global::Loom.LoomString[{names.Count}];");
            for (int i = 0; i < names.Count; i++)
            {
                Line($"names[{i}] = {Constant(names[i].State)};");
            }
            Line($"Watch(names, {names.Count});");
            Close();
        }

        private void WriteLists()
        {
            var lists = Lists.ToList();
            for (int i = 0; i < lists.Count; i++)
            {
                var list = lists[i];
                var rows = $"{Field(list)}Rows";
                var held = $"{Field(list)}List";

                Line();
                Line($"private void {Update(list)}()");
                Open();
                Line($"var rows = {list.Value};");
                Line($"var isReplaced = {rows} != null && !ReferenceEquals(rows, {rows});");
                Line($"Listen{list.Name}(rows);");
                if (list.IsOptional)
                {
                    Line("if (rows == null)");
                    Open();
                    Line($"{held}.Empty();");
                    Line($"Set({CSharp.Utf8(list.State)}, default(global::Loom.LoomValue));");
                    Line("return;");
                    Close();
                    Line();
                }
                Line($"Set({CSharp.Utf8(list.State)}, ref {held}, rows?.{list.Fit.Count} ?? 0, isReplaced);");
                Close();

                Line();
                Line($"private void Listen{list.Name}({Absent(list.Fit)} rows)");
                Open();
                Line($"if ({rows} != null)");
                Open();
                Line($"((global::System.Collections.Specialized.INotifyCollectionChanged){rows}).CollectionChanged -= On{list.Name}Changed;");
                Close();
                Line();
                Line($"{rows} = rows;");
                Line();
                Line("if (rows != null)");
                Open();
                Line($"((global::System.Collections.Specialized.INotifyCollectionChanged)rows).CollectionChanged += On{list.Name}Changed;");
                Close();
                Close();

                Line();
                Line($"private void On{list.Name}Changed(object? sender, global::System.Collections.Specialized.NotifyCollectionChangedEventArgs e)");
                Open();
                Line($"RowsChanged(ref {held}, e, {rows}{Sure(list.Fit)}.{list.Fit.Count});");
                Close();

                Line();
                Line($"public bool {list.Name}Held(int from, out int first, out int count) => RowsHeld({held}.List, from, out first, out count);");
                Line();
                Line($"public bool {list.Name}RowHeld(int index) => RowHeld({held}.List, index);");
                Line();
                Line($"public void {list.Name}RowChanged(int index) => RowChanged(ref {held}, index);");
            }

            if (lists.Count == 0)
            {
                return;
            }

            Line();
            Line("protected override void Release()");
            Open();
            Line("base.Release();");
            foreach (var list in lists)
            {
                Line($"Listen{list.Name}(null);");
            }
            Close();

            Line();
            Line("protected override long RowCount(ulong list) => (uint)list switch");
            Open();
            for (int i = 0; i < lists.Count; i++)
            {
                Line($"{i + 1} => {Field(lists[i])}Rows?.{lists[i].Fit.Count} ?? 0,");
            }
            Line("_ => base.RowCount(list)");
            Close(";");

            Line();
            Line("protected override global::Loom.LoomValue OnRows(ulong list, ulong first, ulong count)");
            Open();
            Line("switch ((uint)list)");
            Open();
            for (int i = 0; i < lists.Count; i++)
            {
                Line($"case {i + 1}:");
                Line($"    return Write{lists[i].Fit.Writer}({Field(lists[i])}Rows, (int)first, (int)count);");
            }
            Line("default:");
            Line("    return default;");
            Close();
            Close();
        }

        private void WriteEvents()
        {
            if (_page.Events.Count == 0 && !Watched.Any())
            {
                return;
            }

            Line();
            Line("protected override bool Handle(in global::Loom.LoomEvent e)");
            Open();
            Line("var name = e.Name.Span;");
            Line("var arguments = e.Arguments;");

            if (Watched.Any())
            {
                Line();
                Line("if (e.Kind == global::Loom.LoomEventKind.State)");
                Open();
                WriteCases(Watched.Select(x => (x.State, (string)null, $"{x.Value} = {TakeWhole(x.Taken, "arguments[0]")};")));
                Line("return true;");
                Close();
            }

            Line();
            Line("if (e.Kind != global::Loom.LoomEventKind.Named)");
            Open();
            Line("return false;");
            Close();
            Line();

            if (_page.Events.Count > 0)
            {
                WriteCases(_page.Events.Select(x => (x.Name, $"e.ArgumentCount == {x.Arguments.Count}",
                    $"{(x.Returns ? "_ = " : string.Empty)}{x.Method}({string.Join(", ", x.Arguments.Select((y, i) => TakeWhole(y, $"arguments[{i}]")))});")), "return false;");
                Line("return true;");
            }
            else
            {
                Line("return false;");
            }

            Close();
        }

        private void WriteCases(IEnumerable<(string Name, string And, string Does)> cases, string otherwise = null)
        {
            var word = "if";
            foreach (var (name, and, does) in cases)
            {
                Line($"{word} (global::System.MemoryExtensions.SequenceEqual(name, {CSharp.Utf8(name)}){(and == null ? string.Empty : $" && {and}")})");
                Open();
                Line(does);
                Close();
                word = "else if";
            }

            if (otherwise != null)
            {
                Line("else");
                Open();
                Line(otherwise);
                Close();
            }

            Line();
        }

        private void WriteHandler(HandlerMatch handler)
        {
            Line();
            var values = Names.Free("values", handler.Parameters.Select(x => x.Name));
            var local = "v";
            while (handler.Parameters.Any(x => x.Name.StartsWith(local) && x.Name.Substring(local.Length).All(y => char.IsDigit(y) || y == '_')))
            {
                local += "_";
            }

            Line($"{(handler.Parameters.All(x => x.Fit?.IsPublic ?? true) || !CSharp.IsPublic(_page.Page) ? "public" : "internal")} void {CSharp.Escape(handler.Method)}({string.Join(", ", handler.Parameters.Select(x => $"{x.Type} {x.Name}{x.Default}"))})");
            Open();
            Line($"var {values} = stackalloc global::Loom.LoomValue[{Math.Max(handler.Parameters.Count, 1)}];");
            for (int i = 0; i < handler.Parameters.Count; i++)
            {
                var given = handler.Parameters[i];
                Line($"{values}[{i}] = {(given.Fit == null ? $"{given.Name}.Write(Arena)" : Give(given.Fit, given.Value, $"{local}{i}"))};");
            }
            Line($"Send({CSharp.Utf8(handler.Name)}, {values}, {handler.Parameters.Count});");
            Close();
        }

        private void WriteFit(Fit fit)
        {
            if (fit.IsRead && fit.Kind != FitKind.Enum)
            {
                WriteRead(fit);
                return;
            }

            var type = fit.Full;
            var given = Absent(fit);

            switch (fit.Kind)
            {
                case FitKind.List:
                    Line();
                    Line($"private global::Loom.LoomValue Write{fit.Writer}({given} items) => Write{fit.Writer}(items, 0, {(fit.IsValue ? $"items.{fit.Count}" : $"items?.{fit.Count} ?? 0")});");
                    Line();
                    Line($"private global::Loom.LoomValue Write{fit.Writer}({given} items, int first, int count)");
                    Open();
                    Line("var values = Arena.Values(count);");
                    Line("for (int i = 0; i < count; i++)");
                    Open();
                    Line($"var item = items{Sure(fit)}[first + i];");
                    Line($"values[i] = {Give(fit.Inner, "item", "v0")};");
                    Close();
                    Line();
                    Line("return global::Loom.LoomValue.List(values, count);");
                    Close();
                    break;
                case FitKind.Dictionary:
                    Line();
                    Line($"private global::Loom.LoomValue Write{fit.Writer}({given} items)");
                    Open();
                    Line("if (items == null)");
                    Open();
                    Line("return default;");
                    Close();
                    Line();
                    Line("var count = 0;");
                    Line("var fields = Arena.Fields(items.Count);");
                    Line("foreach (var pair in items)");
                    Open();
                    Line("var item = pair.Value;");
                    Line($"fields[count++] = new global::Loom.LoomField(Arena.String(pair.Key), {Give(fit.Inner, "item", "v0")});");
                    Close();
                    Line();
                    Line("return global::Loom.LoomValue.Fields(fields, count);");
                    Close();
                    break;
                case FitKind.Enum:
                    Line();
                    Line($"private static global::Loom.LoomValue Write{fit.Writer}({type} value) => value switch");
                    Open();
                    foreach (var (name, member) in fit.Cases)
                    {
                        Line($"{type}.{CSharp.Escape(member)} => global::Loom.LoomValue.From({Constant(name)}),");
                    }
                    Line("_ => default");
                    Close(";");
                    WriteEnumRead(fit);
                    break;
                case FitKind.Union:
                    Line();
                    Line($"private global::Loom.LoomValue Write{fit.Writer}({given} item)");
                    Open();
                    Line("switch (item)");
                    Open();
                    for (int i = 0; i < fit.Fields.Count; i++)
                    {
                        var one = fit.Fields[i];
                        Line($"case {type}.{CSharp.Escape(one.Member)}{(one.Fit == null ? string.Empty : " one")}:");
                        Line($"    return {(one.Fit == null ? $"global::Loom.LoomValue.From({Constant(one.Name)})" : $"Arena.Case({CSharp.Utf8(fit.Shape.Name)}, {CSharp.Utf8(one.Name)}, {Give(one.Fit, $"one.{fit.Holds}", $"v{i}")})")};");
                    }
                    Line("default:");
                    Line("    return default;");
                    Close();
                    Close();
                    break;
                case FitKind.Record:
                    Line();
                    Line($"private global::Loom.LoomValue Write{fit.Writer}({given} item)");
                    Open();
                    if (!fit.IsValue)
                    {
                        Line("if (item == null)");
                        Open();
                        Line("return default;");
                        Close();
                        Line();
                    }
                    if (fit.Row != null)
                    {
                        Line($"var row = default({fit.Row});");
                        if (fit.IsWritten)
                        {
                            Line("Write(item, ref row);");
                        }
                        Line();
                    }
                    Line($"var fields = Arena.Fields({fit.Fields.Count});");
                    for (int i = 0; i < fit.Fields.Count; i++)
                    {
                        var field = fit.Fields[i];
                        Line($"fields[{i}] = new global::Loom.LoomField({Constant(field.Name)}, {Give(field.Fit, field.Value, $"v{i}")});");
                    }
                    Line($"return global::Loom.LoomValue.Fields(fields, {fit.Fields.Count});");
                    Close();
                    break;
            }
        }

        private static string Give(Fit fit, string value, string local) => fit.Kind switch
        {
            FitKind.Bool => $"global::Loom.LoomValue.From({value})",
            FitKind.Int => $"global::Loom.LoomValue.From((long){value})",
            FitKind.Double => $"global::Loom.LoomValue.From((double){value})",
            FitKind.Date => $"global::Loom.LoomValue.From({value})",
            FitKind.String when fit.IsOptional => $"({value} is {fit.Some} {local} ? global::Loom.LoomValue.From(Arena.String({local})) : default)",
            FitKind.String => $"global::Loom.LoomValue.From(Arena.String({value}))",
            FitKind.Nullable => $"({value} is {{ }} {local} ? {Give(fit.Inner, local, $"{local}_")} : default)",
            FitKind.Maybe when fit.Inner.Kind is FitKind.List or FitKind.Dictionary => $"({value} is {{ }} {local} ? {Give(fit.Inner, local, $"{local}_")} : default)",
            FitKind.Maybe => Give(fit.Inner, value, local),
            FitKind.Raw => value,
            FitKind.Argument => $"{value}.Write(Arena)",
            _ => $"Write{fit.Writer}({value})"
        };

        private static string TakeWhole(Fit fit, string value) => fit.HoldsList ? $"Whole({value}, static x => {Take(fit, "x")})" : Take(fit, value);

        private string Update(StateMatch state) => $"Update{state.Name}{(_page.Handlers.Any(x => x.Method == "Update" + state.Name && x.Parameters.Count == 0) ? "_" : string.Empty)}";

        private string Word(List<FieldFit> fields) => CSharp.IsPublic(_page.Page) && !fields.All(x => x.Fit.IsPublic) ? "internal" : "public";

        private static string Constant(string text) => $"global::Loom.LoomString.Constant({CSharp.Utf8(text)})";

        private static string Field(StateMatch state) => "_" + CSharp.Camel(state.Name);

        private static string Absent(Fit fit) => fit.IsValue ? fit.Full : fit.Full + "?";

        private static string Sure(Fit fit) => fit.IsValue ? string.Empty : "!";
    }
}
