#nullable enable

using System;
using System.Collections.Generic;
using System.Globalization;

namespace Loom
{
    public enum LoomDateStyle
    {
        Short,
        Medium,
        Long,
        Time,
        DateTime,
        RelativeDateTime
    }

    public enum LoomDurationStyle
    {
        Units,
        Clock
    }

    public class LoomFormatter
    {
        private const int MostDigits = 12;
        private const double Year = 365 * Day;
        private const double Month = 30 * Day;
        private const double Week = 7 * Day;
        private const double Day = 24 * Hour;
        private const double Hour = 60 * Minute;
        private const double Minute = 60;

        private static readonly string[] _numbers = Patterns("N");
        private static readonly string[] _percents = Patterns("P");
        private static readonly string[] _sizes = { "B", "kB", "MB", "GB", "TB", "PB" };
        private static readonly (double Seconds, string One, string Many)[] _spans =
        {
            (Year, "year", "years"),
            (Month, "month", "months"),
            (Week, "week", "weeks"),
            (Day, "day", "days"),
            (Hour, "hour", "hours"),
            (Minute, "minute", "minutes"),
            (1, "second", "seconds")
        };

        private static readonly object _lock = new();
        private static Dictionary<string, (string Symbol, int Digits)>? _codes;

        private readonly Dictionary<string, NumberFormatInfo> _currencies = new(StringComparer.Ordinal);
        private CultureInfo? _culture;
        private string? _medium;
        private string? _long;

        protected CultureInfo Culture => LoomView.Culture ?? CultureInfo.CurrentCulture;

        protected TimeZoneInfo TimeZone => LoomView.TimeZone ?? TimeZoneInfo.Local;

        public virtual string Number(decimal value, int? digits)
        {
            var rounded = Round(value, digits ?? 3, out var shown);
            return rounded.ToString(_numbers[shown], Culture);
        }

        public virtual string Percent(decimal fraction, int? digits)
        {
            var rounded = Round(fraction * 100, digits ?? 0, out var shown);
            return (rounded / 100).ToString(_percents[shown], Culture);
        }

        public virtual string Currency(long amount, string code)
        {
            var culture = Prepare();
            if (!_currencies.TryGetValue(code, out var format))
            {
                var (symbol, digits) = CodeOf(code);
                format = (NumberFormatInfo)culture.NumberFormat.Clone();
                format.CurrencySymbol = symbol;
                format.CurrencyDecimalDigits = digits;
                _currencies[code] = format;
            }

            var value = (decimal)amount;
            for (int i = 0; i < format.CurrencyDecimalDigits; i++)
            {
                value /= 10;
            }

            return value.ToString("C", format).Trim();
        }

        public virtual string Date(double seconds, LoomDateStyle style)
        {
            var culture = Prepare();
            var date = Local(seconds);
            if (style == LoomDateStyle.RelativeDateTime && culture.TwoLetterISOLanguageName == "en")
            {
                var days = (date.Date - Local(DateTimeOffset.UtcNow.ToUnixTimeSeconds()).Date).TotalDays;
                var day = days switch
                {
                    0 => "Today",
                    -1 => "Yesterday",
                    1 => "Tomorrow",
                    _ => null
                };

                if (day != null)
                {
                    return day + " at " + date.ToString(culture.DateTimeFormat.ShortTimePattern, culture);
                }
            }

            var pattern = style switch
            {
                LoomDateStyle.Short => culture.DateTimeFormat.ShortDatePattern,
                LoomDateStyle.Long => _long,
                LoomDateStyle.Time => culture.DateTimeFormat.ShortTimePattern,
                LoomDateStyle.DateTime or LoomDateStyle.RelativeDateTime => _medium + " " + culture.DateTimeFormat.ShortTimePattern,
                _ => _medium
            };

            return date.ToString(pattern, culture);
        }

        public virtual string RelativeDate(double seconds, double reference)
        {
            var apart = seconds - reference;
            var distance = Math.Abs(apart);
            var span = _spans[_spans.Length - 1];
            foreach (var each in _spans)
            {
                if (distance >= each.Seconds)
                {
                    span = each;
                    break;
                }
            }

            var count = Math.Floor(distance / span.Seconds);
            var text = $"{count.ToString("N0", Culture)} {(count == 1 ? span.One : span.Many)}";
            return apart < 0 ? text + " ago" : "in " + text;
        }

