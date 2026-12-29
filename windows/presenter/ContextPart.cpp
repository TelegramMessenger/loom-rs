#include "ContextPart.h"

#include "Presenter.h"
#include "WindowPart.h"

#include <algorithm>
#include <cstring>
#include <utility>

namespace loom
{
    namespace
    {
        LoomNamedColor const Plain[] = { { { "text", 4 }, 0xff1b1b1bu } };

        ContextPart& Of(void* context)
        {
            return *static_cast<ContextPart*>(context);
        }
    }

    ContextPart::Applying::Applying(ContextPart& part) : m_part(part)
    {
        ++m_part.m_applies;
    }

    ContextPart::Applying::~Applying()
    {
        --m_part.m_applies;
        m_part.Arrange();
    }

    ContextPart::Inside::Inside(ContextPart& part, Phase phase, LoomPort asks) :
        m_part(part), m_before(std::exchange(part.m_phase, phase)), m_asks(asks)
    {
        if (m_asks)
        {
            m_part.m_asking.push_back(m_asks);
        }
    }

    ContextPart::Inside::~Inside()
    {
        if (m_asks)
        {
            m_part.m_asking.pop_back();
        }
        m_part.m_phase = m_before;
        m_part.Arrange();
    }

    ContextPart::ContextPart(LoomPresenterOwner const& owner) : m_owner(owner)
    {
    }

    ContextPart::~ContextPart()
    {
        m_text_changes.revoke();
        m_color_changes.revoke();
        m_power_changes.revoke();
        if (m_context)
        {
            for (auto const* event : m_events)
            {
                loom_event_free(m_context, event);
            }
            loom_context_free(m_context);
        }
        if (m_owner.ended)
        {
            m_owner.ended(m_owner.context);
        }
    }

    LoomStatus ContextPart::Begin(LoomApp const& app, LoomPresenterAssets const& assets)
    {
        if (m_context)
        {
            return LOOM_BAD_CALL;
        }
        m_app = app;
        m_assets = assets;
        m_fonts = Fonts::System();
        m_texts = std::make_unique<Texts>(m_fonts);
        m_texts->Enlarge(m_settings.TextScaleFactor());
        auto wrapped = Wrapped();
        LoomContext* context = nullptr;
        if (auto status = loom_context_create(LOOM_INTERFACE, &wrapped, &context); status != LOOM_OK)
        {
            return status;
        }
        m_context = context;
        auto status = Surround();
        for (size_t i = 0; status == LOOM_OK && i < m_windows.size(); ++i)
        {
            status = m_windows[i]->Root();
        }
        Watch();
        return status;
    }

    void ContextPart::AskForGraphics(void* (*graphics)(void* context, void* compositor))
    {
        m_graphics.reset();
        if (!graphics)
        {
            return;
        }
        m_graphics = std::make_shared<Devices::Given>(
            [part = weak_from_this(), graphics](winrt::UIComposition::Compositor const& compositor) -> winrt::UIComposition::CompositionGraphicsDevice {
                auto here = part.lock();
                if (!here)
                {
                    return nullptr;
                }
                Inside inside(*here, Phase::Working);
                winrt::Windows::Foundation::IInspectable given{ graphics(here->m_owner.context, winrt::get_abi(compositor)),
                    winrt::take_ownership_from_abi };
                return given.try_as<winrt::UIComposition::CompositionGraphicsDevice>();
            });
    }

    void ContextPart::Watch()
    {
        auto hears = [this](void (ContextPart::*changed)()) {
            return [part = weak_from_this(), queue = m_queue, changed](auto const&, auto const&) {
                queue.TryEnqueue(winrt::UIDispatching::DispatcherQueuePriority::Low, [part, changed] {
                    if (auto kept = part.lock())
                    {
                        (*kept.*changed)();
                    }
                });
            };
        };
        m_text_changes = m_settings.TextScaleFactorChanged(winrt::auto_revoke, hears(&ContextPart::Enlarge));
        m_color_changes = m_settings.ColorValuesChanged(winrt::auto_revoke, hears(&ContextPart::Changed));
        m_power_changes = winrt::Windows::System::Power::PowerManager::EnergySaverStatusChanged(winrt::auto_revoke, hears(&ContextPart::Changed));
    }

    void ContextPart::Changed()
    {
        Surround();
    }

    ContextPart::Known ContextPart::KnownNow() const
    {
        using namespace winrt::Windows::System::Power;
        HIGHCONTRASTW contrast{ sizeof(contrast) };
        bool contrasts = SystemParametersInfoW(SPI_GETHIGHCONTRAST, sizeof(contrast), &contrast, 0) && (contrast.dwFlags & HCF_HIGHCONTRASTON);
        bool saves = m_told.power_saving == LOOM_PRESENTER_FOLLOWS ? PowerManager::EnergySaverStatus() == EnergySaverStatus::On
                                                                   : m_told.power_saving == LOOM_PRESENTER_ON;
        return { m_told.assets, saves, contrasts };
    }

