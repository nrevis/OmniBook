//! A single countdown follows the open book across reading and listening modes.
use super::{Context, Duration, Instant, Key, Modifiers, Ui};
use std::time::SystemTime;

const PRESETS: [u64; 4] = [15, 30, 45, 60];

#[derive(Default)]
pub(super) struct SleepTimer {
    alarm: Option<Alarm>,
}

struct Alarm {
    started: Instant,
    wall: SystemTime,
    minutes: u64,
}

impl Alarm {
    fn left(&self, now: Instant, wall: SystemTime) -> Duration {
        // Monotonic time prevents a backwards clock change extending the timer.
        // On systems that suspend it during sleep use elapsed wall time as well.
        let elapsed = now
            .saturating_duration_since(self.started)
            .max(wall.duration_since(self.wall).unwrap_or_default());
        Duration::from_secs(self.minutes * 60).saturating_sub(elapsed)
    }
}

impl SleepTimer {
    fn set(&mut self, minutes: u64) {
        self.alarm = (minutes > 0).then(|| Alarm {
            started: Instant::now(),
            wall: SystemTime::now(),
            minutes,
        });
    }

    fn poll(&mut self, ctx: &Context, now: Instant, wall: SystemTime) -> bool {
        let Some(alarm) = &self.alarm else {
            return false;
        };
        let left = alarm.left(now, wall);
        if left.is_zero() {
            self.alarm = None;
            return true;
        }
        ctx.request_repaint_after(left.min(Duration::from_secs(1)));
        false
    }

    pub(super) fn expired(&mut self, ctx: &Context) -> bool {
        self.poll(ctx, Instant::now(), SystemTime::now())
    }

    pub(super) fn shortcut(&mut self, ctx: &Context) -> Option<String> {
        if ctx.wants_keyboard_input()
            || ctx.memory(|m| m.any_popup_open())
            || !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::T))
        {
            return None;
        }
        let minutes = self.alarm.as_ref().map_or(0, |a| a.minutes);
        let next = PRESETS
            .into_iter()
            .find(|&n| n > minutes)
            .unwrap_or_default();
        self.set(next);
        ctx.request_repaint();
        Some(if next == 0 {
            "Таймер сна выключен".into()
        } else {
            format!("Таймер сна · {next} мин")
        })
    }

    pub(super) fn menu(&mut self, ui: &mut Ui) {
        let label = match &self.alarm {
            Some(alarm) => {
                let left = alarm
                    .left(Instant::now(), SystemTime::now())
                    .as_secs()
                    .div_ceil(60);
                format!("Сон · {} мин", left.max(1))
            }
            None => "Таймер".into(),
        };
        ui.menu_button(label, |ui| {
            ui.label("Таймер сна");
            ui.small("Пауза озвучки и скорочтения");
            ui.separator();
            for minutes in PRESETS {
                if ui.button(format!("{minutes} мин")).clicked() {
                    self.set(minutes);
                    ui.ctx().request_repaint();
                    ui.close_menu();
                }
            }
            if self.alarm.is_some() && ui.button("Выключить").clicked() {
                self.set(0);
                ui.close_menu();
            }
        })
        .response
        .on_hover_text("Таймер сна · T меняет длительность");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn countdown_survives_suspend_and_fires_once() {
        let mut t = SleepTimer::default();
        let ctx = Context::default();
        t.set(15);
        let a = t.alarm.as_ref().unwrap();
        let (now, wall) = (a.started, a.wall);
        assert!(!t.poll(&ctx, now, wall + Duration::from_secs(899)));
        assert!(t.poll(&ctx, now, wall + Duration::from_secs(900)));
        assert!(!t.poll(&ctx, now, wall + Duration::from_secs(905)));
        t.set(30);
        let now = t.alarm.as_ref().unwrap().started;
        assert!(t.poll(
            &ctx,
            now + Duration::from_secs(1800),
            SystemTime::UNIX_EPOCH
        ));
    }

    #[test]
    fn cancelling_or_replacing_drops_the_old_deadline() {
        let mut t = SleepTimer::default();
        let ctx = Context::default();
        t.set(15);
        let old = t.alarm.as_ref().unwrap().started;
        t.set(45);
        assert!(!t.poll(&ctx, old + Duration::from_secs(901), SystemTime::now()));
        t.set(0);
        assert!(!t.poll(&ctx, old + Duration::from_secs(4000), SystemTime::now()));
    }
}
