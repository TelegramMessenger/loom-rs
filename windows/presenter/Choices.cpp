#include "Choices.h"
#include "Presenter.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <string_view>

#ifdef WINUI3
#include <winrt/Microsoft.UI.Content.h>
#else
#include <corewindow.h>
#endif

extern "C" uint8_t const* loom_presenter_choices(size_t* size);

namespace loom
{
    using namespace winrt::UIXaml;
    using winrt::UIXaml::Controls::Primitives::Popup;

    namespace
    {
        constexpr double Edge = 5;
        constexpr double Most = 504;
        constexpr double Least = 80;
        constexpr double RowText = 6 + 11;
        constexpr double BoxText = 12;
        constexpr double Inset = RowText - BoxText;
        constexpr uint32_t Shown = 15;
        constexpr uint32_t Side = 7;
        constexpr double OpenRatio = 0.5;
        constexpr double CloseRatio = 0.15;
        constexpr float Depth = 32;
        constexpr double Corner = 8;

        double Now()
        {
            LARGE_INTEGER counter, frequency;
            QueryPerformanceCounter(&counter);
            QueryPerformanceFrequency(&frequency);
            return double(counter.QuadPart) / double(frequency.QuadPart);
        }

        LoomString Name(std::string_view name)
        {
            return { name.data(), name.size() };
        }

        double Band(double ratio, double off, double height)
        {
            double clip = height * ratio;
            if (std::abs(off) > height * (1 - ratio) / 2)
            {
                return (clip / 2 - (height / 2 - std::abs(off))) / height * 2 + ratio;
            }
            return ratio;
        }

        LoomRect Area(winrt::UIXaml::XamlRoot const& root)
        {
            auto size = root.Size();
            LoomRect window{ 0, 0, size.Width, size.Height };
            HWND hwnd = nullptr;
#ifdef WINUI3
            if (auto environment = root.ContentIslandEnvironment())
            {
                hwnd = reinterpret_cast<HWND>(environment.AppWindowId().Value);
            }
#else
            if (auto interop = winrt::Windows::UI::Core::CoreWindow::GetForCurrentThread().try_as<ICoreWindowInterop>())
            {
                interop->get_WindowHandle(&hwnd);
            }
#endif
            MONITORINFO monitor{ sizeof(monitor) };
            POINT origin{};
            if (!hwnd || !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &monitor) || !ClientToScreen(hwnd, &origin))
            {
                return window;
            }
            double scale = root.RasterizationScale();
            auto const& work = monitor.rcWork;
            return { (work.left - origin.x) / scale, (work.top - origin.y) / scale, (work.right - work.left) / scale,
                (work.bottom - work.top) / scale };
        }

        bool Animated()
        {
            return winrt::Windows::UI::ViewManagement::UISettings().AnimationsEnabled();
        }

