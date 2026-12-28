#include "Fields.h"

#include "Items.h"

#include <algorithm>
#include <cmath>
#include <limits>
#include <string_view>
#include <utility>

namespace loom
{
    using namespace winrt::UIXaml;
    using namespace winrt::UIControls;

    namespace
    {
        constexpr double Narrowest = 200;
        constexpr double SearchHigh = 32;
        constexpr double IconRoom = 32;
        constexpr double IconSize = 12;
        constexpr double Faded = 0.6;
        constexpr double Disabled = 0.4;

        constexpr wchar_t Template[] =
            L"<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' "
            L"xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='";
        constexpr wchar_t Body[] =
            L"'><Grid Background='{TemplateBinding Background}'>"
            L"<ScrollViewer x:Name='ContentElement' Padding='{TemplateBinding Padding}' "
            L"HorizontalScrollMode='{TemplateBinding ScrollViewer.HorizontalScrollMode}' "
            L"HorizontalScrollBarVisibility='{TemplateBinding ScrollViewer.HorizontalScrollBarVisibility}' "
            L"VerticalScrollMode='{TemplateBinding ScrollViewer.VerticalScrollMode}' "
            L"VerticalScrollBarVisibility='{TemplateBinding ScrollViewer.VerticalScrollBarVisibility}' "
            L"VerticalAlignment='{TemplateBinding VerticalContentAlignment}' "
            L"IsTabStop='False' ZoomMode='Disabled' AutomationProperties.AccessibilityView='Raw'/>"
            L"<TextBlock x:Name='PlaceholderTextContentPresenter' Text='{TemplateBinding PlaceholderText}' "
            L"Margin='{TemplateBinding Padding}' VerticalAlignment='{TemplateBinding VerticalContentAlignment}' "
            L"Foreground='{TemplateBinding BorderBrush}' TextWrapping='NoWrap' TextTrimming='CharacterEllipsis' "
            L"IsHitTestVisible='False' AutomationProperties.AccessibilityView='Raw'/>"
            L"</Grid></ControlTemplate>";

        ControlTemplate Plain(bool secret)
        {
            std::wstring text = std::wstring(Template) + (secret ? L"PasswordBox" : L"TextBox") + Body;
            return winrt::UIXaml::Markup::XamlReader::Load(text).as<ControlTemplate>();
        }

        winrt::UIMedia::SolidColorBrush BrushOf(LoomColor color, double part = 1)
        {
            return winrt::UIMedia::SolidColorBrush(
                { uint8_t(std::lround((color >> 24) * part)), uint8_t(color >> 16), uint8_t(color >> 8), uint8_t(color) });
        }

        ScrollViewer ViewerIn(DependencyObject const& element)
        {
            using winrt::UIMedia::VisualTreeHelper;
            for (int32_t i = 0; i < VisualTreeHelper::GetChildrenCount(element); ++i)
            {
                auto child = VisualTreeHelper::GetChild(element, i);
                auto viewer = child.try_as<ScrollViewer>();
                if (viewer || (viewer = ViewerIn(child)))
                {
                    return viewer;
                }
            }
            return nullptr;
        }

        std::string Sent(std::wstring text)
        {
            std::wstring sent;
            sent.reserve(text.size());
            for (size_t i = 0; i < text.size(); ++i)
            {
                if (text[i] != L'\r' && text[i] != L'\v')
                {
                    sent.push_back(text[i]);
                }
                else if (text[i] == L'\v' || i + 1 == text.size() || text[i + 1] != L'\n')
                {
                    sent.push_back(L'\n');
                }
            }
            return winrt::to_string(sent);
        }

        std::wstring Boxed(std::string_view text)
        {
            std::wstring boxed(winrt::to_hstring(text));
            std::replace(boxed.begin(), boxed.end(), L'\n', L'\r');
            return boxed;
        }

        size_t Letters(std::wstring_view text)
        {
            return size_t(std::count_if(text.begin(), text.end(), [](wchar_t c) { return c < 0xdc00 || c > 0xdfff; }));
        }

        bool SameFont(LoomFont const& a, LoomFont const& b)
        {
            return a.size == b.size && a.weight == b.weight && a.flags == b.flags;
        }

        std::string_view TextOf(LoomString text)
        {
            return { text.data, text.size };
        }
    }

    std::wstring Fields::Field::Shown() const
    {
        return std::wstring(form.secret ? box.as<PasswordBox>().Password() : box.as<TextBox>().Text());
    }

