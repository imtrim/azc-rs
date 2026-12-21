pub mod actions;
pub mod app;
mod detail;
pub mod forms;
mod keys;
mod pay;
pub mod settings;
#[cfg(test)]
mod tests;
pub mod theme;
mod ui;

use std::{io::stdout, time::Duration};

use anyhow::Result;
use ratatui::{
    DefaultTerminal,
    crossterm::{
        ExecutableCommand,
        event::{
            self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyboardEnhancementFlags,
            PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
        },
        terminal::supports_keyboard_enhancement,
    },
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::config::Config;
use app::{App, Msg};

pub async fn run(cfg: Config, profile: String, key: Option<String>, key_from_env: bool) -> Result<()> {
    let (tx, mut rx) = unbounded_channel();
    let mut terminal = ratatui::init();
    let _ = stdout().execute(EnableBracketedPaste);
    let key_release = supports_keyboard_enhancement().unwrap_or(false);
    if key_release {
        let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES | KeyboardEnhancementFlags::REPORT_EVENT_TYPES;
        let _ = stdout().execute(PushKeyboardEnhancementFlags(flags));
    }
    spawn_input(tx.clone());
    let mut app = App::new(cfg, profile, key, key_from_env, tx);
    app.key_release = key_release;
    #[cfg(feature = "demo")]
    let demo = app.cfg.demo;
    #[cfg(not(feature = "demo"))]
    let demo = false;
    if demo {
        app.update = app::UpdateState::Latest(crate::version::VERSION.into());
    } else {
        app.check_update();
    }
    app.hash_binary();
    let result = main_loop(&mut terminal, &mut app, &mut rx).await;
    if key_release {
        let _ = stdout().execute(PopKeyboardEnhancementFlags);
    }
    let _ = stdout().execute(DisableBracketedPaste);
    ratatui::restore();
    result
}

async fn main_loop(terminal: &mut DefaultTerminal, app: &mut App, rx: &mut UnboundedReceiver<Msg>) -> Result<()> {
    loop {
        terminal.draw(|f| ui::draw(f, app))?;
        if let Ok(msg) = tokio::time::timeout(Duration::from_millis(120), rx.recv()).await {
            match msg {
                Some(m) => app.handle(m),
                None => break,
            }
        }
        while let Ok(m) = rx.try_recv() {
            app.handle(m);
        }
        app.on_tick();
        if app.quit {
            break;
        }
    }
    Ok(())
}

fn spawn_input(tx: UnboundedSender<Msg>) {
    std::thread::spawn(move || {
        loop {
            let msg = match event::read() {
                Ok(Event::Key(k)) => Msg::Key(k),
                Ok(Event::Paste(s)) => Msg::Paste(s),
                Ok(Event::Resize(..)) => Msg::Redraw,
                Ok(_) => continue,
                Err(_) => break,
            };
            if tx.send(msg).is_err() {
                break;
            }
        }
    });
}
