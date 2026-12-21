//! Weather & Time sheet (`docs/design/m8-ui-step2.md` §3.1, mockup `05-weather-time.html`).
//!
//! Renders a `520 px` POH paper sheet docked left (with scrim when opened from Pause) or anchored
//! top-right below the in-flight toolbar (`Alt+W`). All controls clamp strictly to valid physical
//! bounds (`wind_dir_deg ∈ [0, 360)`, `wind_speed_kt ∈ [0, 40]`, `wind_gust_kt ∈ [0, 50]`,
//! `qnh_hpa ∈ [940, 1050]`, `cloud_base_ft ∈ [500, 12_000]`, cover/precip ∈ [0, 1],
//! `time_minutes ∈ 0..1440`). Any manual edit disables `live_metar` auto-overwrite cleanly.

use vello::Scene;
use vello::kurbo::{Affine, Line as KurboLine, Point, Rect as KurboRect, RoundedRect, Stroke};
use vello::peniko::Fill;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::fonts::{TextSpec, UiFonts, format_thin_grouped_int};
use crate::tokens;

/// Standard conversion factor `hPa / inHg` (`1013.25 / 29.9212553...`).
pub const HPA_PER_INHG: f32 = 33.863_888;
pub const QNH_MIN_HPA: f32 = 940.0;
pub const QNH_MAX_HPA: f32 = 1050.0;
pub const WIND_SPEED_MAX_KT: f32 = 40.0;
pub const WIND_GUST_MAX_KT: f32 = 50.0;
pub const CLOUD_BASE_MIN_FT: f32 = 500.0;
pub const CLOUD_BASE_MAX_FT: f32 = 12_000.0;

/// Season selection for foliage, ground snow, and daylight profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SeasonChoice {
    #[default]
    Auto,
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl SeasonChoice {
    pub const ALL: [Self; 5] = [Self::Auto, Self::Spring, Self::Summer, Self::Autumn, Self::Winter];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (sim date)",
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Autumn => "Autumn",
            Self::Winter => "Winter",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Autumn => "Autumn",
            Self::Winter => "Winter",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Auto => Self::Spring,
            Self::Spring => Self::Summer,
            Self::Summer => Self::Autumn,
            Self::Autumn => Self::Winter,
            Self::Winter => Self::Auto,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Auto => Self::Winter,
            Self::Spring => Self::Auto,
            Self::Summer => Self::Spring,
            Self::Autumn => Self::Summer,
            Self::Winter => Self::Autumn,
        }
    }
}

/// Manual weather parameters edited in [`WeatherTimeSheet`], strictly bounded to valid ranges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherDraft {
    /// Wind direction FROM in degrees true, wrapped `[0, 360)`.
    pub wind_dir_deg: f32,
    /// Sustained wind speed in knots (`0..=40`).
    pub wind_speed_kt: f32,
    /// Gust speed in knots (`0..=50`, `0` or `>= wind_speed_kt`).
    pub wind_gust_kt: f32,
    /// Sea-level altimeter pressure in hectopascals (`940..=1050`).
    pub qnh_hpa: f32,
    /// Cumulus sky cover fraction (`0..=1`).
    pub cumulus_cover: f32,
    /// Cumulus base height in feet AGL (`500..=12 000`).
    pub cloud_base_ft: f32,
    /// Cirrus sky cover fraction (`0..=1`).
    pub cirrus_cover: f32,
    /// Rain intensity (`0..=1`).
    pub rain: f32,
    /// Snow intensity (`0..=1`).
    pub snow: f32,
    /// Runway/pavement wetness (`0..=1`).
    pub wetness: f32,
    /// Ground snow cover (`0..=1`).
    pub snow_cover: f32,
}

impl Default for WeatherDraft {
    fn default() -> Self {
        Self {
            wind_dir_deg: 210.0,
            wind_speed_kt: 8.0,
            wind_gust_kt: 0.0,
            qnh_hpa: 1013.25,
            cumulus_cover: 0.25,
            cloud_base_ft: 4500.0,
            cirrus_cover: 0.15,
            rain: 0.0,
            snow: 0.0,
            wetness: 0.0,
            snow_cover: 0.0,
        }
    }
}

