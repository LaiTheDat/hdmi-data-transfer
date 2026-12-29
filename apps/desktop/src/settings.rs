//! The user's choices, kept in `settings.json`, and the "Settings" tab.
use crate::{SendView, claude, i18n::{self, tr}};
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, button::*, h_flex, switch::Switch, tab::{Tab, TabBar}, v_flex};
use gpui_kit::{prelude::FluentBuilder as _, *};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Mutex};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "en" or "vi"; None follows Windows.
    pub language: Option<String>,
    /// Leave the card at 640×480 when the app closes.
    pub keep_card_mode: bool,
    /// The card's width, height and refresh rate before the app first changed them.
    pub card_mode: Option<[u32; 3]>,
    /// Turn Claude on at startup if it was on when the app closed.
    pub reconnect_claude: bool,
    /// Where Claude Code opens; None asks every time.
    pub claude_folder: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self { Settings { language: None, keep_card_mode: true, card_mode: None, reconnect_claude: true, claude_folder: None } }
}

static CURRENT: Mutex<Option<Settings>> = Mutex::new(None);

fn file() -> PathBuf { claude::folder().join("settings.json") }

fn load() -> Settings { std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }

pub fn get() -> Settings { CURRENT.lock().unwrap().get_or_insert_with(load).clone() }

pub fn update(change: impl FnOnce(&mut Settings)) {
    let mut current = CURRENT.lock().unwrap();
    let s = current.get_or_insert_with(load);
    change(s);
    if let Ok(text) = serde_json::to_vec_pretty(s) {
        let _ = std::fs::create_dir_all(claude::folder()).and_then(|_| std::fs::write(file(), text));
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Report { Idle, Working, Copied }

const LANGUAGES: [Option<&str>; 3] = [None, Some("en"), Some("vi")];

impl SendView {
    pub fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = get();
        let language = LANGUAGES.iter().position(|l| *l == s.language.as_deref()).unwrap_or(0);
        let folder = s.claude_folder.as_ref().map_or_else(|| tr("Ask every time"), |f| f.display().to_string().into());
        v_flex()
            .id("settings")
            .size_full()
            .overflow_y_scroll()
            .gap_5()
            .child(section("Language", cx).child(
                div().w_80().child(TabBar::new("languages").segmented().selected_index(language)
                    .on_click(cx.listener(|this, i: &usize, _, cx| {
                        update(|s| s.language = LANGUAGES[*i].map(Into::into));
                        i18n::apply();
                        this.error = None; // it was written in the old language
                        cx.notify();
                    }))
                    .child(Tab::new().label(tr("Same as Windows")))
                    .child(Tab::new().label("English"))
                    .child(Tab::new().label("Tiếng Việt"))),
            ))
            .child(section("HDMI card", cx).child(toggle("keep-mode", "Keep the card ready",
                "The card's display stays at 640×480 when the app closes. If this is off, all screens go black for a moment whenever the app opens or closes.",
                s.keep_card_mode, |s, on| s.keep_card_mode = on, cx)))
            .child(section("Claude Code", cx)
                .child(toggle("reconnect", "Reconnect when the app opens", "Turns Claude on again if it was on when you closed the app.",
                    s.reconnect_claude, |s, on| s.reconnect_claude = on, cx))
                .child(
                    h_flex().gap_4().justify_between()
                        .child(text("Working folder", SharedString::default(), cx).child(div().w_full().truncate().text_sm().text_color(cx.theme().muted_foreground).child(folder)))
                        .child(h_flex().flex_none().gap_2()
                            .when(s.claude_folder.is_some(), |this| this.child(Button::new("ask-folder").ghost().small().label(tr("Ask every time")).on_click(cx.listener(|_, _, _, cx| {
                                update(|s| s.claude_folder = None);
                                cx.notify();
                            }))))
                            .child(Button::new("pick-folder").outline().small().label(tr("Choose folder…")).on_click(cx.listener(|this, _, window, cx| this.pick_claude_folder(window, cx))))),
                ))
            .child(section("About", cx)
                .child(
                    h_flex().gap_4().justify_between()
                        .child(text("HDMI Data", env!("CARGO_PKG_VERSION").into(), cx))
                        .child(Button::new("project").outline().small().label(tr("Project page")).on_click(|_, _, cx| cx.open_url(env!("CARGO_PKG_REPOSITORY")))),
                )
                .child(
                    h_flex().gap_4().justify_between()
                        .child(text("Report a hardware problem", tr("Copies details of this PC's graphics and drivers, without personal information, to paste into the report."), cx))
                        .child(h_flex().flex_none().gap_2()
                            .child(Button::new("copy-report").outline().small()
                                .label(match self.report { Report::Idle => tr("Copy details"), Report::Working => tr("Copying…"), Report::Copied => tr("Copied") })
                                .disabled(self.report == Report::Working)
                                .on_click(cx.listener(|this, _, _, cx| this.copy_report(cx))))
                            .child(Button::new("open-report").outline().small().label(tr("Open report page"))
                                .on_click(|_, _, cx| cx.open_url(concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new?template=hardware.yml"))))),
                ))
    }

    fn copy_report(&mut self, cx: &mut Context<Self>) {
        self.report = Report::Working;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let text = cx.background_executor().spawn(async { crate::report::build() }).await;
            this.update(cx, |this, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                this.report = Report::Copied;
                cx.notify();
            }).ok();
        })
        .detach();
    }

    fn pick_claude_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(tr("Choose folder…")) });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = folder.await && let Some(dir) = paths.pop() {
                update(|s| s.claude_folder = Some(dir));
                this.update(cx, |_, cx| cx.notify()).ok();
            }
        })
        .detach();
    }
}

fn section(title: &str, cx: &App) -> Div {
    v_flex().gap_3().child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(cx.theme().primary).child(tr(title)))
}

fn text(title: &str, detail: SharedString, cx: &App) -> Div {
    v_flex().flex_1().min_w_0()
        .child(div().child(tr(title)))
        .when(!detail.is_empty(), |this| this.child(div().w_full().text_sm().text_color(cx.theme().muted_foreground).child(detail)))
}

fn toggle(id: &'static str, title: &str, detail: &str, on: bool, set: fn(&mut Settings, bool), cx: &mut Context<SendView>) -> Div {
    h_flex().gap_4().justify_between()
        .child(text(title, tr(detail), cx))
        .child(div().flex_none().pr_1().child(Switch::new(id).checked(on).accessibility_label(tr(title)).on_click(cx.listener(move |_, on: &bool, _, cx| {
            update(|s| set(s, *on));
            cx.notify();
        }))))
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn missing_fields_get_defaults() {
        let s: Settings = serde_json::from_str(r#"{"language":"vi"}"#).unwrap();
        assert!(s.keep_card_mode && s.reconnect_claude && s.language.as_deref() == Some("vi"));
    }
}
