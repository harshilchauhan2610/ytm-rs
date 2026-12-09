//! The phone layout (the Android build held upright): the same pages, rows, cards, now
//! playing and settings as the desktop window, in a phone's chrome. A mini player and
//! tabs along the bottom take the sidebar's and the player bar's place; in now playing
//! the bottom area holds its seek bar and buttons instead.
//!
//! Everything phone-only lives here, so the shared code only asks [`phone`] at the few
//! places where the two layouts part.
//!
//! Originally authored in gabialonso/ytm-rs-android and lukitazr/ytm-rs-android, updated for grapedjuice/ytm-rs v0.4.1+.

use std::sync::atomic::{AtomicU32, Ordering};

use egui::{Align2, Color32, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::widgets::{self, icon_at, named, paint_cover, text_at};
use super::{Action, App, LibTab, NpTab, Page, Repeat, fmt_time, pages, shell};
use crate::theme::{self, icon};

/// Wider than this (a tablet, a phone turned sideways) the desktop layout fits.
const PHONE_MAX_W: f32 = 600.0;
const MINI_H: f32 = 60.0;
const TABS_H: f32 = 60.0;
/// Now playing's seek bar, buttons and their bottom row.
const CONTROLS_H: f32 = 216.0;

/// Whether to lay the app out for a phone: the Android build, upright.
pub(super) fn phone(ctx: &egui::Context) -> bool {
    cfg!(target_os = "android") && ctx.content_rect().width() < PHONE_MAX_W
}

/// The bottom area's height while the phone layout shows (f32 bits; 0 when it doesn't).
static BAR_H: AtomicU32 = AtomicU32::new(0);

/// For `App::bar_height`: now playing and settings end where the bottom area starts.
pub(super) fn bar_height() -> Option<f32> {
    match BAR_H.load(Ordering::Relaxed) {
        0 => None,
        bits => Some(f32::from_bits(bits)),
    }
}

/// The window's chrome and the page, for a phone. `covered`: now playing fills the
/// screen, so the page under it isn't drawn.
pub(super) fn layout(app: &mut App, ui: &mut Ui, now: f64, covered: bool) {
    let ctx = ui.ctx().clone();
    let np = theme::anim_bool_timed(&ctx, "np-open", app.np_open && app.current().is_some(), app.look().app.np_open_secs).min(1.0);
    let h = TABS_H + if app.current().is_some() { MINI_H } else { 0.0 };
    BAR_H.store(h.to_bits(), Ordering::Relaxed);

    let bar_alpha = app.look().app.bar_alpha.clamp(0.0, 1.0);
    egui::Panel::bottom("player")
        .resizable(false)
        .exact_size(h)
        .frame(egui::Frame::new().fill(theme::panel(bar_alpha)))
        .show_separator_line(false)
        .show(ui, |ui| {
            let r = ui.max_rect();
            let mut y = r.top();
            if app.current().is_some() {
                mini_player(app, ui, Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), MINI_H)), now);
                y += MINI_H;
            }
            tabs(app, ui, Rect::from_min_max(pos2(r.left(), y), pos2(r.right(), y + TABS_H)));
        });
    // Now playing's controls ride up with it, over its backdrop.
    if np >= 1.0 {
        // A swipe down closes it: from its header, or anywhere over the artwork alone (the
        // lyrics and Up next scroll).
        let screen = ctx.content_rect();
        let from = if app.np_tab == NpTab::Art { screen.bottom() - CONTROLS_H } else { screen.top() + 110.0 };
        let area = Rect::from_min_max(screen.min, pos2(screen.right(), from));
        if swipe(ui, egui::Id::unique("np-swipe"), area).is_some_and(|d| d.y > 90.0 && d.y > d.x.abs() * 1.5) {
            app.np_open = false;
        }
    }
    if np > 0.001 {
        let screen = ctx.content_rect();
        let r = Rect::from_min_max(pos2(screen.left(), screen.bottom() - CONTROLS_H), screen.max).translate(vec2(0.0, screen.height() * (1.0 - np)));
        egui::Area::new(egui::Id::unique("np-controls")).order(egui::Order::Foreground).fixed_pos(r.min).show(&ctx, |ui| {
            ui.set_min_size(r.size());
            controls(app, ui, r, now);
        });
    }
    if covered {
        return;
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 0, top: 10, bottom: 0 }))
        .show(ui, |ui| {
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                shell::top_bar(app, ui);
            });
            ui.add_space(6.0);
            pages::page(app, ui, now);
        });
}

