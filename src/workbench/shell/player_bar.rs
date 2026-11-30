use crate::{
    app::ViperApp,
    features::{
        library::{AlbumIndex, Track},
        playback::RepeatMode,
    },
    shared::ui::{
        controls::{describe_button, horizontal_fraction, measure, sz, tooltip, unzoomed},
        icons::{icon, IconName},
        slider::{bound_slider, BoundSlider, SliderSpec},
        theme::{self, Palette},
    },
};
use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, relative, AnyElement, ClickEvent,
    Context, Entity, FontWeight, Hsla, Window,
};
use gpui_base::{motion::spring, Slider as BaseSlider, SliderIndicator, SliderThumb, SliderTrack};
use gpui_component::{
    button::{Button, ButtonRounded, ButtonVariants},
    slider::SliderState,
    ActiveTheme, Disableable, Sizable, Size,
};
use std::time::{Duration, Instant};

/// Height of the player bar at 100% zoom.
pub(in crate::workbench) const PANEL_HEIGHT: f32 = 112.0;
const ROW_HEIGHT: f32 = 72.0;
/// Horizontal padding on each side of the bar.
const PANEL_PADDING: f32 = 24.0;
const TRACK_ART_SIZE: f32 = 68.0;
/// Width of the time labels on either side of the seek bar.
const TIME_LABEL_WIDTH: f32 = 38.0;
/// Shortest wait between repaints while playing, about 60 fps.
const MIN_PLAYING_REPAINT: Duration = Duration::from_millis(16);
/// Height of the player bar sliders' groove, in logical pixels.
const TRACK_HEIGHT: f32 = 4.0;
/// Size of the play and pause icon, at 100% zoom.
const PLAY_ICON_SIZE: f32 = 24.0;
/// Size of the volume icon, at 100% zoom.
const VOLUME_ICON_SIZE: f32 = 17.0;
/// Diameter of a resting slider knob.
const KNOB_SIZE: f32 = 16.0;
/// How much the knob grows when hovered, and again when dragged.
const KNOB_GROWTH: f32 = 2.0;
/// Width of the halo around a hovered knob.
const KNOB_HALO: f32 = 4.0;
/// Width of the accent ring around the middle of the knob, which shows the panel color.
const KNOB_RING: f32 = 4.0;
/// How much accent the sliders' gradient starts with, the rest being the groove behind it.
const GRADIENT_START: f32 = 0.85;
/// Finest position the seek bar can be dragged to, as a fraction of the track.
const SEEK_STEP: f32 = 0.0001;
/// Steps the seek knob is redrawn in, per physical pixel.
const KNOB_STEPS_PER_PIXEL: f64 = 4.0;
/// Furthest the seek clock may drift from the decoder before it jumps to it, as after a seek.
const CLOCK_RESYNC: Duration = Duration::from_millis(300);
/// Time over which the seek clock catches up with the decoder's position.
const CLOCK_CORRECTION: Duration = Duration::from_secs(1);

/// The playback position the seek bar draws. The decoder reports its position a whole audio
/// buffer at a time, so between reports the bar runs on the clock and eases towards each report.
#[derive(Default)]
pub(crate) struct SeekClock {
    /// The position drawn last, and when.
    anchor: Option<(Duration, Instant)>,
}

impl SeekClock {
    /// Advance the clock and return the position to draw.
    ///
    /// # Arguments
    /// * `reported` - The decoder's position.
    /// * `playing` - Whether playback is running; a paused clock shows `reported` as it is.
    ///
    /// # Returns
    /// The position to draw.
    fn position(&mut self, reported: Duration, playing: bool) -> Duration {
        let now = Instant::now();
        let Some((drawn, at)) = self.anchor.filter(|_| playing) else {
            self.anchor = playing.then_some((reported, now));
            return reported;
        };
        let elapsed = now.duration_since(at);
        let estimate = drawn + elapsed;
        let error = reported.as_secs_f64() - estimate.as_secs_f64();
        let position = if error.abs() > CLOCK_RESYNC.as_secs_f64() {
            reported
        } else {
            let weight = (elapsed.as_secs_f64() / CLOCK_CORRECTION.as_secs_f64()).min(1.0);
            Duration::from_secs_f64((estimate.as_secs_f64() + error * weight).max(0.0))
        };
        self.anchor = Some((position, now));
        position
    }
}

