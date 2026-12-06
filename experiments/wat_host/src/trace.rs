use cerune_lang::runtime::trace::{
    BoundedEvents, DatabaseEvent,
    file::{Config, Fields},
};
use wasmi::{Error, Module};

pub(super) struct Capture {
    config: Config,
    sites: Vec<Fields<String>>,
    events: Events,
}

enum Events {
    Sites(BoundedEvents<usize>),
    WithDatabase(BoundedEvents<Entry>),
}

enum Entry {
    Site(usize),
    Database(DatabaseEvent),
}

impl From<DatabaseEvent> for Entry {
    fn from(event: DatabaseEvent) -> Self {
        Self::Database(event)
    }
}

#[derive(serde::Serialize)]
#[serde(untagged)]
enum Saved<'a> {
    Site(&'a Fields<String>),
    Database(Fields<&'a str>),
}

impl Capture {
    pub fn open(module: &Module, config: Option<Config>) -> Result<Option<Self>, String> {
        let instrumented = module
            .imports()
            .any(|i| i.module() == "cerune" && i.name() == "trace_event_v1");
        let mut sections = module
            .custom_sections()
            .filter(|s| s.name() == "cerune.trace.v1");
        let section = sections.next();
        if instrumented != section.is_some() || sections.next().is_some() {
            return Err("trace_event_v1 requires one cerune.trace.v1 site table".into());
        }
        let Some(config) = config else {
            return Ok(None);
        };
        let section =
            section.ok_or("--trace requires a module built with emit-wat --with-trace")?;
        let table = std::str::from_utf8(section.data()).map_err(|_| "invalid trace site table")?;
        let sites: Vec<Fields<String>> = table
            .lines()
            .map(serde_json::from_str)
            .collect::<Result<_, _>>()
            .map_err(|_| "invalid trace site record")?;
        if sites.iter().any(|site| !site.is_control_flow()) {
            return Err("invalid trace site record: expected a control-flow event".into());
        }
        let events = if config.database {
            Events::WithDatabase(BoundedEvents::new(config.events))
        } else {
            Events::Sites(BoundedEvents::new(config.events))
        };
        Ok(Some(Self {
            config,
            sites,
            events,
        }))
    }
    pub fn record(&mut self, id: i32) -> Result<(), Error> {
        let id = id as u32 as usize;
        if id >= self.sites.len() {
            return Err(Error::new("unknown trace site"));
        }
        match &mut self.events {
            Events::Sites(events) => events.record(id),
            Events::WithDatabase(events) => events.record(Entry::Site(id)),
        }
        Ok(())
    }
    pub fn record_database(
        &mut self,
        origin: cerune_lang::runtime::output::Origin,
        report: &cerune_lang::runtime::db::Report,
    ) {
        if let Events::WithDatabase(events) = &mut self.events {
            events.record_database(origin, report);
        }
    }
    pub fn save(&self) -> Result<(), String> {
        match &self.events {
            Events::Sites(events) => {
                self.config
                    .save_rows(events.events().len(), events.incomplete(), |i| {
                        &self.sites[events.events()[i]]
                    })
            }
            Events::WithDatabase(events) => self.config.save_rows(
                events.events().len(),
                events.incomplete(),
                |i| match &events.events()[i] {
                    Entry::Site(id) => Saved::Site(&self.sites[*id]),
                    Entry::Database(event) => Saved::Database(event.fields()),
                },
            ),
        }
    }
}