/// Where now playing lays out its artwork and lyrics: above the controls on a phone,
/// with narrower side margins.
pub(super) fn np_body(ctx: &egui::Context, r: Rect) -> Rect {
    if !phone(ctx) {
        return r;
    }
    Rect::from_min_max(pos2(r.left() - 12.0, r.top()), pos2(r.right() + 12.0, r.bottom() + 20.0 - CONTROLS_H))
}

/// The playing song along the top of the bottom area: tap it for now playing.
fn mini_player(app: &mut App, ui: &mut Ui, r: Rect, now: f64) {
    let Some(t) = app.current().cloned() else { return };
    let status = app.audio.status.clone();
    let total = status.duration().map(|d| d.as_secs_f32()).or(t.duration.map(|d| d as f32)).unwrap_or(0.0);
    let pos = status.position_smooth().as_secs_f32().min(total.max(0.0));

    // The whole strip opens now playing (a tap or a swipe up); its buttons take their own
    // taps first.
    let open = named(ui.interact(r, ui.scope_id().with("mini-open"), Sense::click()), crate::tr!("ui-open-now-playing"));
    let up = swipe(ui, egui::Id::unique("mini-swipe"), r).is_some_and(|d| d.y < -40.0 && d.y.abs() > d.x.abs());
    if open.clicked() || up {
        app.actions.push(Action::OpenNowPlaying(true));
    }

    // Progress: a hairline along the top.
    let line = Rect::from_min_size(r.min, vec2(r.width(), 2.0));
    ui.painter().rect_filled(line, 0.0, theme::glass(0.12));
    if total > 0.0 {
        ui.painter().rect_filled(Rect::from_min_size(line.min, vec2(line.width() * pos / total, 2.0)), 0.0, app.accent_color());
    }

    let cy = r.center().y + 1.0;
    let art = Rect::from_center_size(pos2(r.left() + 16.0 + 22.0, cy), Vec2::splat(44.0));
    paint_cover(ui, art, &t.thumbs, theme::thumb_radius(), 1.0);

    // Right: play / pause, next.
    let next = Rect::from_center_size(pos2(r.right() - 16.0 - 20.0, cy), Vec2::splat(40.0));
    let play = Rect::from_center_size(pos2(next.left() - 26.0, cy), Vec2::splat(44.0));
    if play_button(app, ui, play, 19.0, now).clicked() {
        app.toggle();
    }
    let mut nui = ui.new_child(egui::UiBuilder::new().max_rect(next));
    if widgets::icon_button(&mut nui, icon::SKIP_FORWARD, 20.0, crate::tr!("ui-next"), false).clicked() {
        app.next();
    }

    let x = art.right() + 12.0;
    let w = (play.left() - 8.0 - x).max(40.0);
    text_at(ui, pos2(x, cy - 19.0), &t.title, theme::semibold(15.0), theme::text(), w);
    text_at(ui, pos2(x, cy + 1.0), &t.artist_line(), theme::regular(13.0), theme::text_dim(), w);
}

