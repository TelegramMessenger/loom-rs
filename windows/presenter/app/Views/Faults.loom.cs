using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Linq;
using System.Runtime.CompilerServices;
using Microsoft.UI.Xaml.Controls;

namespace Loom.Views
{
    public sealed class FaultRow(FaultsViewModel model, int id)
    {
        public int Id { get; } = id;

        public string Title
        {
            get
            {
                model.Reads.Add(Id);
                model.Try($"row {Id}");
                return $"{Id}{model.Suffix}";
            }
        }
    }

    public sealed class FaultRows(FaultsViewModel model, IEnumerable<FaultRow> rows) : ObservableCollection<FaultRow>(rows)
    {
        public new int Count
        {
            get
            {
                model.Try("count");
                return base.Count;
            }
        }
    }

    public sealed class FaultsViewModel : INotifyPropertyChanged
    {
        private string _kept = "0";

        public FaultsViewModel()
        {
            Rows = new(this, Enumerable.Range(1, 6).Select(x => new FaultRow(this, x)));
        }

        public event PropertyChangedEventHandler PropertyChanged;

        public HashSet<string> Faults { get; } = new();

        public FaultRows Rows { get; }

        public List<int> Reads { get; } = new();

        public string Suffix { get; set; } = "";

        public bool IsFollowed => PropertyChanged != null;

        public string Kept
        {
            get
            {
                Try("kept");
                return _kept;
            }
        }

        public Action Hitting { get; set; }

        public Action Failing { get; set; }

        public Action Measuring { get; set; }

        public Action Changing { get; set; }

        [MethodImpl(MethodImplOptions.NoInlining)]
        public void Try(string what)
        {
            if (Faults.Contains(what))
            {
                var failing = Failing;
                Failing = null;
                failing?.Invoke();
                throw new InvalidOperationException(what);
            }
        }

        public void Keep(string text)
        {
            _kept = text;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Kept)));
        }

        public void Hit(string how)
        {
            Hitting?.Invoke();
            Try(how);
        }

        public async void Later()
        {
            await System.Threading.Tasks.Task.Yield();
            Try("later");
        }
    }

    public sealed unsafe class FaultsContents(FaultsViewModel model) : ILoomContents
    {
        public List<string> Asked { get; } = new();

        public ulong Measured { get; private set; }

        public nint Make(LoomView view, LoomItem* item)
        {
            var name = item->Content->Name.ToString();
            Asked.Add($"make {name}");
            Measured = name == "measured" ? item->Id : Measured;
            model.Try($"make {name}");
            return LoomView.ToNative(new Border());
        }

        public bool Change(LoomView view, LoomItem* item)
        {
            var name = item->Content->Name.ToString();
            Asked.Add($"change {name}");
            model.Try($"change {name}");
            return true;
        }

        public void Drop(LoomView view, ulong item)
        {
            Asked.Add("drop");
            model.Try("drop");
        }

        public void Playable(LoomView view, ulong item, bool playable) => model.Try("playable");

        public bool Measure(LoomMeasure* what, out LoomPoint size)
        {
            size = new LoomPoint { X = 40, Y = 40 };
            var measuring = model.Measuring;
            model.Measuring = null;
            measuring?.Invoke();
            model.Try("measure");
            return true;
        }
    }

    [LoomPage("Faults.loom")]
    public sealed partial class FaultsLoom : LoomView<FaultsViewModel>
    {
        private readonly FaultsContents _contents;

        public FaultsLoom(FaultsViewModel model) : base(model)
        {
            _contents = new FaultsContents(model);
        }

        public FaultsContents Boxes => _contents;

        protected override ILoomContents Contents => _contents;

        protected override void OnClosing() => ViewModel.Try("closing");

        protected override void OnUpdateFailed(LoomStatus status, string error) => throw new InvalidOperationException(error);
    }
}