/// What the transport needs to know about playback for one frame.
struct Transport {
    current: Option<usize>,
    playing: bool,
    shuffle: bool,
    repeat: RepeatMode,
    previous_enabled: bool,
    next_enabled: bool,
    play_enabled: bool,
    position: Duration,
}

/// Draw the playback bar along the bottom of the window.
///
/// # Arguments
/// * `app` - Application holding playback and the library.
/// * `window` - Window being drawn, whose width lays out the bar.
/// * `cx` - Application entity context.
///
/// # Returns
/// The playback bar element.
pub(in crate::workbench) fn render(
    app: &mut ViperApp,
    window: &mut Window,
    cx: &mut Context<ViperApp>,
) -> AnyElement {
    let colors = theme::colors(cx);
    let mut transport = {
        let playback = app.playback();
        let library = &app.library;
        let current = playback.current;
        let can_start = library
            .view
            .selected_album
            .and_then(|index| library.model.albums.get(index))
            .is_some_and(|album| !album.tracks.is_empty())
            || playback.has_next()
            || (playback.shuffle_enabled && !library.model.tracks.is_empty());
        Transport {
            current,
            playing: playback.is_playing(),
            shuffle: playback.shuffle_enabled,
            repeat: playback.repeat_mode,
            previous_enabled: current.is_some() || playback.has_history(),
            next_enabled: playback.has_next(),
            play_enabled: current.is_some() || can_start,
            position: playback.position(),
        }
    };
    transport.position = app
        .ui
        .seek_clock
        .position(transport.position, transport.playing);
    let track = transport
        .current
        .and_then(|index| app.library.model.tracks.get(index))
        .cloned();
    let duration = track
        .as_ref()
        .and_then(|track| track.duration_ms)
        .map(Duration::from_millis);

    let row_width = (unzoomed(window.viewport_size().width, window) - PANEL_PADDING * 2.0).max(0.0);
    let volume_width = if row_width < 862.0 { 150.0 } else { 176.0 };
    let spacing = ((row_width * 0.5 - volume_width - 50.0 - 17.0 - 8.0) / 2.0).clamp(54.0, 68.0);
    let controls_width = spacing * 4.0 + 34.0;
    let max_info_width = ((row_width - controls_width) * 0.5 - 16.0).max(0.0);
    let info_width = (row_width * 0.4).min(440.0).min(max_info_width);
    let center = row_width * 0.5;
    let volume_left = row_width - volume_width - 90.0;

    let mut row = div()
        .relative()
        .flex_none()
        .w_full()
        .h(sz(ROW_HEIGHT))
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(sz(info_width))
                .children(track_info(app, transport.current, cx)),
        );

    let shuffle_tooltip = if transport.shuffle {
        "Shuffle: On"
    } else {
        "Shuffle: Off"
    };
    row = row.child(
        place(
            transport_button(
                "player-shuffle",
                IconName::Shuffle,
                20.0,
                shuffle_tooltip,
                transport.shuffle,
                true,
                colors,
            ),
            center - spacing * 2.0,
            (34.0, 38.0),
        )
        .on_click(cx.listener(|app, _, _, cx| {
            let tracks = std::sync::Arc::clone(&app.library.model.tracks);
            app.playback().toggle_shuffle(&tracks);
            cx.notify();
        })),
    );
    row = row.child(
        place(
            transport_button(
                "player-previous",
                IconName::SkipBack,
                28.0,
                "Previous track",
                false,
                transport.previous_enabled,
                colors,
            ),
            center - spacing,
            (40.0, 44.0),
        )
        .when(transport.previous_enabled, |button| {
            button.on_click(cx.listener(|app, _, _, cx| {
                app.playback().previous(&app.library.model.tracks);
                cx.notify();
            }))
        }),
    );
    row = row.child(play_button(&transport, center, colors, window, cx));
    row = row.child(
        place(
            transport_button(
                "player-next",
                IconName::SkipForward,
                28.0,
                "Next track",
                false,
                transport.next_enabled,
                colors,
            ),
            center + spacing,
            (40.0, 44.0),
        )
        .when(transport.next_enabled, |button| {
            button.on_click(cx.listener(|app, _, _, cx| {
                app.playback().skip_next(&app.library.model.tracks);
                cx.notify();
            }))
        }),
    );
    let (repeat_icon, repeat_tooltip) = match transport.repeat {
        RepeatMode::Off => (IconName::Repeat, "Repeat: Off"),
        RepeatMode::All => (IconName::Repeat, "Repeat: Queue"),
        RepeatMode::One => (IconName::Repeat1, "Repeat: Track"),
    };
    row = row.child(
        place(
            transport_button(
                "player-repeat",
                repeat_icon,
                20.0,
                repeat_tooltip,
                transport.repeat != RepeatMode::Off,
                true,
                colors,
            ),
            center + spacing * 2.0,
            (34.0, 38.0),
        )
        .on_click(cx.listener(|app, event: &ClickEvent, _, cx| {
            let mut playback = app.playback();
            if event.click_count() >= 2 {
                playback.set_repeat_mode(RepeatMode::One);
            } else {
                playback.toggle_repeat_all();
            }
            drop(playback);
            cx.notify();
        })),
    );

    if let Some(track) = &track {
        let left = center + controls_width * 0.5 + 14.0;
        let right = volume_left - 10.0;
        row = row.children(audio_chip(track, left, right, row_width, colors));
    }
    row = row.child(volume_control(
        app,
        (volume_left, volume_width),
        colors,
        window,
        cx,
    ));
    let has_tracks = !app.library.model.tracks.is_empty();
    row = row.child(
        place(
            transport_button(
                "player-queue",
                IconName::ListMusic,
                20.0,
                "Queue",
                app.workbench.show_queue,
                true,
                colors,
            ),
            row_width - 66.0,
            (34.0, 38.0),
        )
        .on_click(cx.listener(|app, _, _, cx| {
            app.workbench.show_queue = !app.workbench.show_queue;
            cx.notify();
        })),
    );
    row = row.child(
        place(
            transport_button(
                "player-random-track",
                IconName::Dice5,
                20.0,
                "Play random song",
                false,
                has_tracks,
                colors,
            ),
            row_width - 24.0,
            (34.0, 38.0),
        )
        .when(has_tracks, |button| {
            button.on_click(cx.listener(|app, _, _, cx| {
                app.playback().play_random_track(&app.library.model.tracks);
                cx.notify();
            }))
        }),
    );

    let seek = seek_row(app, &transport, duration, window, colors, cx);
    div()
        .id("scrubber-controls")
        .flex()
        .flex_col()
        .flex_none()
        .h(sz(PANEL_HEIGHT))
        .px(sz(PANEL_PADDING))
        .py(sz(8.0))
        .bg(colors.panel)
        .border_t_1()
        .border_color(colors.border)
        .child(row)
        .child(seek)
        .into_any_element()
}