/// Home, Explore, Library and Settings, along the bottom edge.
fn tabs(app: &mut App, ui: &mut Ui, r: Rect) {
    let accent = app.accent_color();
    let settings = app.settings_open;
    let items: [(char, &str, Option<Page>, bool); 4] = [
        (icon::HOUSE, crate::tr!("settings-home"), Some(Page::Home), !settings && app.page == Page::Home),
        (icon::COMPASS, crate::tr!("nav-explore"), Some(Page::Explore), !settings && app.page == Page::Explore),
        (icon::LIBRARY, crate::tr!("nav-library"), Some(Page::Library(LibTab::Playlists)), !settings && matches!(app.page, Page::Library(_))),
        (icon::SETTINGS, crate::tr!("settings-title"), None, settings),
    ];
    let w = r.width() / items.len() as f32;
    for (i, (glyph, label, page, selected)) in items.into_iter().enumerate() {
        let cell = Rect::from_min_size(pos2(r.left() + w * i as f32, r.top()), vec2(w, r.height()));
        let resp = named(ui.interact(cell, ui.scope_id().with(("tab", i)), Sense::click()), label);
        let s = theme::anim_bool(ui.ctx(), resp.id.with("s"), selected, 0.2);
        let icon_c = pos2(cell.center().x, cell.top() + 22.0);
        if s > 0.0 {
            // The selected tab's pill, as the sidebar marks the page it's on.
            let pill = Rect::from_center_size(icon_c, vec2(56.0 * (0.6 + 0.4 * s), 30.0));
            ui.painter().rect_filled(pill, 15.0, theme::with_alpha(theme::lerp_color(theme::glass(0.14), accent, 0.25), s));
        }
        let fg = theme::lerp_color(theme::text_dim(), theme::text(), s);
        let press = if resp.is_pointer_button_down_on() { 0.9 } else { 1.0 };
        icon_at(ui, icon_c, glyph, 20.0 * press, fg);
        let font = if selected { theme::semibold(12.0) } else { theme::regular(12.0) };
        ui.painter().text(pos2(cell.center().x, cell.top() + 46.0), Align2::CENTER_CENTER, label, font, fg);
        if resp.clicked() {
            match page {
                Some(p) => {
                    app.settings_open = false;
                    app.actions.push(Action::Go(p));
                }
                None => {
                    app.settings_open = !app.settings_open;
                    if app.settings_open {
                        app.settings_page = false;
                    }
                }
            }
        }
    }
}