impl WeatherDraft {
    /// Returns a copy with every field made finite and clamped to its valid physical range.
    #[must_use]
    pub fn clamped(self) -> Self {
        let finite_or = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
        let wind_dir_deg = finite_or(self.wind_dir_deg, 0.0).rem_euclid(360.0);
        let wind_dir_deg = if wind_dir_deg >= 360.0 { 0.0 } else { wind_dir_deg };
        let wind_speed_kt = finite_or(self.wind_speed_kt, 0.0).clamp(0.0, WIND_SPEED_MAX_KT);
        let raw_gust = finite_or(self.wind_gust_kt, 0.0).clamp(0.0, WIND_GUST_MAX_KT);
        let wind_gust_kt = if raw_gust <= 0.0 { 0.0 } else { raw_gust.max(wind_speed_kt) };
        let qnh_hpa = finite_or(self.qnh_hpa, 1013.25).clamp(QNH_MIN_HPA, QNH_MAX_HPA);
        let cumulus_cover = finite_or(self.cumulus_cover, 0.0).clamp(0.0, 1.0);
        let cloud_base_ft = finite_or(self.cloud_base_ft, 4500.0).clamp(CLOUD_BASE_MIN_FT, CLOUD_BASE_MAX_FT);
        let cirrus_cover = finite_or(self.cirrus_cover, 0.0).clamp(0.0, 1.0);
        let rain = finite_or(self.rain, 0.0).clamp(0.0, 1.0);
        let snow = finite_or(self.snow, 0.0).clamp(0.0, 1.0);
        let wetness = finite_or(self.wetness, 0.0).clamp(0.0, 1.0);
        let snow_cover = finite_or(self.snow_cover, 0.0).clamp(0.0, 1.0);
        Self {
            wind_dir_deg,
            wind_speed_kt,
            wind_gust_kt,
            qnh_hpa,
            cumulus_cover,
            cloud_base_ft,
            cirrus_cover,
            rain,
            snow,
            wetness,
            snow_cover,
        }
    }

    pub fn qnh_inhg(self) -> f32 {
        self.qnh_hpa / HPA_PER_INHG
    }
}

/// Actions emitted by [`WeatherTimeSheet`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WeatherAction {
    SetManual(WeatherDraft),
    FetchLiveMetar,
    ToggleLiveMetar(bool),
    SetTimeMinutes(u16),
    SetSeason(SeasonChoice),
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusItem {
    Back,
    ModeLive,
    ModeManual,
    FetchMetar,
    WindDir,
    WindSpeed,
    WindGust,
    Qnh,
    Cumulus,
    CloudBase,
    Cirrus,
    Rain,
    Snow,
    Wetness,
    SnowCover,
    TimeUtc,
    Season,
}

impl FocusItem {
    const ALL: [Self; 17] = [
        Self::Back,
        Self::ModeLive,
        Self::ModeManual,
        Self::FetchMetar,
        Self::WindDir,
        Self::WindSpeed,
        Self::WindGust,
        Self::Qnh,
        Self::Cumulus,
        Self::CloudBase,
        Self::Cirrus,
        Self::Rain,
        Self::Snow,
        Self::Wetness,
        Self::SnowCover,
        Self::TimeUtc,
        Self::Season,
    ];
}

#[derive(Clone, Debug)]
struct RowRects {
    item: FocusItem,
    row: KurboRect,
    minus: Option<KurboRect>,
    plus: Option<KurboRect>,
}

/// Computed logical-pixel layout for [`WeatherTimeSheet`].
#[derive(Clone, Debug)]
pub struct WeatherTimeLayout {
    pub viewport_rect: KurboRect,
    pub sheet_rect: KurboRect,
    pub back_rect: KurboRect,
    pub live_rect: KurboRect,
    pub manual_rect: KurboRect,
    pub fetch_rect: KurboRect,
    pub metar_box_rect: KurboRect,
    rows: Vec<RowRects>,
    pub season_rects: [KurboRect; 5],
}