    void Fields::Field::Show(std::wstring const& shown)
    {
        if (form.secret)
        {
            box.as<PasswordBox>().Password(shown);
            return;
        }
        auto real = box.as<TextBox>();
        int32_t length = int32_t(real.Text().size());
        int32_t start = real.SelectionStart();
        real.Text(shown);
        real.SelectionStart(start >= length ? int32_t(shown.size()) : std::min(start, int32_t(shown.size())));
    }

    Fields::Fields(Canvas const& root, Overlay& overlay, Texts const& texts, Calls calls) :
        m_root(root), m_overlay(overlay), m_texts(texts), m_calls(std::move(calls))
    {
        m_samples.Opacity(0);
        m_samples.IsHitTestVisible(false);
        m_root.Children().Append(m_samples);
    }

    Fields::~Fields()
    {
        for (auto& [id, field] : m_fields)
        {
            field->id = 0;
        }
    }

    void Fields::Theme(bool dark, LoomColor accent)
    {
        m_root.RequestedTheme(dark ? ElementTheme::Dark : ElementTheme::Light);
        m_accent = accent;
        for (auto& [id, field] : m_fields)
        {
            Paint(*field);
        }
    }

    void Fields::Enlarge()
    {
        m_lines.clear();
    }

    void Fields::Renew()
    {
        m_lines.clear();
        for (auto& [id, field] : m_fields)
        {
            if (field->made)
            {
                auto font = field->font;
                font.family = { field->family.data(), field->family.size() };
                Dress(field->box, font);
            }
        }
    }

    void Fields::Dress(Control const& box, LoomFont const& font) const
    {
        box.FontFamily(winrt::UIMedia::FontFamily(m_texts.XamlFamilyOf(font)));
        box.FontSize(font.size > 0 ? font.size : 15);
        box.FontWeight({ uint16_t(font.weight ? font.weight : 400) });
        box.FontStyle(font.flags & LOOM_FONT_ITALIC ? winrt::Windows::UI::Text::FontStyle::Italic : winrt::Windows::UI::Text::FontStyle::Normal);
    }

    void Fields::Paint(Field const& field) const
    {
        if (!m_accent)
        {
            return;
        }
        if (field.form.secret)
        {
            field.box.as<PasswordBox>().SelectionHighlightColor(BrushOf(m_accent));
        }
        else
        {
            field.box.as<TextBox>().SelectionHighlightColor(BrushOf(m_accent));
        }
    }

    std::shared_ptr<Fields::Field> Fields::Make(Form const& form, LoomId id)
    {
        auto field = std::make_shared<Field>();
        field->form = form;
        field->id = id;
        std::weak_ptr<Field> const weak = field;
        auto calls = [this, weak](void (Fields::*act)(Field&)) {
            return [this, weak, act](auto const&, auto const&) {
                if (auto here = weak.lock(); here && here->id)
                {
                    (this->*act)(*here);
                }
            };
        };
        if (form.secret)
        {
            PasswordBox box;
            box.PasswordChanged(calls(&Fields::Typed));
            field->box = box;
        }
        else
        {
            TextBox box;
            box.AcceptsReturn(form.several);
            box.TextWrapping(form.several ? TextWrapping::Wrap : TextWrapping::NoWrap);
            box.BeforeTextChanging([weak](TextBox const& sender, TextBoxBeforeTextChangingEventArgs const& args) {
                auto here = weak.lock();
                auto now = Letters(sender.Text());
                if (here && here->most && now >= here->most && Letters(args.NewText()) > now)
                {
                    args.Cancel(true);
                }
            });
            box.TextChanging(calls(&Fields::Typed));
            box.TextCompositionStarted(calls(&Fields::Composes));
            box.TextCompositionEnded(calls(&Fields::Composed));
            field->box = box;
        }
        auto const& box = field->box;
        box.MinWidth(0);
        box.MinHeight(0);
        box.GotFocus(calls(&Fields::Got));
        box.LostFocus(calls(&Fields::Lost));
        box.Loaded(calls(&Fields::Loaded));
        Paint(*field);
        if (form.search)
        {
            field->icon = FontIcon();
            field->icon.Glyph(L"\xE721");
            field->icon.FontSize(IconSize);
            field->icon.IsHitTestVisible(false);
            field->icon.HorizontalAlignment(HorizontalAlignment::Left);
            field->icon.VerticalAlignment(VerticalAlignment::Center);
            Grid grid;
            grid.Children().Append(box);
            grid.Children().Append(field->icon);
            field->guest.element = grid;
        }
        else
        {
            box.Template(Plain(form.secret));
            box.Background(BrushOf(0));
            box.VerticalContentAlignment(form.several ? VerticalAlignment::Top : VerticalAlignment::Center);
            field->guest.element = box;
        }
        return field;
    }