/// Now playing's controls, under its artwork or lyrics: seek bar, transport, and a row
/// with Up next and Lyrics.
fn controls(app: &mut App, ui: &mut Ui, r: Rect, now: f64) {
    let r = r.shrink2(vec2(24.0, 0.0));
    let status = app.audio.status.clone();
    let track = app.current().cloned();
    let total = status.duration().map(|d| d.as_secs_f32()).or(track.as_ref().and_then(|t| t.duration).map(|d| d as f32)).unwrap_or(0.0);
    let pos = app.seek_drag.unwrap_or(status.position_smooth().as_secs_f32()).min(total.max(0.0));
    let accent = app.accent_color();

    let bar = Rect::from_min_size(pos2(r.left(), r.top() + 8.0), vec2(r.width(), 28.0));
    let bar_resp = named(ui.interact(bar, egui::Id::unique("mobile-seek"), Sense::click_and_drag()), crate::tr!("player-seek"));
    let active = bar_resp.dragged() || bar_resp.is_pointer_button_down_on();
    let grow = theme::anim_bool(ui.ctx(), bar_resp.id.with("grow"), active, 0.14);
    let frac = if total > 0.0 { (pos / total).clamp(0.0, 1.0) } else { 0.0 };
    let cy = bar.center().y;
    let h = 4.0 + 3.0 * grow;
    ui.painter().rect_filled(Rect::from_center_size(pos2(bar.center().x, cy), vec2(bar.width(), h)), h / 2.0, theme::glass(0.22));
    if frac > 0.0 {
        let fill = Rect::from_min_size(pos2(bar.left(), cy - h / 2.0), vec2(bar.width() * frac, h));
        ui.painter().rect_filled(fill, h / 2.0, accent);
    }
    ui.painter().circle_filled(pos2(bar.left() + bar.width() * frac, cy), 6.0 + 3.0 * grow, Color32::WHITE);
    if total > 0.0 {
        if let Some(p) = bar_resp.interact_pointer_pos().filter(|_| bar_resp.dragged() || bar_resp.clicked()) {
            let t = ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0) * total;
            if bar_resp.dragged() {
                app.seek_drag = Some(t);
            }
            if bar_resp.drag_stopped() || (bar_resp.clicked() && !bar_resp.dragged()) {
                app.seek_drag = None;
                app.actions.push(Action::Seek(t));
            }
        } else if bar_resp.drag_stopped() {
            app.seek_drag = None;
        }
    }

    let time_y = bar.bottom() + 4.0;
    ui.painter().text(pos2(r.left(), time_y), Align2::LEFT_TOP, fmt_time(pos.max(0.0) as u32), theme::regular(12.0), theme::text_dim());
    ui.painter().text(pos2(r.right(), time_y), Align2::RIGHT_TOP, fmt_time(total.max(0.0) as u32), theme::regular(12.0), theme::text_dim());

    // Transport: shuffle, prev, play/pause, next, repeat.
    let y = time_y + 44.0;
    let cx = r.center().x;
    let play = Rect::from_center_size(pos2(cx, y), Vec2::splat(64.0));
    let btn = |ui: &mut Ui, x: f32, glyph: char, size: f32, name: &str, on: bool| -> bool {
        let b = Rect::from_center_size(pos2(x, y), Vec2::splat(44.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(b));
        widgets::icon_button(&mut child, glyph, size, name, on).clicked()
    };
    let spread = (r.width() / 2.0 - 24.0).min(136.0);
    let inner_d = spread * 0.52;
    let shuffled = app.queue.shuffled();
    if btn(ui, cx - spread, icon::SHUFFLE, 20.0, crate::tr!("player-shuffle"), shuffled) {
        app.toggle_shuffle();
    }
    if btn(ui, cx - inner_d, icon::SKIP_BACK, 28.0, crate::tr!("ui-previous"), false) {
        app.prev();
    }
    if play_button(app, ui, play, 26.0, now).clicked() {
        app.toggle();
    }
    if btn(ui, cx + inner_d, icon::SKIP_FORWARD, 28.0, crate::tr!("ui-next"), false) {
        app.next();
    }
    let (rep_icon, rep_on) = match app.queue.repeat {
        Repeat::Off => (icon::REPEAT, false),
        Repeat::All => (icon::REPEAT, true),
        Repeat::One => (icon::REPEAT_1, true),
    };
    if btn(ui, cx + spread, rep_icon, 20.0, crate::tr!("player-repeat"), rep_on) {
        app.queue.repeat = match app.queue.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    // Bottom row: Up next | Lyrics. Tapping either switches between them and the artwork.
    let no_lyrics = app.no_lyrics();
    let row_y = y + 66.0;
    let mut tab_btn = |ui: &mut Ui, x: f32, align: Align2, glyph: char, label: &str, tab: NpTab| {
        let on = app.np_tab == tab && !(tab == NpTab::Lyrics && no_lyrics);
        let enabled = !(tab == NpTab::Lyrics && no_lyrics);
        let color = if !enabled {
            theme::text_faint()
        } else if on {
            theme::text()
        } else {
            theme::text_dim()
        };
        let cell = Rect::from_center_size(pos2(x, row_y), vec2(120.0, 40.0));
        let resp = named(ui.interact(cell, ui.scope_id().with(("np-tab", label)), if enabled { Sense::click() } else { Sense::hover() }), label);
        let tw = ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(13.0), color).size().x;
        let left = match align {
            Align2::LEFT_CENTER => cell.left(),
            Align2::RIGHT_CENTER => cell.right() - (22.0 + tw),
            _ => cell.center().x - (22.0 + tw) / 2.0,
        };
        icon_at(ui, pos2(left + 8.0, row_y), glyph, 17.0, color);
        ui.painter().text(pos2(left + 22.0, row_y), Align2::LEFT_CENTER, label, theme::semibold(13.0), color);
        if resp.clicked() {
            app.np_tab = if app.np_tab == tab { NpTab::Art } else { tab };
        }
    };
    tab_btn(ui, r.left() + 60.0, Align2::LEFT_CENTER, icon::LIST_MUSIC, crate::tr!("player-up-next"), NpTab::UpNext);
    tab_btn(ui, r.right() - 60.0, Align2::RIGHT_CENTER, icon::MIC_VOCAL, crate::tr!("nav-lyrics"), NpTab::Lyrics);

    // Heart beside them, centred.
    let liked = app.heard_liked();
    let heard_id = app.playing_track().map(|t| t.id.clone()).unwrap_or_default();
    let heart_box = Rect::from_center_size(pos2(cx, row_y), Vec2::splat(44.0));
    let heart = named(ui.interact(heart_box, egui::Id::unique("mobile-np-like"), Sense::click()), crate::tr!("ui-like"));
    let heart_color = if liked { accent } else { theme::text_dim() };
    widgets::heart(ui, heart_box.center(), 20.0, if liked { 1.0 } else { 0.0 }, heart_color, accent);
    if heart.clicked() && !heard_id.is_empty() {
        // Same target as the desktop heart: `playing_track`, so a video switched to its
        // studio track rates that track.
        app.actions.push(Action::LikeHeard { like: !liked, video_id: heard_id, generation: app.generation });
    }
}