impl WeatherTimeLayout {
    pub fn compute(width: u32, height: u32, docked_in_flight: bool) -> Self {
        let vw = f64::from(width.max(1));
        let vh = f64::from(height.max(1));
        let sheet_w = 520.0_f64.min(vw - 24.0).max(360.0);
        let sheet_rect = if docked_in_flight {
            let top = 56.0;
            let bottom = (vh - 16.0).max(top + 520.0);
            KurboRect::new((vw - sheet_w - 16.0).max(8.0), top, vw - 16.0, bottom)
        } else {
            KurboRect::new(0.0, 0.0, sheet_w, vh)
        };

        let pad_x = 24.0;
        let inner_l = sheet_rect.x0 + pad_x;
        let inner_r = sheet_rect.x1 - pad_x;
        let inner_w = (inner_r - inner_l).max(200.0);
        let compact = sheet_rect.height() < 760.0;
        let mut y = sheet_rect.y0 + if compact { 14.0 } else { 20.0 };

        let back_rect = KurboRect::new(inner_l, y, inner_l + 116.0, y + 28.0);
        y += 34.0;
        // Title block
        y += if compact { 32.0 } else { 40.0 };

        // Source mode row: [Live METAR] [Manual] ... [Fetch now]
        let btn_h = 30.0;
        let live_rect = KurboRect::new(inner_l, y, inner_l + 124.0, y + btn_h);
        let manual_rect = KurboRect::new(live_rect.x1 + 6.0, y, live_rect.x1 + 106.0, y + btn_h);
        let fetch_rect = KurboRect::new(inner_r - 112.0, y, inner_r, y + btn_h);
        y += btn_h + 8.0;

        // METAR readout box
        let metar_h = if compact { 36.0 } else { 44.0 };
        let metar_box_rect = KurboRect::new(inner_l, y, inner_r, y + metar_h);
        y += metar_h + if compact { 10.0 } else { 14.0 };

        // Parameter rows
        let row_h = if compact { 28.0 } else { 32.0 };
        let row_gap = if compact { 4.0 } else { 6.0 };
        let stepper_items = [
            FocusItem::WindDir,
            FocusItem::WindSpeed,
            FocusItem::WindGust,
            FocusItem::Qnh,
            FocusItem::Cumulus,
            FocusItem::CloudBase,
            FocusItem::Cirrus,
            FocusItem::Rain,
            FocusItem::Snow,
            FocusItem::Wetness,
            FocusItem::SnowCover,
            FocusItem::TimeUtc,
        ];
        let mut rows = Vec::with_capacity(stepper_items.len() + 1);
        for (idx, item) in stepper_items.into_iter().enumerate() {
            if idx == 4 || idx == 11 {
                y += if compact { 8.0 } else { 12.0 };
            }
            let row = KurboRect::new(inner_l, y, inner_r, y + row_h);
            let plus = KurboRect::new(inner_r - 30.0, y + 2.0, inner_r - 2.0, y + row_h - 2.0);
            let minus = KurboRect::new(plus.x0 - 34.0, y + 2.0, plus.x0 - 6.0, y + row_h - 2.0);
            rows.push(RowRects { item, row, minus: Some(minus), plus: Some(plus) });
            y += row_h + row_gap;
        }

        // Season segmented buttons
        y += 4.0;
        let seg_h = 28.0;
        let seg_gap = 4.0;
        let seg_w = (inner_w - seg_gap * 4.0) / 5.0;
        let mut season_rects = [KurboRect::ZERO; 5];
        for (i, slot) in season_rects.iter_mut().enumerate() {
            let x0 = inner_l + (i as f64) * (seg_w + seg_gap);
            *slot = KurboRect::new(x0, y, x0 + seg_w, y + seg_h);
        }
        rows.push(RowRects {
            item: FocusItem::Season,
            row: KurboRect::new(inner_l, y, inner_r, y + seg_h),
            minus: None,
            plus: None,
        });

        Self {
            viewport_rect: KurboRect::new(0.0, 0.0, vw, vh),
            sheet_rect,
            back_rect,
            live_rect,
            manual_rect,
            fetch_rect,
            metar_box_rect,
            rows,
            season_rects,
        }
    }
}

/// Interactive Weather & Time POH sheet.
pub struct WeatherTimeSheet {
    station_icao: String,
    back_label: String,
    docked_in_flight: bool,
    live_metar: bool,
    metar_raw: Option<String>,
    metar_observed_utc: Option<String>,
    metar_error: Option<String>,
    draft: WeatherDraft,
    time_minutes: u16,
    season: SeasonChoice,
    focus_index: usize,
    hover_point: Option<Point>,
    modifiers: ModifiersState,
    layout: Option<WeatherTimeLayout>,
    viewport: (u32, u32),
}

