//! ⚙: the bar's settings. The quick ones (the themes) on hovering, all of them when it's pinned. It's a pill like
//! any other: what it knows and changes of the bar goes through the protocol's `manage`.

mod dates;
mod own;
mod pages;
mod parts;
mod privacy;

use dates::Dates;
use ostrobar_pill::parts::scroll;
use ostrobar_pill::{Bar, Hello, Words, words};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{FromPill, Place, Surroundings, ToPill, Value},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use pages::Page;
use parts::{button, chip, column, line};
use privacy::Privacy;
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};
use std::{collections::BTreeMap, io, process::Command};

/// What there is to know of the bar, as it was last told.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Got {
    settings: Map<String, Json>,
    theme: Now,
    themes: Vec<Theme>,
    language: String,
    languages: Vec<Tongue>,
    sizes: Vec<Size>,
    pills: Vec<own::Pill>,
    services: Vec<own::Offered>,
    places: privacy::Places,
    automations: Automations,
}

#[derive(Debug, Default, Deserialize)]
struct Automations {
    some: bool,
    on: bool,
    now: String,
}

#[derive(Debug, Default, Deserialize)]
struct Now {
    name: String,
    light: bool,
}

#[derive(Debug, Deserialize)]
pub struct Theme {
    name: String,
    scheme: String,
    title: String,
    variant: String,
    light: bool,
    order: f64,
    colors: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct Tongue {
    code: String,
    name: String,
}

#[derive(Debug, Deserialize)]
pub struct Size {
    key: String,
    least: f64,
    most: f64,
    value: f64,
    own: bool,
}

const WHAT: [&str; 10] = [
    "settings",
    "theme",
    "themes",
    "language",
    "languages",
    "sizes",
    "pills",
    "services",
    "places",
    "automations",
];

impl Got {
    fn is_on(&self, key: &str) -> bool {
        self.settings.get(key) == Some(&Json::Bool(true))
    }

    /// True in an object there.
    fn has(&self, object: &str, key: &str) -> bool {
        self.settings.get(object).and_then(|o| o.get(key)) == Some(&Json::Bool(true))
    }

    fn setting(&self, key: &str) -> String {
        self.settings.get(key).and_then(Json::as_str).unwrap_or_default().into()
    }

    fn text(&self, object: &str, key: &str) -> String {
        self.settings.get(object).and_then(|o| o.get(key)).and_then(Json::as_str).unwrap_or_default().into()
    }
}

struct Settings {
    words: Words,
    got: Got,
    page: Page,
    /// The pill whose settings are shown, by its instance.
    chosen: Option<String>,
    wrong: own::Wrong,
    dates: Dates,
    privacy: Privacy,
    /// What was asked of the places, and is waited for; and what's said when it can't be done.
    waited: Option<(u64, &'static str)>,
    /// The fonts the bar can have, once they've been looked for.
    fonts: Option<Vec<String>>,
    request: u64,
    /// The last time it asked how things are: an older answer doesn't count.
    asked: u64,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let mut pill = Settings {
        words: words(&Surroundings::default()),
        got: Got::default(),
        page: Page::Theme,
        chosen: None,
        wrong: None,
        dates: Dates::default(),
        privacy: Privacy::default(),
        waited: None,
        fonts: None,
        request: 0,
        asked: 0,
    };
    while let Some(message) = bar.next()? {
        match message {
            ToPill::Hello { surroundings, .. } => {
                bar.hello_with(Hello {
                    commands: &["open", "close", "section"],
                    manages: true,
                    ..Hello::default()
                })?;
                pill.words = words(&surroundings);
                pill.dates.set(&surroundings);
                pill.show_tab(&bar)?;
                pill.ask(&bar)?;
            }
            ToPill::Surroundings { surroundings } => {
                pill.words = words(&surroundings);
                pill.dates.set(&surroundings);
                pill.show_tab(&bar)?;
            }
            // (which pills have a card isn't told as it changes)
            ToPill::Changed | ToPill::Opened { part: Part::Full, .. } => pill.ask(&bar)?,
            ToPill::Closed { .. } => {
                pill.dates.forget();
                pill.privacy = Privacy::default();
            }
            ToPill::Managed { request, result } if pill.waited.is_some_and(|(asked, _)| asked == request) => {
                pill.placed(&bar, result.is_ok())?;
            }
            ToPill::Managed { request, result } => match result {
                Ok(got) if request == pill.asked => {
                    pill.got = serde_json::from_value(got).unwrap_or_default();
                    pill.show(&bar)?;
                }
                Ok(_) => {}
                Err(why) => eprintln!("the bar didn't: {why}"),
            },
            ToPill::Action { action, value, .. } => pill.act(&bar, &action, value)?,
            ToPill::Call { request, command, args } => pill.told(&bar, request, &command, &args)?,
            _ => {}
        }
    }
    Ok(())
}

impl Settings {
    fn manage(&mut self, bar: &Bar, command: &str, data: Json) -> io::Result<u64> {
        self.request += 1;
        bar.send(&FromPill::Manage { request: self.request, command: command.into(), data })?;
        Ok(self.request)
    }