/// The artwork, title, and artists under it, inside now playing's upper space. True when
/// drawn (false on a wider screen, where the desktop column takes over).
pub(super) fn np_cover(app: &mut App, ui: &mut Ui, col: Rect, track: &crate::model::Track) -> bool {
    if !phone(ui.ctx()) {
        return false;
    }
    let cs = &app.look().cover;
    let w = (col.width() - 16.0).min(col.height() - 96.0).clamp(160.0, 380.0);
    let art = Rect::from_center_size(pos2(col.center().x, col.top() + (col.height() - 80.0) / 2.0), Vec2::splat(w));
    if cs.shadow > 0.0 {
        let r = cs.radius.min(255.0);
        if cs.shadow_offset != 0.0 {
            widgets::soft_shadow_placed(ui, art.translate(vec2(0.0, cs.shadow_offset)), r, cs.shadow_blur, cs.shadow.min(1.0));
        } else {
            widgets::soft_shadow(ui, art, r, cs.shadow_blur, cs.shadow.min(1.0));
        }
        for [y, blur, a] in [cs.shadow2, cs.shadow3, cs.shadow4, cs.shadow5].into_iter().flatten() {
            widgets::soft_shadow_placed(ui, art.translate(vec2(0.0, y)), r, blur, a);
        }
    }
    paint_cover(ui, art, &track.thumbs, cs.radius, 1.0);

    // Track title and artist under the cover.
    let title_y = art.bottom() + 24.0;
    let text_w = art.width().max(col.width() - 32.0);
    text_at(ui, pos2(art.left(), title_y), &track.title, theme::bold(21.0), theme::text(), text_w);
    let line = track.artist_line();
    if !line.is_empty() {
        widgets::linked_text(ui, pos2(art.left(), title_y + 32.0), &line, &track.artists, theme::regular(15.0), theme::text_dim(), text_w, &mut app.actions);
    }
    true
}

/// In the header while the lyrics or queue fill now playing: which song they're for
/// (centred beside the close button, since the cover is hidden).
pub(super) fn np_header(app: &mut App, ui: &mut Ui, header: Rect, track: &crate::model::Track) {
    if !phone(ui.ctx()) {
        return;
    }
    let panel = matches!(app.np_tab, NpTab::UpNext | NpTab::Related | NpTab::Comments) || (app.np_tab == NpTab::Lyrics && !app.no_lyrics());
    if !panel {
        return;
    }
    let x = header.left() + 52.0;
    let w = (header.right() - 52.0 - x).max(40.0);
    text_at(ui, pos2(x, header.top() + 2.0), &track.title, theme::semibold(15.0), theme::text(), w);
    text_at(ui, pos2(x, header.top() + 22.0), &track.artist_line(), theme::regular(12.5), theme::text_dim(), w);
}

/// The solid play / pause circle for both the mini player and now playing.
fn play_button(app: &App, ui: &mut Ui, r: Rect, glyph_r: f32, now: f64) -> egui::Response {
    let resp = named(ui.interact(r, ui.scope_id().with(("mobile-play", r.min.y as i32)), Sense::click()), crate::tr!("ui-play-pause"));
    let center = r.center();
    let press = theme::anim_bool(ui.ctx(), resp.id.with("p"), resp.is_pointer_button_down_on(), 0.1);
    let radius = (r.width() / 2.0) * (1.0 - 0.08 * press);
    let playing = app.playing();
    let accent = app.accent_color();
    let (fill, glyph) = if app.accent_controls {
        (theme::lerp_color(Color32::WHITE, accent, if playing { 1.0 } else { 0.85 }), theme::on_fill(accent))
    } else {
        (Color32::WHITE, Color32::BLACK)
    };
    ui.painter().circle_filled(center, radius, fill);
    let morph = theme::anim_bool(ui.ctx(), ("play-morph", r.min.y as i32), playing || app.buffering, 0.18);
    if app.buffering {
        let a = now as f32 * 6.0;
        ui.painter().add(egui::Shape::Path(egui::epaint::PathShape::line(
            (0..20).map(|i| {
                let t = a + i as f32 * 0.22;
                center + vec2(t.cos(), t.sin()) * glyph_r * 0.5
            })
            .collect(),
            egui::epaint::PathStroke::new(2.5, glyph),
        )));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    } else if morph > 0.5 {
        widgets::pause_bars(ui, center, glyph_r * 0.42 * (2.0 * morph - 1.0).max(0.4), glyph);
    } else {
        widgets::play_triangle(ui, center + vec2(glyph_r * 0.08, 0.0), glyph_r * 0.45 * (1.0 - 2.0 * morph).max(0.4), glyph);
    }
    resp
}

