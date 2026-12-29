//! The instances of a running server: the present one, those that finish, and how another takes its place
//! (specs/040-blue-green-swaps research R1, R5, R7).

use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use adapter_http::{Finishing, IngressRules, Instance};
use adapter_index::{SiteIndex, SiteIndexes, SiteSitemap};
use adapter_sandbox::Locked;
use adapter_telemetry::OtelMetrics;
use application::live::{Live, Present};
use application::serving::{Answers as _, Current as _};
use application::telemetry::{Metrics as _, catalogue};
use domain::serving_way::HostName;
use jiff::Timestamp;

use crate::follow::{LiveSite, warn_of};
use crate::make::{Bus, Site};
use crate::memory::give_back;
use crate::outbound::Calling;
use crate::sitemap::Sitemap;

/// What requests are answered from.
pub type Answering = Instance<LiveSite, Bus>;

/// The present one.
pub type LiveInstance = Live<Answering, Locked<Present<Answering>>>;

/// So long an instance may finish its requests once another has taken its place, in times of a minute.
const FINISHING: u32 = 10;

/// So many may do that at the same time.
const AT_ONCE: usize = 2;

/// An instance whose plugins know that it started, and may call services.
pub struct Manned {
    answering: Arc<Answering>,
    calling: Calling,
    sitemap: Sitemap,
}

impl Manned {
    /// Tells the plugins of `events` that `site` starts, whose index is in `content`. No visitor gets it yet. It is
    /// answered under these `additional_hosts` too.
    pub fn new(
        (site, events): (Site, Bus),
        content: &SiteIndex,
        additional_hosts: Vec<HostName>,
    ) -> Self {
        let events = Arc::new(events);
        let calling = Calling::start(&events);
        events.started(&site.state.commit, &site.reading(None, Timestamp::now()));
        let rules = IngressRules {
            rate_limit: site.site.rate_limit(),
            cors: site.site.cors().clone(),
            base_address: site.site.base_address().clone(),
            additional_hosts,
            kept_out: site.discovery.kept_out().is_some(),
        };
        let metrics = site.metrics.clone();
        let live = LiveSite::new(Arc::new(site));
        let store = SiteSitemap::new(content);
        let sitemap = Sitemap::new((live.clone(), &events), store, metrics);
        Self {
            answering: Arc::new(Instance::new(live, events, rules)),
            calling,
            sitemap,
        }
    }

    /// Writes its sitemap. Whether there is one then, or there is to be none.
    pub fn write_sitemap(&mut self) -> bool {
        self.sitemap.write()
    }

    /// Its site.
    pub fn live(&self) -> LiveSite {
        self.answering.answers().clone()
    }

    /// Ends it without a visitor.
    pub fn give_up(self) {
        self.answering.answers().end();
        self.calling.stop();
    }
}

/// The instances of a server.
pub struct Instances {
    present: LiveInstance,
    duties: Mutex<Duties>,
    indexes: SiteIndexes,
    count: Arc<Count>,
    minute: Duration,
}

/// How many instances there are, for the operator.
struct Count {
    instances: Mutex<u8>,
    metrics: OtelMetrics,
}

impl Count {
    /// There is one more, or one less.
    fn change(&self, by: i8) {
        let mut instances = { self.instances.lock() }.unwrap_or_else(PoisonError::into_inner);
        *instances = instances.saturating_add_signed(by);
        let instances = f64::from(*instances);
        self.metrics
            .set(&catalogue::INSTANCE_PRESENT, instances, &[]);
    }
}

/// What is to be ended with the instances.
struct Duties {
    /// The calls to services of the present one.
    calling: Option<Calling>,
    /// Those that finish their requests, the oldest first.
    former: Vec<(Finishing, JoinHandle<()>)>,
}