/// Seek `track` to `fraction` of its length, unless another track has started since the drag began.
fn seek_to(app: &mut ViperApp, track: usize, fraction: f32) {
    let mut playback = app.playback();
    let Some(duration) = playback
        .current
        .filter(|&current| current == track)
        .and_then(|index| app.library.model.tracks.get(index))
        .and_then(|track| track.duration_ms)
        .map(Duration::from_millis)
    else {
        return;
    };
    playback.seek(&app.library.model.tracks, duration.mul_f32(fraction));
}

/// Position `element` of `size` so it is centered at `x` across the row.
fn place<E: Styled>(element: E, x: f32, size: (f32, f32)) -> E {
    element
        .absolute()
        .left(sz(x - size.0 * 0.5))
        .top(sz((ROW_HEIGHT - size.1) * 0.5))
        .w(sz(size.0))
        .h(sz(size.1))
}

/// A transport icon that lights up while its mode is on.
fn transport_button(
    id: &'static str,
    name: IconName,
    size: f32,
    description: &'static str,
    active: bool,
    enabled: bool,
    colors: Palette,
) -> Button {
    Button::new(id)
        .when(enabled, |button| button.cursor_pointer())
        .ghost()
        .icon(icon(
            name,
            size,
            if active { colors.accent } else { colors.muted },
        ))
        .accessibility_label(description)
        .tooltip(description)
        .disabled(!enabled)
}