// ------------------------------------------------------------------ pages

/// A carousel column's width (Quick picks): the whole width on a phone, so no column
/// shows cut off at the edge.
pub(super) fn column_width(ui: &Ui, desktop: f32) -> f32 {
    if phone(ui.ctx()) { ui.available_width().floor() } else { desktop }
}

/// Frame pacing on a phone, in place of the desktop's (true when it's set): each frame
/// lays the whole UI out again, the main cost on the battery. The seek bar and the mini
/// player's line move under 2 points a second, and the clock a second at a time, so 2 fps
/// reads the same; the playing row's bars get 30, and the synced lyrics ask for their own
/// (every refresh) while they move.
pub(super) fn pace(app: &App, ctx: &egui::Context) -> bool {
    if !phone(ctx) || app.window_hidden {
        return false;
    }
    if app.playing() || app.buffering {
        let lyrics = app.np_open && app.np_tab == NpTab::Lyrics && !app.no_lyrics();
        let ms = if lyrics || widgets::equalizer_shown(ctx) { 33 } else { 500 };
        ctx.request_repaint_after(std::time::Duration::from_millis(ms));
    }
    true
}

/// Width of a card in a grid with `gap` between cards: two columns on a phone, `desktop`
/// elsewhere.
pub(super) fn card_width(ui: &Ui, desktop: f32, gap: f32) -> f32 {
    if phone(ui.ctx()) { ((ui.available_width() - gap) / 2.0).floor().min(desktop + 40.0) } else { desktop }
}

/// Settings › About's first row: the app and its version. The Android app has its own
/// (`android/version.properties`), on top of the ytm-rs version it's built on.
pub(super) fn about_title() -> String {
    let base = crate::update::build_version();
    if !cfg!(target_os = "android") {
        return format!("ytm-rs {base}");
    }
    let props = include_str!("../../android/version.properties");
    let version = props.lines().find_map(|l| l.strip_prefix("versionName=")).unwrap_or("?").trim();
    format!("ytm-rs for Android {version} (ytm-rs {base})")
}

/// Settings' dividers, on the phone: a `divider` waits for the next row that shows and is
/// drawn above it, so hidden rows leave no stray lines and no section ends with one.
const DIVIDER: &str = "mobile-divider-pending";

/// `pages::divider`: true when it's left for the next row to draw.
pub(super) fn divider_defer(ui: &Ui) -> bool {
    phone(ui.ctx()) && {
        ui.data_mut(|d| d.insert_temp(egui::Id::unique(DIVIDER), true));
        true
    }
}

/// A new section: a divider left over from the one before isn't drawn.
pub(super) fn divider_reset(ui: &Ui) {
    if phone(ui.ctx()) {
        ui.data_mut(|d| d.insert_temp(egui::Id::unique(DIVIDER), false));
    }
}

/// A row is shown: whether a divider is waiting to go above it.
pub(super) fn divider_due(ui: &Ui) -> bool {
    phone(ui.ctx()) && ui.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<bool>(egui::Id::unique(DIVIDER))))
}

/// Settings (sections and rows, by localized title) that do nothing in the Android build:
/// window chrome, tray, updates, log folder, output device, proxy, video/animated covers,
/// frosted glass, animated/reactive background, and zoom.
pub(super) fn hidden_setting(title: &str) -> bool {
    if !cfg!(target_os = "android") {
        return false;
    }
    [
        crate::tr!("settings-window"),
        crate::tr!("settings-updates"),
        crate::tr!("settings-log-files"),
        crate::tr!("settings-output-device"),
        crate::tr!("settings-local-network"),
        crate::tr!("settings-proxy"),
        crate::tr!("settings-song-notifications"),
        crate::tr!("settings-animated-covers"),
        crate::tr!("settings-animated-background"),
        crate::tr!("settings-pulse-with-the-music"),
        crate::tr!("settings-frosted-glass"),
        crate::tr!("settings-zoom"),
        crate::tr!("settings-logarithmic-volume"),
    ]
    .contains(&title)
}

