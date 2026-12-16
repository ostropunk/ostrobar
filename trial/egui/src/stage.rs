//! The box of pills, and the card or panel it opens. Everything is reckoned anew each frame.

use crate::nodes::{self, State, named};
use egui::{
    Color32, CornerRadius, Id, Rect as ERect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role,
    pos2, vec2,
};
use ostrobar_protocol::view::{Part, Style};
use std::collections::HashMap;
use trial_common::{
    ANIM_MS, BAR, BOX_RIGHT, CARD_RADIUS, FLARE_TOP, Frames, GAP, LEAVE_MS, MARGIN, PAD, PEEK_MS, PILL, Pill,
    RADIUS, Rect, bridge, ease,
};

type Key = (usize, Part);

pub struct Stage {
    pills: Vec<Pill>,
    /// One per pill: their ids are their own.
    states: Vec<State>,
    bottom: bool,
    pub shown: Option<Key>,
    drawn: Option<Key>,
    panel: bool,
    /// How high each view was when it was last laid out: egui knows only afterwards.
    heights: HashMap<Key, f32>,
    strip_w: f32,
    now: Rect,
    from: Rect,
    to: Rect,
    started: Option<f64>,
    last: f64,
    frames: Frames,
    /// The tab the pointer rests on, or None for outside, since when.
    over: (Option<usize>, f64),
    focus: bool,
    /// Where the pointer is ours.
    pub input: Vec<Rect>,
}

fn er(r: Rect) -> ERect {
    ERect::from_min_size(pos2(r.x, r.y), vec2(r.w, r.h))
}

impl Stage {
    pub fn new(pills: Vec<Pill>, bottom: bool) -> Self {
        Self {
            states: pills.iter().map(|_| State::default()).collect(),
            pills,
            bottom,
            shown: None,
            drawn: None,
            panel: false,
            heights: HashMap::new(),
            strip_w: 200.0,
            now: Rect::default(),
            from: Rect::default(),
            to: Rect::default(),
            started: None,
            last: 0.0,
            frames: Frames::default(),
            over: (None, 0.0),
            focus: false,
            input: vec![],
        }
    }

    pub fn pinned(&self) -> bool {
        matches!(self.shown, Some((_, Part::Full)))
    }

    pub fn open(&mut self, pill: usize, part: Part) {
        if self.shown == Some((pill, part)) {
            return;
        }
        self.shown = Some((pill, part));
        self.drawn = self.shown;
        self.focus = part == Part::Full;
        let panel = self.pills[pill].views[&part].style == Style::Panel;
        if panel != self.panel || (panel && self.now.h < 1.0) {
            self.panel = panel;
            self.now = Rect::default();
        }
    }

    pub fn close(&mut self) {
        self.shown = None;
    }