    LoomApp ContextPart::Wrapped()
    {
        LoomApp app = m_app;
        app.context = this;
        app.port_at = [](void* context, LoomRoot root, LoomPort port, LoomPoint* at) {
            try
            {
                return Of(context).PlaceOf(root, port, *at);
            }
            catch (...)
            {
                return false;
            }
        };
        if (m_app.call)
        {
            app.call = [](void* context, LoomCaller const* caller, uint32_t function, LoomValue const* arguments, size_t count,
                           LoomAnswer* answer) {
                auto& here = Of(context);
                Inside inside(here, Phase::Working);
                here.m_app.call(here.m_app.context, caller, function, arguments, count, answer);
            };
        }
        if (m_app.subscribe)
        {
            app.subscribe = [](void* context, LoomCaller const* caller, uint64_t subscription, uint32_t function, LoomValue const* arguments,
                                size_t count, LoomAnswer* answer) {
                auto& here = Of(context);
                Inside inside(here, Phase::Working);
                here.m_app.subscribe(here.m_app.context, caller, subscription, function, arguments, count, answer);
            };
        }
        if (m_app.unsubscribe)
        {
            app.unsubscribe = [](void* context, uint64_t subscription) {
                auto& here = Of(context);
                Inside inside(here, Phase::Working);
                here.m_app.unsubscribe(here.m_app.context, subscription);
            };
        }
        if (m_app.read_rows)
        {
            app.read_rows = [](void* context, LoomCaller const* caller, uint64_t list, uint64_t first, uint64_t count, LoomAnswer* answer) {
                auto& here = Of(context);
                if (caller->tag)
                {
                    Inside inside(here, Phase::Working);
                    here.m_app.read_rows(here.m_app.context, caller, list, first, count, answer);
                }
            };
        }
        if (m_app.row_with_key)
        {
            app.row_with_key = [](void* context, LoomCaller const* caller, uint64_t list, LoomValue const* key, uint64_t* row) -> LoomRowPlace {
                auto& here = Of(context);
                if (!caller->tag)
                {
                    return LOOM_ROW_UNKNOWN;
                }
                Inside inside(here, Phase::Working);
                return here.m_app.row_with_key(here.m_app.context, caller, list, key, row);
            };
        }
        if (m_app.string)
        {
            app.string = [](void* context, LoomString language, LoomString key, LoomValue const* arguments, size_t count,
                             LoomAnswer* answer) {
                auto& here = Of(context);
                Inside inside(here, Phase::Working);
                here.m_app.string(here.m_app.context, language, key, arguments, count, answer);
            };
        }
        if (m_app.format)
        {
            app.format = [](void* context, LoomString language, LoomFormat format, LoomValue const* arguments, size_t count,
                             LoomAnswer* answer) {
                auto& here = Of(context);
                Inside inside(here, Phase::Working);
                here.m_app.format(here.m_app.context, language, format, arguments, count, answer);
            };
        }
        if (m_app.fault)
        {
            app.fault = [](void* context, LoomFault const* fault) {
                auto& here = Of(context);
                if (fault->tag || !fault->port)
                {
                    Inside inside(here, Phase::Working);
                    here.m_app.fault(here.m_app.context, fault);
                }
            };
        }
        app.measure_text = [](void* context, LoomText const* text, LoomTextSize* size) {
            try
            {
                Of(context).m_texts->Measure(*text, *size);
            }
            catch (...)
            {
                *size = {};
            }
        };
        app.text_at = [](void* context, LoomText const* text, LoomPoint size, LoomPoint point) -> uint32_t {
            try
            {
                return Of(context).m_texts->At(*text, size, point);
            }
            catch (...)
            {
                return LOOM_NO_INDEX;
            }
        };
        app.forget_text = [](void* context, uint64_t layout) { Of(context).m_texts->Forget(layout); };
        app.measure = [](void* context, LoomCaller const* caller, LoomMeasure const* what, LoomTextSize* size) {
            auto& here = Of(context);
            Inside inside(here, Phase::Measuring, caller->port);
            return here.Measure(*caller, *what, *size);
        };
        app.wake = [](void* context, LoomRoot root) {
            for (auto* window : Of(context).m_windows)
            {
                if (window->Id() == root)
                {
                    window->Wake();
                }
            }
        };
        return app;
    }