/// The round play and pause button in the middle of the bar.
fn play_button(
    transport: &Transport,
    center: f32,
    colors: Palette,
    window: &Window,
    cx: &mut Context<ViperApp>,
) -> Button {
    let has_current = transport.current.is_some();
    let hover_text = if !has_current && !transport.play_enabled {
        "Select an album or turn on Shuffle to play"
    } else if transport.playing {
        "Pause"
    } else if has_current {
        "Resume"
    } else {
        "Play"
    };
    let description = if transport.playing { "Pause" } else { "Play" };
    let button = Button::new("player-play-pause")
        .when(transport.play_enabled, |button| button.cursor_pointer())
        .when(has_current, |button| button.primary())
        .when(!has_current, |button| button.secondary())
        .rounded(ButtonRounded::Size(px(999.0)))
        // Icon-only buttons size their icon from the button size, three quarters of it.
        .with_size(Size::Size(
            sz(PLAY_ICON_SIZE / 0.75).to_pixels(window.rem_size()),
        ))
        .icon(icon(
            if transport.playing {
                IconName::Pause
            } else {
                IconName::Play
            },
            PLAY_ICON_SIZE,
            if has_current {
                colors.on_accent
            } else {
                colors.muted
            },
        ))
        .accessibility_label(description)
        .tooltip(hover_text)
        .disabled(!transport.play_enabled)
        .on_click(cx.listener(|app, _, _, cx| {
            app.playback().play_pause(&app.library);
            cx.notify();
        }));
    place(button, center, (46.0, 46.0))
}

/// The current track's artwork, title and artist, which open its album when clicked.
fn track_info(
    app: &mut ViperApp,
    current: Option<usize>,
    cx: &mut Context<ViperApp>,
) -> Option<AnyElement> {
    let colors = theme::colors(cx);
    let index = current?;
    let track = app.library.model.tracks.get(index)?;
    let (title, artist) = (track.title.clone(), track.artist.clone());
    let album_index = app
        .library
        .model
        .track_album
        .get(index)
        .copied()
        .flatten()
        .map(AlbumIndex::get);
    let texture = album_index.and_then(|album_index| {
        let bytes = app.library.model.albums.get(album_index)?.art.clone()?;
        app.artwork_cache.texture(&app.repaint, album_index, &bytes)
    });
    let cover = div()
        .flex_none()
        .size(sz(TRACK_ART_SIZE))
        .children(texture.map(|texture| img(texture).size_full()));
    let text = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(sz(15.0))
                .font_weight(FontWeight::BOLD)
                .text_color(colors.text)
                .truncate()
                .child(title),
        )
        .child(
            div()
                .text_size(sz(13.0))
                .text_color(colors.muted)
                .truncate()
                .child(artist),
        );
    let info = div()
        .id("now-playing-album")
        .flex()
        .items_center()
        .gap(sz(9.0))
        .h_full()
        .max_w_full()
        .child(cover)
        .child(text);
    Some(match album_index {
        Some(album_index) => describe_button(info, "Go to playing album")
            .cursor_pointer()
            .tooltip(tooltip("Go to album"))
            .on_click(cx.listener(move |app, _, _, cx| {
                app.workbench.open_album(&mut app.library.view, album_index);
                cx.notify();
            }))
            .into_any_element(),
        None => info.into_any_element(),
    })
}

/// The volume icon, slider and percentage, which save the volume once it is set.
fn volume_control(
    app: &mut ViperApp,
    (left, width): (f32, f32),
    colors: Palette,
    window: &mut Window,
    cx: &mut Context<ViperApp>,
) -> AnyElement {
    let volume = app.settings.volume;
    let volume_icon = match volume {
        0 => IconName::VolumeX,
        1..=35 => IconName::Volume1,
        36..=u8::MAX => IconName::Volume2,
    };
    let state = bound_slider(
        &mut app.ui.volume_slider,
        SliderSpec {
            min: 0.0,
            max: 100.0,
            step: 1.0,
            resync: 0.5,
            on_change: |app, volume, released| {
                app.settings.volume = volume.round().clamp(0.0, 100.0) as u8;
                app.playback().set_volume(app.settings.volume);
                if released {
                    app.save_settings();
                }
            },
        },
        f32::from(volume),
        window,
        cx,
    );
    let dragging = app
        .ui
        .volume_slider
        .as_ref()
        .is_some_and(BoundSlider::dragging);
    let slider = div()
        .id("player-volume-bar")
        .relative()
        .flex_1()
        .flex()
        .items_center()
        .child(measure(&app.ui.volume_bounds))
        .child(knob_slider(
            &state,
            KnobLook {
                name: "volume",
                label: "Volume",
                fraction: f32::from(volume) / 100.0,
                width: f32::from(app.ui.volume_bounds.get().size.width),
                enabled: true,
                hovered: app.ui.volume_hovered,
                dragging,
            },
            colors,
            window,
            cx,
        ))
        .on_hover(cx.listener(|app, hovered: &bool, _, cx| {
            app.ui.volume_hovered = *hovered;
            cx.notify();
        }));
    div()
        .absolute()
        .left(sz(left))
        .top(sz(ROW_HEIGHT * 0.5 - 15.0))
        .w(sz(width))
        .h(sz(30.0))
        .flex()
        .items_center()
        .child(div().flex_none().w(sz(30.0)).child(icon(
            volume_icon,
            VOLUME_ICON_SIZE,
            colors.muted,
        )))
        .child(slider)
        .child(
            div()
                .flex_none()
                .ml(sz(8.0))
                .w(sz(46.0))
                .flex()
                .justify_center()
                .text_size(sz(11.0))
                .text_color(colors.muted)
                .child(format!("{volume}%")),
        )
        .into_any_element()
}