    void Fields::Loaded(Field& field)
    {
        if (!field.viewer)
        {
            field.viewer = ViewerIn(field.box);
            if (!field.viewer)
            {
                return;
            }
            std::weak_ptr<Field> const weak = m_fields.at(field.id);
            auto changed = [this, weak](auto const&, auto const&) {
                if (auto here = weak.lock(); here && here->id)
                {
                    Lend(*here);
                }
            };
            field.viewer.RegisterPropertyChangedCallback(ScrollViewer::ScrollableWidthProperty(), changed);
            field.viewer.RegisterPropertyChangedCallback(ScrollViewer::ScrollableHeightProperty(), changed);
        }
        Lend(field);
    }

    void Fields::Lend(Field& field)
    {
        if (!field.viewer)
        {
            return;
        }
        bool pans = field.form.several ? field.viewer.ScrollableHeight() > 0
                                       : field.box.FocusState() != FocusState::Unfocused && field.viewer.ScrollableWidth() > 0;
        bool takes = pans || !m_overlay.InList(field.guest);
        if (takes != field.viewer.IsHitTestVisible())
        {
            field.viewer.IsHitTestVisible(takes);
        }
    }

    void Fields::Got(Field& field)
    {
        Lend(field);
        m_calls.focused(field.id, true);
    }

    void Fields::Lost(Field& field)
    {
        Lend(field);
        auto menu = field.box.ContextFlyout();
        if (!menu || !menu.IsOpen())
        {
            m_calls.focused(field.id, false);
        }
    }

    void Fields::Composes(Field& field)
    {
        field.composes = true;
    }

    void Fields::Composed(Field& field)
    {
        field.composes = false;
        Typed(field);
        if (m_stale)
        {
            m_calls.wakes();
        }
    }

    void Fields::Typed(Field& field)
    {
        auto text = Sent(field.Shown());
        if (text == field.text)
        {
            return;
        }
        field.text = std::move(text);
        m_stale = true;
        m_calls.changed(field.id, std::string(field.text), false);
    }

    void Fields::Drop(Field& field)
    {
        auto id = std::exchange(field.id, 0);
        auto root = m_root.XamlRoot();
        auto focused = root ? winrt::UIXamlInput::FocusManager::GetFocusedElement(root) : nullptr;
        if (id && focused && focused == field.box)
        {
            m_calls.yields();
        }
        m_overlay.Remove(field.guest);
    }

    void Fields::Apply(PortUpdate const& update, std::vector<uint32_t> const& items, Contents const* replaced)
    {
        m_stale = false;
        ++m_stamp;
        Items const all(update);
        for (auto index : items)
        {
            auto const& item = all[index];
            if (item.kind != LOOM_ITEM_FIELD || (replaced && replaced->Has(item.id)))
            {
                continue;
            }
            auto const& look = *item.as.field;
            bool search = TextOf(look.look) == "search";
            Form form{ search, look.secret, !search && !look.secret && look.max_lines != 1 };
            auto& field = m_fields[item.id];
            if (field && field->form != form)
            {
                Drop(*field);
                field.reset();
            }
            if (!field)
            {
                field = Make(form, item.id);
            }
            field->stamp = m_stamp;
            Sync(*field, item);
            auto parent = field->guest.parent;
            m_overlay.Place(field->guest, update, index);
            if (parent != field->guest.parent)
            {
                Lend(*field);
            }
        }
        for (auto it = m_fields.begin(); it != m_fields.end();)
        {
            if (it->second->stamp == m_stamp)
            {
                ++it;
                continue;
            }
            Drop(*it->second);
            it = m_fields.erase(it);
        }
    }

