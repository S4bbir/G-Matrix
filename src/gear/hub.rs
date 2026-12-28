//! Finds accessories and talks to them on a thread of its own, because they can take long to answer.
use super::{
    Driver, Gear, Light, Saved, What,
    headsets::{self, Headset},
    keyboards::{self, Keyboard},
    link::{self, Manner, Port, Usb},
    mice::{self, Mouse},
};
use crate::{aura::Lighting, hid};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub enum Order {
    /// What is plugged in now.
    Devices(Vec<hid::Info>),
    Set(String, What, i32),
    /// For one part of the device or all of it.
    Light(String, Option<usize>, Light),
    Sync(String, bool),
    /// The light of the laptop changed.
    Follow(Lighting),
    /// Whether somebody is looking.
    Watched(bool),
}
impl Order {
    /// A newer order makes this one pointless.
    fn replaced_by(&self, newer: &Order) -> bool {
        match (self, newer) {
            (Order::Devices(_), Order::Devices(_)) | (Order::Follow(_), Order::Follow(_)) => true,
            (Order::Set(a, w, _), Order::Set(b, x, _)) => (a, w) == (b, x),
            (Order::Light(a, z, _), Order::Light(b, y, _)) => (a, z) == (b, y),
            _ => false,
        }
    }
}

/// Several mice and keyboards can share this receiver.
const RECEIVER: u16 = 0x1ACE;
const RECEIVER_ASK: &str = "mi_02&col01";

/// A device that can be controlled, before it was opened.
struct Found {
    driver: Box<dyn Driver>,
    manner: Manner,
    info: hid::Info,
    /// For keyboards whose interface is not known.
    probe: Option<u8>,
}

struct Member {
    driver: Box<dyn Driver>,
    port: Box<dyn Port>,
    gear: Gear,
}
impl Member {
    fn poll(&mut self, saved: &Saved, laptop: &Lighting) {
        let was = self.gear.ready;
        if !self.driver.poll(self.port.as_ref(), &mut self.gear) {
            return;
        }
        self.driver.read(self.port.as_ref(), &mut self.gear, saved);
        // The laptop may have changed its light while this one was away.
        if !was && saved.synced && let Some(light) = self.gear.follow(laptop).filter(|l| self.gear.lights.first() != Some(l)) {
            self.light(None, light);
        }
    }
    fn light(&mut self, zone: Option<usize>, light: Light) -> bool {
        self.gear.relight(zone, light);
        self.driver.light(self.port.as_ref(), &self.gear, zone, &light)
    }
    fn set(&mut self, what: What, value: i32, saved: &Saved) -> bool {
        let done = self.gear.change(what, value) && self.driver.set(self.port.as_ref(), &self.gear, what);
        // Each profile has its own settings, and new stages have their own values.
        if !done || matches!(what, What::Profile | What::Stages) {
            self.driver.read(self.port.as_ref(), &mut self.gear, saved);
        }
        done
    }
}

#[derive(Clone)]
pub struct Hub {
    orders: Sender<Order>,
}
impl Hub {
    /// `publish` gets the list whenever it may have changed, `complain` a sentence for the user.
    pub fn start(
        saved: BTreeMap<String, Saved>,
        laptop: Lighting,
        publish: impl Fn(Vec<Gear>) + Send + 'static,
        complain: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (orders, inbox) = channel();
        thread::spawn(move || {
            Desk { members: vec![], failed: HashMap::new(), paired: vec![], asked: None, saved, laptop, complain: Box::new(complain) }.work(inbox, publish)
        });
        Self { orders }
    }
    pub fn send(&self, order: Order) {
        let _ = self.orders.send(order);
    }
}

struct Desk {
    members: Vec<Member>,
    /// Interfaces that could not be used, and how often they were tried.
    failed: HashMap<String, u8>,
    /// Products behind the shared receiver.
    paired: Vec<u16>,
    asked: Option<Instant>,
    saved: BTreeMap<String, Saved>,
    laptop: Lighting,
    complain: Box<dyn Fn(String) + Send>,
}