    bool ContextPart::Measure(LoomCaller const& caller, LoomMeasure const& what, LoomTextSize& size)
    {
        if (what.kind == LOOM_ITEM_IMAGE && what.as.image)
        {
            auto const& name = what.as.image->name;
            if (auto glyph = GlyphOf({ name.data, name.size }))
            {
                size = { glyph->size, glyph->size };
                return true;
            }
            LoomPixels pixels{};
            if (!m_assets.image || !m_assets.image(m_assets.context, name, &pixels) || !pixels.pixels)
            {
                return false;
            }
            size = { double(pixels.width), double(pixels.height) };
            return true;
        }
        auto* asks = PageOf(caller.port);
        if (asks && asks->Makes() && m_app.measure && m_app.measure(m_app.context, &caller, &what, &size))
        {
            return true;
        }
        try
        {
            if (what.kind == LOOM_ITEM_FIELD && what.as.field)
            {
                auto* page = PageOf(caller.port);
                return page && page->MeasureField(*what.as.field, what.max_width, size);
            }
            if (what.kind != LOOM_ITEM_CONTROL || !what.as.control)
            {
                return false;
            }
            auto wished = ControlSize(*what.as.control, *m_texts, what.max_width);
            size = { wished.x, wished.y };
            return true;
        }
        catch (...)
        {
            return false;
        }
    }

    Images ContextPart::ImagesOf()
    {
        if (!m_assets.image && !m_assets.glyph)
        {
            return {};
        }
        return [this](std::string const& name) -> std::shared_ptr<Bitmap const> {
            if (auto glyph = GlyphOf(name))
            {
                return glyph;
            }
            LoomPixels pixels{};
            if (!m_assets.image || !m_assets.image(m_assets.context, { name.data(), name.size() }, &pixels) || !pixels.pixels)
            {
                return nullptr;
            }
            auto bitmap = std::make_shared<Bitmap>();
            bitmap->width = pixels.width;
            bitmap->height = pixels.height;
            bitmap->pixels.resize(size_t(pixels.width) * pixels.height);
            for (uint32_t row = 0; row < pixels.height; ++row)
            {
                std::memcpy(bitmap->pixels.data() + size_t(row) * pixels.width,
                    static_cast<uint8_t const*>(pixels.pixels) + size_t(row) * pixels.stride, size_t(pixels.width) * 4);
            }
            return bitmap;
        };
    }

    std::shared_ptr<Bitmap const> ContextPart::GlyphOf(std::string const& name)
    {
        if (!m_assets.glyph)
        {
            return nullptr;
        }
        if (auto found = m_glyphs.find(name); found != m_glyphs.end())
        {
            return found->second;
        }
        std::shared_ptr<Bitmap const> kept;
        LoomGlyph glyph{};
        if (m_assets.glyph(m_assets.context, { name.data(), name.size() }, &glyph) && glyph.text.size > 0 && glyph.size > 0)
        {
            auto made = std::make_shared<Bitmap>();
            made->glyph.assign(glyph.text.data, glyph.text.size);
            made->family.assign(glyph.family.data, glyph.family.size);
            made->size = glyph.size;
            kept = std::move(made);
        }
        m_glyphs.insert_or_assign(name, kept);
        return kept;
    }

    bool ContextPart::Refuses(LoomPort port) const
    {
        return m_phase == Phase::Working ||
            (m_phase == Phase::Measuring && (!port || std::find(m_asking.begin(), m_asking.end(), port) != m_asking.end()));
    }

    void ContextPart::Later(LoomPort port, std::function<void()> call)
    {
        m_kept.push_back({ port, std::move(call) });
        Arrange();
    }

    void ContextPart::Arrange()
    {
        if (m_kept.empty() || m_posted || m_settles || IsBusy())
        {
            return;
        }
        m_posted = m_queue.TryEnqueue([part = weak_from_this()] {
            if (auto kept = part.lock())
            {
                kept->m_posted = false;
                kept->Settle();
            }
        });
    }

    void ContextPart::Settle()
    {
        if (m_kept.empty() || m_settles || IsBusy())
        {
            return;
        }
        auto self = shared_from_this();
        struct Settling
        {
            explicit Settling(ContextPart& part) : part(part)
            {
                part.m_settles = true;
            }

            ~Settling()
            {
                part.m_settles = false;
                part.Arrange();
            }

            ContextPart& part;
        } settling(*this);
        for (auto count = m_kept.size(); count > 0; --count)
        {
            auto next = std::move(m_kept.front());
            m_kept.pop_front();
            next.call();
        }
    }