/// A settings row on a phone: the control beside the text when it leaves the text room
/// (a switch), else under it (a button, a list to pick from). Its width is the one it
/// took last frame.
pub(super) fn setting_row(ui: &mut Ui, title: &str, desc: Option<&str>, control: impl FnOnce(&mut Ui)) -> egui::Response {
    let w = ui.available_width();
    let id = ui.scope_id().with(("setting-control", title));
    let ctl_w: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(56.0);
    let beside = w - ctl_w - 16.0 >= 170.0;
    let text_w = if beside { w - ctl_w - 16.0 } else { w };
    let title_g = widgets::galley(ui, title, theme::semibold(14.5), theme::text(), text_w);
    let desc_g = desc.map(|d| widgets::galley_wrapped(ui, d, theme::regular(12.5), theme::text_dim(), text_w, 4));
    let text_h = title_g.size().y + desc_g.as_ref().map_or(0.0, |g| g.size().y + 3.0);
    let ctl_h = 40.0;
    let h = if beside { (text_h + 26.0).max(58.0) } else { text_h + 26.0 + ctl_h + 8.0 };
    let (rect, row) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let fade = if ui.is_enabled() { 1.0 } else { 0.45 };
    let top = if beside { rect.center().y - text_h / 2.0 } else { rect.top() + 13.0 };
    ui.painter().galley(pos2(rect.left(), top), title_g.clone(), theme::with_alpha(theme::text(), fade));
    if let Some(g) = desc_g {
        ui.painter().galley(pos2(rect.left(), top + title_g.size().y + 3.0), g, theme::with_alpha(theme::text_dim(), fade));
    }
    let ctl = if beside {
        Rect::from_min_max(pos2(rect.right() - ctl_w, rect.top()), rect.max)
    } else {
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - 13.0 - ctl_h), pos2(rect.right(), rect.bottom() - 13.0))
    };
    let layout = if beside { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) };
    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(ctl).layout(layout));
    control(&mut cui);
    let used = cui.min_rect().width();
    if (used - ctl_w).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, used));
        ui.ctx().request_repaint();
    }
    row
}

/// Side by side on a wider screen, one under the other on a phone.
pub(super) fn row_or_column<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    if phone(ui.ctx()) { ui.vertical(add) } else { ui.horizontal_top(add) }
}

fn page_drag_key() -> egui::Id {
    egui::Id::unique("mobile-page-drag")
}

/// Remembers the page's scroll area (built in `ui` with this `id_salt`). `back`: how many
/// pages Back goes through. A page opened anew starts at its top with its carousels at
/// their start; one gone back to is where it was left.
pub(super) fn page_scroll(ui: &Ui, salt: impl egui::AsIdSalt, back: usize) {
    if !phone(ui.ctx()) {
        return;
    }
    let state = ui.make_persistent_id(egui::IdSalt::new(salt));
    let id = state.with("area");
    let last_key = egui::Id::unique("mobile-last-page");
    let last = ui.ctx().data(|d| d.get_temp::<(egui::Id, usize)>(last_key));
    if let Some((last_id, last_back)) = last
        && last_id != id
        && back > last_back
    {
        ui.ctx().data_mut(|d| {
            d.remove::<egui::scroll_area::State>(state);
            *d.get_temp_mut_or_default::<u32>(id.with("visit")) += 1;
        });
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(last_key, (id, back));
        d.insert_temp(page_drag_key(), id);
    });
}

/// A carousel's ID, `id` on its own page and visit: each artist, each search keeps its
/// carousels' offsets until it's opened anew, rather than opening at the last one's.
pub(super) fn carousel_id(ctx: &egui::Context, id: egui::Id) -> egui::Id {
    match ctx.data(|d| d.get_temp::<egui::Id>(page_drag_key())) {
        Some(page) if phone(ctx) => id.with((page, ctx.data(|d| d.get_temp::<u32>(page.with("visit")).unwrap_or(0)))),
        _ => id,
    }
}

/// A row of chips: wrapped onto more lines on a wider screen; on a phone, one line that
/// scrolls sideways.
pub(super) fn wrapped_or_scroll<R>(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    if !phone(ui.ctx()) {
        return ui.horizontal_wrapped(add).inner;
    }
    let sid = carousel_id(ui.ctx(), egui::Id::unique(("chip-row", id)));
    egui::ScrollArea::horizontal()
        .id_salt(sid)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| ui.horizontal(add).inner)
        .inner
}