        LoomValue Int(int64_t value)
        {
            LoomValue made{};
            made.kind = LOOM_VALUE_INT;
            made.as.integer = value;
            return made;
        }
    }

    Placement Place(uint32_t count, int64_t chosen, double row, double edge, double most, double box_top, double box_height, double window)
    {
        Placement placed;
        if (count == 0)
        {
            placed.top = box_top;
            placed.height = box_height;
            return placed;
        }
        int64_t center = chosen >= 0 && chosen < int64_t(count) ? chosen : int64_t(count / 2);
        if (box_top + box_height >= window)
        {
            box_top = window - box_height;
        }
        double above = std::max(box_top + box_height / 2 - row / 2 - edge, 0.0);
        double upper = std::max(box_top + box_height / 2 - most / 2, 0.0);
        double reach = above + row + 2 * edge;
        double below = std::min(reach, window);
        double lower = std::min(upper + most, window);
        int64_t up = center - 1;
        int64_t down = center + 1;
        uint32_t laid = 1;
        uint32_t side = std::min(Side, count);
        uint32_t shown = std::min(Shown, count);
        if (reach > window)
        {
            above = std::max(above - reach + window, 0.0);
        }
        while (up >= 0 && above - row >= upper && laid < side)
        {
            above -= row;
            ++laid;
            --up;
        }
        while (down < int64_t(count) && below + row < lower && below - above < most && laid < shown)
        {
            below += row;
            ++laid;
            ++down;
        }
        while ((up >= 0 || down < int64_t(count)) && below - above + row <= most && (below + row < window || above - row >= 0) &&
               laid < shown)
        {
            if (up >= 0)
            {
                --up;
            }
            else
            {
                ++down;
            }
            if (above - row <= 0)
            {
                below += row;
            }
            else
            {
                above -= row;
            }
            ++laid;
        }
        placed.first = uint32_t(up + 1);
        placed.top = above;
        placed.height = below - above;
        return placed;
    }

    Choices::Choices(Chosen chosen) : m_chosen(std::move(chosen))
    {
    }

    Choices::~Choices()
    {
        Close();
        Release();
        if (m_page)
        {
            loom_page_free(m_page);
        }
    }

    void Choices::Open(FrameworkElement const& host, LoomTheme const& theme, LoomId item, std::vector<std::string> const& titles,
        int64_t chosen, LoomRect box, bool right_to_left, bool ring)
    {
        Close();
        Release();
        if (!m_page)
        {
            size_t size = 0;
            auto const* data = loom_presenter_choices(&size);
            if (loom_page_load(data, size, &m_page) != LOOM_OK)
            {
                m_page = nullptr;
                return;
            }
        }
        void* made = nullptr;
        if (loom_presenter_create(&m_presenter, &made) != LOOM_OK)
        {
            m_presenter = nullptr;
            return;
        }
        winrt::Windows::Foundation::IInspectable element{ made, winrt::take_ownership_from_abi };
        m_element = element.as<FrameworkElement>();
        loom_presenter_theme(m_presenter, &theme);
        LoomApp app{};
        LoomPresenterApp owner{};
        owner.context = this;
        owner.event = Heard;
        if (loom_presenter_open(m_presenter, m_page, &app, &owner, &m_view) != LOOM_OK)
        {
            m_view = nullptr;
            Release();
            return;
        }

        std::vector<LoomValue> rows(titles.size());
        for (size_t i = 0; i < titles.size(); ++i)
        {
            rows[i].kind = LOOM_VALUE_STRING;
            rows[i].as.string = Name(titles[i]);
        }
        LoomValue list{};
        list.kind = LOOM_VALUE_ITEMS;
        list.as.items = { rows.data(), rows.size() };
        auto index = Int(chosen);
        double now = Now();
        loom_view_set(m_view, now, Name("titles"), &list);
        loom_view_set(m_view, now, Name("chosen"), &index);
        loom_presenter_refresh(m_presenter);

        auto origin = host.TransformToVisual(nullptr).TransformPoint({ float(box.x), float(box.y) });
        m_box = { origin.X, origin.Y, box.width, box.height };
        m_item = item;
        m_count = uint32_t(titles.size());
        m_index = chosen;
        m_right_to_left = right_to_left;
        m_ring = ring;
        m_placed = false;

        m_popup = Popup();
        m_popup.XamlRoot(host.XamlRoot());
        m_popup.ShouldConstrainToRootBounds(false);
        m_frame = winrt::UIControls::Border();
        m_frame.CornerRadius({ Corner, Corner, Corner, Corner });
        m_frame.Background(winrt::UIMedia::SolidColorBrush(theme.dark ? winrt::UIColors::Color{ 0xff, 0x2c, 0x2c, 0x2c } : winrt::UIColors::Color{ 0xff, 0xf9, 0xf9, 0xf9 }));
        m_frame.Child(m_element);
        m_frame.Name(L"DropShadowFadeInTarget");
        m_frame.Shadow(winrt::UIMedia::ThemeShadow());
        m_frame.Translation({ 0, 0, Depth });
        m_popup.Child(m_frame);
        m_popup.IsLightDismissEnabled(true);
        m_popup.HorizontalOffset(m_box.x);
        m_popup.VerticalOffset(m_box.y);
        m_frame.Opacity(0);
        m_sized = m_element.SizeChanged(winrt::auto_revoke, [this](auto const&, auto const&) { Sized(); });
        m_closed = m_popup.Closed(winrt::auto_revoke, [this](auto const&, auto const&) { Finish(-1, false); });
        m_popup.IsOpen(true);
    }

    void Choices::Sized()
    {
        if (m_placed || !m_view)
        {
            return;
        }
        m_placed = true;
        m_sized.revoke();
        double width = m_element.ActualWidth();
        double height = m_element.ActualHeight();
        auto area = Area(m_element.XamlRoot());
        double row = m_count ? (height - 2 * Edge) / double(m_count) : 0;
        auto placed = Place(m_count, m_index, row, Edge, Most, m_box.y - area.y, m_box.height, area.height);
        placed.top += area.y;
        width = std::min(std::max({ width, m_box.width + 2 * Inset, Least }), area.width);
        double scale = m_element.XamlRoot().RasterizationScale();
        auto snap = [scale](double value) { return std::round(value * scale) / scale; };
        double left = m_right_to_left ? snap(m_box.x + m_box.width - BoxText) + snap(RowText) - width : snap(m_box.x + BoxText) - snap(RowText);
        left = snap(std::clamp(left, area.x, std::max(area.x, area.x + area.width - width)));
        double shown = std::max(std::min(height, placed.height), m_box.height);
        double top = placed.top;
        if (top + shown > area.y + area.height)
        {
            top = std::max(top - (top + shown - area.y - area.height), area.y);
        }
        top = snap(top);
        m_element.Width(width);
        if (shown < height)
        {
            m_element.Height(shown);
        }
        m_popup.HorizontalOffset(left);
        m_popup.VerticalOffset(top);
        if (placed.first)
        {
            loom_presenter_scroll_to(m_presenter, double(placed.first) * row);
        }
        Reveal(top, shown);
        m_frame.Opacity(1);
        reinterpret_cast<Presenter*>(m_presenter)->Ring(m_ring);
        auto at = Int(m_index >= 0 && m_index < int64_t(m_count) ? m_index : int64_t(placed.first));
        loom_view_send(m_view, Now(), Name("open"), &at, 1);
        loom_presenter_refresh(m_presenter);
    }

    void Choices::Heard(void* context, LoomEvent const* event)
    {
        auto* self = static_cast<Choices*>(context);
        if (event->kind != LOOM_EVENT_NAMED)
        {
            return;
        }
        std::string_view name(event->name.data, event->name.size);
        if (name == "choose" && event->argument_count == 1)
        {
            auto const& value = event->arguments[0];
            int64_t index = value.kind == LOOM_VALUE_INT ? value.as.integer : value.kind == LOOM_VALUE_NUMBER ? int64_t(value.as.number) : -1;
            self->Finish(index, true);
        }
        else if (name == "dismiss")
        {
            self->Finish(-1, true);
        }
    }

    void Choices::Finish(int64_t index, bool focus)
    {
        if (!m_view)
        {
            return;
        }
        m_closed.revoke();
        m_sized.revoke();
        m_view = nullptr;
        if (focus && m_band && Animated())
        {
            Fold();
        }
        else
        {
            loom_presenter_close(m_presenter);
            m_popup.IsOpen(false);
        }
        m_chosen(m_item, index, focus);
    }

    void Choices::Reveal(double top, double height)
    {
        m_center = m_box.y + m_box.height / 2 - top;
        m_height = height;
        if (!Animated() || height <= 0)
        {
            return;
        }
        double off = m_center - height / 2;
        auto visual = winrt::UIHosting::ElementCompositionPreview::GetElementVisual(m_frame);
        auto compositor = visual.Compositor();
        m_band = compositor.CreatePropertySet();
        m_band.InsertScalar(L"h", float(Band(OpenRatio, off, height) * height));
        m_clip = compositor.CreateInsetClip();
        std::pair<wchar_t const*, wchar_t const*> const insets[] = { { L"TopInset", L"Max(0,c-p.h/2)" }, { L"BottomInset", L"Max(0,e-c-p.h/2)" } };
        for (auto const& [property, text] : insets)
        {
            auto expression = compositor.CreateExpressionAnimation(text);
            expression.SetReferenceParameter(L"p", m_band);
            expression.SetScalarParameter(L"c", float(m_center));
            expression.SetScalarParameter(L"e", float(height));
            m_clip.StartAnimation(property, expression);
        }
        visual.Clip(m_clip);
        auto batch = compositor.CreateScopedBatch(winrt::UIComposition::CompositionBatchTypes::Animation);
        auto grow = compositor.CreateScalarKeyFrameAnimation();
        grow.InsertKeyFrame(1, float((0.5 + std::abs(off) / height) * 2 * height), compositor.CreateCubicBezierEasingFunction({ 0, 0 }, { 0, 1 }));
        grow.Duration(std::chrono::milliseconds(250));
        m_band.StartAnimation(L"h", grow);
        m_frame.Translation({ 0, 0, 0 });
        batch.End();
        m_revealed.batch = batch;
        m_revealed.token = batch.Completed([this, visual, compositor](auto const&, auto const&) {
            m_revealed.Stop();
            if (m_folding || !m_frame)
            {
                return;
            }
            visual.Clip(nullptr);
            auto lift = compositor.CreateVector3KeyFrameAnimation();
            lift.InsertKeyFrame(0, { 0, 0, 0 });
            lift.InsertKeyFrame(1, { 0, 0, Depth }, compositor.CreateLinearEasingFunction());
            lift.Duration(std::chrono::milliseconds(125));
            lift.Target(L"Translation");
            m_frame.Translation({ 0, 0, Depth });
            m_frame.StartAnimation(lift);
        });
    }

    void Choices::Fold()
    {
        auto compositor = m_band.Compositor();
        double off = m_center - m_height / 2;
        m_revealed.Stop();
        winrt::UIHosting::ElementCompositionPreview::GetElementVisual(m_frame).Clip(m_clip);
        auto batch = compositor.CreateScopedBatch(winrt::UIComposition::CompositionBatchTypes::Animation);
        auto shrink = compositor.CreateScalarKeyFrameAnimation();
        shrink.InsertKeyFrame(1, float(Band(CloseRatio, off, m_height) * m_height), compositor.CreateCubicBezierEasingFunction({ 0, 0 }, { 0, 1 }));
        shrink.Duration(std::chrono::milliseconds(167));
        m_band.StartAnimation(L"h", shrink);
        auto linear = compositor.CreateLinearEasingFunction();
        auto fade = compositor.CreateScalarKeyFrameAnimation();
        fade.InsertKeyFrame(0, 1, linear);
        fade.InsertKeyFrame(84.0f / 167.0f, 1, linear);
        fade.InsertKeyFrame(1, 0, linear);
        fade.Duration(std::chrono::milliseconds(167));
        winrt::UIHosting::ElementCompositionPreview::GetElementVisual(m_frame).StartAnimation(L"Opacity", fade);
        batch.End();
        m_folding = true;
        m_folded.batch = batch;
        m_folded.token = batch.Completed([this](auto const&, auto const&) { Ended(); });
    }

    void Choices::Ended()
    {
        if (!m_folding)
        {
            return;
        }
        m_folding = false;
        m_folded.Stop();
        loom_presenter_close(m_presenter);
        m_popup.IsOpen(false);
    }

    void Choices::Close()
    {
        Ended();
        if (m_view)
        {
            m_closed.revoke();
            m_sized.revoke();
            m_view = nullptr;
            loom_presenter_close(m_presenter);
            m_popup.IsOpen(false);
        }
    }

    void Choices::Release()
    {
        if (m_popup)
        {
            m_popup.Child(nullptr);
            m_popup = nullptr;
        }
        m_revealed.Stop();
        m_folded.Stop();
        m_band = nullptr;
        m_clip = nullptr;
        m_frame = nullptr;
        m_element = nullptr;
        m_presenter = nullptr;
    }
}