    bool ContextPart::Ready(LoomPort port)
    {
        Settle();
        return !Refuses(port) &&
            std::none_of(m_kept.begin(), m_kept.end(), [port](Kept const& kept) { return !port || !kept.port || kept.port == port; });
    }

    bool ContextPart::Events()
    {
        if (!m_context)
        {
            return true;
        }
        if (IsBusy())
        {
            return false;
        }
        auto self = shared_from_this();
        while (true)
        {
            while (auto const* event = loom_context_next_event(m_context))
            {
                m_events.push_back(event);
            }
            auto next = std::find_if(m_events.begin(), m_events.end(), [this](LoomEvent const* event) {
                auto const* page = PageOf(event->port);
                return !page || !page->Hears();
            });
            if (next == m_events.end())
            {
                return true;
            }
            struct Held
            {
                LoomContext* context;
                LoomEvent const* event;

                ~Held()
                {
                    loom_event_free(context, event);
                }
            } held{ m_context, *next };
            m_events.erase(next);
            if (auto* page = PageOf(held.event->port))
            {
                page->Take(*held.event);
            }
        }
    }

    LoomStatus ContextPart::Surround(LoomPresenterSurroundings const& surroundings)
    {
        Told told{ surroundings.assets, surroundings.power_saving };
        if (told == m_told)
        {
            return LOOM_OK;
        }
        m_told = told;
        return m_context ? Surround() : LoomStatus(LOOM_OK);
    }

    LoomStatus ContextPart::Surround()
    {
        if (IsBusy())
        {
            Later(0, [this] { Surround(); });
            return LOOM_OK;
        }
        auto known = KnownNow();
        if (m_known == known)
        {
            return LOOM_OK;
        }
        bool renews = m_known && m_known->assets != known.assets;
        m_known = known;
        if (renews)
        {
            m_glyphs.clear();
            m_fonts = Fonts::System();
            m_texts->Renew(m_fonts);
            for (size_t i = 0; i < m_windows.size(); ++i)
            {
                m_windows[i]->Renewed();
            }
        }
        LoomEnvironment now{};
        now.colors = Plain;
        now.color_count = std::size(Plain);
        now.assets = known.assets;
        now.power_saving = known.power_saving;
        now.high_contrast = known.high_contrast;
        now.parts = LOOM_ENVIRONMENT_POWER_SAVING | LOOM_ENVIRONMENT_HIGH_CONTRAST;
        return loom_context_environment(m_context, &now);
    }

    void ContextPart::Enlarge()
    {
        if (IsBusy())
        {
            Later(0, [this] { Enlarge(); });
            return;
        }
        if (m_texts->Enlarge(m_settings.TextScaleFactor()))
        {
            for (auto* window : m_windows)
            {
                window->Enlarged();
            }
        }
    }

    void ContextPart::Add(WindowPart& window)
    {
        m_windows.push_back(&window);
    }

    void ContextPart::Remove(WindowPart& window)
    {
        std::erase(m_windows, &window);
    }

    void ContextPart::Opening()
    {
        m_glyphs.clear();
        if (!m_pages.empty() || Refuses())
        {
            return;
        }
        loom_context_locale(m_context);
        if (auto fonts = Fonts::System(); fonts.files != m_fonts.files)
        {
            m_fonts = std::move(fonts);
            m_texts = std::make_unique<Texts>(m_fonts);
            m_texts->Enlarge(m_settings.TextScaleFactor());
        }
    }

    void ContextPart::Add(Presenter& page, LoomPort port)
    {
        m_pages.insert_or_assign(port, &page);
    }

    void ContextPart::Remove(LoomPort port)
    {
        if (Refuses(port))
        {
            auto* page = PageOf(port);
            Later(port, [this, port, place = page ? page->Place() : std::nullopt] {
                m_freed = place;
                loom_port_free(m_context, port);
                m_freed.reset();
            });
        }
        else
        {
            loom_port_free(m_context, port);
        }
        m_pages.erase(port);
    }

    bool ContextPart::PlaceOf(LoomRoot root, LoomPort port, LoomPoint& at) const
    {
        auto window = std::find_if(m_windows.begin(), m_windows.end(), [root](WindowPart const* one) { return one->Id() == root; });
        if (window == m_windows.end())
        {
            return false;
        }
        auto* page = PageOf(port);
        auto place = page ? page->Place() : m_freed;
        if (!place)
        {
            return false;
        }
        at = { place->x, place->y };
        if (Draws())
        {
            return page && (*window)->Crosses(*page);
        }
        (*window)->Leaves(*place);
        return true;
    }

    Presenter* ContextPart::PageOf(LoomPort port) const
    {
        auto found = m_pages.find(port);
        return found == m_pages.end() ? nullptr : found->second;
    }
}