impl Default for WeatherTimeSheet {
    fn default() -> Self {
        Self::new()
    }
}

impl WeatherTimeSheet {
    pub fn new() -> Self {
        Self {
            station_icao: "KJAC".to_owned(),
            back_label: "← Pause".to_owned(),
            docked_in_flight: false,
            live_metar: false,
            metar_raw: None,
            metar_observed_utc: None,
            metar_error: None,
            draft: WeatherDraft::default(),
            time_minutes: 15 * 60 + 30,
            season: SeasonChoice::Auto,
            focus_index: 1,
            hover_point: None,
            modifiers: ModifiersState::empty(),
            layout: None,
            viewport: (1280, 720),
        }
    }

    pub fn set_context(&mut self, station_icao: &str, back_label: &str, docked_in_flight: bool) {
        self.station_icao = station_icao.to_owned();
        self.back_label = back_label.to_owned();
        if self.docked_in_flight != docked_in_flight {
            self.docked_in_flight = docked_in_flight;
            self.layout = None;
        }
    }

    pub fn set_state(
        &mut self,
        live_metar: bool,
        draft: WeatherDraft,
        time_minutes: u16,
        season: SeasonChoice,
    ) {
        self.live_metar = live_metar;
        self.draft = draft.clamped();
        self.time_minutes = time_minutes % 1440;
        self.season = season;
    }

    pub fn set_metar_status(
        &mut self,
        raw: Option<String>,
        observed_utc: Option<String>,
        error: Option<String>,
    ) {
        self.metar_raw = raw;
        self.metar_observed_utc = observed_utc;
        self.metar_error = error;
    }

    pub fn live_metar(&self) -> bool {
        self.live_metar
    }

    pub fn draft(&self) -> WeatherDraft {
        self.draft
    }

    pub fn time_minutes(&self) -> u16 {
        self.time_minutes
    }

    pub fn season(&self) -> SeasonChoice {
        self.season
    }

    pub fn metar_error(&self) -> Option<&str> {
        self.metar_error.as_deref()
    }

    pub fn docked_in_flight(&self) -> bool {
        self.docked_in_flight
    }

    pub fn ensure_layout(&mut self, width: u32, height: u32) -> &WeatherTimeLayout {
        if self.viewport != (width, height) || self.layout.is_none() {
            self.viewport = (width, height);
            self.layout = Some(WeatherTimeLayout::compute(width, height, self.docked_in_flight));
        }
        self.layout.as_ref().expect("weather layout computed")
    }

    fn focused(&self) -> FocusItem {
        FocusItem::ALL[self.focus_index.min(FocusItem::ALL.len() - 1)]
    }