    void Fields::Sync(Field& field, LoomItem const& item)
    {
        auto const& look = *item.as.field;
        auto const& box = field.box;
        bool first = !std::exchange(field.made, true);
        field.most = look.max_length;
        if (first || !SameFont(look.font, field.font) || TextOf(look.font.family) != field.family)
        {
            field.font = look.font;
            field.font.family = {};
            field.family = TextOf(look.font.family);
            Dress(box, look.font);
        }
        bool enabled = !(item.flags & LOOM_IS_DISABLED);
        if (first || look.color != field.color || enabled != field.enabled)
        {
            field.color = look.color;
            field.enabled = enabled;
            box.IsEnabled(enabled);
            if (field.form.search)
            {
                field.icon.Foreground(BrushOf(look.color, enabled ? Faded : Disabled));
            }
            else
            {
                box.Foreground(BrushOf(look.color, enabled ? 1 : Disabled));
                box.BorderBrush(BrushOf(look.color, enabled ? Faded : Disabled));
            }
        }
        LoomRect const inner = look.bounds;
        LoomRect edges{ inner.x, inner.y, item.frame.width - inner.x - inner.width, item.frame.height - inner.y - inner.height };
        if (item.flags & LOOM_IS_RIGHT_TO_LEFT)
        {
            std::swap(edges.x, edges.width);
        }
        if (first || edges.x != field.inner.x || edges.y != field.inner.y || edges.width != field.inner.width || edges.height != field.inner.height)
        {
            field.inner = edges;
            Thickness const around{ edges.x, edges.y, edges.width, edges.height };
            if (field.form.search)
            {
                field.guest.element.as<Grid>().Padding(around);
                field.icon.Margin({ (IconRoom - IconSize) / 2, 0, 0, 0 });
                box.Padding({ IconRoom, 5, 6, 6 });
            }
            else
            {
                box.Padding(around);
            }
        }
        if (first || TextOf(look.placeholder) != field.placeholder)
        {
            field.placeholder = TextOf(look.placeholder);
            auto shown = winrt::to_hstring(field.placeholder);
            if (field.form.secret)
            {
                box.as<PasswordBox>().PlaceholderText(shown);
            }
            else
            {
                box.as<TextBox>().PlaceholderText(shown);
            }
        }
        if (TextOf(look.text) != field.text)
        {
            if (field.composes)
            {
                m_stale = true;
                return;
            }
            field.text = TextOf(look.text);
            field.Show(Boxed(field.text));
        }
    }

    bool Fields::Focus(LoomId id)
    {
        auto found = m_fields.find(id);
        return found != m_fields.end() && found->second->box.Focus(FocusState::Programmatic);
    }

    bool Fields::Owns(winrt::Windows::Foundation::IInspectable const& element) const
    {
        return std::any_of(m_fields.begin(), m_fields.end(), [&](auto const& one) { return one.second->box == element; });
    }

    bool Fields::Sends(LoomId id, uint32_t key, LoomModifiers modifiers) const
    {
        auto found = m_fields.find(id);
        return key == VK_RETURN && found != m_fields.end() && !(found->second->form.several && (modifiers & (LOOM_SHIFT | LOOM_ALT)));
    }

    bool Fields::Press(LoomId id, uint32_t key, LoomModifiers modifiers, bool repeats)
    {
        auto found = m_fields.find(id);
        if (found == m_fields.end())
        {
            return false;
        }
        auto field = found->second;
        if (key == VK_ESCAPE && field->form.search && !field->text.empty())
        {
            field->box.as<TextBox>().Text(L"");
            return true;
        }
        if (key != VK_RETURN)
        {
            return false;
        }
        if (!Sends(id, key, modifiers))
        {
            auto box = field->box.as<TextBox>();
            box.SelectedText(L"\r");
            box.Select(box.SelectionStart() + box.SelectionLength(), 0);
            return true;
        }
        if (!repeats)
        {
            m_calls.changed(id, std::string(field->text), true);
        }
        return true;
    }

    bool Fields::Measure(LoomFieldItem const& field, double max_width, LoomPoint& size)
    {
        size.x = std::isfinite(max_width) ? max_width : Narrowest;
        if (TextOf(field.look) == "search")
        {
            size.y = SearchHigh;
            return true;
        }
        constexpr float Any = std::numeric_limits<float>::infinity();
        auto tall = [&](std::wstring const& text, bool wraps, float width) {
            if (!m_sample)
            {
                m_sample = TextBox();
                m_sample.Template(Plain(false));
                m_sample.MinWidth(0);
                m_sample.MinHeight(0);
                m_sample.Padding({});
                m_sample.IsTabStop(false);
                m_sample.AcceptsReturn(true);
                m_samples.Children().Append(m_sample);
            }
            Dress(m_sample, field.font);
            m_sample.TextWrapping(wraps ? TextWrapping::Wrap : TextWrapping::NoWrap);
            m_sample.Text(text);
            m_sample.Measure({ width, Any });
            return double(m_sample.DesiredSize().Height);
        };
        auto key = std::make_tuple(std::string(TextOf(field.font.family)), field.font.size, field.font.weight, field.font.flags);
        auto line = m_lines.find(key);
        if (line == m_lines.end())
        {
            double height = std::ceil(tall(L"X", false, Any));
            if (height <= 0)
            {
                return false;
            }
            line = m_lines.emplace(std::move(key), height).first;
        }
        size.y = line->second;
        if (!field.secret && field.max_lines != 1 && field.text.size > 0)
        {
            size.y = std::max(size.y, std::ceil(tall(Boxed(TextOf(field.text)), true, float(size.x))));
            if (field.max_lines)
            {
                size.y = std::min(size.y, line->second * field.max_lines);
            }
        }
        return true;
    }
}
