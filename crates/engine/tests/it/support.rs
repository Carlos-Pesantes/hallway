use hallway_engine::{Session, TimelineRow, View};
use hallway_fixtures::{FixtureProvider, Scenario};
use hallway_model::FixedClock;
use serde_json::{Value, json};

pub struct Harness {
    pub session: Session,
    pub provider: FixtureProvider,
}

impl Harness {
    pub fn new(persona: &str) -> Self {
        Self::with(Scenario::load(persona).unwrap())
    }

    pub fn with(scenario: Scenario) -> Self {
        let mut session = Session::new(FixedClock(scenario.now));
        let mut provider = FixtureProvider::new(scenario);
        session.settle(&mut provider);
        Self { session, provider }
    }

    /// Run a command and settle; panics with the command's error.
    pub fn run(&mut self, id: &str, params: Value) -> Value {
        let r = self.session.execute(id, &params).unwrap_or_else(|e| panic!("{id}: {e}"));
        self.session.settle(&mut self.provider);
        r
    }

    pub fn try_run(&mut self, id: &str, params: Value) -> Result<Value, String> {
        let r = self.session.execute(id, &params).map_err(|e| e.0);
        self.session.settle(&mut self.provider);
        r
    }

    pub fn view(&self) -> View {
        self.session.view()
    }

    pub fn open(&mut self, conversation: &str) {
        self.run("nav.select", json!({"conversation": conversation}));
    }
}

pub fn unread_of(view: &View, conversation: &str) -> usize {
    view.sidebar.sections.iter().flat_map(|s| &s.rows).find(|r| r.conversation.as_str() == conversation).map_or(0, |r| r.unread)
}

pub fn message_bodies(view: &View) -> Vec<String> {
    view.timeline
        .as_ref()
        .map(|t| {
            t.rows
                .iter()
                .filter_map(|r| match r {
                    TimelineRow::Message(m) => Some(m.body.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}