/// What a player bar slider shows for one frame.
struct KnobLook {
    /// Name that keeps the knob's animations apart from other sliders'.
    name: &'static str,
    /// Name read out by assistive technology.
    label: &'static str,
    /// Position of the knob as a fraction of the track.
    fraction: f32,
    /// Width of the bar at the last frame, in logical pixels.
    width: f32,
    /// Whether the slider can be moved.
    enabled: bool,
    /// Whether the pointer is over the slider.
    hovered: bool,
    /// Whether the knob is being dragged.
    dragging: bool,
}

/// A player bar slider, built from the component library's slider parts with a knob of its own.
///
/// The filled part is the theme's accent, deepening gently toward the start of the bar. The
/// knob is the accent too; it grows a halo while the pointer is over the slider and swells while
/// dragged.
///
/// # Arguments
/// * `state` - The slider's state.
/// * `look` - Position and pointer state for this frame.
/// * `colors` - Theme palette.
/// * `window` - Window being drawn.
/// * `cx` - Application entity context.
///
/// # Returns
/// The slider element.
fn knob_slider(
    state: &Entity<SliderState>,
    look: KnobLook,
    colors: Palette,
    window: &mut Window,
    cx: &mut Context<ViperApp>,
) -> AnyElement {
    let policy = cx.theme().motion_tokens().spring_control;
    let hovered = f32::from(look.hovered || look.dragging);
    let halo = spring(
        format!("{}-knob-halo", look.name),
        hovered,
        policy,
        window,
        cx,
    )
    .clamp(0.0, 1.0);
    let swell = spring(
        format!("{}-knob-swell", look.name),
        f32::from(look.dragging),
        policy,
        window,
        cx,
    )
    .clamp(0.0, 1.0);
    let scale = window.scale_factor();
    // Whole device pixels keep the knob's edges sharp.
    let snap = |length: f32| (length * scale).round() / scale;
    let center = snap(look.fraction * look.width);
    // The frame keeps its largest size and place while the knob and halo grow inside it, so the
    // animation never shifts the knob's center.
    let frame = KNOB_SIZE + KNOB_GROWTH * 2.0 + KNOB_HALO * 2.0;
    let disc = |diameter: f32| {
        div()
            .absolute()
            .left(px((frame - diameter) * 0.5))
            .top(px((frame - diameter) * 0.5))
            .size(px(diameter))
            .rounded_full()
    };
    let knob = KNOB_SIZE + KNOB_GROWTH * (halo + swell);
    let thumb = SliderThumb::new(state)
        .disabled(!look.enabled)
        .absolute()
        .left(px(center - frame * 0.5))
        .top(px(snap((TRACK_HEIGHT - frame) * 0.5)))
        .size(px(frame))
        .cursor_pointer()
        .child(disc(knob + KNOB_HALO * 2.0 * halo).bg(colors.accent.opacity(0.3 * halo)))
        .child(
            disc(knob)
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.accent)
                .child(
                    div()
                        .size(px(knob - KNOB_RING * 2.0))
                        .rounded_full()
                        .bg(colors.panel),
                ),
        );
    // The gradient spans the whole bar; the elapsed part shows as much of it as has played.
    let filled = div()
        .absolute()
        .left_0()
        .top_0()
        .h_full()
        .w(px(center))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(px(look.width))
                .rounded_full()
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(dimmed(colors), 0.0),
                    linear_color_stop(colors.accent, 1.0),
                )),
        );
    BaseSlider::new(state)
        .disabled(!look.enabled)
        .accessibility_label(look.label)
        .flex()
        .flex_1()
        .items_center()
        .w_full()
        .when(look.enabled, |slider| slider.cursor_pointer())
        .child(
            SliderTrack::new(state)
                .disabled(!look.enabled)
                .flex()
                .items_center()
                .h(sz(20.0))
                .w_full()
                .child(
                    SliderIndicator::new(state)
                        .relative()
                        .w_full()
                        .h(px(TRACK_HEIGHT))
                        .rounded_full()
                        .bg(colors.surface)
                        .child(filled)
                        .when(look.enabled, |track| track.child(thumb)),
                ),
        )
        .into_any_element()
}