    pub fn play_updates(&mut self) {
        for (pill, state) in self.pills.iter().zip(&mut self.states) {
            for node in pill.updates.iter().flat_map(|u| &u.1) {
                state.new.insert(node.id.clone().unwrap_or_default(), node.clone());
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let time = ui.input(|i| i.time);
        let screen = ui.ctx().content_rect();
        let (width, height) = (screen.width(), screen.height());
        let bottom = self.bottom;
        let flip = |r: Rect| if bottom { r.flip(height) } else { r };
        let home = Rect::new(width - BOX_RIGHT - self.strip_w, (BAR - PILL) / 2.0, self.strip_w, PILL);

        // where the frame is going
        let mut to = home;
        let mut body_at = None;
        if let Some(key) = self.drawn {
            let w = trial_common::width(self.pills[key.0].views[&key.1].width).min(width - 2.0 * MARGIN);
            let h = self.heights.get(&key).copied();
            let known = h.unwrap_or(0.0);
            let frame = if self.panel {
                Rect::new(width - MARGIN - w, home.y + PILL + GAP, w, known + 2.0 * PAD)
            } else {
                Rect::new(width - BOX_RIGHT - w, home.y, w, PILL + known + 1.5 * PAD)
            };
            let top = if self.panel { frame.y + PAD } else { frame.y + PILL + PAD / 2.0 };
            body_at = Some((key, h.is_some(), Rect::new(frame.x + PAD, top, w - 2.0 * PAD, known)));
            let closed = if self.panel { Rect { h: 0.0, ..frame } } else { home };
            if self.now == Rect::default() {
                (self.now, self.to) = (closed, closed);
            }
            to = if self.shown.is_some() && h.is_some() { frame } else { closed };
        } else if self.now == Rect::default() || !self.panel {
            (self.now, self.to) = (home, home);
        }
        if to != self.to && self.drawn.is_some() {
            (self.from, self.to, self.started) = (self.now, to, Some(time));
        }
        if let Some(start) = self.started {
            let ms = ((time - start) * 1000.0) as f32;
            self.now = if ms >= ANIM_MS { self.to } else { self.from.to(self.to, ease(ms)) };
            if self.last > 0.0 {
                self.frames.add(((time - self.last) * 1000.0) as f32);
            }
            self.last = time;
            if ms >= ANIM_MS {
                self.started = None;
                self.last = 0.0;
                self.frames.tell(if self.shown.is_some() { "opening" } else { "closing" });
                if self.shown.is_none() {
                    self.drawn = None;
                    body_at = None;
                }
            }
            ui.ctx().request_repaint();
        }

        let (now, panel) = (self.now, self.panel);
        let open = if panel { now.h > 0.5 } else { now != home };
        let (bg, border) = (named("bg"), Stroke::new(1.0, named("border")));
        let round = RADIUS as u8;
        let corners = match (panel && open, bottom) {
            (false, _) => CornerRadius::same(round),
            (true, false) => CornerRadius { nw: round, ne: round, sw: 0, se: 0 },
            (true, true) => CornerRadius { nw: 0, ne: 0, sw: round, se: round },
        };
        // (an open card takes its place: its corners are rounder)
        if panel || !open {
            ui.painter().rect_filled(er(flip(home)), corners, bg);
        }
        if open {
            let grown = ((now.h - home.h) / 40.0).clamp(0.0, 1.0);
            let radius =
                if panel { CARD_RADIUS.min(now.h / 2.0) } else { RADIUS + (CARD_RADIUS - RADIUS) * grown };
            ui.painter().rect(er(flip(now)), radius, bg, border, StrokeKind::Inside);
        }
        if open && panel {
            let (fill, line) = bridge(home.x + FLARE_TOP, home.w - 2.0 * FLARE_TOP, home.y + PILL, GAP);
            let place = |p: egui::Pos2| if bottom { pos2(p.x, height - p.y) } else { p };
            if let (Some(fill), Some(line)) = (crate::shapes::parse(&fill), crate::shapes::parse(&line)) {
                ui.painter().add(crate::shapes::fill(&fill, place, |_| bg));
                // (the fill has no soft edge of its own)
                ui.painter().extend(crate::shapes::line(&fill, place, Stroke::new(0.7, bg)));
                ui.painter().extend(crate::shapes::line(&line, place, border));
            }
        }

        self.strip(ui, flip(home), time);

        if let Some((key, known, at)) = body_at {
            let rect = if known { flip(at) } else { at };
            let part =
                if known { (now.h / self.to.h.max(self.from.h).max(1.0)).clamp(0.0, 1.0) } else { 0.0 };
            // egui clips to rectangles only: the corners' roundness is the padding's to keep clear
            let clip = if known { er(flip(now)) } else { ERect::NOTHING };
            let mut room = er(rect);
            room.max.y = room.min.y + 2000.0;
            let view = &self.pills[key.0].views[&key.1];
            let h = nodes::body(
                ui,
                room,
                clip,
                part,
                Id::unique(("body", key.0, key.1)),
                &view.root,
                &mut self.states[key.0],
            )
            .ceil();
            if self.heights.insert(key, h) != Some(h) {
                ui.ctx().request_repaint();
            }
            if std::mem::take(&mut self.focus) {
                match &view.focus {
                    Some(id) => ui.memory_mut(|m| m.request_focus(Id::unique(id))),
                    None => ui.memory_mut(|m| m.move_focus(egui::FocusDirection::Next)),
                }
            }
        }

        self.input = vec![flip(home)];
        if self.shown.is_some() {
            self.input.push(flip(self.to));
            if panel {
                self.input.push(flip(Rect { h: PILL + GAP, ..home }));
            }
        }
        self.hover(ui, time);
    }

    fn strip(&mut self, ui: &mut Ui, home: Rect, time: f64) {
        let mut x = home.x;
        let mut over = None;
        for i in 0..self.pills.len() {
            let view = &self.pills[i].views[&Part::Tab];
            let id = Id::unique(("tab", i));
            let w = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(60.0);
            let rect = er(Rect::new(x, home.y, w + 16.0, PILL));
            let r = ui.interact(rect, id, Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &view.name));
            let on = matches!(self.shown, Some((p, _)) if p == i);
            let fill = if on || r.hovered() { named("bgHigh") } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(rect, RADIUS, fill);
            if r.has_focus() {
                let ring = Stroke::new(2.0, named("highlight"));
                ui.painter().rect_stroke(rect, RADIUS, ring, StrokeKind::Inside);
            }
            let inside = ERect::from_min_size(rect.min + vec2(8.0, 0.0), vec2(400.0, PILL));
            let wide = ui
                .scope_builder(egui::UiBuilder::new().max_rect(inside).id_salt(id), |ui| {
                    nodes::show(ui, &view.root, &mut self.states[i]);
                    ui.min_rect().width()
                })
                .inner;
            if (wide - w).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(id, wide));
                ui.ctx().request_repaint();
            }
            if r.contains_pointer() {
                over = Some(i);
            }
            if r.clicked() {
                if self.shown == Some((i, Part::Full)) { self.close() } else { self.open(i, Part::Full) }
            }
            x += rect.width() + 2.0;
        }
        self.strip_w = x - 2.0 - home.x;
        if over != self.over.0 {
            self.over = (over, time);
        }
    }

    /// A peek after resting on a tab, closed a while after the pointer has left.
    fn hover(&mut self, ui: &Ui, time: f64) {
        if self.pinned() {
            return;
        }
        let inside = ui
            .input(|i| i.pointer.latest_pos())
            .is_some_and(|p| self.input.iter().any(|r| er(*r).contains(p)));
        if inside && self.over.0.is_none() {
            // on the card: what's counted is the time since it was left
            self.over.1 = time;
        }
        let since = ((time - self.over.1) * 1000.0) as u64;
        let wait = match self.over.0 {
            Some(i) if self.shown != Some((i, Part::Peek)) => {
                if since >= PEEK_MS {
                    self.open(i, Part::Peek);
                }
                PEEK_MS
            }
            None if !inside && self.shown.is_some() => {
                if since >= LEAVE_MS
                    && ui.input(|i| i.pointer.latest_pos().is_none() && i.time > 0.0)
                    && self.over.1 > 0.0
                {
                    self.close();
                }
                LEAVE_MS
            }
            _ => return,
        };
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(wait.saturating_sub(since).max(1)));
    }
}