impl Instances {
    /// The `first` is present. Each has its index in a folder of `indexes`. The time to finish requests is counted in times
    /// of this `minute`, and the instances with these `metrics`.
    pub fn new(
        first: Manned,
        indexes: SiteIndexes,
        metrics: OtelMetrics,
        minute: Duration,
    ) -> Self {
        let Manned {
            answering,
            calling,
            sitemap,
        } = first;
        sitemap.keep(indexes.clone());
        metrics.set(&catalogue::INSTANCE_PRESENT, 1.0, &[]);
        Self {
            count: Arc::new(Count {
                instances: Mutex::new(1),
                metrics,
            }),
            present: LiveInstance::new(answering),
            duties: Mutex::new(Duties {
                calling: Some(calling),
                former: Vec::new(),
            }),
            indexes,
            minute,
        }
    }

    /// The present one, for those who need to know when that is another.
    pub const fn live(&self) -> &LiveInstance {
        &self.present
    }

    /// The present site.
    pub fn site(&self) -> Arc<Site> {
        self.present.present().answers().now()
    }

    /// Answers from `next` from now on. The one before finishes its requests, tells its plugins that it stops, and ends.
    /// Once the server stops, `next` is given up instead. Whether it is present.
    pub fn exchange(&self, next: Manned) -> bool {
        let Some(former) = self.present.exchange(Arc::clone(&next.answering)) else {
            next.give_up();
            return false;
        };
        self.count.change(1);
        // Whoever looks after the site of that one sees that there is another.
        former.answers().end();
        next.sitemap.keep(self.indexes.clone());
        let mut duties = self.duties.lock().unwrap_or_else(PoisonError::into_inner);
        let calling = duties.calling.replace(next.calling);
        duties.former.retain(|(_, thread)| !thread.is_finished());
        let too_many = (duties.former.len() + 1).saturating_sub(AT_ONCE);
        for (finishing, _) in duties.former.iter().take(too_many) {
            finishing.hurry();
        }
        let finishing = former.finishing();
        let ending = Ending {
            site: former.answers().now(),
            events: Arc::clone(former.phases()),
            calling,
            at_most: self.minute * FINISHING,
            indexes: self.indexes.clone(),
            count: Arc::clone(&self.count),
        };
        drop(former);
        let waiting = finishing.clone();
        let thread = thread::spawn(move || ending.end(&waiting));
        duties.former.push((finishing, thread));
        true
    }

    /// Ends all of them, once the server has stopped, which told the plugins of the present one.
    pub fn stop(&self) {
        let (calling, former) = {
            let mut duties = self.duties.lock().unwrap_or_else(PoisonError::into_inner);
            (duties.calling.take(), std::mem::take(&mut duties.former))
        };
        for (finishing, _) in &former {
            finishing.hurry();
        }
        calling.into_iter().for_each(Calling::stop);
        for (_, thread) in former {
            // Whatever ended the thread before was in the log.
            let _ = thread.join();
        }
    }
}

/// What ends with an instance.
struct Ending {
    site: Arc<Site>,
    events: Arc<Bus>,
    calling: Option<Calling>,
    at_most: Duration,
    indexes: SiteIndexes,
    count: Arc<Count>,
}

impl Ending {
    /// Waits until its requests are `finishing`, and ends it.
    fn end(self, finishing: &Finishing) {
        let began = Instant::now();
        let finished = finishing.wait(self.at_most);
        let commit = self.site.state.commit.clone();
        let reading = self.site.reading(None, Timestamp::now());
        self.events.stopping(&commit, &reading);
        drop(reading);
        self.calling.into_iter().for_each(Calling::stop);
        drop((self.events, self.site));
        self.count.change(-1);
        tidy(&self.indexes);
        give_back();
        tracing::info!(
            %commit,
            milliseconds = began.elapsed().as_millis(),
            unfinished = !finished,
            "the former instance has ended"
        );
    }
}

/// Removes the indexes that nobody uses any more.
pub fn tidy(indexes: &SiteIndexes) {
    warn_of(indexes.tidy(), "indexes that nobody uses stay for now");
}