/// The dimmer shade of the accent that the sliders' gradient starts from.
///
/// Mixing toward the groove, rather than darkening, keeps the accent's own hue: a pale accent
/// darkened in HSL turns more saturated and drifts toward red.
fn dimmed(colors: Palette) -> Hsla {
    colors.surface.blend(colors.accent.opacity(GRADIENT_START))
}

/// The seek bar with the elapsed time and the track length on either side.
fn seek_row(
    app: &mut ViperApp,
    transport: &Transport,
    duration: Option<Duration>,
    window: &mut Window,
    colors: Palette,
    cx: &mut Context<ViperApp>,
) -> AnyElement {
    let max_seconds = duration.map_or(0.0, |duration| duration.as_secs_f64());
    let can_seek = max_seconds > 0.0;
    // Dragging previews the target time; the decoder seeks once on release.
    let shown = app
        .ui
        .seek_preview
        .filter(|&(track, _)| can_seek && transport.current == Some(track))
        .map_or(transport.position, |(_, fraction)| {
            Duration::from_secs_f64(max_seconds * f64::from(fraction))
        });
    let fraction = if can_seek {
        (shown.as_secs_f64() / max_seconds).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let pixels = f64::from(f32::from(app.ui.seek_bounds.get().size.width) * window.scale_factor());
    // The knob moves in steps of a fraction of a pixel, so it is redrawn no more often than that.
    let knob_step = if pixels > 0.0 {
        (1.0 / (pixels * KNOB_STEPS_PER_PIXEL)) as f32
    } else {
        0.0
    };
    if transport.playing {
        // Repaint when the time label's second changes or the knob next moves, not at a fixed
        // rate: a long track moves the knob a pixel only every second or so.
        let position = shown.as_secs_f64();
        let mut next_change = 1.0 - position.fract();
        if can_seek && knob_step > 0.0 {
            let seconds_per_step = max_seconds * f64::from(knob_step);
            next_change = next_change.min(seconds_per_step - position % seconds_per_step);
        }
        app.repaint
            .request_repaint_after(Duration::from_secs_f64(next_change).max(MIN_PLAYING_REPAINT));
    }
    let state = bound_slider(
        &mut app.ui.seek_slider,
        SliderSpec {
            min: 0.0,
            max: 1.0,
            step: SEEK_STEP,
            resync: knob_step,
            on_change: |app, fraction, released| {
                // The drag stays with the track it began on.
                let track = match app.ui.seek_preview {
                    Some((track, _)) => Some(track),
                    None => app.playback().current,
                };
                if released {
                    app.ui.seek_preview = None;
                    if let Some(track) = track {
                        seek_to(app, track, fraction);
                    }
                } else {
                    app.ui.seek_preview = track.map(|track| (track, fraction));
                }
            },
        },
        fraction,
        window,
        cx,
    );
    let hover = app.ui.seek_hover.filter(|_| can_seek);
    let hover_bounds = std::rc::Rc::clone(&app.ui.seek_bounds);
    let time_label = |text: String| {
        div()
            .flex_none()
            .w(sz(TIME_LABEL_WIDTH))
            .text_size(sz(11.0))
            .text_color(colors.subtle)
            .child(text)
    };
    let bar = div()
        .id("player-seek-bar")
        .relative()
        .flex_1()
        .flex()
        .items_center()
        .child(measure(&app.ui.seek_bounds))
        .child(knob_slider(
            &state,
            KnobLook {
                name: "seek",
                label: "Playback position",
                fraction,
                width: f32::from(app.ui.seek_bounds.get().size.width),
                enabled: can_seek,
                hovered: hover.is_some(),
                dragging: app.ui.seek_preview.is_some(),
            },
            colors,
            window,
            cx,
        ))
        .children(hover.map(|at| {
            div()
                .absolute()
                .bottom(sz(22.0))
                .left(relative(at))
                .ml(sz(-20.0))
                .w(sz(40.0))
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(sz(6.0))
                        .py(sz(2.0))
                        .bg(colors.surface)
                        .border_1()
                        .border_color(colors.border)
                        .rounded(sz(4.0))
                        .text_size(sz(11.0))
                        .text_color(colors.text)
                        .child(format_time(Duration::from_secs_f64(
                            max_seconds * f64::from(at),
                        ))),
                )
        }))
        .when(can_seek, |bar| {
            bar.on_mouse_move(
                cx.listener(move |app, event: &gpui::MouseMoveEvent, _, cx| {
                    app.ui.seek_hover =
                        Some(horizontal_fraction(hover_bounds.get(), event.position));
                    cx.notify();
                }),
            )
            .on_hover(cx.listener(|app, hovered: &bool, _, cx| {
                if !hovered {
                    app.ui.seek_hover = None;
                    cx.notify();
                }
            }))
        });
    div()
        .flex()
        .items_center()
        .gap(sz(8.0))
        .w_full()
        .child(time_label(format_time(shown)))
        .child(bar)
        .child(time_label(duration.map(format_time).unwrap_or_default()))
        .into_any_element()
}