    fn ask(&mut self, bar: &Bar) -> io::Result<()> {
        self.asked = self.manage(bar, "get", json!(WHAT))?;
        Ok(())
    }

    /// One of a pill's own settings, as it was chosen or typed.
    fn set_own(&mut self, bar: &Bar, action: &str, name: &str, said: &Json) -> io::Result<()> {
        let Some((pill, key)) = own::find(&self.got.pills, name) else { return Ok(()) };
        let change = pill.read(key, said).map(|value| own::change(pill, key, value));
        let wrong = change.is_none().then(|| action.to_owned());
        if wrong != self.wrong {
            self.wrong = wrong;
            self.show(bar)?;
        }
        match change {
            Some(change) => self.manage(bar, "setPill", change).map(drop),
            None => Ok(()),
        }
    }

    /// Something about the places, which may wait for the user to unlock the keyring.
    fn place(&mut self, bar: &Bar, command: &str, data: Json, otherwise: &'static str) -> io::Result<()> {
        self.privacy = Privacy::default();
        self.waited = Some((self.manage(bar, command, data)?, otherwise));
        self.show(bar)
    }

    /// And what became of it.
    fn placed(&mut self, bar: &Bar, done: bool) -> io::Result<()> {
        let Some((_, otherwise)) = self.waited.take() else { return Ok(()) };
        let forgotten = otherwise == privacy::NOT_PLACES;
        self.privacy.said = if done { forgotten.then_some(privacy::FORGOTTEN) } else { Some(otherwise) };
        self.show(bar)?;
        self.ask(bar)
    }

    fn act(&mut self, bar: &Bar, action: &str, value: Option<Value>) -> io::Result<()> {
        if let Some(name) = action.strip_prefix("own:") {
            let said = match value {
                Some(Value::Bool(on)) => json!(on),
                Some(Value::Text(text)) => json!(text),
                _ => return Ok(()),
            };
            return self.set_own(bar, action, name, &said);
        }
        if let Some(name) = action.strip_prefix("default:") {
            let Some((pill, key)) = own::find(&self.got.pills, name) else { return Ok(()) };
            let change = own::change(pill, key, Json::Null);
            return self.manage(bar, "setPill", change).map(drop);
        }
        match (action, &value) {
            ("typing", Some(Value::Text(text))) => {
                self.dates.typed = Some(text.clone());
                return self.show(bar);
            }
            ("pattern", Some(Value::Text(text))) => {
                let Some(pattern) = dates::pattern(text) else { return Ok(()) };
                let change = json!({ "key": "dateTime", "member": "date", "value": pattern });
                return self.manage(bar, "set", change).map(drop);
            }
            ("set:dateTime.date", Some(Value::Text(chosen))) => {
                self.dates.forget();
                self.dates.own = chosen == dates::OWN;
                if self.dates.own {
                    return self.show(bar);
                }
            }
            ("atHome", Some(Value::Text(on))) => {
                return self.place(bar, "place", json!({ "atHome": on == "true" }), privacy::LOCKED);
            }
            ("intoKeyring", _) => return self.place(bar, "place", json!(action), privacy::LOCKED),
            ("forget", _) => return self.place(bar, "forget", Json::Null, privacy::NOT_PLACES),
            ("askForget" | "keepIt", _) => {
                self.privacy = Privacy { asking: action == "askForget", said: None };
                return self.show(bar);
            }
            ("set:automationsOn", Some(Value::Bool(true))) => {
                let change = json!({ "key": "automationsOn", "value": null });
                return self.manage(bar, "set", change).map(drop);
            }
            // (on is the default)
            ("set:dateTime.weekNumbers", Some(Value::Bool(true))) => {
                let change = json!({ "key": "dateTime", "member": "weekNumbers", "value": null });
                return self.manage(bar, "set", change).map(drop);
            }
            _ => {}
        }
        let value = match value {
            Some(Value::Bool(on)) => json!(on),
            Some(Value::Number(n)) => json!(n),
            // (what's chosen comes as text)
            Some(Value::Text(text)) => text.parse::<bool>().map_or_else(|_| json!(text), |on| json!(on)),
            _ => Json::Null,
        };
        let (what, name) = action.split_once(':').unwrap_or((action, ""));
        let change = match what {
            "page" => {
                self.page = Page::named(name).unwrap_or(self.page);
                return self.show(bar);
            }
            // Esc in a page: back to its section
            "sections" => return bar.open(place(), Part::Full),
            "pill" => {
                self.chosen = if self.chosen.as_deref() == Some(name) { None } else { Some(name.into()) };
                self.wrong = None;
                return self.show(bar);
            }
            // (the button to add one has no value)
            "service" => {
                let change = json!({ "pill": name, "on": value != false });
                return self.manage(bar, "setService", change).map(drop);
            }
            "extra" => {
                json!({ "key": "extras", "member": name, "value": if value == true { value } else { Json::Null } })
            }
            "open" => return bar.open(place(), Part::Full),
            "config" | "privacy" => {
                self.manage(bar, "open", json!(what))?;
                return bar.close_for_window(&place());
            }
            "theme" => json!({ "key": "theme", "value": name }),
            "size" => json!({ "key": "look", "member": name, "value": value }),
            "reset" => json!({ "key": "look", "member": name, "value": null }),
            "set" => match name.split_once('.') {
                // (as the theme has it: no setting of one's own)
                Some((key, member)) if value == "" => json!({ "key": key, "member": member, "value": null }),
                Some((key, member)) => json!({ "key": key, "member": member, "value": value }),
                None => json!({ "key": name, "value": value }),
            },
            _ => return Ok(()),
        };
        self.manage(bar, "set", change)?;
        Ok(())
    }