    fn adjust_focused(&mut self, delta: i32) -> Option<WeatherAction> {
        let step = delta as f32;
        match self.focused() {
            FocusItem::WindDir => {
                self.live_metar = false;
                self.draft.wind_dir_deg = (self.draft.wind_dir_deg + 10.0 * step).rem_euclid(360.0);
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::WindSpeed => {
                self.live_metar = false;
                self.draft.wind_speed_kt += 2.0 * step;
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::WindGust => {
                self.live_metar = false;
                if delta > 0 && self.draft.wind_gust_kt <= 0.0 {
                    self.draft.wind_gust_kt = (self.draft.wind_speed_kt + 5.0).min(WIND_GUST_MAX_KT);
                } else if delta < 0 && self.draft.wind_gust_kt <= self.draft.wind_speed_kt + 2.0 {
                    self.draft.wind_gust_kt = 0.0;
                } else {
                    self.draft.wind_gust_kt += 2.0 * step;
                }
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::Qnh => {
                self.live_metar = false;
                self.draft.qnh_hpa += step;
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::Cumulus => {
                self.live_metar = false;
                self.draft.cumulus_cover += 0.1 * step;
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::CloudBase => {
                self.live_metar = false;
                self.draft.cloud_base_ft += 500.0 * step;
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::Cirrus => {
                self.live_metar = false;
                self.draft.cirrus_cover += 0.1 * step;
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::Rain => {
                self.live_metar = false;
                self.draft.rain += 0.1 * step;
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::Snow => {
                self.live_metar = false;
                self.draft.snow += 0.1 * step;
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::Wetness => {
                self.live_metar = false;
                self.draft.wetness += 0.1 * step;
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::SnowCover => {
                self.live_metar = false;
                self.draft.snow_cover += 0.1 * step;
                self.draft = self.draft.clamped();
                Some(WeatherAction::SetManual(self.draft))
            }
            FocusItem::TimeUtc => {
                let next = (i32::from(self.time_minutes) + 15 * delta).rem_euclid(1440) as u16;
                self.time_minutes = next;
                Some(WeatherAction::SetTimeMinutes(next))
            }
            FocusItem::Season => {
                self.season = if delta >= 0 { self.season.next() } else { self.season.prev() };
                Some(WeatherAction::SetSeason(self.season))
            }
            FocusItem::Back | FocusItem::ModeLive | FocusItem::ModeManual | FocusItem::FetchMetar => None,
        }
    }

    pub fn handle_event(&mut self, event: &WindowEvent, scale_factor: f64) -> Option<WeatherAction> {
        let scale = scale_factor.max(0.5);
        match event {
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                None
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.hover_point = Some(Point::new(position.x / scale, position.y / scale));
                None
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let pt = self.hover_point?;
                let layout = self.layout.clone()?;
                if layout.back_rect.contains(pt) {
                    return Some(WeatherAction::Back);
                }
                if layout.live_rect.contains(pt) {
                    self.live_metar = true;
                    return Some(WeatherAction::ToggleLiveMetar(true));
                }
                if layout.manual_rect.contains(pt) {
                    self.live_metar = false;
                    return Some(WeatherAction::ToggleLiveMetar(false));
                }
                if layout.fetch_rect.contains(pt) {
                    self.live_metar = true;
                    return Some(WeatherAction::FetchLiveMetar);
                }
                for (i, rect) in layout.season_rects.iter().enumerate() {
                    if rect.contains(pt) {
                        self.season = SeasonChoice::ALL[i];
                        return Some(WeatherAction::SetSeason(self.season));
                    }
                }
                for row in &layout.rows {
                    if let Some(m) = row.minus
                        && m.contains(pt)
                    {
                        self.focus_index = FocusItem::ALL.iter().position(|&f| f == row.item).unwrap_or(0);
                        return self.adjust_focused(-1);
                    }
                    if let Some(p) = row.plus
                        && p.contains(pt)
                    {
                        self.focus_index = FocusItem::ALL.iter().position(|&f| f == row.item).unwrap_or(0);
                        return self.adjust_focused(1);
                    }
                }
                if !layout.sheet_rect.contains(pt) && !self.docked_in_flight {
                    return Some(WeatherAction::Back);
                }
                None
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { state: ElementState::Pressed, physical_key: PhysicalKey::Code(code), .. },
                ..
            } => match code {
                KeyCode::Escape => Some(WeatherAction::Back),
                KeyCode::ArrowDown => {
                    self.focus_index = (self.focus_index + 1) % FocusItem::ALL.len();
                    None
                }
                KeyCode::ArrowUp => {
                    self.focus_index = (self.focus_index + FocusItem::ALL.len() - 1) % FocusItem::ALL.len();
                    None
                }
                KeyCode::Tab => {
                    if self.modifiers.shift_key() {
                        self.focus_index =
                            (self.focus_index + FocusItem::ALL.len() - 1) % FocusItem::ALL.len();
                    } else {
                        self.focus_index = (self.focus_index + 1) % FocusItem::ALL.len();
                    }
                    None
                }
                KeyCode::ArrowLeft => self.adjust_focused(-1),
                KeyCode::ArrowRight => self.adjust_focused(1),
                KeyCode::Enter | KeyCode::Space => match self.focused() {
                    FocusItem::Back => Some(WeatherAction::Back),
                    FocusItem::ModeLive => {
                        self.live_metar = true;
                        Some(WeatherAction::ToggleLiveMetar(true))
                    }
                    FocusItem::ModeManual => {
                        self.live_metar = false;
                        Some(WeatherAction::ToggleLiveMetar(false))
                    }
                    FocusItem::FetchMetar => {
                        self.live_metar = true;
                        Some(WeatherAction::FetchLiveMetar)
                    }
                    _ => self.adjust_focused(1),
                },
                _ => None,
            },
            _ => None,
        }
    }

    pub fn build_scene(&mut self, scene: &mut Scene, fonts: &mut UiFonts, width: u32, height: u32) {
        let layout = self.ensure_layout(width, height).clone();
        if !self.docked_in_flight {
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SCRIM, None, &layout.viewport_rect);
        }

        // Paper sheet surface + crisp 2 px ink border
        let sheet_r = RoundedRect::from_rect(layout.sheet_rect, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &sheet_r);
        scene.stroke(&Stroke::new(tokens::STROKE_STRONG), Affine::IDENTITY, tokens::INK_0, None, &sheet_r);

        let focused = self.focused();

        // Back button
        draw_button(
            scene,
            fonts,
            layout.back_rect,
            &self.back_label,
            false,
            focused == FocusItem::Back,
            self.hover_point.is_some_and(|p| layout.back_rect.contains(p)),
        );

        // Sheet header
        let title_x = layout.back_rect.x0;
        let title_y = layout.back_rect.y1 + 8.0;
        fonts.draw_text(
            scene,
            "Weather & time",
            title_x,
            title_y,
            TextSpec::ui(tokens::TYPE_24, 700, tokens::INK_0),
            None,
        );
        fonts.draw_text_right(
            scene,
            &format!("{} · METAR / Manual", self.station_icao),
            layout.fetch_rect.x1,
            title_y + 7.0,
            TextSpec::data(tokens::TYPE_12, 600, tokens::INK_2),
        );

        // Source mode buttons
        draw_button(
            scene,
            fonts,
            layout.live_rect,
            "Live METAR",
            self.live_metar,
            focused == FocusItem::ModeLive,
            self.hover_point.is_some_and(|p| layout.live_rect.contains(p)),
        );
        draw_button(
            scene,
            fonts,
            layout.manual_rect,
            "Manual",
            !self.live_metar,
            focused == FocusItem::ModeManual,
            self.hover_point.is_some_and(|p| layout.manual_rect.contains(p)),
        );
        draw_button(
            scene,
            fonts,
            layout.fetch_rect,
            "Fetch METAR",
            false,
            focused == FocusItem::FetchMetar,
            self.hover_point.is_some_and(|p| layout.fetch_rect.contains(p)),
        );

        // METAR raw status well
        let metar_r = RoundedRect::from_rect(layout.metar_box_rect, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &metar_r);
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &metar_r);
        let (metar_line, metar_color) = if let Some(err) = &self.metar_error {
            (format!("METAR offline: {err}"), tokens::AVIONICS_AMBER)
        } else if let Some(raw) = &self.metar_raw {
            let suffix = self.metar_observed_utc.as_deref().map_or(String::new(), |u| format!(" ({u})"));
            (format!("{raw}{suffix}"), tokens::INK_0)
        } else if self.live_metar {
            (format!("Live METAR active for {} (15 s easing)", self.station_icao), tokens::INK_1)
        } else {
            ("Manual atmosphere active — adjustments apply immediately".to_owned(), tokens::INK_2)
        };
        fonts.draw_text(
            scene,
            &metar_line,
            layout.metar_box_rect.x0 + 10.0,
            layout.metar_box_rect.y0 + 10.0,
            TextSpec::mono(tokens::TYPE_11, 500, metar_color),
            Some((layout.metar_box_rect.width() - 20.0) as f32),
        );

        // Parameter rows
        for row in &layout.rows {
            if row.item == FocusItem::Season {
                continue;
            }
            let is_focused = focused == row.item;
            let fill = if is_focused { tokens::PAPER_RAISED } else { tokens::PAPER_0 };
            let r = RoundedRect::from_rect(row.row, tokens::RADIUS_SM);
            scene.fill(Fill::NonZero, Affine::IDENTITY, fill, None, &r);
            if is_focused {
                scene.stroke(
                    &Stroke::new(tokens::FOCUS_OUTLINE_WIDTH),
                    Affine::IDENTITY,
                    tokens::SIGN_YELLOW,
                    None,
                    &r,
                );
            } else {
                let rule = KurboLine::new((row.row.x0, row.row.y1), (row.row.x1, row.row.y1));
                scene.stroke(
                    &Stroke::new(tokens::HAIRLINE),
                    Affine::IDENTITY,
                    tokens::PAPER_RULE,
                    None,
                    &rule,
                );
            }
            let (label, value) = self.row_text(row.item);
            let text_y = row.row.y0 + (row.row.height() - 15.0) * 0.5;
            fonts.draw_text(
                scene,
                label,
                row.row.x0 + 8.0,
                text_y,
                TextSpec::ui(tokens::TYPE_13, 600, tokens::INK_1),
                None,
            );
            let minus_x = row.minus.map_or(row.row.x1, |m| m.x0) - 10.0;
            fonts.draw_text_right(
                scene,
                &value,
                minus_x,
                text_y,
                TextSpec::data(tokens::TYPE_13, 700, tokens::INK_0),
            );
            if let Some(m) = row.minus {
                draw_stepper(scene, fonts, m, "−", self.hover_point.is_some_and(|p| m.contains(p)));
            }
            if let Some(p) = row.plus {
                draw_stepper(scene, fonts, p, "+", self.hover_point.is_some_and(|pt| p.contains(pt)));
            }
        }

        // Season selector
        for (i, rect) in layout.season_rects.iter().enumerate() {
            let choice = SeasonChoice::ALL[i];
            draw_button(
                scene,
                fonts,
                *rect,
                choice.short_label(),
                self.season == choice,
                focused == FocusItem::Season && self.season == choice,
                self.hover_point.is_some_and(|p| rect.contains(p)),
            );
        }
    }

    fn row_text(&self, item: FocusItem) -> (&'static str, String) {
        let d = self.draft;
        match item {
            FocusItem::WindDir => ("Wind direction (true)", format!("{:03.0}° T", d.wind_dir_deg)),
            FocusItem::WindSpeed => ("Wind speed", format!("{:.0} kt", d.wind_speed_kt)),
            FocusItem::WindGust => (
                "Wind gusts",
                if d.wind_gust_kt <= 0.0 { "None".to_owned() } else { format!("{:.0} kt", d.wind_gust_kt) },
            ),
            FocusItem::Qnh => ("Altimeter (QNH)", format!("{:.0} hPa · {:.2} inHg", d.qnh_hpa, d.qnh_inhg())),
            FocusItem::Cumulus => ("Cumulus cover", format!("{:.0}%", d.cumulus_cover * 100.0)),
            FocusItem::CloudBase => (
                "Cloud base (AGL)",
                format!("{} ft", format_thin_grouped_int(d.cloud_base_ft.round() as i64)),
            ),
            FocusItem::Cirrus => ("Cirrus cover", format!("{:.0}%", d.cirrus_cover * 100.0)),
            FocusItem::Rain => ("Rain", format!("{:.0}%", d.rain * 100.0)),
            FocusItem::Snow => ("Snowfall", format!("{:.0}%", d.snow * 100.0)),
            FocusItem::Wetness => ("Runway wetness", format!("{:.0}%", d.wetness * 100.0)),
            FocusItem::SnowCover => ("Ground snow cover", format!("{:.0}%", d.snow_cover * 100.0)),
            FocusItem::TimeUtc => {
                let hh = self.time_minutes / 60;
                let mm = self.time_minutes % 60;
                ("UTC time of day", format!("{hh:02}:{mm:02} Z"))
            }
            _ => ("", String::new()),
        }
    }
}

fn draw_button(
    scene: &mut Scene,
    fonts: &mut UiFonts,
    rect: KurboRect,
    label: &str,
    active: bool,
    focused: bool,
    hovered: bool,
) {
    let rr = RoundedRect::from_rect(rect, tokens::RADIUS_SM);
    let fill = if active {
        tokens::INK_0
    } else if hovered {
        tokens::PAPER_2
    } else {
        tokens::PAPER_RAISED
    };
    let ink = if active { tokens::PAPER_0 } else { tokens::INK_0 };
    scene.fill(Fill::NonZero, Affine::IDENTITY, fill, None, &rr);
    scene.stroke(
        &Stroke::new(if focused { tokens::FOCUS_OUTLINE_WIDTH } else { tokens::HAIRLINE }),
        Affine::IDENTITY,
        if focused { tokens::SIGN_YELLOW } else { tokens::PAPER_RULE_STRONG },
        None,
        &rr,
    );
    let layout = fonts.shape(label, TextSpec::ui(tokens::TYPE_12, 600, ink), None);
    let x = rect.x0 + ((rect.width() - f64::from(layout.width())) * 0.5).max(4.0);
    let y = rect.y0 + ((rect.height() - f64::from(layout.height())) * 0.5).max(2.0);
    crate::fonts::draw_layout(scene, &layout, x, y);
}

fn draw_stepper(scene: &mut Scene, fonts: &mut UiFonts, rect: KurboRect, glyph: &str, hovered: bool) {
    let rr = RoundedRect::from_rect(rect, tokens::RADIUS_SM);
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        if hovered { tokens::PAPER_2 } else { tokens::PAPER_1 },
        None,
        &rr,
    );
    scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &rr);
    let layout = fonts.shape(glyph, TextSpec::mono(tokens::TYPE_13, 700, tokens::INK_0), None);
    let x = rect.x0 + ((rect.width() - f64::from(layout.width())) * 0.5).max(2.0);
    let y = rect.y0 + ((rect.height() - f64::from(layout.height())) * 0.5).max(1.0);
    crate::fonts::draw_layout(scene, &layout, x, y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_draft_clamps_strictly_and_handles_nan() {
        let bad = WeatherDraft {
            wind_dir_deg: -30.0,
            wind_speed_kt: 99.0,
            wind_gust_kt: 120.0,
            qnh_hpa: 800.0,
            cumulus_cover: 2.5,
            cloud_base_ft: 100.0,
            cirrus_cover: -1.0,
            rain: f32::NAN,
            snow: f32::INFINITY,
            wetness: -0.2,
            snow_cover: 1.4,
        }
        .clamped();
        assert!((bad.wind_dir_deg - 330.0).abs() < 1e-4);
        assert_eq!(bad.wind_speed_kt, WIND_SPEED_MAX_KT);
        assert_eq!(bad.wind_gust_kt, WIND_GUST_MAX_KT);
        assert_eq!(bad.qnh_hpa, QNH_MIN_HPA);
        assert_eq!(bad.cumulus_cover, 1.0);
        assert_eq!(bad.cloud_base_ft, CLOUD_BASE_MIN_FT);
        assert_eq!(bad.cirrus_cover, 0.0);
        assert_eq!(bad.rain, 0.0);
        assert_eq!(bad.snow, 0.0);
        assert_eq!(bad.wetness, 0.0);
        assert_eq!(bad.snow_cover, 1.0);

        let high =
            WeatherDraft { qnh_hpa: 1100.0, cloud_base_ft: 50_000.0, ..WeatherDraft::default() }.clamped();
        assert_eq!(high.qnh_hpa, QNH_MAX_HPA);
        assert_eq!(high.cloud_base_ft, CLOUD_BASE_MAX_FT);
    }

    #[test]
    fn manual_edit_disables_live_metar_cleanly_and_scene_builds() {
        let mut sheet = WeatherTimeSheet::new();
        sheet.set_context("KJAC", "← Pause", false);
        sheet.set_state(true, WeatherDraft::default(), 900, SeasonChoice::Auto);
        assert!(sheet.live_metar());

        // Focus QNH and increment by +1 hPa.
        sheet.focus_index = FocusItem::ALL.iter().position(|&f| f == FocusItem::Qnh).unwrap();
        let act = sheet.adjust_focused(1);
        assert!(matches!(act, Some(WeatherAction::SetManual(d)) if (d.qnh_hpa - 1014.25).abs() < 1e-3));
        assert!(!sheet.live_metar(), "manual edit must disable live METAR auto-overwrite");

        // Time wraps cleanly in 0..1440.
        sheet.focus_index = FocusItem::ALL.iter().position(|&f| f == FocusItem::TimeUtc).unwrap();
        sheet.time_minutes = 1435;
        let t_act = sheet.adjust_focused(1);
        assert_eq!(t_act, Some(WeatherAction::SetTimeMinutes(10)));

        // Offline error renders cleanly without panicking.
        sheet.set_metar_status(None, None, Some("network unreachable".to_owned()));
        let mut scene = Scene::new();
        let mut fonts = UiFonts::new();
        sheet.build_scene(&mut scene, &mut fonts, 1280, 720);
        assert!(!scene.encoding().is_empty());
    }
}
