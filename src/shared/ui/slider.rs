//! Sliders from the component library, bound to a setting of the application.
use crate::app::ViperApp;
use gpui::{AppContext, Context, Entity, Subscription, Window};
use gpui_component::slider::{SliderEvent, SliderState};
use std::{cell::Cell, rc::Rc};

/// A slider's state, kept between frames, and whether the user is moving it.
pub(crate) struct BoundSlider {
    state: Entity<SliderState>,
    dragging: Rc<Cell<bool>>,
    _subscription: Subscription,
}

impl BoundSlider {
    /// Whether the user is dragging the slider.
    pub(crate) fn dragging(&self) -> bool {
        self.dragging.get()
    }
}

/// Range, step, and handler of a slider bound to the application.
pub(crate) struct SliderSpec {
    /// Smallest value.
    pub(crate) min: f32,
    /// Largest value.
    pub(crate) max: f32,
    /// Distance between the values the slider stops at.
    pub(crate) step: f32,
    /// Smallest difference from the setting that moves the slider while it isn't being dragged.
    /// Moving it redraws the window, so a setting that changes every frame needs a coarser one.
    pub(crate) resync: f32,
    /// Called with each new value, and whether the user has let go of the slider.
    pub(crate) on_change: fn(&mut ViperApp, f32, bool),
}

/// The state of the slider kept in `slot`, created on first use and moved to `value` unless the
/// user is dragging it.
///
/// # Arguments
/// * `slot` - Where the slider's state lives between frames.
/// * `spec` - Range, step, and change handler.
/// * `value` - The setting's current value.
/// * `window` - Window the slider is drawn in.
/// * `cx` - Application entity context.
///
/// # Returns
/// The state to draw the slider with.
pub(crate) fn bound_slider(
    slot: &mut Option<BoundSlider>,
    spec: SliderSpec,
    value: f32,
    window: &mut Window,
    cx: &mut Context<ViperApp>,
) -> Entity<SliderState> {
    let resync = spec.resync;
    let slider = slot.get_or_insert_with(|| {
        let state = cx.new(|_| {
            SliderState::new()
                .min(spec.min)
                .max(spec.max)
                .step(spec.step)
                .default_value(value)
        });
        let dragging = Rc::new(Cell::new(false));
        let on_change = spec.on_change;
        let moving = Rc::clone(&dragging);
        let subscription =
            cx.subscribe_in(&state, window, move |app, _, event: &SliderEvent, _, cx| {
                match event {
                    SliderEvent::Change(value) => {
                        moving.set(true);
                        on_change(app, value.end(), false);
                    }
                    SliderEvent::Release(value) => {
                        moving.set(false);
                        on_change(app, value.end(), true);
                    }
                }
                cx.notify();
            });
        BoundSlider {
            state,
            dragging,
            _subscription: subscription,
        }
    });
    let state = slider.state.clone();
    if !slider.dragging.get() && (state.read(cx).value().end() - value).abs() >= resync {
        state.update(cx, |state, cx| state.set_value(value, window, cx));
    }
    state
}