impl Desk {
    fn work(mut self, inbox: Receiver<Order>, publish: impl Fn(Vec<Gear>)) {
        let mut waiting: VecDeque<Order> = VecDeque::new();
        let mut watched = true;
        let mut polled = Instant::now();
        loop {
            // Rarely while nobody looks, to leave a wireless device in peace.
            let every = Duration::from_secs(if watched { 15 } else { 300 });
            if waiting.is_empty() {
                match inbox.recv_timeout(every.saturating_sub(polled.elapsed())) {
                    Ok(order) => waiting.push_back(order),
                    Err(RecvTimeoutError::Timeout) => {
                        polled = Instant::now();
                        for m in &mut self.members {
                            let saved = self.saved.get(&m.gear.model).cloned().unwrap_or_default();
                            m.poll(&saved, &self.laptop);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            waiting.extend(inbox.try_iter());
            if let Some(order) = waiting.pop_front() {
                if waiting.iter().any(|newer| order.replaced_by(newer)) {
                    continue;
                }
                if let Order::Watched(now) = order {
                    watched = now;
                    continue;
                }
                self.follow(order);
            }
            waiting.extend(inbox.try_iter());
            // An older state would undo what the window already shows.
            if waiting.is_empty() {
                publish(self.members.iter().map(|m| m.gear.clone()).collect());
            }
        }
    }

    fn follow(&mut self, order: Order) {
        match order {
            Order::Devices(devices) => self.look(&devices),
            Order::Set(id, what, value) => {
                let Some(i) = self.awake(&id) else { return };
                let m = &mut self.members[i];
                let saved = self.saved.entry(m.gear.model.clone()).or_default();
                let before = saved.clone();
                saved.keep(what, value);
                if !m.set(what, value, &before) {
                    *saved = before;
                    self.refused(i);
                }
            }
            Order::Light(id, zone, light) => {
                let Some(i) = self.awake(&id) else { return };
                let m = &mut self.members[i];
                self.saved.entry(m.gear.model.clone()).or_default().light = Some(light);
                if !m.light(zone, light) {
                    self.refused(i);
                }
            }
            Order::Sync(id, on) => {
                let Some(i) = self.members.iter().position(|m| m.gear.id == id) else { return };
                self.saved.entry(self.members[i].gear.model.clone()).or_default().synced = on;
                if on {
                    self.copy(i);
                }
            }
            Order::Follow(laptop) => {
                self.laptop = laptop;
                (0..self.members.len()).for_each(|i| self.copy(i));
            }
            Order::Watched(_) => {}
        }
    }

    /// Asks a device that did not answer before once more.
    fn rouse(&mut self, i: usize) {
        let m = &mut self.members[i];
        if !m.gear.ready {
            m.poll(&self.saved.get(&m.gear.model).cloned().unwrap_or_default(), &self.laptop);
        }
    }
    fn awake(&mut self, id: &str) -> Option<usize> {
        let i = self.members.iter().position(|m| m.gear.id == id)?;
        self.rouse(i);
        if !self.members[i].gear.ready {
            (self.complain)(format!("{} does not answer. Wake it up and try again.", self.members[i].gear.name));
            return None;
        }
        Some(i)
    }
    fn refused(&self, i: usize) {
        (self.complain)(format!("{} did not accept the change.", self.members[i].gear.name));
    }
    /// Gives a synced device the light of the laptop. A sleeping one gets it when it wakes up.
    fn copy(&mut self, i: usize) {
        if !self.saved.get(&self.members[i].gear.model).is_some_and(|s| s.synced) {
            return;
        }
        self.rouse(i);
        let m = &mut self.members[i];
        if m.gear.ready && let Some(light) = m.gear.follow(&self.laptop) && !m.light(None, light) {
            self.refused(i);
        }
    }

    fn look(&mut self, devices: &[hid::Info]) {
        self.members.retain(|m| devices.iter().any(|d| d.path == m.gear.id));
        self.failed.retain(|path, _| devices.iter().any(|d| d.path == *path));
        self.ask_receiver(devices);
        for found in find(devices, &self.paired) {
            let path = found.info.path.clone();
            let known = self.members.iter().any(|m| m.gear.id == path) || self.failed.get(&path).is_some_and(|n| *n >= 3);
            // Only one interface of a keyboard is the right one.
            let other = found.probe.is_some() && self.members.iter().any(|m| m.gear.product == found.info.product);
            if known || other {
                continue;
            }
            match open(found) {
                Some(mut member) => {
                    let saved = self.saved.get(&member.gear.model).cloned().unwrap_or_default();
                    member.poll(&saved, &self.laptop);
                    self.members.push(member);
                }
                None => *self.failed.entry(path).or_default() += 1,
            }
        }
    }

    /// Asks the shared receiver which devices it serves.
    fn ask_receiver(&mut self, devices: &[hid::Info]) {
        let Some(info) = link::interface(devices, RECEIVER, Some(RECEIVER_ASK), 64) else {
            (self.paired, self.asked) = (vec![], None);
            return;
        };
        let often = Duration::from_secs(if self.paired.is_empty() { 0 } else { 60 });
        if self.asked.is_some_and(|t| t.elapsed() < often) {
            return;
        }
        self.asked = Some(Instant::now());
        let answer = Usb::open(info, Manner { easy: true, tries: 1, ..Manner::MOUSE }).ok().and_then(|usb| usb.ask(&[0x01, 0xA0], 2));
        if let Some(paired) = answer.map(|a| products(&a)).filter(|p| !p.is_empty() && *p != self.paired) {
            self.members.retain(|m| m.gear.product != RECEIVER);
            self.paired = paired;
        }
    }
}

/// The USB numbers of the paired devices, four bytes apart.
fn products(answer: &[u8]) -> Vec<u16> {
    let known = |p: &u16| mice::MODELS.iter().any(|m| m.paired && m.product == *p) || keyboards::MODELS.iter().any(|k| k.paired && k.product == *p);
    answer.get(5..).unwrap_or_default().chunks_exact(4).map(|c| u16::from_le_bytes([c[0], c[1]])).filter(known).collect()
}

/// Everything in the list that GMatrix has a driver for.
fn find(devices: &[hid::Info], paired: &[u16]) -> Vec<Found> {
    let mut all = vec![];
    let mut add = |driver: Box<dyn Driver>, manner, info: &hid::Info, probe| all.push(Found { driver, manner, info: info.clone(), probe });
    let serves = |on_receiver: bool, product: u16| if on_receiver { paired.contains(&product) } else { devices.iter().any(|d| d.product == product) };
    let usb = |on_receiver: bool, product: u16| if on_receiver { RECEIVER } else { product };
    let mut mouse_found = false;
    for model in mice::MODELS.iter().filter(|m| serves(m.paired, m.product)) {
        // The receiver has one channel for a mouse and one for a keyboard.
        if model.paired && std::mem::replace(&mut mouse_found, true) {
            continue;
        }
        if let Some(info) = link::interface(devices, usb(model.paired, model.product), Some(model.path), 64) {
            let extreme = model.product == 0x1AD0 && info.name.to_ascii_uppercase().contains("EXTREME");
            let model = if extreme { mice::HARPE_2_EXTREME } else { *model };
            add(Box::new(Mouse::new(model, false)), Manner::MOUSE, info, None);
        }
    }
    let mut keyboard_found = false;
    for model in keyboards::MODELS.iter().filter(|m| serves(m.paired, m.product)) {
        if model.paired && std::mem::replace(&mut keyboard_found, true) {
            continue;
        }
        let product = usb(model.paired, model.product);
        let driver = || Box::new(Keyboard { model: *model });
        if let Some(path) = model.path {
            if let Some(info) = link::interface(devices, product, Some(path), 64) {
                add(driver(), Manner::KEYBOARD, info, None);
            }
            continue;
        }
        let mut candidates: Vec<_> = devices.iter().filter(|d| d.product == product && d.output_len >= 64).collect();
        candidates.sort_by_key(|d| d.usage_page != 0xFF00);
        candidates.into_iter().for_each(|info| add(driver(), Manner::KEYBOARD, info, Some(model.report)));
    }
    for model in headsets::MODELS {
        let headset = Headset::new(*model);
        if let Some(info) = headset.interface(devices) {
            let manner = headset.manner();
            add(Box::new(headset), manner, info, None);
        }
    }
    all
}

fn open(found: Found) -> Option<Member> {
    let Found { mut driver, manner, info, probe } = found;
    let usb = Usb::open(&info, manner).ok()?;
    if probe.is_some_and(|report| !keyboards::answers(&usb, report)) {
        return None;
    }
    let mut gear = driver.describe();
    gear.id = info.path.clone();
    gear.model = format!("{:04X}", gear.product);
    if info.product == RECEIVER {
        if gear.kind == super::Kind::Mouse
            && usb.ask(&[0x03, 0x7D, 0x20, 0x02], 3).is_some_and(|a| a[5] == 1)
            && let Some(model) = mice::MODELS.iter().find(|m| m.paired && m.product == gear.product)
        {
            driver = Box::new(Mouse::new(*model, true));
        }
        gear.product = RECEIVER;
    }
    Some(Member { driver, port: Box::new(usb), gear })
}

#[cfg(test)]
mod tests {
    use super::{super::link::fake::Fake, *};
    use crate::aura::Effect;
    use std::sync::{Arc, Mutex};

    fn info(path: &str, product: u16, usage_page: u16, name: &str) -> hid::Info {
        let path = format!(r"\\?\HID#VID_0B05&PID_{product:04X}&{path}#8&1&0000");
        hid::Info { path, name: name.into(), product, usage_page, usage: 1, input_len: 64, output_len: 64, feature_len: 0, reports: vec![] }
    }

    #[test]
    fn finds_the_mouse_and_the_keyboard_behind_the_receiver() {
        let mut answer = vec![1, 0xA0, 0, 0, 0];
        answer.extend([0xD7, 0x1A, 1, 0, 0x85, 0x1A, 1, 0, 0, 0, 0, 0]);
        let paired = products(&answer);
        assert_eq!(paired, [0x1AD7, 0x1A85]);
        let devices = [info("MI_02&Col01", RECEIVER, 0xFF00, ""), info("MI_02&Col02", RECEIVER, 0xFF00, ""), info("MI_02&Col03", RECEIVER, 0xFF00, "")];
        let found = find(&devices, &paired);
        let names: Vec<_> = found.iter().map(|f| (f.driver.describe().name, f.info.path == devices[2].path)).collect();
        assert_eq!(names, [("ROG Strix Impact III Wireless".to_string(), true), ("ROG Azoth".to_string(), false)]);
        assert!(find(&devices, &[]).is_empty());
    }

    #[test]
    fn finds_devices_on_a_cable() {
        let devices = [
            info("MI_02&Col03", 0x1AD0, 0xFF00, "ROG HARPE II ACE EXTREME EDITION 20"),
            info("MI_00", 0x1875, 0x01, ""),
            info("MI_01", 0x1875, 0xFF00, ""),
            info("MI_03", 0x1AFA, 0xFF00, ""),
            info("MI_02&Col04", 0x19B6, 0xFF31, "N-KEY Device"),
        ];
        let found = find(&devices, &[]);
        let names: Vec<_> = found.iter().map(|f| f.driver.describe().name).collect();
        assert_eq!(names, ["ROG Harpe II Extreme Edition 20 (Wireless)", "ROG Strix Flare", "ROG Strix Flare", "ROG Delta II"]);
        assert_eq!(found[1].info.path, devices[2].path, "the likely interface is tried first");
        // Nothing of the laptop itself is touched.
        assert!(find(&devices[4..], &[]).is_empty());
    }

    fn desk(port: &Fake) -> (Desk, Arc<Mutex<Vec<String>>>) {
        let model = mice::MODELS.iter().find(|m| m.product == 0x1AD7).unwrap();
        let driver = Box::new(Mouse::new(*model, false));
        let gear = Gear { id: "a".into(), model: "1AD7".into(), ..driver.describe() };
        let said = Arc::new(Mutex::new(vec![]));
        let heard = said.clone();
        let complain = Box::new(move |t| heard.lock().unwrap().push(t));
        let members = vec![Member { driver, port: Box::new(port.clone()), gear }];
        (Desk { members, failed: HashMap::new(), paired: vec![], asked: None, saved: BTreeMap::new(), laptop: Lighting::default(), complain }, said)
    }
    fn awake() -> Fake {
        Fake::default().with(&[3, 0x12], &[(5, 80), (11, 0), (12, 1)])
    }

    #[test]
    fn a_synced_mouse_follows_the_laptop() {
        let port = awake();
        let (mut desk, said) = desk(&port);
        desk.members[0].poll(&Saved::default(), &Lighting::default());
        port.changes();
        let light = |effect| Lighting { effect, colors: [[1, 2, 3]; 4], ..Default::default() };
        desk.follow(Order::Follow(light(Effect::Static)));
        assert!(port.changes().is_empty(), "only if the user wants it");
        desk.follow(Order::Sync("a".into(), true));
        assert_eq!(port.changes()[0][2..11], [0x28, 3, 0, 0, 100, 1, 2, 3, 0]);
        desk.follow(Order::Follow(light(Effect::Dark)));
        assert_eq!(port.changes()[0][5], 0xF0);
        assert!(said.lock().unwrap().is_empty());
    }

    #[test]
    fn a_sleeping_mouse_says_so_and_catches_up() {
        let (mut desk, said) = desk(&Fake { silent: true, ..Default::default() });
        desk.members[0].poll(&Saved::default(), &Lighting::default());
        desk.follow(Order::Set("a".into(), What::Rate, 2));
        assert!(said.lock().unwrap()[0].contains("Wake it up"));
        desk.follow(Order::Sync("a".into(), true));
        let port = awake();
        desk.members[0].port = Box::new(port.clone());
        let saved = desk.saved["1AD7"].clone();
        desk.members[0].poll(&saved, &Lighting::default());
        assert_eq!(port.changes()[0][1..3], [0x51, 0x28], "it gets the light of the laptop");
    }

    #[test]
    fn a_refused_change_is_told_and_forgotten() {
        let port = awake();
        let (mut desk, said) = desk(&port);
        desk.members[0].poll(&Saved::default(), &Lighting::default());
        desk.members[0].port = Box::new(Fake { silent: true, ..Default::default() });
        desk.follow(Order::Set("a".into(), What::Snapping, 1));
        assert!(said.lock().unwrap()[0].contains("did not accept"));
        assert!(desk.saved["1AD7"].values.is_empty());
        desk.follow(Order::Set("gone".into(), What::Rate, 1));
        assert_eq!(said.lock().unwrap().len(), 1);
    }

    #[test]
    fn only_the_newest_of_the_same_change_counts() {
        let set = |w, v| Order::Set("a".into(), w, v);
        assert!(set(What::Dpi(0), 1).replaced_by(&set(What::Dpi(0), 2)));
        assert!(!set(What::Dpi(0), 1).replaced_by(&set(What::Dpi(1), 2)));
        assert!(!Order::Watched(true).replaced_by(&Order::Watched(false)));
    }
}