/// File type, bitrate and resolution of the playing track between the controls and the volume.
fn audio_chip(
    track: &Track,
    left: f32,
    right: f32,
    row_width: f32,
    colors: Palette,
) -> Option<AnyElement> {
    if right <= left {
        return None;
    }
    let file_type = track
        .path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("AUDIO")
        .to_ascii_uppercase();
    let audio = track.audio;

    let mut details = vec![file_type.clone()];
    let mut tooltip_details = vec![format!("File type: {file_type}")];
    if let Some(bitrate) = audio.bitrate_kbps {
        details.push(format!("{bitrate} kb/s"));
        tooltip_details.push(format!("Bitrate: {bitrate} kb/s"));
    }
    if let (Some(bit_depth), Some(sample_rate)) = (audio.bit_depth, audio.sample_rate_hz) {
        let sample_rate_khz = sample_rate as f32 / 1000.0;
        let sample_rate_label = if sample_rate % 1000 == 0 {
            format!("{}", sample_rate / 1000)
        } else {
            format!("{sample_rate_khz:.1}")
        };
        details.push(format!("{bit_depth}/{sample_rate_label}"));
        tooltip_details.push(format!(
            "{bit_depth}-bit, {sample_rate_khz:.1} kHz sample rate"
        ));
    } else if let Some(sample_rate) = audio.sample_rate_hz {
        let label = format!("{:.1} kHz", sample_rate as f32 / 1000.0);
        details.push(label.clone());
        tooltip_details.push(format!("Sample rate: {label}"));
    } else if let Some(bit_depth) = audio.bit_depth {
        details.push(format!("{bit_depth}-bit"));
        tooltip_details.push(format!("Bit depth: {bit_depth}-bit"));
    }

    let label = details.join("  •  ");
    // Text is not measured before layout, so a generous average glyph width decides whether the
    // chip fits; the chip itself is as wide as its text.
    let chip_width = label.chars().count() as f32 * 5.6 + 16.0;
    if chip_width > right - left {
        return None;
    }
    Some(
        div()
            .id("audio-info-chip")
            .absolute()
            .right(sz(row_width - right))
            .top(sz(ROW_HEIGHT * 0.5 - 11.0))
            .h(sz(22.0))
            .px(sz(8.0))
            .flex()
            .items_center()
            .bg(colors.panel)
            .border_1()
            .border_color(colors.border)
            .rounded(sz(3.0))
            .text_size(sz(10.0))
            .text_color(colors.muted)
            .whitespace_nowrap()
            .tooltip(tooltip(tooltip_details.join("\n")))
            .child(label)
            .into_any_element(),
    )
}

fn format_time(time: Duration) -> String {
    let total = time.as_secs();
    format!("{}:{:02}", total / 60, total % 60)
}