        public virtual string FileSize(double bytes)
        {
            var unit = bytes >= 1 ? Math.Min(_sizes.Length - 1, (int)(Math.Log10(bytes) / 3)) : 0;
            var scaled = bytes / Math.Pow(1000, unit);
            var rounded = Round(Math.Abs(scaled) < 7.9e27 ? (decimal)scaled : 0, 1, out var shown);
            return $"{rounded.ToString(_numbers[shown], Culture)} {_sizes[unit]}";
        }

        public virtual string Duration(double seconds, LoomDurationStyle style)
        {
            var total = (long)Math.Floor(Math.Min(seconds, 1e15));
            if (style == LoomDurationStyle.Clock)
            {
                var hours = total / 3600;
                var minutes = total / 60 % 60;
                return hours > 0 ? $"{hours}:{minutes:00}:{total % 60:00}" : $"{total / 60}:{total % 60:00}";
            }

            Span<long> parts = stackalloc long[] { total / 86400, total / 3600 % 24, total / 60 % 60, total % 60 };
            var first = 0;
            while (first < 3 && parts[first] == 0)
            {
                first++;
            }

            var text = Unit(parts[first], first);
            if (first < 3 && parts[first + 1] != 0)
            {
                text += " " + Unit(parts[first + 1], first + 1);
            }

            return text;
        }

        public virtual long UtcOffset(double? seconds)
        {
            var at = seconds is double when ? DateTimeOffset.FromUnixTimeMilliseconds((long)(when * 1000)) : DateTimeOffset.UtcNow;
            return (long)TimeZone.GetUtcOffset(at).TotalSeconds;
        }

        private DateTime Local(double seconds)
        {
            var at = DateTimeOffset.FromUnixTimeMilliseconds((long)Math.Floor(seconds * 1000));
            try
            {
                return TimeZoneInfo.ConvertTime(at, TimeZone).DateTime;
            }
            catch (ArgumentOutOfRangeException)
            {
                return at.UtcDateTime;
            }
        }

        private string Unit(long count, int unit) => count.ToString("N0", Culture) + unit switch
        {
            0 => "d",
            1 => "h",
            2 => "m",
            _ => "s"
        };

        private CultureInfo Prepare()
        {
            var culture = Culture;
            if (ReferenceEquals(culture, _culture))
            {
                return culture;
            }

            _culture = culture;
            _currencies.Clear();
            _long = WithoutWeekday(culture.DateTimeFormat.LongDatePattern);
            _medium = _long.Replace("MMMM", "MMM");
            return culture;
        }

        private static string WithoutWeekday(string pattern)
        {
            var at = pattern.IndexOf("dddd", StringComparison.Ordinal);
            if (at < 0)
            {
                return pattern;
            }

            var end = at + 4;
            while (end < pattern.Length && pattern[end] is ',' or ' ' or '\u060C')
            {
                end++;
            }

            return pattern.Remove(at, end - at).TrimEnd(',', ' ', '\u060C');
        }

        private static decimal Round(decimal value, int digits, out int shown)
        {
            var rounded = Math.Round(value, digits, MidpointRounding.ToEven);
            shown = digits;
            while (shown > 0 && Math.Round(rounded, shown - 1) == rounded)
            {
                shown--;
            }

            return rounded;
        }

        private static (string Symbol, int Digits) CodeOf(string code)
        {
            lock (_lock)
            {
                if (_codes == null)
                {
                    _codes = new Dictionary<string, (string, int)>(StringComparer.Ordinal) { ["XTR"] = (string.Empty, 0), ["TON"] = (string.Empty, 9) };
                    try
                    {
                        foreach (var culture in CultureInfo.GetCultures(CultureTypes.SpecificCultures))
                        {
                            RegionInfo region;
                            try
                            {
                                region = new RegionInfo(culture.Name);
                            }
                            catch (ArgumentException)
                            {
                                continue;
                            }

                            var iso = region.ISOCurrencySymbol;
                            if (iso.Length > 0 && (!_codes.ContainsKey(iso) || iso.StartsWith(region.TwoLetterISORegionName, StringComparison.Ordinal)))
                            {
                                _codes[iso] = (region.CurrencySymbol, culture.NumberFormat.CurrencyDecimalDigits);
                            }
                        }
                    }
                    catch (Exception e) when (e is NotSupportedException or PlatformNotSupportedException or CultureNotFoundException)
                    {
                    }
                }

                return _codes.TryGetValue(code, out var found) ? found : (code, 2);
            }
        }

        private static string[] Patterns(string kind)
        {
            var patterns = new string[MostDigits + 1];
            for (int i = 0; i <= MostDigits; i++)
            {
                patterns[i] = kind + i.ToString(CultureInfo.InvariantCulture);
            }

            return patterns;
        }
    }
}
