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
    WithRuntime(BoundedEvents<Entry>),
}

enum Entry {
    Site(usize),
    Clock {
        site: cerune_lang::runtime::trace::Site,
        sample: Result<u64, cerune_lang::runtime::clock::Error>,
    },
    Tcp(cerune_lang::runtime::net::Report),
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
    Runtime(Fields<&'a str>),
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
        let clock = module
            .imports()
            .any(|i| i.module() == "cerune" && i.name() == "clock_monotonic_ns_v1");
        let events = if config.database || config.tcp || clock {
            Events::WithRuntime(BoundedEvents::new(config.events))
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
            Events::WithRuntime(events) => events.record(Entry::Site(id)),
        }
        Ok(())
    }
    pub fn record_clock(
        &mut self,
        site: cerune_lang::runtime::trace::Site,
        sample: Result<u64, cerune_lang::runtime::clock::Error>,
    ) {
        if let Events::WithRuntime(events) = &mut self.events {
            events.record(Entry::Clock { site, sample });
        }
    }
    pub fn record_database(
        &mut self,
        origin: cerune_lang::runtime::output::Origin,
        report: &cerune_lang::runtime::db::Report,
    ) {
        if self.config.database
            && let Events::WithRuntime(events) = &mut self.events
        {
            events.record_database(origin, report);
        }
    }
    pub fn record_tcp(&mut self, report: cerune_lang::runtime::net::Report) {
        if self.config.tcp
            && let Events::WithRuntime(events) = &mut self.events
        {
            events.record(Entry::Tcp(report));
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
            Events::WithRuntime(events) => self.config.save_rows(
                events.events().len(),
                events.incomplete(),
                |i| match &events.events()[i] {
                    Entry::Clock { site, sample } => Saved::Runtime(Fields::clock(*site, *sample)),
                    Entry::Site(id) => Saved::Site(&self.sites[*id]),
                    Entry::Database(event) => Saved::Runtime(event.fields()),
                    Entry::Tcp(report) => Saved::Runtime(report.fields()),
                },
            ),
        }
    }
}