/// Whether to show a hover effect: never on a touch screen, where it would light up
/// whatever a finger passes over while scrolling, and stay after a tap.
pub(super) fn hover(on: bool) -> bool {
    on && !cfg!(target_os = "android")
}

/// The lyrics' look on Android: no blurred lines. Each blur is a Gaussian worked out on
/// the CPU, again on every frame a line's blur or size changes, too slow at a phone's
/// pixel density. (The words' glow is off too: `YTM_LYR_OFF`, set in `android_main`.)
pub(super) fn lyric_style(s: &'static crate::preset::LyricStyle) -> &'static crate::preset::LyricStyle {
    if !cfg!(target_os = "android") {
        return s;
    }
    static CACHE: std::sync::Mutex<Option<std::collections::HashMap<usize, &'static crate::preset::LyricStyle>>> = std::sync::Mutex::new(None);
    let key = s as *const crate::preset::LyricStyle as usize;
    let mut guard = CACHE.lock().unwrap();
    let map = guard.get_or_insert_with(Default::default);
    *map.entry(key).or_insert_with(|| {
        let mut copy = s.clone();
        for list in [&mut copy.past, &mut copy.upcoming, &mut copy.past_line_synced, &mut copy.upcoming_line_synced] {
            for v in list.iter_mut() {
                v[1] = 0.0;
            }
        }
        Box::leak(Box::new(copy))
    })
}

/// Room for a page's cover (an album's, a playlist's): `side` square on a wider screen;
/// on a phone, bigger and centred above the title.
pub(super) fn cover_slot(ui: &mut Ui, side: f32, sense: Sense) -> (Rect, egui::Response) {
    if !phone(ui.ctx()) {
        return ui.allocate_exact_size(Vec2::splat(side), sense);
    }
    let w = ui.available_width();
    let s = (w * 0.68).clamp(side, 300.0);
    let (row, _) = ui.allocate_exact_size(vec2(w, s), Sense::hover());
    let rect = Rect::from_center_size(row.center(), Vec2::splat(s));
    let resp = ui.interact(rect, ui.scope_id().with("cover-slot"), sense);
    (rect, resp)
}

/// A page heading's size: smaller on a phone, where the desktop size takes a line a word.
pub(super) fn title_size(ctx: &egui::Context, desktop: f32) -> f32 {
    if phone(ctx) { (desktop * 0.7).max(24.0) } else { desktop }
}

impl App {
    /// The phone's Back: closes a dialog, now playing, settings or search-all, else goes
    /// back a page. False when there's nowhere back to go (the app then goes to the
    /// background, as Home does).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn phone_back(&mut self) -> bool {
        if self.dialog.is_some() {
            self.dialog = None;
        } else if self.notes_dialog.is_some() {
            self.notes_dialog = None;
        } else if self.np_open {
            self.np_open = false;
        } else if self.settings_open {
            if self.settings_page {
                self.settings_page = false;
            } else {
                self.settings_open = false;
            }
        } else if self.search_all_shown().is_some() {
            self.show_search_all(None);
        } else if let Some(p) = self.back.pop() {
            self.forward.push(std::mem::replace(&mut self.page, p));
            self.page_loaded();
        } else {
            return false;
        }
        true
    }
}

/// A swipe that started in `rect`: how far the finger went, on the frame it lets go.
fn swipe(ui: &Ui, id: egui::Id, rect: Rect) -> Option<Vec2> {
    let (down, pressed, pos) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_pressed(), i.pointer.latest_pos()));
    // Where it started and where the finger was last seen: once it lifts, a touch
    // screen has no pointer position any more.
    let key = id.with("from");
    if pressed && let Some(p) = pos.filter(|p| rect.contains(*p)) {
        ui.data_mut(|d| d.insert_temp(key, (p, p)));
    }
    if down {
        if let Some(p) = pos {
            ui.data_mut(|d| {
                if let Some((from, _)) = d.get_temp::<(egui::Pos2, egui::Pos2)>(key) {
                    d.insert_temp(key, (from, p));
                }
            });
        }
        return None;
    }
    let (from, last) = ui.data_mut(|d| d.remove_temp::<(egui::Pos2, egui::Pos2)>(key))?;
    Some(pos.unwrap_or(last) - from)
}
