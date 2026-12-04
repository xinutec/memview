//! How near a session's prompt cache is to lapsing, as a colour: the phone's
//! ramp (`console-web/src/app/cache-heat.ts`). The cache lasts an hour from
//! the last request; past it a turn re-reads the whole context.

use ratatui::style::{Color, Modifier, Style};

/// The prompt cache's life, in minutes.
const LIFE: f64 = 60.0;
/// Where the ramp reaches yellow. Before it, the colour is only arriving.
const YELLOW: f64 = 20.0;
/// Where the last band starts, and the weight takes over from the hue.
const URGENT: f64 = 50.0;

/// The phone's dark-theme colours: unremarkable, the warning, the peak.
const PLAIN: (u8, u8, u8) = (160, 160, 160);
const WARN: (u8, u8, u8) = (239, 217, 86);
const PEAK: (u8, u8, u8) = (232, 72, 56);

fn mix(from: (u8, u8, u8), to: (u8, u8, u8), share: f64) -> (u8, u8, u8) {
    let channel =
        |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * share).round() as u8;
    (
        channel(from.0, to.0),
        channel(from.1, to.1),
        channel(from.2, to.2),
    )
}

/// The style of a session's age: plain to yellow over the first twenty
/// minutes since it last moved, yellow to red over the next forty, bold for
/// the last ten. `None` where there is no cache to lose — nothing was ever
/// sent, or the hour is over. `rich` is whether the terminal draws any colour;
/// without it the ramp is the nearest of the sixteen.
pub fn cache_heat(now: u64, at: u64, cached: bool, rich: bool) -> Option<Style> {
    let minutes = now.saturating_sub(at) as f64 / 60_000.0;
    if !cached || minutes >= LIFE {
        return None;
    }
    let leg = |from: f64, span: f64| ((minutes - from) / span).clamp(0.0, 1.0);
    let colour = if rich {
        let (r, g, b) = mix(
            mix(PLAIN, WARN, leg(0.0, YELLOW)),
            PEAK,
            leg(YELLOW, LIFE - YELLOW),
        );
        Color::Rgb(r, g, b)
    } else if minutes >= URGENT {
        Color::Red
    } else if minutes >= (YELLOW + LIFE) / 2.0 {
        Color::LightRed
    } else if minutes >= YELLOW {
        Color::Yellow
    } else {
        Color::Reset
    };
    let style = Style::new().fg(colour);
    Some(if minutes >= URGENT {
        style.add_modifier(Modifier::BOLD)
    } else {
        style
    })
}

/// The style of how full a context is, in percent: the phone's ramp
/// (`filled` in `sessions-view.ts`). Quiet until 80, towards the warning from
/// there to 90, towards the peak from 90 to 95: past 95 a compaction has no
/// room left to write its summary. `None` below 80.
pub fn context_heat(full: u64, rich: bool) -> Option<Style> {
    if full < 80 {
        return None;
    }
    let ramp = |from: f64, to: f64| ((full as f64 - from) / (to - from)).clamp(0.0, 1.0);
    let colour = if rich {
        // Squared, so it stays quiet early.
        let (r, g, b) = mix(
            mix(PLAIN, WARN, ramp(80.0, 90.0).powi(2)),
            PEAK,
            ramp(90.0, 95.0),
        );
        Color::Rgb(r, g, b)
    } else if full >= 90 {
        Color::Red
    } else {
        Color::Yellow
    };
    let style = Style::new().fg(colour);
    Some(if full >= 95 {
        style.add_modifier(Modifier::BOLD)
    } else {
        style
    })
}
