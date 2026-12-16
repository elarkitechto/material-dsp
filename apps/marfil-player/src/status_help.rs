use eframe::egui::{Context, Id, Rect, Response, Ui};

#[derive(Clone)]
struct StatusHint {
    priority: u8,
    text: String,
}

fn hint_id() -> Id {
    Id::unique("player-status-hint")
}

fn enabled_id() -> Id {
    Id::unique("player-status-help-enabled")
}

pub(crate) fn begin_status_help(ctx: &Context, enabled: bool) {
    ctx.data_mut(|data| {
        data.insert_temp(enabled_id(), enabled);
        data.remove::<StatusHint>(hint_id());
    });
}

pub(crate) fn status_hint(ctx: &Context) -> Option<String> {
    ctx.data(|data| data.get_temp::<StatusHint>(hint_id()))
        .map(|hint| hint.text)
}

fn footer_enabled(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(enabled_id()).unwrap_or(false))
}

fn set_hint(ctx: &Context, priority: u8, text: String) {
    ctx.data_mut(|data| {
        if data.get_temp::<StatusHint>(hint_id()).is_none_or(|hint| hint.priority <= priority) {
            data.insert_temp(hint_id(), StatusHint { priority, text });
        }
    });
}

pub(crate) trait ControlHelp {
    fn control_help(self, text: impl Into<String>) -> Self;
}

impl ControlHelp for Response {
    fn control_help(self, text: impl Into<String>) -> Self {
        if !footer_enabled(&self.ctx) {
            return self.on_hover_text(text.into());
        }
        if self.dragged() {
            set_hint(&self.ctx, 2, text.into());
        } else if self.hovered() {
            set_hint(&self.ctx, 1, text.into());
        }
        self
    }
}

pub(crate) fn control_help_at(ui: &Ui, rect: Rect, text: impl Into<String>) {
    if footer_enabled(ui.ctx()) && ui.is_enabled() && ui.rect_contains_pointer(rect) {
        set_hint(ui.ctx(), 1, text.into());
    }
}

pub(crate) fn editing_help(response: &Response, text: impl Into<String>) {
    if footer_enabled(&response.ctx) && response.has_focus() {
        set_hint(&response.ctx, 2, text.into());
    }
}
