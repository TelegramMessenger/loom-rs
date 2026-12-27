using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace Loom.Generator
{
    internal sealed class Json
    {
        private readonly string _text;
        private int _at;

        private Json(string text)
        {
            _text = text;
        }

        public static object Parse(string text)
        {
            var json = new Json(text);
            var value = json.Value();
            json.Space();
            return json._at == text.Length ? value : throw json.Wrong();
        }

        private object Value()
        {
            Space();

            switch (Peek())
            {
                case '{':
                    var record = new Dictionary<string, object>();
                    _at++;
                    while (!Ends('}', record.Count > 0))
                    {
                        Space();
                        var name = Text();
                        Space();
                        Take(':');
                        record[name] = Value();
                    }
                    return record;
                case '[':
                    var list = new List<object>();
                    _at++;
                    while (!Ends(']', list.Count > 0))
                    {
                        list.Add(Value());
                    }
                    return list;
                case '"':
                    return Text();
                default:
                    return Word();
            }
        }

        private bool Ends(char end, bool isNext)
        {
            Space();

            if (Peek() == end)
            {
                _at++;
                return true;
            }

            if (isNext)
            {
                Take(',');
            }

            return false;
        }

        private string Text()
        {
            var text = new StringBuilder();
            Take('"');

            while (Peek() != '"')
            {
                var c = _text[_at++];
                if (c != '\\')
                {
                    text.Append(c);
                    continue;
                }

                c = Peek();
                _at++;

                if (c == 'u')
                {
                    text.Append((char)int.Parse(_text.Substring(_at, 4), NumberStyles.HexNumber, CultureInfo.InvariantCulture));
                    _at += 4;
                }
                else
                {
                    text.Append(c switch { 'n' => '\n', 'r' => '\r', 't' => '\t', 'b' => '\b', 'f' => '\f', _ => c });
                }
            }

            _at++;
            return text.ToString();
        }

        private object Word()
        {
            var start = _at;
            while (_at < _text.Length && (char.IsLetterOrDigit(_text[_at]) || _text[_at] is '-' or '+' or '.'))
            {
                _at++;
            }

            var word = _text.Substring(start, _at - start);
            return word switch
            {
                "true" => true,
                "false" => false,
                "null" => null,
                _ when long.TryParse(word, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var whole) => whole,
                _ => double.TryParse(word, NumberStyles.Float, CultureInfo.InvariantCulture, out var number) ? number : throw Wrong()
            };
        }

        private void Space()
        {
            while (_at < _text.Length && char.IsWhiteSpace(_text[_at]))
            {
                _at++;
            }
        }

        private char Peek() => _at < _text.Length ? _text[_at] : throw Wrong();

        private void Take(char c)
        {
            if (Peek() != c)
            {
                throw Wrong();
            }

            _at++;
        }

        private FormatException Wrong() => new($"This isn't JSON, at {_at}.");
    }
}