    /// A command from outside: `settings open`, `settings section look`.
    fn told(&mut self, bar: &Bar, request: u64, command: &str, args: &[String]) -> io::Result<()> {
        match command {
            "close" => bar.close(&place())?,
            "section" => match args.first().and_then(|name| Page::named(name)) {
                Some(page) => {
                    self.page = page;
                    self.show(bar)?;
                    bar.open(place(), Part::Full)?;
                }
                None => {
                    let all = Page::ALL.map(|(_, name, ..)| name).join(", ");
                    return bar.reply(request, false, format!("which section? {all}"));
                }
            },
            _ => bar.open(place(), Part::Full)?,
        }
        bar.reply(request, true, "")
    }

    fn show_tab(&self, bar: &Bar) -> io::Result<()> {
        let icon =
            Kind::Glyph { icon: "settings".into(), size: TextSize::Body, color: None, breathes: false }
                .into();
        self.send(bar, Part::Tab, icon, CardWidth::S)
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let mut quick = pages::theme(&self.got, &self.words);
        quick.push(button(self.words.t("all_settings", &[]), "settings", "open").id("all"));
        self.send(bar, Part::Peek, column(1.0, quick), CardWidth::M)?;

        let section = |(page, name, word, icon): &(Page, &str, &str, &str)| {
            let chip = chip(self.words.t(word, &[]), icon, *page == self.page, format!("page:{name}"));
            line(0.0, vec![chip.id(format!("page:{name}")).grow()])
        };
        let sections = column(0.5, Page::ALL.iter().map(section).collect()).id("sections");
        let (got, words) = (&self.got, &self.words);
        let page = match self.page {
            Page::Theme => column(1.0, pages::theme(got, words)),
            Page::Look => pages::look(got, words, self.fonts.get_or_insert_with(fonts)),
            Page::Bar => pages::bar(got, words),
            Page::Dates => self.dates.page(got, words),
            Page::Units => self.dates.units(got, words),
            Page::Privacy => self.privacy.page(got, words),
            Page::Pills => own::page(got, words, self.chosen.as_deref(), &self.wrong),
        };
        // (a page is another, not the one before changed)
        let page = scroll(22, page);
        let page = page.id(format!("page {:?}", self.page)).grow().back("sections");
        let both = Kind::Line {
            gap: 4.0,
            align: ostrobar_protocol::look::Align::Start,
            wrap: false,
            children: vec![sections, page],
        };
        self.send(bar, Part::Full, both.into(), CardWidth::L)
    }

    /// The chip of the page that's shown, by id.
    fn section(&self) -> String {
        let name = Page::ALL.iter().find(|(page, ..)| *page == self.page).map_or("", |(_, name, ..)| name);
        format!("page:{name}")
    }

    fn send(&self, bar: &Bar, part: Part, root: Node, width: CardWidth) -> io::Result<()> {
        let name = self.words.t("settings", &[]);
        let style = if part == Part::Full { Style::Panel } else { Style::Card };
        bar.send(&FromPill::Show {
            place: place(),
            part,
            // (in the whole card: the section that's shown)
            view: View { root, name, width, style, focus: (part == Part::Full).then(|| self.section()) },
        })
    }
}

fn place() -> Place {
    Place::of("settings")
}

/// The families that have the bar's icons too (a few of a Nerd Font's characters), by fontconfig.
fn fonts() -> Vec<String> {
    let args = [":charset=ee27 f001 f0f36", "--format", "%{family[0]}\n"];
    let out = Command::new("fc-list").args(args).output();
    let out = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_else(|e| {
        eprintln!("fc-list can't be started: {e}");
        String::new()
    });
    let mut all: Vec<_> =
        out.lines().map(str::trim).filter(|l| !l.is_empty()).map(ToOwned::to_owned).collect();
    all.sort();
    all.dedup();
    all
}
